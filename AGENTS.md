# Working on this repository

Read `ROADMAP.md` first: it holds the goal, the architecture, the engineering choices and the code standards.

## Language

Everything in this repository is in English: code, comments, commits, branch names, issues, pull requests, reviews and docs. No French, even when the person asking writes in French.

## Commits and pull requests

- Titles follow Conventional Commits: `fix: show factor labels`. The release version is computed from them.
- One pull request, one subject. Keep the text short and use the template.
- **In short** is written for someone who does not code: what was wrong, what is better now.
- A visual change comes with before and after screenshots.
- Never say something works without having run it. Say what was not tested.

## Never

- Show a value that differs from what R prints. If it cannot be read, say so.
- Send a user's file, or anything about it, over the network.
- Open an R file from the internet with R itself in tests or research: loading one can run code.
