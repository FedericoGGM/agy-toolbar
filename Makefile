.PHONY: help lint lint-rust lint-bash test setup-hooks

help:
	@echo "Available quality targets:"
	@echo "  make lint         - Run all applicable gs-ci-hub linters"
	@echo "  make lint-rust    - Run rustfmt and cargo clippy validation"
	@echo "  make lint-bash    - Run ShellCheck & Bash syntax validation"
	@echo "  make test         - Run cargo unit tests"
	@echo "  make setup-hooks  - Install pre-commit and pre-push Git hooks"

lint:
	@./ci-hub/bin/ci-lint all .

lint-rust:
	@./ci-hub/bin/lint-rust.sh .

lint-bash:
	@./ci-hub/bin/lint-bash.sh .

test:
	@cargo test --all-targets

setup-hooks:
	@./ci-hub/bin/install-hooks.sh
