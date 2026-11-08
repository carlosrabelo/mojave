# Mojave

Cycle-driven emulator for several 8-bit computers.

## Highlights

- Emulate several 8-bit computers from one guest core
- Count time in guest CPU cycles
- Keep the core free of host I/O
- Keep memory and port I/O in separate address spaces
- Specify each machine before writing its devices
- Build and test the Rust workspace with `make`

## Prerequisites

- **Rust** — stable toolchain with `cargo`, `rustfmt`, and `clippy`; [install](https://rustup.rs/)
- **Guest assemblers** (optional) — `z80asm` and `cc65` via `make install-tools`

## Installation

### Build from Source

From a checkout of this repository:

```bash
make build
make install             # copies mojave, mojave-sdl, and mojave-qt to ~/.local/bin
make package             # optional .deb with those binaries at /usr/bin
```

## Usage

Run the headless `mojave-tty` binary with `make run-tty`. Arguments after `--` are program arguments.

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
Makefile                 # Root orchestrator (delegates to mojave/)
mojave/                  # Rust workspace component
mojave/crates/           # mojave-core, mojave-session, mojave-cli, mojave-sdl, mojave-qt
mojave/.make/            # Build, test, and run scripts
docs/                    # Machine documentation
specs/                   # Behavior specs
```

## Development

```bash
make build               # Release-build and copy mojave, mojave-sdl, mojave-qt to bin/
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
make install             # Install all three binaries to ~/.local/bin (requires prior make build)
make uninstall           # Remove all three from ~/.local/bin
make package             # Build a .deb into mojave/dist/ (requires prior make build)
make deb                 # Alias for package
make install-tools       # Install Z80 and 6502 assemblers from apt
make clean               # Remove target/ and bin/
```

## License

No license is chosen yet.
