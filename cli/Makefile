.PHONY: prechecks fmt test build clippy deny advisories package-source package-release package-check version check-release
prechecks:
	python3 scripts/do-prechecks.py
fmt:
	cargo fmt --all
test:
	cargo test --locked
build:
	cargo build --locked
clippy:
	cargo clippy --locked --all-targets -- -D warnings
deny:
	cargo deny --all-features check licenses bans sources
advisories:
	cargo deny --all-features check advisories
version:
	python3 scripts/release-version.py --check
package-source:
	./scripts/package-source.sh
package-release:
	SOURCE_DATE_EPOCH=0 ./scripts/package-release.sh
package-check:
	./scripts/package-release.sh --check
check-release: version package-release package-check
