# Roadmap

**Goal:** the best way to open an R data file without R, wherever you are: VS Code, the browser, the terminal, Orca, or an AI agent. One engine, offline, never wrong.

**For whom:** first the everyday analyst with small tables and lists, then researchers who share very large objects. See [how people use R data files](docs/research/how-people-use-r-files.md).

**Out of scope:** SAS, SPSS, Stata and MATLAB formats; editing files; running R code.

## Principles

1. **Never show a wrong value.** If something cannot be read, say so. Expected values in tests come from R itself, never from our own output.
2. **Files stay on the user's machine.** No upload, no telemetry, no CDN. The website only fetches a file when the user follows a link to that file.
3. **One engine, thin apps.** An app contains only what is specific to its host.
4. **The repo runs without a daily maintainer.** Everything routine is automated. A human is only needed when something breaks.

## Architecture

One repository. The engine is written in Rust and compiled to WebAssembly; the screens and the VS Code glue are TypeScript, since an extension has to start from JavaScript. Imports only ever point upwards in this list, and a package can only import what it declares, so breaking the rule fails the build.

| Folder | Language | Role | May import |
|---|---|---|---|
| `crates/rdata` | Rust | Bytes to R objects. Knows nothing about its hosts | nothing |
| `crates/explorer` | Rust | List, describe, read rows, sort, filter, profile, format as text, export | `rdata` |
| `crates/wasm` | Rust | Thin bindings between the engine and JavaScript | `explorer` |
| `packages/ui` | TypeScript | Grid and tree. Displays ready-made text, decides nothing | `wasm` |
| `apps/vscode` | TypeScript | VS Code extension, desktop and web | `ui`, `wasm` |
| `apps/web` | TypeScript | Showcase website, static | `ui`, `wasm` |
| `apps/orca` | TypeScript | Orca custom editor | `ui`, `wasm` |

The data stays in the engine's memory. The screen asks for the rows it shows and receives text.

Only plain data crosses a boundary: webviews and workers cannot pass anything else.

## Engineering choices

Each one gets a short decision record in `docs/decisions/`, with what would make us change our mind.

| Choice | Alternative considered | Why |
|---|---|---|
| Engine in Rust, compiled to WebAssembly | TypeScript | Control over memory, no garbage collector, and the same code can run natively later. The TypeScript prototype is the baseline to beat: 30 million values (82 MB compressed) in 1.2 s |
| Read as a stream | Decompress everything, then parse | That same prototype used 1.2 GB for 360 MB of values. Rust alone does not fix this, streaming does. WebAssembly stops at 4 GB, so large vectors are skipped at first and read only when shown |
| Cargo and pnpm workspaces | npm workspaces | Undeclared imports fail, which enforces the architecture for free |
| `regular-table` for the grid | Writing our own, Perspective, a React grid | No dependency, no framework, maintained, real HTML table. It asks for a window of text, which is what `explorer` returns |
| Preact for the rest of the interface | React, Svelte, plain DOM | Small and familiar to contributors |
| Vite, Vitest, Biome, current TypeScript | esbuild scripts, Jest, ESLint and Prettier | One tool per job |
| `release-please` | Changesets, manual versions | Works from commit messages, nothing to remember |

## Code standards

- Rust: no `unsafe`, no `unwrap` on data read from a file, `clippy` and `rustfmt` clean. Plain Rust over clever Rust.
- TypeScript: strict, including `noUncheckedIndexedAccess`. No `any`.
- The owner is learning Rust with this project. Each new concept gets a short entry in `docs/rust-notes.md`, explained with our own code.
- Functions and plain data first. A class, trait or interface needs a second real use.
- Reading errors are typed values with a message the user can act on.
- The reference is R: every reader test compares with what R exported. A bug fix starts with a failing test.
- Few end-to-end tests, but real ones: a real VS Code, a real browser.
- CI also checks bundle size, reading speed, memory, and accessibility.
- No runtime dependency without a decision record.
- Comments say why, not what. One pull request, one subject.

## Phase 0: ship 0.1.1 and never publish by hand again

**Deadline: 27 January 2027.** Azure DevOps retires global access tokens that day, and with them the manual `vsce publish` token.

| # | Task | Done when |
|---|---|---|
| 0.1 | Merge the 0.1.1 fixes | On `main` |
| 0.2 | CI on every pull request: types, build, R fixtures, opening files in a real headless VS Code | A pull request that breaks factor labels is refused |
| 0.3 | Release pipeline: conventional commits, a release pull request with version and changelog, then publication to the VS Code Marketplace (Trusted Publishing, `vsce` 4+), Open VSX and GitHub Releases | 0.1.1 is published by merging a pull request |
| 0.4 | Protect `main`, auto-merge, Dependabot, issue templates, `AGENTS.md`, GitHub topics and description | A green patch update merges by itself |

Owner only (accounts):

- [ ] Marketplace: create the Trusted Publishing policy for the release workflow
- [ ] Domain name for the website (`rdataviewer.com` looks free as of 31 December 2026)
- [ ] Open VSX: Eclipse account, publisher agreement, namespace `Thomas-Fernandes`, token as a GitHub secret

## Phase 1: the reader (`crates/rdata`)

| # | Task | Depends on |
|---|---|---|
| 1.0 | Build or reuse: test the `rdstream` crate (streaming, every compression, MIT or Apache) and `rds2rust` on our fixtures, in WebAssembly, for correctness and memory. Decide between depending on one, contributing to it, or writing ours | 1.4 |
| 1.1 | Rust and TypeScript workspaces, WebAssembly build in CI, public types for R objects | 0.2 |
| 1.2 | Streaming parser, unless 1.0 provides it: serialization versions 2 and 3, `.RData` containers, every object type including S4, environments and ALTREP | 1.1 |
| 1.3 | Decompression: gzip, bzip2, xz, and zstd (written by R 4.5 and later), with a memory limit | 1.1 |
| 1.4 | Fixtures written by R 3.6, 4.4, 4.6 and R-devel in Docker, with the expected values exported by R | 0.2 |
| 1.5 | Hostile files: truncated, corrupted, absurd lengths, deep nesting | 1.2, 1.3 |
| 1.6 | Structure first: list what a file contains without keeping its large vectors, then load one on demand | 1.2 |

**Done when** every fixture matches R, 1 million rows by 4 columns open in under a second, and peak memory stays under 1.5 times the size of the values (the prototype needs 3.4).

## Phase 2: VS Code 1.0

| # | Task | Depends on |
|---|---|---|
| 2.1 | `explorer`: tree of any object, with vectors, matrices and uneven lists as first-class citizens (half of real files), variable labels, row windows, sort, filter, R-like formatting | 1.2 |
| 2.2 | `ui`: virtualized grid and object tree, keyboard and screen reader support, themes | 2.1 contract |
| 2.3 | `apps/vscode` on the new engine; remove webR and Perspective | 2.1, 2.2 |
| 2.4 | Column profile: type, share of missing values, min and max, small histogram | 2.1 |
| 2.5 | Export to CSV; copy the R code that reaches the selected element | 2.1 |

**Done when** it works offline and on vscode.dev, with no row limit, every file type refused by 0.1.1 opens, and a `.rds` file that is not an R file gets a clear message.

## Phase 3: the showcase website

Dropping a file and reading it in the browser is not enough: DevToolLab already does it well, with every compression and no upload. It shows a Seurat object as raw text, though, and cannot open a link. That is where we differ.

| # | Task | Depends on |
|---|---|---|
| 3.1 | `apps/web`: drop a file or open a sample in one click | 2.2 |
| 3.2 | Open from a link: `?url=` for files on GitHub, Zenodo, Figshare and Hugging Face, which all allow it. A README badge, "Open in RData Viewer", so that other projects bring visitors | 3.1 |
| 3.3 | Seurat and SingleCellExperiment view: table of cells, map of cells (UMAP, t-SNE) coloured by any column, list of genes | 3.1 |
| 3.4 | Model view: coefficients and fit of `lm` and `glm` | 3.1 |
| 3.5 | Search pages that are the tool itself: open RDS online, RDS to CSV, open a Seurat object without R | 3.1 |

**Done when** a public Seurat file on Zenodo opens from a link, as an interactive map, on our own domain. Local files work with the network cut off.

Launch at the end of this phase: R Weekly, Posit Community, Bioconductor and Biostars, Hacker News, awesome-r lists.

## Phase 4: more places

| # | Task |
|---|---|
| 4.1 | `apps/orca`: read-only custom editor, once VS Code and the website are stable |

Then, to be decided from what users ask for:

| # | Task |
|---|---|
| 4.2 | `npx rdata-viewer file.rds`: structure, preview, `--json`, `--csv` |
| 4.3 | MCP server: describe a file, read rows, profile columns |
| 4.4 | Git: readable diffs of `.rds` files through `textconv` |

Orca notes: its editor frame has no network access, so this needs the offline engine. Files are capped at 64 MiB. The community catalog expects `orca-plugin.json` at the root of a repository, so the source stays here and the release pipeline pushes the built plugin to a small distribution repository.

The npm name `rdata` is taken; `rdata-viewer` is free as of 31 December 2026.

**Success is measured by** Marketplace and Open VSX installs, npm downloads, and Google Search Console (no script on the site).

## Living without daily attention

| What changes | Effect on us | What handles it |
|---|---|---|
| New R version | Almost none. The format went from version 2 (2001) to version 3 (2019). The last change that matters is zstd compression, in R 4.5 | Weekly job: files written by R release and R-devel must still open |
| R packages | None on reading: the reader follows the structure, not the package. Only the dedicated views (Seurat, models) can age | They fall back to the generic tree |
| npm dependencies | Mostly build tools, which users never receive | Dependabot, grouped weekly, a few days of delay against compromised releases, merged when CI is green. Major versions wait for a human |
| VS Code or Orca API | Rare | Weekly job on the latest VS Code; the Orca plugin is validated by its CLI |
| A failure in a scheduled job | | It opens a GitHub issue, or updates the existing one |

A release is only cut when what users receive changes. Tool updates alone do not trigger one.

GitHub disables scheduled workflows in public repositories after 60 days without activity. Dependabot merges normally prevent it; a monthly maintenance agent, outside GitHub Actions, checks that the jobs still run, triages issues and proposes fixes as pull requests.

## How the work is run

One coordinator agent splits a phase into tasks, starts up to 4 workers in parallel, each in its own worktree with one pull request, and reports to the owner. It does not write the features.

1. The coordinator writes a self-contained brief: goal, files allowed, constraints, proof expected.
2. The worker delivers a pull request with green CI.
3. Another agent, which has not seen the worker's reasoning, reviews it.
4. The owner decides on releases, public posts, accounts, and anything that changes the scope.

Order: 0.1, then 0.2 to 0.4 in parallel. 1.4 then 1.0 before any engine code. 1.1 alone, since it sets the contracts, then 1.2 and 1.3 in parallel. Phase 3 can start as soon as 2.1 and 2.2 are stable, alongside the end of phase 2.
