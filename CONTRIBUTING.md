# Contributing

Follow [AGENTS.md](AGENTS.md), the [roadmap](design/ROADMAP.md) and the
[release policy](design/RELEASE.md). All components live in this repository:
`api/`, `admin-ui/`, `auth-ui/` and `cli/`.

## Before opening a change

```sh
python3 -m pip install -r requirements-dev.txt   # ruff; shellcheck is a system package
make lint             # ruff + shellcheck for distribution tooling
make contracts-check  # the API artifact and every vendored copy agree
make versions         # product and component versions agree
make check            # distribution checks plus every component's own gate
```

`make check-ci` additionally requires Docker Compose and nginx; CI runs the same
components in path-filtered workflows. A local partial gate is not runtime or
release qualification: record unavailable checks in the pull request.

Component gates can also be run directly, for example `make -C api prechecks`,
`python3 admin-ui/scripts/do-prechecks.py`, `npm --prefix auth-ui run gate` or
`python3 cli/scripts/do-prechecks.py`.

## Contracts and versions

`api/openapi/v1/openapi.json` is the only authoritative contract artifact.
After changing it, run `make contracts`, regenerate the consumer bindings and
commit the API, the vendored copies and the generated types together. Never
hand-edit a vendored copy. The product is SemVer (`VERSION`); the API is SemVer;
the Admin UI, Auth UI and CLI are CalVer. A version bump must add the matching
root `CHANGELOG.md` heading and the `api/CHANGELOG.md` heading in the same
change; `make versions` enforces the root heading and the API release-version
check enforces the component heading.

## Development environment

Use `./scripts/dev up` with a disposable namespace and synthetic media; never a
real library, NAS, credentials or unrelated Docker resources. The edge routing
test starts only a temporary nginx process and local synthetic HTTP upstreams.

Optional hook: `git config core.hooksPath .githooks`. The hook runs the root
distribution gate, which degrades to static checks when Docker or nginx is absent.
