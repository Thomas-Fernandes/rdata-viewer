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
pnpm check   # everything a pull request must pass, including a real VS Code
```

## Open a pull request

- Follow the rules in [AGENTS.md](AGENTS.md). They apply to people too.
- Start the title with what the change is: `fix:` and `feat:` reach users and go in the changelog; `docs:`, `test:`, `ci:` and `chore:` do not. The next version number is computed from it.
- Leave the version and `CHANGELOG.md` alone: both are updated by the release pull request.

Never attach private data, to an issue or to a test. Use made-up values.
