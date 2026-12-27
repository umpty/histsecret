# Brief

| Field | Value |
|---|---|
| Size | tool |
| Blueprint | [cli.md](https://github.com/umpty/handbook/blob/main/blueprints/cli.md), and from [security-tool.md](https://github.com/umpty/handbook/blob/main/blueprints/security-tool.md) what it says about false positives and secrets in output |
| Stack | rust |
| Owner | ssl |

## Problem

A password that was once typed on a command line stays in a file for years. The file is copied into backups and synchronized settings, and it is the first thing a thief reads. The same happens in the consoles of databases and languages, which almost nobody thinks of. Finding it with `grep` shows it on the screen again. Taking it out with an editor breaks easily: every program has its own notation for dates, line breaks and special characters, shells that are open append at the same moment, and some write their whole memory back when they close.

## Users

People who work in a terminal on Linux or macOS: developers and administrators. They know what a token is. They do not know how zsh writes a line break.

## Prior art

shellclear in Go, PassDetective, gitleaks and trufflehog were run in a container, on one made up bash history with 14 kinds of secret, a psql and a mysql history.

| Tool | Used or read | Gets right | Gets wrong | We take |
|---|---|---|---|---|
| [shellclear](https://github.com/devops247-online/shellclear) 0.3.4, the one in Go | Used | Four shells. Changes only what has to go, under the lock of zsh | Found 8 of 14. Reported a commit message. Shows 8 characters of a token. Keeps a copy with every secret by default. No histories of databases and languages | Appending is allowed while it works |
| [shellclear](https://github.com/rusty-ferris-club/shellclear) 0.4.8, the original | Read | The idea, and a short reminder in a new shell | Not maintained since 2023. Leaves a part of the secret | |
| [histclean](https://github.com/mk24x7/histclean) 1.0.0 | Read, its manual | Eleven histories. Good rules against false alarms | Only macOS 13 and later. Shows up to 6 characters. Takes no lock, and warns that the secret can come back without saying which program is open | The list of histories |
| [PassDetective](https://github.com/aydinnyunus/PassDetective) 1.1.0 | Used | Checks the program a command starts with | Printed the secrets themselves. Finds only | |
| [gitleaks](https://github.com/gitleaks/gitleaks) 8.30.1 | Used | The best public list of token forms, with the MIT license | Knows files, not histories: no dates, no removing, no `mysql -p` | The forms of the tokens |
| [trufflehog](https://github.com/trufflesecurity/trufflehog) 3.101.0 | Used | Asks the service whether a token still works | Sends secrets out for that. Its license, AGPL, does not allow the use of its rules here | |
| PSReadLine | Read, its source | Keeps commands with a secret out of the history file by itself | Only in PowerShell | The idea of a guard |

## What makes this one worth using

1. It reads thirteen kinds of history, also those of psql, mysql, redis-cli, sqlite, python, node and less, and finds secrets by their place on the command line of 169 programs.
2. It leaves nothing behind: no part of a secret in the output and no copy with the secrets. What can bring them back is named: programs that are open, by name and with the command that makes them forget.
3. It keeps new ones out, in bash, zsh, fish and PowerShell.
4. What it does to a file is checked against the real programs, in several versions.

## Stack

Rust: it ships as one binary, reads untrusted bytes, and runs before every command as a guard, so it has to start instantly ([stack.md](https://github.com/umpty/handbook/blob/main/stack.md), step 3). Python was ruled out because of its start time.

## Scope

- `histsecret find` lists the commands with a secret, masked, as text or JSON.
- `histsecret remove` removes them, or with `--mask` only the secrets.
- `histsecret guard` prints the settings that keep new ones out, and `histsecret check` is what they call.

## Non goals

- Asking a service whether a token still works, or replacing it. Nothing is ever sent.
- Files that are not histories. gitleaks does that well.
- Histories kept in a database: atuin, nushell with SQLite, ipython. They are named as not checked.
- Windows, see Deviations.

## Updates

One command installs and updates it on Linux and macOS, with the umpty installer or Homebrew. Nothing is stored between runs, so there is nothing to migrate. The settings of `guard` are read from the program each time a shell starts, so they are updated with it.

## Budgets

| Budget | Target | Measured by |
|---|---|---|
| `check` on one command, 99th percentile of 200 runs, which is what the guard adds to every command | under 50 ms | `benches/budgets.rs` |
| `find` on a zsh history of 100,000 commands | under 1 s | `benches/budgets.rs` |
| Resident memory of that | under 150 MB | `benches/budgets.rs` |
| Harmless commands reported as certain, in the 12,607 commands of nl2bash and those of the tldr pages. Examples with made up secrets do not count | under 1 in 1000 | `tests/accuracy.sh` |

## Entry points

| Input | Defended against |
|---|---|
| Arguments | Parsed into types before anything is read. File names are printed with control characters and invisible characters escaped |
| Environment | Only the names of histories are read from it. Without `HOME` it stops, and never asks the user database for another directory |
| Settings of the shells | Read for `HISTFILE`, `ZDOTDIR` and the other names of places, with the files that they source, at most 500, 8 deep and 1 MiB each. Nothing in them is run. A line that names a history and takes more than reading is named as not understood |
| Histories | Any bytes. At most 256 MiB each. Devices and pipes are not waited for. Shown with control characters escaped |
| Secrets | Never in the output, a message, a panic, a file or an argument of another program. The one program that is started is `/bin/ps` on macOS |
| A history that changes during the run | Locked the way fish and zsh do it, read again before it is replaced, and what is appended to the old file at the last moment is added to the new one. Checked again at the end |
| The place of the new version | A file next to the history, readable by its owner only until it gets the permissions of the history. It is made new and never followed when it is a link. It does not hold the removed secrets |
| A run that is killed | The history is the old or the new one. A new version that did not get its place is removed by the next `remove` |

Out of scope: a program that replaces the whole history by a rename in the microseconds between the last look and the replacement, without a lock. bash does that when it shortens its history. What it added is then lost. Copies elsewhere, such as backups, snapshots and the unused space of a disk, are out of reach, and the output and the README say so.

## Choices

- **Remove the command, do not mask the secret, by default.** A secret that is recognized only in part would leave the rest. `--mask` is there for a long command that is worth keeping.
- **No backup.** It would hold every secret that was just removed. Instead the new content is read again before it replaces the old one: every other command has to be there, in the same order and with the same date. Otherwise nothing is changed.
- **Certain and possible.** Certain is a token with a form of its own, or a value that is not a word, a name, a variable or a famous test password, in a place that takes a secret. Only that changes the exit code and is removed without `--possible`.
- **A secret that is known is looked for in every history**, also where nothing says that it is one.
- **Too much is masked rather than too little.** After `password=` in an address everything up to the next space is covered, because a password can have an ampersand in it.
- **`remove` exits 4 only when an open program writes the secret back.** For bash and zsh their settings tell: `history -w`, `fc -W`, and in zsh no option that adds to the file. When these have lines that are not understood, it says so and exits 4 too. What was typed in an open shell cannot be seen from outside.
- **When in doubt a secret is possible and never certain**, because a certain one is removed. Patterns, scripts, formats, messages, conditions, words that describe a value and names of something elsewhere are never certain.
- **A known secret is looked for everywhere from eight characters on.** A shorter one is also a word, a host or a directory, and only counts in the same command or in a place for a secret.
- **A secret in quotes goes on until the quote ends.** Without quotes of its own a password with spaces has no other end, so what follows it there is covered too.
- **The guard of bash does its work after the command.** A `DEBUG` trap can refuse one before, and other tools use it, so that would break them.
- **The lines of a bash history without dates are commands of their own**, because bash reads them so.

## Deviations

- **No Windows build.** The locks, the replacement in one step and the list of open programs work differently there. Histories of PowerShell on Linux and macOS are read.
- **`find` exits 1 when it finds a certain secret**, as interface.md asks of a scan, and `remove` exits 1 when a secret is still there and 4 when it is gone and an open program writes it back.

## Done

- Real bash, zsh, fish, PowerShell, psql, mysql, mariadb, sqlite, redis-cli, python, node and less, in old and new versions, read the changed history as before, without the removed commands.
- Random secrets in many commands and formats never show up in the output or in a file, not even four characters of one.
- Shells that append at the same time lose nothing.
- The guards lose no other command, also when the settings are read again, several lines are pasted at once, or another setting saves every command early.
- Every command that the program prints was run in the shell it is for.
- The budgets are met.
