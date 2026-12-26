# Contributing

This project follows the [umpty handbook](https://github.com/umpty/handbook). Read `process.md` there before the first change.

```sh
make check
```

runs the lint, tests and audit of CI. `make fmt` formats. A change is ready when `make check` passes.

```sh
make real
```

lets real shells and other programs write their histories in containers, in old and new versions, removes the secrets and asks the same programs what they read. Run it after every change to a format, to saving or to the settings of `guard`. `make real IMAGE=fedora` runs one of the images in `tests/real/run.sh`. CI runs all of them on Linux.

```sh
make accuracy
```

counts what is reported in public collections of commands. Run it after every change to what is found, and look at every line that is certain.

## Test data

- No test reads the history of the person who runs it. The program is only started with a home directory in the temporary directory, and the tests with real programs refuse to run outside of a container or a worker, because some programs look up the home directory of the user themselves.
- A secret in a test is made when the test runs, so that no scanner takes this repository for a leak.

## Requirements

- Rust through [rustup](https://rustup.rs); the toolchain is pinned in `rust-toolchain.toml`
- make
- Docker, `jq` and the Rust target for musl of your processor, for `make real`
- `make setup` installs the remaining tools

## Deviations

- There is no Windows build, see [docs/brief.md](docs/brief.md#deviations).
- One module uses `unsafe`, for the access control list of macOS: `src/save/attributes.rs`.
