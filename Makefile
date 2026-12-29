.PHONY: help lint lint-rust lint-bash lint-secrets test setup-hooks

help:
	@echo "Available quality targets:"
	@echo "  make lint         - Run all applicable gs-ci-hub linters and Gitleaks"
	@echo "  make lint-rust    - Run rustfmt and cargo clippy validation"
	@echo "  make lint-bash    - Run ShellCheck & Bash syntax validation"
	@echo "  make lint-secrets - Scan git history and staged files with Gitleaks"
	@echo "  make test         - Run cargo unit tests"
	@echo "  make setup-hooks  - Install pre-commit and pre-push Git hooks"

lint:
	@./ci-hub/bin/ci-lint all .
	@$(MAKE) --no-print-directory lint-secrets

lint-rust:
	@./ci-hub/bin/lint-rust.sh .

lint-bash:
	@./ci-hub/bin/lint-bash.sh .

lint-secrets:
	@gitleaks git --redact --no-banner .
	@gitleaks git --pre-commit --staged --redact --no-banner .

test:
	@cargo test --all-targets

setup-hooks:
	@git config core.hooksPath .githooks
	@echo "[✓] Configured git core.hooksPath -> .githooks (gs-ci-hub + gitleaks)"
