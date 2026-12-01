.PHONY: check check-ci
check:
	python3 scripts/do-prechecks.py
check-ci:
	python3 scripts/do-prechecks.py --require-compose
