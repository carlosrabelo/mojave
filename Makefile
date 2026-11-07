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
	@$(MAKE) -C mojave build

build-debug: ## Compile the workspace (debug)
	@$(MAKE) -C mojave build-debug

run-qt: ## Run the Qt shell
	@$(MAKE) -C mojave run-qt RUN_ARGS='$(RUN_ARGS)'

run-sdl: ## Run the SDL window
	@$(MAKE) -C mojave run-sdl RUN_ARGS='$(RUN_ARGS)'

run-tty: ## Run the headless binary
	@$(MAKE) -C mojave run-tty RUN_ARGS='$(RUN_ARGS)'

install: ## Build release and install to ~/.local/bin
	@$(MAKE) -C mojave install

install-system: ## Build release and install to /usr/local/bin
	@$(MAKE) -C mojave install-system

install-tools: ## Install Z80 and 6502 assemblers from apt
	@$(MAKE) -C mojave install-tools

uninstall: ## Remove the binary from ~/.local/bin
	@$(MAKE) -C mojave uninstall

uninstall-system: ## Remove the binary from /usr/local/bin
	@$(MAKE) -C mojave uninstall-system

test: ## Run the full suite
	@$(MAKE) -C mojave test

test-fast: ## Run library unit tests
	@$(MAKE) -C mojave test-fast

test-changed: ## Run tests touched by the diff
	@$(MAKE) -C mojave test-changed

test-all: ## Run the full suite, including guest fixtures
	@$(MAKE) -C mojave test-all

check: ## Type-check without producing binaries
	@$(MAKE) -C mojave check

fmt: ## Format sources
	@$(MAKE) -C mojave fmt

lint: ## Run clippy
	@$(MAKE) -C mojave lint

quality: ## Format check, clippy, the full suite, and the isolation guard
	@$(MAKE) -C mojave quality

coverage: ## Write an HTML line-coverage report
	@$(MAKE) -C mojave coverage

clean: ## Remove target/
	@$(MAKE) -C mojave clean
