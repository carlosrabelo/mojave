MAKEFLAGS += --no-print-directory -s

.DEFAULT_GOAL := help

.PHONY: build build-debug check clean coverage fmt help install install-system install-tools lint quality run-qt run-sdl run-tty test test-all test-changed test-fast uninstall uninstall-system

# `make run-sdl -- --machine zx81 --load-bin zx81` leaves the words after the
# target as Make goals. Turn each unique word into a silent phony no-op so a
# repeated alias like `zx81` does not print "Nothing to be done".
ifneq ($(filter run-qt run-sdl run-tty,$(firstword $(MAKECMDGOALS))),)
  RUN_ARGS := $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))
  ifneq ($(RUN_ARGS),)
    $(foreach goal,$(sort $(RUN_ARGS)),$(eval .PHONY: $(goal)))
    $(foreach goal,$(sort $(RUN_ARGS)),$(eval $(goal): ; @:))
  endif
endif

help: ## Show available targets
	@echo "mojave - Available targets"
	@echo ""
	@grep -hE '^[a-zA-Z_-]+:.*## ' $(MAKEFILE_LIST) \
		| sort \
		| awk 'BEGIN {FS = ":.*## "} {printf "  %-18s %s\n", $$1, $$2}'

build: ## Compile the workspace (release)
	@./.make/build.sh

build-debug: ## Compile the workspace (debug)
	@./.make/build.sh debug

run-qt: build-debug ## Run the Qt shell
	@./.make/run-qt.sh $(RUN_ARGS)

run-sdl: build-debug ## Run the SDL window
	@./.make/run-sdl.sh $(RUN_ARGS)

run-tty: build-debug ## Run the headless binary
	@./.make/run-tty.sh $(RUN_ARGS)

install: build ## Build release and install to ~/.local/bin
	@./.make/install.sh

install-system: build ## Build release and install to /usr/local/bin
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
