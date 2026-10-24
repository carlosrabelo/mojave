MAKEFLAGS += --no-print-directory

.DEFAULT_GOAL := help

.PHONY: build check clean coverage fmt help install install-system install-tools lint quality run run-qt run-sdl test test-all test-changed test-fast uninstall uninstall-system

ifneq ($(filter run run-qt run-sdl,$(firstword $(MAKECMDGOALS))),)
  RUN_ARGS := $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))
  ifneq ($(RUN_ARGS),)
    $(foreach goal,$(sort $(RUN_ARGS)),$(eval $(goal):;@:))
  endif
endif

help: ## Show available targets
	@echo "mojave - Available targets"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*## "} {printf "  %-18s %s\n", $$1, $$2}'

build: ## Compile the workspace
	@./.make/build.sh

run: ## Run the headless binary
	@./.make/run.sh $(RUN_ARGS)

run-qt: ## Run the Qt shell
	@./.make/run-qt.sh $(RUN_ARGS)

run-sdl: ## Run the SDL window
	@./.make/run-sdl.sh $(RUN_ARGS)

install: ## Install the release binary to ~/.local/bin
	@./.make/install.sh

install-system: ## Install the release binary to /usr/local/bin
	@SYSTEM=1 ./.make/install.sh

install-tools: ## Install Z80 and 6502 assemblers from apt
	@./.make/install-tools.sh

uninstall: ## Remove the binary from ~/.local/bin
	@./.make/uninstall.sh

uninstall-system: ## Remove the binary from /usr/local/bin
	@SYSTEM=1 ./.make/uninstall.sh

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
