# Contributing

Bug reports and pull requests are welcome. For anything large, open an issue first.

## Install

You need Node.js 24.5 or later and [pnpm](https://pnpm.io/installation).

```sh
pnpm install
```

Press `F5` in VS Code to try the extension in a new window.

## Test

```sh
pnpm test    # quick tests
pnpm check   # everything the extension must pass, including a real VS Code
```

## The reader of R files

`crates/rdata` reads R files, and `crates/explorer` turns them into what a screen shows. They are written in Rust, and the extension does not use them yet. Install [rustup](https://rustup.rs): it downloads the right version of Rust by itself. The second command needs Node.js.

```sh
cargo test                                            # compares them with R on every file of fixtures/
cargo test --release --target wasm32-wasip1           # the same in WebAssembly, and the memory it needs
cargo fmt && cargo clippy --workspace --all-targets   # format and common mistakes
```

`packages/engine` runs them in a browser, in a worker. This builds and tests it:

```sh
pnpm --filter engine check
```

`packages/ui` is the next interface, and `apps/vscode` the next extension. Press F5 and choose "Run New Extension", or open it on a folder:

```sh
pnpm --filter rdata-viewer-next start <folder>   # "check" instead of "start" tests it
```

## Open a pull request

- Follow the rules in [AGENTS.md](AGENTS.md). They apply to people too.
- Start the title with what the change is: `fix:` and `feat:` reach users and go in the changelog; `docs:`, `test:`, `ci:`, `build:` and `chore:` do not. The next version number is computed from it.
- Leave the version and `CHANGELOG.md` alone: both are updated by the release pull request.

Never attach private data, to an issue or to a test. Use made-up values.
