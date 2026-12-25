<img src=".github/logo.svg" width="72" height="72" alt="">

# histsecret

Finds passwords, tokens and keys in the history of shells and other programs, removes them safely and keeps new ones out.

Not released yet.

## Install and update

Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/umpty/install/main/install.sh | sh -s -- histsecret
```

Windows:

```powershell
& ([scriptblock]::Create((irm https://raw.githubusercontent.com/umpty/install/main/install.ps1))) -Name histsecret
```

Run the same command again to update. With Homebrew: `brew install umpty/tap/histsecret` and `brew upgrade`.

## Usage

```sh
histsecret
```

## Development

```sh
make check
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
