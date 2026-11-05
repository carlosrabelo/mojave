# Mojave

Cycle-driven emulator for several 8-bit computers.

## Highlights

- Emulate several 8-bit computers from one guest core
- Count time in guest CPU cycles
- Keep the core free of host I/O
- Keep memory and port I/O in separate address spaces
- Specify each machine before writing its devices
- Build and test the workspace with `make`

## Prerequisites

- **Rust** — stable toolchain with `cargo`, `rustfmt`, and `clippy`; [install](https://rustup.rs/)
- **Guest assemblers** (optional) — `z80asm` and `cc65` via `make install-tools`

## Installation

### Build from Source

From a checkout of this repository:

```bash
make build
```

## Usage

Run the headless `mojave` binary with `make run-tty`. Arguments after `--` are program arguments.

```bash
make run-tty -- --help
```

Run the SDL window with `make run-sdl`. Arguments after `--` are program arguments.

```bash
make run-sdl -- --help
```

Run the Qt shell with `make run-qt`. Arguments after `--` are program arguments.

```bash
make run-qt -- --help
```

Stop the guest program with Ctrl+C (TTY break). Stop the emulator with Ctrl+\ in the headless CLI, or by closing the SDL or Qt window. F12 resets the machine in those windows.

## Project Layout

```
mojave/crates/mojave-core/src/       # Guest core library
mojave/crates/mojave-session/src/    # Registry, loader, clock, frame runner
mojave/crates/mojave-cli/src/        # Headless frontend
mojave/crates/mojave-sdl/src/        # SDL frontend
mojave/crates/mojave-qt/src/         # Qt frontend
.make/                               # Scripts the root Makefile calls
specs/                               # Behavior specs
```

## Development

```bash
make build               # Compile the workspace (release)
make build-debug         # Compile the workspace (debug)
make test                # Run the full suite
make test-fast           # Run library unit tests
make test-changed        # Run tests touched by the diff
make test-all            # Run the full suite, including guest fixtures
make coverage            # Write an HTML line-coverage report
make check               # Type-check
make fmt                 # Format sources
make lint                # Run clippy
make quality             # Format check, clippy, the full suite, and the isolation guard
make run-tty -- --help   # Run the headless binary
make run-sdl -- --help   # Run the SDL window
make run-qt -- --help    # Run the Qt shell
make install             # Build release and install to ~/.local/bin
make install-system      # Build release and install to /usr/local/bin
make install-tools       # Install Z80 and 6502 assemblers from apt
make uninstall           # Remove the binary from ~/.local/bin
make uninstall-system    # Remove the binary from /usr/local/bin
make clean               # Remove target/
```

## License

No license is chosen yet.
