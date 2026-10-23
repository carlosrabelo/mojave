MAKEFLAGS += --no-print-directory

.DEFAULT_GOAL := help

.PHONY: build check clean coverage fmt help lint quality test test-all test-changed test-fast

help: ## Show available targets
	@echo "mojave - Available targets"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*## "} {printf "  %-15s %s\n", $$1, $$2}'

build: ## Compile the workspace
	@./.make/build.sh

test: ## Run the full suite
	@./.make/test.sh

test-fast: ## Run library unit tests
	@./.make/test-fast.sh

test-changed: ## Run tests touched by the diff
	@./.make/test-changed.sh

test-all: ## Run the full suite, including guest fixtures
	@./.make/test-all.sh

check: ## Type-check without producing binaries
	@./.make/check.sh

fmt: ## Format sources
	@./.make/fmt.sh

lint: ## Run clippy
	@./.make/lint.sh

quality: ## Format check, clippy, the full suite, and the isolation guard
	@./.make/quality.sh

coverage: ## Write an HTML line-coverage report
	@./.make/coverage.sh

clean: ## Remove target/
	@./.make/clean.sh
