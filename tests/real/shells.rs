//! Shells: what they write is found, and what is left is read as before.

use std::fs;
use std::process::Command;

use crate::common::{Home, secret};
use crate::terminal::{Terminal, directory_of, once, shell_marker};
use crate::{has, output};

/// Commands that are hard to write down, with a secret between them.
fn lines(secret: &str) -> Vec<String> {
    vec![
        "echo \u{e9}t\u{e9} \u{2019}quote\u{2019} \u{65e5}\u{672c} \u{144} \u{1f600}".to_owned(),
        format!("export DB_PASSWORD='{secret}'"),
        "echo \"two\nlines\"".to_owned(),
        "echo 'back\\\\slash \\n' \\\\".to_owned(),
        format!("echo 'a\nmysql -p{secret} b\nc'"),
        ": 1700000000:0;echo no date".to_owned(),
        "echo '#1700000000'".to_owned(),
        format!("true --password='\u{f8}{secret}'"),
        "echo end".to_owned(),
    ]
}

struct Shell {
    name: &'static str,
    open: &'static str,
    settings: &'static str,
    content: &'static str,
    history: &'static str,
    /// Prints the history as the shell reads it.
    list: fn(&Home) -> Command,
}

fn list_bash(home: &Home) -> Command {
    let script = "HISTTIMEFORMAT=$'\\x1f'; history -r ~/.bash_history; history";
    once(home, "bash", &["--norc", "-c", script])
}

fn list_zsh(home: &Home) -> Command {
    let script = "HISTSIZE=10000 SAVEHIST=10000; fc -R ~/.zsh_history; \
                  zmodload zsh/parameter; for n in ${(kon)history}; do print -rn -- $'\\x1f'\"$history[$n]\"; done";
    once(home, "zsh", &["-f", "-c", script])
}

fn list_fish(home: &Home) -> Command {
    once(
        home,
        "fish",
        &["-c", "builtin history search --null --reverse"],
    )
}

const SHELLS: [Shell; 6] = [
    Shell {
        name: "bash",
        open: "bash -i",
        settings: ".bashrc",
        content: "",
        history: ".bash_history",
        list: list_bash,
    },
    Shell {
        name: "bash",
        open: "bash -i",
        settings: ".bashrc",
        content: "HISTTIMEFORMAT='%F '\nshopt -s histappend cmdhist lithist\nPROMPT_COMMAND='history -a'\n",
        history: ".bash_history",
        list: list_bash,
    },
    Shell {
        name: "zsh",
        open: "zsh -d -i",
        settings: ".zshrc",
        content: "HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\n",
        history: ".zsh_history",
        list: list_zsh,
    },
    Shell {
        name: "zsh",
        open: "zsh -d -i",
        settings: ".zshrc",
        content: "HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\nsetopt share_history extended_history\n",
        history: ".zsh_history",
        list: list_zsh,
    },
    Shell {
        name: "zsh",
        open: "zsh -d -i",
        settings: ".zshrc",
        content: "HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\nsetopt inc_append_history_time hist_fcntl_lock\n",
        history: ".zsh_history",
        list: list_zsh,
    },
    Shell {
        name: "fish",
        open: "fish",
        settings: ".config/fish/config.fish",
        content: "",
        history: ".local/share/fish/fish_history",
        list: list_fish,
    },
];

impl Shell {
    fn home(&self) -> Home {
        Home::with(&[(self.settings, self.content), (".hushlogin", "")])
    }

    /// fish leaves out what was entered in the second in which it starts.
    fn listed(&self, home: &Home) -> Vec<String> {
        for _ in 0..50 {
            let listed = output(&mut (self.list)(home));
            if !listed.is_empty() {
                return commands(self.name, &listed);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{} lists nothing", self.name);
    }
}

#[test]
fn every_shell_reads_the_rest_as_before() {
    for shell in &SHELLS {
        if !has(shell.name) {
            continue;
        }
        let home = shell.home();
        let secret = secret(5);
        let mut terminal = Terminal::open(&home, shell.open, shell_marker);
        for line in lines(&secret) {
            terminal.enter(&line);
        }
        terminal.close("exit");
        let written = home.text(shell.history);
        assert!(written.contains(&secret), "{}: {written}", shell.name);
        let mut expected = shell.listed(&home);
        expected.retain(|command| !command.contains(&secret));
        if shell.content.contains("HISTTIMEFORMAT") {
            // bash 3.2 reads the lines of one command as several, and they go
            // together.
            expected.retain(|line| !["echo 'a", "c'"].contains(&line.as_str()));
        }

        let run = home.run(&["remove", "--yes"]);
        assert!([Some(0), Some(1)].contains(&run.code), "{}", run.stderr);
        let left = home.text(shell.history);
        assert!(!left.contains(&secret), "{}: {left}", shell.name);
        assert_eq!(home.run(&["find", "--quiet"]).code, Some(0));

        let mut after = shell.listed(&home);
        for listed in [&mut expected, &mut after] {
            // bash 3.2 lists the dates as commands.
            listed.retain(|line| !(line.starts_with("#1") && line.len() == 11));
        }
        assert_eq!(after, expected, "{} {}\n{left}", shell.name, shell.content);
        assert!(
            after.iter().any(|command| command.contains('\u{e9}')),
            "{after:?}"
        );
    }
}

/// The commands in what the shell listed. bash puts a number before each.
fn commands(shell: &str, listed: &str) -> Vec<String> {
    if shell == "fish" {
        return listed.split('\0').map(ToOwned::to_owned).collect();
    }
    let command = |part: &str| {
        let part = if shell == "bash" {
            part.trim_end_matches(' ')
                .trim_end_matches(|byte: char| byte.is_ascii_digit())
        } else {
            part
        };
        part.trim_end().to_owned()
    };
    listed.split('\u{1f}').skip(1).map(command).collect()
}

/// The line that `remove` prints for an open shell works in it, also when
/// something is not saved yet and when every prompt writes the whole history.
#[test]
fn an_open_shell_can_be_made_to_forget() {
    for shell in SHELLS.iter().chain(&WRITING) {
        if !has(shell.name) {
            continue;
        }
        let (line, is_saving) = match shell.name {
            "bash" => (histsecret::problem::REMOVE_BASH, true),
            "zsh" => (histsecret::problem::REMOVE_ZSH, true),
            _ => (histsecret::problem::RELOAD_FISH, false),
        };
        let home = shell.home();
        if shell.name == "bash" {
            // The line is only printed for a history that is there, and without
            // one bash 3.2 saves nothing before it closes.
            home.write(shell.history, "echo old\n");
        }
        let secret = secret(6);
        let mut terminal = Terminal::open(&home, shell.open, shell_marker);
        let directory = directory_of(env!("CARGO_BIN_EXE_histsecret"));
        terminal.enter(&if shell.name == "fish" {
            format!("set PATH {directory} $PATH")
        } else {
            format!("PATH={directory}:$PATH")
        });
        terminal.enter("echo before");
        terminal.enter(&format!("export DB_PASSWORD={secret}"));
        if !is_saving {
            let run = home.run(&["remove", "--yes"]);
            assert_eq!(run.code, Some(0), "{}", run.stderr);
            assert!(run.stderr.contains(line), "{}", run.stderr);
        }
        terminal.enter(line);
        terminal.enter("echo after");
        terminal.close("exit");
        let left = home.text(shell.history);
        assert!(
            !left.contains(&secret),
            "{} {}: {left}",
            shell.name,
            shell.content
        );
        for line in ["echo before", "echo after"] {
            assert!(
                left.contains(line),
                "{} {}: {left}",
                shell.name,
                shell.content
            );
        }
    }
}

/// Shells that write everything that they remember, and one of which nobody can
/// say it.
const WRITING: [Shell; 4] = [
    Shell {
        content: "PROMPT_COMMAND='history -w'\n",
        ..SHELLS[0]
    },
    Shell {
        content: "trap 'history -w' EXIT\n",
        ..SHELLS[0]
    },
    Shell {
        content: "HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\nunsetopt appendhistory\n",
        ..SHELLS[2]
    },
    Shell {
        content: "eval \"$SETTINGS_OF_SOMEBODY\"\nPROMPT_COMMAND='history -w'\n",
        ..SHELLS[0]
    },
];

/// `remove` exits with 4 when the open shell brings the secret back, and not when
/// it does not.
#[test]
fn the_exit_code_tells_whether_an_open_shell_writes_it_back() {
    for (shell, comes_back) in SHELLS
        .iter()
        .map(|shell| (shell, false))
        .chain(WRITING.iter().map(|shell| (shell, true)))
    {
        if !has(shell.name) {
            continue;
        }
        let save = match shell.name {
            "bash" => histsecret::problem::SAVE_BASH,
            "zsh" => histsecret::problem::SAVE_ZSH,
            _ => "true",
        };
        let home = shell.home();
        if shell.name == "bash" {
            // Without a file bash 3.2 saves nothing before it closes.
            home.write(shell.history, "echo old\n");
        }
        let secret = secret(6);
        let mut terminal = Terminal::open(&home, shell.open, shell_marker);
        terminal.enter(&format!("export DB_PASSWORD={secret}"));
        terminal.enter(save);
        let run = home.run(&["remove", "--yes", "--quiet"]);
        let code = if comes_back { 4 } else { 0 };
        let what = format!("{} {}: {}", shell.name, shell.content, run.stderr);
        assert_eq!(run.code, Some(code), "{what}");
        assert_eq!(
            run.stderr.contains("removed commands"),
            comes_back,
            "{what}"
        );
        terminal.enter("true");
        terminal.close("exit");
        let left = home.text(shell.history);
        assert_eq!(left.contains(&secret), comes_back, "{what} {left}");
    }
}

/// A history that a shell keeps under another name is found through its
/// settings.
#[test]
fn a_history_with_another_name_is_found() {
    if !has("zsh") {
        return;
    }
    let home = Home::with(&[(
        ".zshrc",
        "export HISTFILE=\"${XDG_STATE_HOME:-$HOME/.local/state}/zsh-own\"\nHISTSIZE=100\nSAVEHIST=100\n",
    )]);
    fs::create_dir_all(home.path(".local/state")).unwrap();
    let mut terminal = Terminal::open(&home, "zsh -d -i", shell_marker);
    terminal.enter(&format!("export DB_PASSWORD={}", secret(1)));
    terminal.close("exit");
    assert_eq!(home.run(&["find", "--quiet"]).code, Some(1));
}
