# Contributing

Follow [AGENTS.md](AGENTS.md), the [roadmap](design/ROADMAP.md) and
[release policy](design/RELEASE.md). Keep application changes in component repos.

## Before opening a change

```sh
python3 -m pip install -r requirements-dev.txt   # ruff; shellcheck is a system package
make lint     # ruff + shellcheck
make check    # unit tests, edge routing when nginx exists, links, nginx -t, Compose
```

`make check-ci` requires Docker Compose and nginx and is what CI runs on Python
3.11 and 3.13; CI also installs nginx and shellcheck. A local partial gate is not
runtime qualification: record unavailable checks in the pull request.

Use a disposable synthetic-media environment for system integration; no real
library, credentials or unrelated Docker resources. The edge routing test starts
only a temporary nginx process and local synthetic HTTP upstreams. It does not
pull or run component images.

Optional hook: `git config core.hooksPath .githooks`. The hook runs
`make check`, which degrades to static checks when Docker or nginx is absent.

Document exact checks and limitations in the pull request. Request review for
routing, security, image lock, migration, storage and lifecycle changes.
