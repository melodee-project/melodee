.PHONY: check check-ci test static lint

check:
	python3 scripts/do-prechecks.py

check-ci:
	python3 scripts/do-prechecks.py --require-compose --require-nginx

test:
	python3 -m unittest discover -s tests -v

static:
	python3 scripts/do-static-extras.py

lint:
	ruff check scripts tests
	shellcheck -s sh melodee .githooks/pre-commit
