//! Settings for shells that keep a command with a secret out of the history.

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    Pwsh,
}

impl Shell {
    /// Every command is given to `histsecret check` on its standard input, where
    /// the list of processes does not show it.
    pub fn settings(self) -> &'static str {
        match self {
            Self::Bash => include_str!("guard/bash.sh"),
            Self::Zsh => include_str!("guard/zsh.zsh"),
            Self::Fish => include_str!("guard/fish.fish"),
            Self::Pwsh => include_str!("guard/powershell.ps1"),
        }
    }
}
