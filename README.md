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

## Installation

### Build from Source

From a checkout of this repository:

```bash
make build
```

## Usage

This repository has no host program yet. The `mojave` binary comes later. The core is the `mojave-core` library.

```bash
make test
```

## Project Layout

```
mojave/crates/mojave-core/src/    # Guest core library
.make/                           # Scripts the root Makefile calls
specs/                           # Behavior specs
```

## Development

```bash
make build           # Compile the workspace
make test            # Run cargo test
make check           # Type-check
make fmt             # Format sources
make lint            # Run clippy
make quality         # Format check, clippy, and tests
make clean           # Remove target/
```

## License

No license is chosen yet.
