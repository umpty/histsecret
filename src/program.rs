//! The programs whose history is read.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, clap::ValueEnum)]
pub enum Program {
    Bash,
    Zsh,
    Fish,
    #[value(name = "powershell")]
    PowerShell,
    Ash,
    Psql,
    Mysql,
    Mariadb,
    Sqlite,
    Redis,
    Python,
    Node,
    Less,
}

/// What the commands of a history are written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Shell,
    Fish,
    PowerShell,
    Sql,
    Redis,
    Code,
    Search,
}

impl Program {
    pub fn language(self) -> Language {
        match self {
            Self::Bash | Self::Zsh | Self::Ash => Language::Shell,
            Self::Fish => Language::Fish,
            Self::PowerShell => Language::PowerShell,
            Self::Psql | Self::Mysql | Self::Mariadb | Self::Sqlite => Language::Sql,
            Self::Redis => Language::Redis,
            Self::Python | Self::Node => Language::Code,
            Self::Less => Language::Search,
        }
    }

    /// Whether the program can replace its whole history by what it has in
    /// memory, also by what was removed from the file since it started. bash and
    /// zsh do so with some settings and commands, such as `fc -W`.
    pub fn writes_back(self) -> bool {
        matches!(
            self,
            Self::Bash
                | Self::Zsh
                | Self::Psql
                | Self::Mysql
                | Self::Mariadb
                | Self::Sqlite
                | Self::Redis
                | Self::Python
                | Self::Node
                | Self::Less
        )
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::PowerShell => "powershell",
            Self::Ash => "ash",
            Self::Psql => "psql",
            Self::Mysql => "mysql",
            Self::Mariadb => "mariadb",
            Self::Sqlite => "sqlite",
            Self::Redis => "redis",
            Self::Python => "python",
            Self::Node => "node",
            Self::Less => "less",
        }
    }
}

impl fmt::Display for Program {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}
