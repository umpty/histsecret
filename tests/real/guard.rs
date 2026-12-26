//! The settings that keep a command with a secret out of the history file.

use std::process::Command;

use crate::common::{Home, secret};
use crate::has;
use crate::terminal::{Terminal, shell_marker};

fn power_shell_marker(number: usize) -> String {
    format!("echo ('rea' + 'dy-{number}')")
}

struct Guarded {
    name: &'static str,
    open: &'static str,
    settings: &'static str,
    /// With `<P>` in the place of the directory of the program.
    content: &'static str,
    history: &'static str,
    marker: fn(usize) -> String,
}

const GUARDED: [Guarded; 7] = [
    Guarded {
        name: "bash",
        open: "bash -i",
        settings: ".bashrc",
        content: "PATH=<P>:$PATH\neval \"$(histsecret guard bash)\"\n",
        history: ".bash_history",
        marker: shell_marker,
    },
    Guarded {
        name: "bash",
        open: "bash -i",
        settings: ".bashrc",
        content: "PATH=<P>:$PATH\nHISTCONTROL=ignoreboth\nHISTTIMEFORMAT='%F '\nPROMPT_COMMAND='history -a'\neval \"$(histsecret guard bash)\"\n",
        history: ".bash_history",
        marker: shell_marker,
    },
    Guarded {
        name: "zsh",
        open: "zsh -d -i",
        settings: ".zshrc",
        content: "PATH=<P>:$PATH\nHISTFILE=~/.zsh_history HISTSIZE=100 SAVEHIST=100\neval \"$(histsecret guard zsh)\"\n",
        history: ".zsh_history",
        marker: shell_marker,
    },
    Guarded {
        name: "zsh",
        open: "zsh -d -i",
        settings: ".zshrc",
        content: "PATH=<P>:$PATH\nHISTFILE=~/.zsh_history HISTSIZE=100 SAVEHIST=100\nsetopt share_history ksh_arrays sh_word_split\nalias print=false\neval \"$(histsecret guard zsh)\"\n",
        history: ".zsh_history",
        marker: shell_marker,
    },
    Guarded {
        name: "fish",
        open: "fish",
        settings: ".config/fish/config.fish",
        content: "set PATH <P> $PATH\nhistsecret guard fish | source\n",
        history: ".local/share/fish/fish_history",
        marker: shell_marker,
    },
    Guarded {
        name: "fish",
        open: "fish",
        settings: ".config/fish/config.fish",
        content: "set PATH <P> $PATH\nfunction fish_should_add_to_history\n  not string match -q '*unwanted*' -- $argv[1]\nend\nhistsecret guard fish | source\n",
        history: ".local/share/fish/fish_history",
        marker: shell_marker,
    },
    Guarded {
        name: "pwsh",
        open: "pwsh -NoLogo",
        settings: ".config/powershell/profile.ps1",
        content: "$env:PATH = '<P>:' + $env:PATH\nhistsecret guard powershell | Out-String | Invoke-Expression\n",
        history: ".local/share/powershell/PSReadLine/ConsoleHost_history.txt",
        marker: power_shell_marker,
    },
];

#[test]
fn a_guarded_shell_does_not_save_a_secret() {
    for shell in &GUARDED {
        let is_left_out = match shell.name {
            "fish" => has("fish") && !fish_can_be_guarded(),
            "pwsh" => std::env::var("REQUIRED").is_ok_and(|names| !names.contains("pwsh")),
            _ => false,
        };
        if is_left_out || !has(shell.name) {
            continue;
        }
        for again in [0, 2] {
            is_guarded(shell, again);
        }
    }
}

/// Reads the settings some more times, as people do after they changed them.
fn is_guarded(shell: &Guarded, again: usize) {
    let home = Home::with(&[
        (shell.settings, &with_program(shell.content)),
        (
            shell.history,
            if shell.name == "fish" {
                ""
            } else {
                "echo old\n"
            },
        ),
    ]);
    let secret = secret(3);
    let mut terminal = Terminal::open(&home, shell.open, shell.marker);
    for _ in 0..again {
        terminal.enter(&if shell.name == "pwsh" {
            ". $PROFILE".to_owned()
        } else {
            format!("source ~/{}", shell.settings)
        });
    }
    terminal.enter("echo first");
    terminal.enter(&format!("echo --password={secret}"));
    assert!(
        terminal.shown().contains("secret in this command"),
        "{}",
        terminal.shown()
    );
    terminal.enter("echo \"two\nlines\"");
    terminal.enter("echo last");
    if shell.name != "pwsh" {
        terminal.send("false");
        terminal.enter(if shell.name == "fish" {
            "echo code-$status"
        } else {
            "echo code-$?"
        });
        assert!(terminal.shown().contains("code-1"), "{}", terminal.shown());
    }
    terminal.close("exit");
    let saved = home.text(shell.history);
    assert!(
        !saved.contains(&secret),
        "{} {}: {saved}",
        shell.name,
        shell.content
    );
    for line in ["echo first", "echo last", "lines", "false", "code-"] {
        let is_entered = shell.name != "pwsh" || !["false", "code-"].contains(&line);
        assert!(
            saved.contains(line) || !is_entered,
            "{} {}: {saved}",
            shell.name,
            shell.content
        );
    }
    assert!(
        shell.name == "fish" || saved.contains("echo old"),
        "{saved}"
    );
    assert_eq!(home.run(&["find", "--quiet"]).code, Some(0));
}

fn with_program(settings: &str) -> String {
    let directory = crate::terminal::directory_of(env!("CARGO_BIN_EXE_histsecret"));
    settings.replace("<P>", &directory)
}

/// Settings of bash that save every command by themselves, before the guard
/// sees it or after.
const SAVING: [&str; 7] = [
    "trap 'history -a' DEBUG\nGUARD",
    "HISTTIMEFORMAT='%F '\ntrap 'history -a' DEBUG\nGUARD",
    "GUARD\nPROMPT_COMMAND=\"history -a; ${PROMPT_COMMAND[0]}\"",
    "PROMPT_COMMAND='history -a; history -c; history -r'\nGUARD",
    "GUARD\nPROMPT_COMMAND=\"history -a; history -c; history -r; ${PROMPT_COMMAND[0]}\"",
    "GUARD\nPROMPT_COMMAND=\"${PROMPT_COMMAND[0]}; history -a; history -c; history -r\"",
    "HISTCONTROL=ignoreboth:erasedups\nGUARD",
];

#[test]
fn a_guarded_bash_loses_no_other_command() {
    if !has("bash") {
        return;
    }
    for settings in SAVING {
        for paste in [["", ""], ["\x1b[200~", "\x1b[201~"]] {
            if !paste[0].is_empty() && !is_bash_from_5_1() {
                continue;
            }
            let settings = settings.replace("GUARD", "eval \"$(histsecret guard bash)\"");
            let settings = with_program(&format!("PATH=<P>:$PATH\n{settings}\n"));
            let old = "echo old\necho \"two\nlines\"\necho old\n";
            let home = Home::with(&[(".bashrc", &settings), (".bash_history", old)]);
            let secret = secret(4);
            let mut terminal = Terminal::open(&home, "bash -i", shell_marker);
            terminal.enter("echo one");
            let lines = ["echo two", &format!("mysql -p{secret}"), "echo three"];
            terminal.enter(&format!("{}{}{}", paste[0], lines.join("\n"), paste[1]));
            terminal.enter("echo four");
            terminal.enter(&format!("mysql -p{secret}"));
            terminal.enter("echo five");
            // This saves the secret, and the lines after it are not saved yet.
            let lines = [
                &format!("mysql -p{secret}; history -a"),
                "echo six",
                "echo seven",
            ];
            terminal.enter(&format!("{}{}{}", paste[0], lines.join("\n"), paste[1]));
            terminal.enter("echo eight");
            let before = terminal.shown().len();
            terminal.enter("history");
            let known = terminal.shown()[before..].to_owned();
            assert!(!known.contains(&secret), "{settings} {known}");
            assert!(
                known.contains("echo old") && known.contains("echo seven"),
                "{settings} {known}"
            );
            assert_eq!(known.matches("echo one").count(), 1, "{settings} {known}");
            terminal.close("exit");
            let saved = home.text(".bash_history");
            assert!(!saved.contains(&secret), "{settings} {saved}");
            for word in [
                "old", "one", "two", "three", "four", "five", "six", "seven", "eight",
            ] {
                let line = format!("echo {word}\n");
                assert!(saved.contains(&line), "{settings} {line} {saved}");
            }
        }
    }
}

/// The first shell saves its commands while the second is open, which had a
/// secret taken out.
#[test]
fn two_guarded_bashes_lose_nothing() {
    if !has("bash") {
        return;
    }
    for settings in ["", "trap 'history -a' DEBUG"] {
        for old in ["", "echo old\n"] {
            let settings =
                format!("PATH=<P>:$PATH\n{settings}\neval \"$(histsecret guard bash)\"\n");
            let settings = with_program(&settings);
            let home = Home::with(&[(".bashrc", &settings), (".bash_history", old)]);
            let secret = secret(7);
            let mut first = Terminal::open(&home, "bash -i", shell_marker);
            let mut second = Terminal::open(&home, "bash -i", shell_marker);
            for line in ["echo a1", "echo a2", "echo a3"] {
                first.enter(line);
            }
            second.enter(&format!("mysql -p{secret}"));
            second.enter("echo b1");
            first.close("exit");
            second.close("exit");
            let saved = home.text(".bash_history");
            assert!(!saved.contains(&secret), "{settings} {saved}");
            for line in ["echo a1\n", "echo a2\n", "echo a3\n", "echo b1\n", old] {
                assert!(saved.contains(line), "{settings} {line} {saved}");
            }
        }
    }
}

#[test]
fn a_guarded_bash_without_a_file_forgets_a_secret() {
    if !has("bash") {
        return;
    }
    let settings =
        "PATH=<P>:$PATH\nunset HISTFILE\nIFS=:\nset -u\neval \"$(histsecret guard bash)\"\n";
    let home = Home::with(&[(".bashrc", &with_program(settings))]);
    let secret = secret(6);
    let mut terminal = Terminal::open(&home, "bash -i", shell_marker);
    terminal.enter(&format!("echo --password={secret}"));
    let before = terminal.shown().len();
    terminal.enter("history");
    let shown = terminal.shown();
    assert!(shown.contains("secret in this command"), "{shown}");
    assert!(
        !shown.contains("error") && !shown[before..].contains(&secret),
        "{shown}"
    );
    terminal.close("exit");
}

fn is_bash_from_5_1() -> bool {
    let is_new = "echo $((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] > 500))";
    crate::output(Command::new("bash").args(["-c", is_new])).trim() == "1"
}

/// The older ones run all of `PROMPT_COMMAND` as one text.
#[test]
fn a_guarded_bash_keeps_the_results_of_a_pipe() {
    if !has("bash") || !is_bash_from_5_1() {
        return;
    }
    let settings = "PATH=<P>:$PATH\nPROMPT_COMMAND='echo \"was-$?-${PIPESTATUS[*]}\"'\neval \"$(histsecret guard bash)\"\n";
    let home = Home::with(&[(".bashrc", &with_program(settings))]);
    let mut terminal = Terminal::open(&home, "bash -i", shell_marker);
    terminal.enter("false | true | (exit 7)");
    assert!(
        terminal.shown().contains("was-7-1 0 7"),
        "{}",
        terminal.shown()
    );
    terminal.close("exit");
}

#[test]
fn a_guarded_zsh_saves_no_secret_when_it_writes_the_whole_file() {
    if !has("zsh") {
        return;
    }
    for (settings, last) in [("unsetopt append_history", "echo last"), ("", "fc -W")] {
        let settings = with_program(&format!(
            "PATH=<P>:$PATH\nHISTFILE=~/.zsh_history HISTSIZE=100 SAVEHIST=100\n{settings}\neval \"$(histsecret guard zsh)\"\n"
        ));
        let home = Home::with(&[(".zshrc", &settings), (".zsh_history", "echo old\n")]);
        let secret = secret(5);
        let mut terminal = Terminal::open(&home, "zsh -d -i", shell_marker);
        terminal.enter("echo first");
        terminal.send(&format!("echo two\nmysql -p{secret}\n{last}"));
        terminal.close("exit");
        let saved = home.text(".zsh_history");
        assert!(!saved.contains(&secret), "{settings} {saved}");
        for line in ["echo old", "echo first", "echo two", last] {
            assert!(saved.contains(line), "{settings} {line} {saved}");
        }
    }
}

fn fish_can_be_guarded() -> bool {
    let version = crate::output(Command::new("fish").arg("--version"));
    let major = version
        .split("version ")
        .nth(1)
        .and_then(|version| version.chars().next());
    major.is_some_and(|major| major >= '4')
}
