MAKEFLAGS += --no-print-directory

.DEFAULT_GOAL := help

.PHONY: build build-debug check clean coverage deb fmt help install install-tools lint package quality run-qt run-sdl run-tty test test-all test-changed test-fast uninstall

help: ## Show available targets
	@echo "mojave - Available targets"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*## "} {printf "  %-18s %s\n", $$1, $$2}'

build: ## Compile the workspace (release) and copy mojave, mojave-sdl, mojave-qt to bin/
	@./.make/build.sh

build-debug: ## Compile the workspace (debug)
	@./.make/build.sh debug

run-qt: build-debug ## Run the Qt shell
	@./.make/run-qt.sh $(RUN_ARGS)

run-sdl: build-debug ## Run the SDL window
	@./.make/run-sdl.sh $(RUN_ARGS)

run-tty: build-debug ## Run the headless binary
	@./.make/run-tty.sh $(RUN_ARGS)

install: ## Install mojave, mojave-sdl, and mojave-qt to ~/.local/bin (requires prior make build)
	@./.make/install.sh

install-tools: ## Install Z80 and 6502 assemblers from apt
	@./.make/install-tools.sh

uninstall: ## Remove from ~/.local/bin (sudo only if needed)
	@./.make/uninstall.sh

package: ## Build a .deb into dist/ (requires prior make build)
	@./.make/package.sh

deb: package ## Alias for package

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

clean: ## Remove target/ and bin/
	@./.make/clean.sh
