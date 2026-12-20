# Contributing to Mote

1. Search for an existing issue or open one before any development, including documentation and refactoring.
   Use the feature form for planned work and the bug form for defects. For vulnerabilities follow [SECURITY.md](SECURITY.md).
2. Specify purpose, scope, requirements, measurable acceptance criteria, a test plan and related documents.
   Replace the suggested title prefix as appropriate, for example `docs(security): define pairing assumptions`.
3. Branch from stable `main`. Include the issue number and a short description, as in `feature/42-session-state`.

| Prefix | Use |
| --- | --- |
| `feature/` | New functionality |
| `fix/` | Bug fixes |
| `docs/` | Documentation |
| `refactor/` | Internal restructuring |

Use Conventional Commits for commits and PR titles, for example `fix(protocol): reject unsupported versions`.
Keep each PR focused. Run the [checks](docs/development/README.md) and inspect the staged diff for private data.

Open a PR against main with `Closes #42` using the actual issue number. Record commands, environments,
observed results, skipped checks and reasons. Describe latency and security implications.
Reviewers must verify acceptance criteria and inspect all applicable build and test results on the latest
revision before merging. Resolve failures first. Use squash merge by default with a conventional title.
Do not push directly to main without explicit approval.
