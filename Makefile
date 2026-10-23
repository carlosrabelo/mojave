MAKEFLAGS += --no-print-directory

.DEFAULT_GOAL := help

.PHONY: build check clean fmt help lint quality test

help: ## Show available targets
	@echo "mojave - Available targets"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*## "} {printf "  %-15s %s\n", $$1, $$2}'

build: ## Compile the workspace
	@./.make/build.sh

test: ## Run tests
	@./.make/test.sh

check: ## Type-check without producing binaries
	@./.make/check.sh

fmt: ## Format sources
	@./.make/fmt.sh

lint: ## Run clippy
	@./.make/lint.sh

quality: ## Format check, clippy, and tests
	@./.make/quality.sh

clean: ## Remove target/
	@./.make/clean.sh
