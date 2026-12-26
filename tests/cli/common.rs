use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

/// A home directory of its own. The program never runs with another one, so
/// that no test can reach the histories of the person who runs it.
pub(crate) struct Home {
    directory: TempDir,
}

#[derive(Debug)]
pub(crate) struct Run {
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Home {
    pub(crate) fn new() -> Self {
        let directory = TempDir::with_prefix("histsecret-test-").expect("a temporary directory");
        Self { directory }
    }

    pub(crate) fn with(files: &[(&str, &str)]) -> Self {
        let home = Self::new();
        for (name, content) in files {
            home.write(name, content);
        }
        home
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.directory.path().join(name)
    }

    pub(crate) fn write(&self, name: &str, content: impl AsRef<[u8]>) {
        let path = self.path(name);
        fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
        fs::write(path, content).expect("the file is written");
    }

    pub(crate) fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.path(name)).expect("the file is read")
    }

    pub(crate) fn text(&self, name: &str) -> String {
        String::from_utf8_lossy(&self.read(name)).into_owned()
    }

    pub(crate) fn command<A: AsRef<OsStr>>(&self, arguments: &[A]) -> Command {
        let mut command = self.around(env!("CARGO_BIN_EXE_histsecret"));
        command.args(arguments);
        command
    }

    /// Any program, with this home directory and nothing else of the person who
    /// runs the tests.
    pub(crate) fn around(&self, program: &str) -> Command {
        let home = self.directory.path();
        refuse_real_home(home);
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", home)
            .env("TZ", "UTC")
            .current_dir(home);
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", profile);
        }
        command
    }

    pub(crate) fn run<A: AsRef<OsStr>>(&self, arguments: &[A]) -> Run {
        let output = self.command(arguments).stdin(Stdio::null()).output();
        output.expect("the program starts").into()
    }

    pub(crate) fn run_with_input<A: AsRef<OsStr>>(&self, arguments: &[A], input: &[u8]) -> Run {
        let mut child = self
            .command(arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let mut stdin = child.stdin.take().expect("the input is a pipe");
        // A program that stops at wrong usage does not read its input.
        let _ = stdin.write_all(input);
        drop(stdin);
        child.wait_with_output().expect("the program ends").into()
    }

    /// The names of all files, to see what was left behind.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names = Vec::new();
        let mut directories = vec![self.directory.path().to_owned()];
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(directory)
                .expect("the directory is read")
                .flatten()
            {
                let path = entry.path();
                if entry.file_type().expect("the type is known").is_dir() {
                    directories.push(path);
                } else {
                    let name = path
                        .strip_prefix(self.directory.path())
                        .expect("it is inside");
                    names.push(String::from_utf8_lossy(name.as_os_str().as_bytes()).into_owned());
                }
            }
        }
        names.sort();
        names
    }
}

fn refuse_real_home(home: &Path) {
    let real = std::env::var_os("HOME").map(PathBuf::from);
    assert!(
        home.starts_with(std::env::temp_dir())
            && real.is_none_or(|real| !home.starts_with(&real) && real != home),
        "the tests only run in a temporary directory"
    );
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        let text = |bytes| String::from_utf8(bytes).expect("the output is UTF-8");
        Self {
            code: output.status.code(),
            stdout: text(output.stdout),
            stderr: text(output.stderr),
        }
    }
}

/// A secret of 18 characters that is different for every number.
pub(crate) fn secret(number: usize) -> String {
    let letters = b"kQ7vR2mWx9Lp4ZtB8nHc3Jd6Fs5Gy";
    (0..18)
        .map(|at| char::from(letters[(number * 7 + at * at + at * 3) % letters.len()]))
        .collect()
}
