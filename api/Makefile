# Melodee API development entry points (S0-01).
#
# `make prechecks` is the single pre-commit gate: run it before any commit (the
# commit itself is created on the repository server) and quote its verdict.
# `make test` is the fast feedback loop: unit tests only, no database, network,
# media tool or sleep-based timing. Every heavier suite has its own target.
#
# Toolchain requirements are documented in docs/development.md. nextest is
# optional; the targets fall back to `cargo test` when it is not installed.

SHELL := bash
CARGO ?= cargo
.DEFAULT_GOAL := help

HAVE_NEXTEST := $(shell command -v cargo-nextest >/dev/null 2>&1 && echo yes)

ifeq ($(HAVE_NEXTEST),yes)
RUN_TESTS := $(CARGO) nextest run
SCALE_CAPTURE := --no-capture
else
RUN_TESTS := $(CARGO) test
SCALE_CAPTURE := -- --nocapture
endif

.PHONY: help prechecks prechecks-fast toolchain build build-release check fmt \
        version-check release-check fmt-check clippy python-lint lint test test-unit test-doctests \
        fuzz fuzz-build \
        test-integration test-contract test-database test-ingest test-api db-evidence db-shell test-media \
        test-scale test-local deny \
        deny-licenses deny-bans deny-sources deny-advisories licenses run clean

help: ## Show available targets
	@printf 'Melodee API make targets\n\n'
	@grep -hE '^[a-z-]+:.*?## ' $(MAKEFILE_LIST) \
		| awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[1m%-18s\033[0m %s\n", $$1, $$2}'
	@printf '\nPre-commit gate: make prechecks  (python3 scripts/do-prechecks.py)\n\n'
	@printf 'Toolchain and suite ownership: docs/development.md\n'

prechecks: ## Pre-commit gate: every quality check (disposable DB included)
	bash scripts/dev-db.sh exec python3 scripts/do-prechecks.py

prechecks-fast: ## Quick subset of the gate, for iteration only (not the gate)
	python3 scripts/do-prechecks.py --fast

toolchain: ## Show the pinned toolchain actually in use
	@rustc --version
	@$(CARGO) --version
	@rustup show active-toolchain

version-check: ## Verify every release-version declaration agrees with VERSION
	python3 scripts/release-version.py --check

release-check: ## Validate TAG=v1.0.0[-rc.N] against VERSION and the contract (no publish)
	@test -n "$(TAG)" || { printf 'usage: make release-check TAG=v1.0.0[-rc.N]\n'; exit 2; }
	python3 scripts/release-version.py --check --tag "$(TAG)"

build: ## Debug build of the library, binary and tests
	$(CARGO) build --all-targets

build-release: ## Release build of the binary (cold, not part of `make check`)
	$(CARGO) build --release --locked

fmt: ## Format the workspace
	$(CARGO) fmt --all

fmt-check: ## Verify formatting without writing
	$(CARGO) fmt --all -- --check

clippy: ## Lint all targets; warnings are errors
	$(CARGO) clippy --all-targets --all-features -- -D warnings

python-lint: ## Lint the Python tooling (ruff; the gate runs this too)
	ruff check --no-cache scripts/

lint: fmt-check clippy ## Formatting and lint gate

check: lint ## Fast static check (no tests, no network)
	$(CARGO) check --all-targets

test: test-unit ## Fast default suite: unit tests only

test-unit: ## Unit tests (lib + bin); no DB, network or media tools
	$(RUN_TESTS) --lib --bins

test-doctests: ## Documentation tests (nextest does not run these)
	$(CARGO) test --doc

test-integration: ## In-process HTTP integration suite
	$(RUN_TESTS) --test integration_http

test-contract: ## Native API contract suite for implemented endpoints
	$(RUN_TESTS) --test contract_api

test-database: ## PostgreSQL schema/migration/constraint suite (disposable cluster)
	bash scripts/dev-db.sh run

db-shell: ## Interactive shell with a disposable MELODEE_TEST_DATABASE_URL
	bash scripts/dev-db.sh exec bash

test-ingest: ## End-to-end ingestion suite (disposable cluster + media tools)
	bash scripts/dev-db.sh run --test ingest

test-api: ## Secured native API suite (disposable cluster + media tools)
	bash scripts/dev-db.sh run --test api_v1

db-evidence: ## Schema footprint + EXPLAIN evidence on a disposable cluster
	bash scripts/dev-db.sh evidence | tee design/evidence/s0-02-db-footprint.txt

test-media: ## Media suite (requires ffmpeg, ffprobe and fpcalc)
	@for tool in ffmpeg ffprobe fpcalc; do \
		command -v $$tool >/dev/null 2>&1 || { \
			printf 'make test-media: %s is not installed\n' "$$tool"; exit 2; }; \
	done
	$(RUN_TESTS) --test media

test-scale: ## Bounded concurrency smoke (NOT scale qualification)
	$(RUN_TESTS) --test scale_smoke $(SCALE_CAPTURE)

test-local: test-unit test-integration test-contract ## Every suite that needs no external service

deny: ## Dependency policy check (licenses, bans, sources, advisories)
	$(CARGO) deny --all-features check

deny-licenses: ## License allowlist check
	$(CARGO) deny --all-features check licenses

deny-bans: ## Duplicate/wildcard/git dependency bans
	$(CARGO) deny --all-features check bans

deny-sources: ## Registry source check
	$(CARGO) deny --all-features check sources

deny-advisories: ## RustSec advisory check (requires advisory database access)
	$(CARGO) deny --all-features check advisories

licenses: ## Print the resolved dependency license list (evidence for review)
	$(CARGO) deny --all-features list

FUZZ_TOOLCHAIN ?= nightly
FUZZ_SECONDS ?= 60
FUZZ_TARGETS := $(shell ls fuzz/fuzz_targets/*.rs 2>/dev/null | xargs -n1 basename | sed 's/\.rs$$//')
FUZZ_TARGET ?= $(FUZZ_TARGETS)

fuzz-build: ## Build the fuzz targets (cargo-fuzz + a dated nightly; sanitizer instrumentation)
	@command -v cargo-fuzz >/dev/null 2>&1 || { \
		printf 'make fuzz-build: cargo-fuzz is not installed (cargo install cargo-fuzz --locked)\n'; exit 2; }
	@$(foreach target,$(FUZZ_TARGET),test -f fuzz/fuzz_targets/$(target).rs || { \
		printf 'make fuzz-build: no fuzz target named $(target)\n'; exit 2; };)
	cd fuzz && $(CARGO) +$(FUZZ_TOOLCHAIN) fuzz build

fuzz: ## Run FUZZ_TARGET (default: every target) for FUZZ_SECONDS each on seeds/<target> (builds what it runs)
	@$(MAKE) fuzz-build
	@for target in $(FUZZ_TARGET); do \
		mkdir -p fuzz/corpus/$$target; \
		seeds=$$(test -d fuzz/seeds/$$target && echo seeds/$$target); \
		( cd fuzz && $(CARGO) +$(FUZZ_TOOLCHAIN) fuzz run $$target \
			corpus/$$target $$seeds -- -max_total_time=$(FUZZ_SECONDS) \
			-rss_limit_mb=4096 -timeout=10 ) \
			|| exit 1; \
	done

run: ## Run the API on the configured address
	$(CARGO) run --bin melodee-api

clean: ## Remove build artifacts
	$(CARGO) clean
