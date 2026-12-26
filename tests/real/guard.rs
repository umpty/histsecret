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

const GUARDED: [Guarded; 6] = [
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
        content: "PATH=<P>:$PATH\nHISTFILE=~/.zsh_history HISTSIZE=100 SAVEHIST=100\nsetopt share_history ksh_arrays sh_word_split\neval \"$(histsecret guard zsh)\"\n",
        history: ".zsh_history",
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
        let directory = crate::terminal::directory_of(env!("CARGO_BIN_EXE_histsecret"));
        let home = Home::with(&[
            (shell.settings, &shell.content.replace("<P>", &directory)),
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
        for line in ["echo first", "echo last", "lines"] {
            assert!(
                saved.contains(line),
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
}

fn fish_can_be_guarded() -> bool {
    let version = crate::output(Command::new("fish").arg("--version"));
    let major = version
        .split("version ")
        .nth(1)
        .and_then(|version| version.chars().next());
    major.is_some_and(|major| major >= '4')
}
