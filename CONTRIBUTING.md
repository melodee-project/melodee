# Contributing

Follow [AGENTS.md](AGENTS.md), the [roadmap](design/ROADMAP.md) and
[release policy](design/RELEASE.md). Keep application changes in component repos.
Use a disposable synthetic-media environment for system integration; no real
library, credentials or unrelated Docker resources. Run `make check-ci` on a
Docker Compose-capable host. Optional hook: `git config core.hooksPath .githooks`.
Document exact checks and limitations in the pull request. Request review for
routing, security, image lock, migration and storage changes.
