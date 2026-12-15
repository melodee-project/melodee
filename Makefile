# Melodee consolidated repository entry points.
#
# One product, one source repository, one authoritative API contract. The root
# gate runs the distribution checks and each component's own quality gate; it
# never replaces a component gate with a superficial aggregate check.
#
#   make check        local pre-commit gate (no disposable services or browsers)
#   make check-ci     CI gate (requires Docker Compose and nginx)
#   make check-fast   quick iteration only; not the gate
#
# Component gates can also be run directly, for example `make -C api prechecks`.

PYTHON ?= python3

.PHONY: help check check-ci check-fast release-check test static lint adr-check contracts contracts-check \
        contracts-generate versions website website-check legacy-archive

help:
	@printf 'Melodee repository make targets\n\n'
	@printf '  make check          local gate: distribution checks + every component gate (API gate\n'
	@printf '                        under its disposable-DB harness when available; gaps are rolled up)\n'
	@printf '  make check-ci       strict aggregate gate: forwards --ci, fails on missing tools,\n'
	@printf '                        compose/nginx or any component coverage gap; hosted CI runs the\n'
	@printf '                        per-component workflows with services plus the distribution checks\n'
	@printf '  make check-fast     quick iteration subset; never the completion gate\n'
	@printf '  make release-check  CI-only surfaces before a release PR: hosted fuzz job parity\n'
	@printf '                        (pinned nightly, cargo-fuzz build + 30s runs) and website\n'
	@printf '                        component content freshness; run with check-ci, not instead of it\n'
	@printf '  make test           distribution unit tests\n'
	@printf '  make static         Markdown link and nginx configuration checks\n'
	@printf '  make adr-check      validate the canonical ADR repository and index\n'
	@printf '  make lint           ruff and shellcheck over distribution tooling\n'
	@printf '  make contracts      re-vendor the authoritative OpenAPI artifact\n'
	@printf '  make contracts-generate  validate, re-vendor and regenerate every consumer artifact\n'
	@printf '  make contracts-check  fail on contract drift\n'
	@printf '  make versions       one product and per-component version consistency\n'
	@printf '  make website        Docusaurus production build with verification\n\n'
	@printf 'Development stack: ./scripts/dev up|verify|status|rebuild|stop|start\n\n'

check:
	$(PYTHON) scripts/do-prechecks.py --components

check-ci:
	$(PYTHON) scripts/do-prechecks.py --ci --components --require-compose --require-nginx

check-fast:
	$(PYTHON) scripts/do-prechecks.py --components-fast

release-check:
	$(PYTHON) scripts/release-check.py

test:
	$(PYTHON) -m unittest discover -s tests -v

static:
	$(PYTHON) scripts/do-static-extras.py

adr-check:
	$(PYTHON) scripts/adr.py check

lint:
	ruff check scripts tests
	shellcheck -s sh melodee .githooks/pre-commit

contracts:
	$(PYTHON) scripts/contracts.py sync

contracts-generate:
	$(PYTHON) scripts/contracts.py generate

contracts-check:
	$(PYTHON) scripts/contracts.py check

versions:
	$(PYTHON) scripts/versions.py check

website:
	cd website && npm run build

website-check:
	cd website && npm run prechecks

legacy-archive:
	cd website && npm run legacy:build
