# Mojave

Emulador de vários computadores de 8 bits, com o tempo contado em ciclos do processador convidado.

## Destaques

- Emular vários computadores de 8 bits a partir de um único núcleo convidado
- Contar o tempo em ciclos do processador convidado
- Manter o núcleo sem I/O do hospedeiro
- Manter memória e portas de I/O em espaços de endereço separados
- Especificar cada máquina antes de escrever os dispositivos dela
- Compilar e testar o workspace Rust com `make`

## Pré-requisitos

- **Rust** — toolchain estável com `cargo`, `rustfmt` e `clippy`; [instalação](https://rustup.rs/)
- **Assemblers de guest** (opcional) — `z80asm` e `cc65` via `make install-tools`

## Instalação

### Compilar a partir do código

A partir de uma cópia deste repositório:

```bash
make build
make install             # copies mojave, mojave-sdl, and mojave-qt to ~/.local/bin
make package             # optional .deb with those binaries at /usr/bin
```

## Uso

Execute o binário headless `mojave-tty` com `make run-tty`. Os argumentos depois de `--` são os argumentos do programa.

```bash
make run-tty -- --help
```

Execute a janela SDL com `make run-sdl`. Os argumentos depois de `--` são os argumentos do programa.

```bash
make run-sdl -- --help
```

Execute o shell Qt com `make run-qt`. Os argumentos depois de `--` são os argumentos do programa.

```bash
make run-qt -- --help
```

Interrompa o programa do convidado com Ctrl+C (break do TTY). Pare o emulador com Ctrl+\ no CLI headless, ou fechando a janela SDL ou Qt. F12 reinicia a máquina nessas janelas.

## Estrutura do Projeto

```
Makefile                 # Root orchestrator (delegates to mojave/)
mojave/                  # Rust workspace component
mojave/crates/           # mojave-core, mojave-session, mojave-cli, mojave-sdl, mojave-qt
mojave/.make/            # Build, test, and run scripts
docs/                    # Machine documentation
specs/                   # Behavior specs
```

## Desenvolvimento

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

## Licença

Nenhuma licença foi escolhida ainda.
