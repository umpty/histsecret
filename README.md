<img src=".github/logo.svg" width="72" height="72" alt="">

# histsecret

Finds passwords, tokens and keys in the history of shells and other programs, removes them safely and keeps new ones out.

Not released yet.

## Install and update

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/umpty/install/main/install.sh | sh -s -- histsecret
```

Run the same command again to update. With Homebrew: `brew install umpty/tap/histsecret` and `brew upgrade`.

## Usage

```sh
histsecret find
```

```
/home/ada/.zsh_history (zsh)
    312  2026-03-02  mysql -uroot -p******** shop
    904  2026-05-17  curl -u ada:******** https://api.example.org/items

/home/ada/.psql_history (psql)
     21  alter role app password '********';

Replace these, because removing one does not make it safe again:
  MySQL password             the database server, with a new password for that user
  Password for a web server  the account it belongs to
  Password in SQL            the database server, with a new password for that user
```

No part of what is found is shown. Nothing is changed and nothing is sent anywhere. To see what removing would do, and then do it:

```sh
histsecret remove --dry-run
histsecret remove
```

`remove` asks before it starts. More examples:

```sh
histsecret remove --mask                  # keep the command, write REDACTED for the secret
histsecret remove --possible              # also what is only possibly a secret
histsecret find --json ~/old/.zsh_history # one object for each command
```

`histsecret help find` and the other help pages describe every option and the JSON fields. `histsecret completions <shell>` prints a completion script and `histsecret man` the manual page.

| Exit code | `find` | `remove` |
|---|---|---|
| 0 | No certain secret | Everything that was to go is gone |
| 1 | A secret was found | Something is still there |
| 2 | Wrong usage | Wrong usage |
| 3 | Something could not be read, or there is no history | The same |
| 4 | | Everything is gone, but an open program writes it back, or nobody can tell |

### Keep new ones out

One line at the end of the settings of the shell. A command with a certain secret is then not written to the history file, and a line says so:

| Shell | Line | File |
|---|---|---|
| zsh | `eval "$(histsecret guard zsh)"` | `~/.zshrc` |
| bash | `eval "$(histsecret guard bash)"` | `~/.bashrc` |
| fish 4.0 or later | `histsecret guard fish \| source` | `~/.config/fish/config.fish` |
| PowerShell | `histsecret guard powershell \| Out-String \| Invoke-Expression` | `$PROFILE` |

bash has no way to refuse a command beforehand. It is taken out when the prompt comes back, so a bash that is closed while the command runs still saves it. Settings that run `history -a` before a command, such as a `DEBUG` trap, write it to the file, and the guard takes it out again afterwards. `histsecret help guard` names the other limits.

### What it reads

| Program | Where |
|---|---|
| bash, zsh, ash | The usual names, `HISTFILE` in the environment and in the settings of the shell with the files that they source, and the sessions of the macOS terminal |
| fish, PowerShell | Every history in the directory of the program |
| psql, mysql, mariadb, sqlite, redis-cli, valkey-cli, python, node, less | The usual name, or the variable of the program, such as `PSQL_HISTORY` |

Copies next to a history count too, such as `.bash_history.old`. Any other file can be named, with `--program` when its name does not say what wrote it. The histories that were read are named. The settings of the shells are read and never run, so a line such as `HISTFILE=$(date +%F)` is not understood: it is named, and the exit code is 3, as it is when there is no history at all. Lines that read or run something else, such as `eval "$(tool init)"`, are named without a change of the exit code. The histories of atuin, nushell, ksh, tcsh, ipython and a few others are named as not checked when they are there.

### After removing

- **Replace the secret first.** It can still be in backups, snapshots, synchronized copies, what a terminal has on its screen and the unused space of the disk, and somebody can have read it.
- **Shells that are open remember it.** They are named, with what makes them forget. In an open bash, one line saves what is not saved yet, removes the secrets and forgets them: `history -a; histsecret remove --yes; history -c; history -r`. With their usual settings bash and zsh write nothing back. With `history -w` in a prompt, or in zsh without `append_history`, they do, and then `remove` exits with 4. Commands that a shell has not saved yet cannot be found in the file, so save them first, with `history -a` in bash or `fc -AI` in zsh.
- **python, node, redis-cli, psql, mysql, mariadb, sqlite and less** write their history back from memory. When one is open, `remove` says so and exits with 4. Close it and run it again.
- When a program that locks nothing replaces the history by another file in the moment before `remove` does, what it added is lost.
- No copy of the old history is kept, because it would have the secrets. The new content is compared with the old one before it takes its place: when any other command would change, nothing is changed.

### How sure it is

What is found is certain or possible. Certain are tokens with a form of their own, such as those of GitHub, and values that look like a password in a place for one, such as `mysql -p`. Only those change the exit code and are removed without `--possible`. When it could be something else it is only possible, such as `token=vault2`, a pattern for `grep`, a format for `printf` or a message for `git commit`. A password that nothing announces, as in `./deploy.sh hunter2`, is not found, unless it has at least eight characters and is certain in another command.

Commands reported, in public collections that have next to no secrets:

| Collection | Commands | histsecret, certain | histsecret, possible | shellclear 0.3.4 | gitleaks 8.30.1 |
|---|---|---|---|---|---|
| [nl2bash](https://github.com/TellinaTool/nl2bash) | 12,607 | 1 | 10 | 13 | 1 |
| [tldr pages](https://github.com/tldr-pages/tldr) for Linux and macOS | 32,374 | 1 | 184 | 89 | 1 |
| [Students of a security course](https://zenodo.org/records/8136017) | 21,094 | 16 | 199 | 9 | 8 |
| Examples in the [help of aws](https://github.com/aws/aws-cli) | 7,355 | 4 | 20 | 17 | 2 |
| Examples in the [help of az](https://github.com/Azure/azure-cli) | 6,648 | 2 | 82 | 30 | 0 |
| [Documents of Docker](https://github.com/docker/docs) | 2,258 | 20 | 5 | 28 | 2 |
| [Google Cloud solutions](https://github.com/GoogleCloudPlatform/professional-services) | 3,471 | 1 | 7 | 6 | 2 |
| [Documents of Helm](https://github.com/helm/helm-www) | 291 | 0 | 2 | 1 | 0 |
| [Documents of Kubernetes](https://github.com/kubernetes/website) | 4,279 | 18 | 16 | 28 | 12 |
| [Documents of Terraform](https://github.com/hashicorp/web-unified-docs) | 928 | 0 | 3 | 10 | 1 |

Every certain one was read. In the documents they are made up passwords, keys and tokens that look real, most of them after `docker swarm join --token` and `kubeadm join --token`, and `ahoj` after `openssl passwd`. In the course they are real. Most of the possible ones there are keys that were pasted as a command. `tests/ordinary.txt` has 800 more commands of which none is certain. In the [test commands of histclean](https://github.com/mk24x7/histclean), another tool of this kind, 41 have a secret. With random letters where they say EXAMPLE, histsecret is certain of 36 of them and finds 2 possible, and shellclear finds 33. `make accuracy` repeats the first table.

### Speed

On an Apple M4 Max, in a Linux container with 2 processors: `find` reads a history of 100,000 commands in 0.4 s and with 23 MB of memory, and `check`, which the guard runs for every command, takes 1 ms.

## Development

```sh
make check
```

See [CONTRIBUTING.md](CONTRIBUTING.md). `cargo bench` measures the budgets in [docs/brief.md](docs/brief.md). The forms of the tokens come from [gitleaks](https://github.com/gitleaks/gitleaks), see [docs/licenses](docs/licenses/gitleaks.txt).

## License

[MIT](LICENSE)
