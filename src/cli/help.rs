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
       remove: something was not removed, or can come back
  2    wrong usage
  3    something could not be read, also when secrets were found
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

Programs that are open are named, with what makes them forget. python, node,
redis-cli, psql, mysql, mariadb, sqlite and less write their whole history back
from memory, so close them first.

With --json every line is one command as in find, with one more field:
  action    removed or masked, with --dry-run would_remove or would_mask

Examples:
  histsecret remove --dry-run
  histsecret remove --mask --yes ~/old/.zsh_history";

pub(super) const CHECK_HELP: &str = "\
Reads one command from the standard input and says whether it has a secret in it.
The secret is not shown. histsecret guard uses this for every command.

Example:
  histsecret check < command.txt";

pub(super) const GUARD_HELP: &str = "\
Prints a function for the settings of the shell that keeps commands with a
certain secret out of the history file. Put this line at the end of them:

  zsh         eval \"$(histsecret guard zsh)\"        in ~/.zshrc
  bash        eval \"$(histsecret guard bash)\"       in ~/.bashrc
  fish        histsecret guard fish | source         in ~/.config/fish/config.fish
  powershell  histsecret guard powershell | Out-String | Invoke-Expression
                                                     in $PROFILE

In zsh, fish and PowerShell the command can still be called back in the same
session. bash forgets it when it has ended, so a bash that is closed while the
command runs saves it. fish can do this from version 4.0.";

pub(super) const FIND_HELP: &str = "\
Without a file it reads the histories of this user: bash, zsh, fish,
PowerShell, ash, psql, mysql, mariadb, sqlite, redis-cli, valkey-cli, python,
node and less, where they are by default, where the environment says and where
HISTFILE in the settings of the shell says. Copies next to them count too, such
as .bash_history.old.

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
