//! The text below the options in the help.

pub(super) const HELP: &str = "\
Example:
  histsecret find
  histsecret remove --dry-run
  histsecret remove

Exit codes:
  0    find and check: nothing that is certainly a secret was found
       remove: everything that was to be removed is gone
  1    find and check: a secret was found
       remove: something was not removed
  2    wrong usage
  3    something could not be read, also when secrets were found, or there was
       no history to read
  4    remove: everything is removed, but a program that is open writes it back,
       or nobody can tell
  129  stopped by a hangup
  130  stopped by Ctrl-C
  143  stopped by a termination signal";

pub(super) const REMOVE_HELP: &str = "\
Removes every command with a secret from the histories that find reads, after
asking. What is only possibly a secret stays, unless --possible is given. With
--mask the command stays and REDACTED takes the place of the secret.

No copy of the old history is kept, because it would have the secrets. Every
other command stays as it is, with its date. The new version replaces the old
one in one step, under the locks that the shells use, and what a shell appends at
that moment is added to it. A link stays a link.

A removed secret is not safe again. It can still be in backups, snapshots,
synchronized copies, the memory of open programs and the unused space of the
disk, and others can have read it. Replace it, then remove it.

Programs that are open are named, with what makes them forget. When one of them
writes back what it remembers, the exit code is 4. python, node, redis-cli,
psql, mysql, mariadb, sqlite and less always do, so close them first. bash does
with history -w in its settings, and zsh with fc -W or without append_history.
When the settings have lines that are not understood, the exit code is 4 too.
What was entered in an open shell is not known.

A secret in a bash that is open is best removed from there. In one line, this
saves what is not saved yet, removes the secrets and makes that bash forget:
  history -a; histsecret remove --yes; history -c; history -r

With --json every line is one command as in find, with one more field:
  action    removed or masked, with --dry-run would_remove or would_mask

Examples:
  histsecret remove --dry-run
  histsecret remove --mask --yes ~/old/.zsh_history";

pub(super) const CHECK_HELP: &str = "\
Reads one command from the standard input and says whether it has a secret in it.
The secret is not shown. histsecret guard uses this for every command.

With --numbered it reads several commands, as bash lists them with a date that
is only the byte 0x1f, and prints the numbers of those with a secret, the last
one first. After a number comes \"saved\" when --saved-in names a history that has
the command. --remove takes the newest line with each of them out of it.

Examples:
  histsecret check < command.txt
  HISTTIMEFORMAT=$'\\x1f' history 9 | histsecret check --numbered";

pub(super) const GUARD_HELP: &str = "\
Prints a function for the settings of the shell that keeps commands with a
certain secret out of the history file. Put this line at the end of them:

  zsh         eval \"$(histsecret guard zsh)\"        in ~/.zshrc
  bash        eval \"$(histsecret guard bash)\"       in ~/.bashrc
  fish        histsecret guard fish | source         in ~/.config/fish/config.fish
  powershell  histsecret guard powershell | Out-String | Invoke-Expression
                                                     in $PROFILE

In fish and PowerShell the command can still be called back in the same session,
in zsh until the next one. fish can do this from version 4.0. A zshaddhistory of
your own that saves the command itself, with print -s, still saves it.

bash cannot refuse a command. It is taken out of the list when the prompt comes
back, so these cannot be prevented:
  A bash that is closed while the command runs saves it.
  Settings that run history -a before the command, such as a DEBUG trap, save
  it. The guard takes it out of the file again afterwards, and then bash reads
  the whole history file again.
  With erasedups in HISTCONTROL and several lines pasted at once, only the last
  one is looked at when they repeat the command before them.
Before version 5.1 of bash, what follows the guard in PROMPT_COMMAND does not
see PIPESTATUS.";

pub(super) const FIND_HELP: &str = "\
Without a file it reads the histories of this user: bash, zsh, fish,
PowerShell, ash, psql, mysql, mariadb, sqlite, redis-cli, valkey-cli, python,
node and less, where they are by default, where the environment says and where
HISTFILE in the settings of the shell says. The settings are read and not run,
with the files that they source. A line that says it in a way that takes more
than reading is named, and the exit code is 3. Lines that read or run something
that is not looked at are named too, without a change of the exit code. Copies
next to a history count too, such as .bash_history.old. The histories that were
read are named.

The secrets are never shown, not even a part of one. What is possibly a secret
is listed apart and does not change the exit code.

With --json every line is one command:
  file      path of the history. file_hex is added when it is not UTF-8
  program   the program it is the history of
  line      number of the line with the first secret
  time      when it was entered, or null when the history does not say
  certain   false when it is only possibly a secret
  command   the line with the secret, masked
  secrets   for each: kind, title, certain and replace, the place where a new
            one is made

Examples:
  histsecret find
  histsecret find --json ~/old/.zsh_history";
