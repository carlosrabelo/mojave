# Mojave

Emulador de vários computadores de 8 bits, com o tempo contado em ciclos do processador convidado.

## Destaques

- Emular vários computadores de 8 bits a partir de um único núcleo convidado
- Contar o tempo em ciclos do processador convidado
- Manter o núcleo sem I/O do hospedeiro
- Manter memória e portas de I/O em espaços de endereço separados
- Especificar cada máquina antes de escrever os dispositivos dela
- Compilar e testar o workspace com `make`

## Pré-requisitos

- **Rust** — toolchain estável com `cargo`, `rustfmt` e `clippy`; [instalação](https://rustup.rs/)

## Instalação

### Compilar a partir do código

A partir de uma cópia deste repositório:

```bash
make build
```

## Uso

Este repositório ainda não tem um programa de hospedeiro. O binário `mojave` vem depois. O núcleo é a biblioteca `mojave-core`.

```bash
make test
```

## Estrutura do Projeto

```
mojave/crates/mojave-core/src/    # Guest core library
.make/                           # Scripts the root Makefile calls
specs/                           # Behavior specs
```

## Desenvolvimento

```bash
make build               # Compile the workspace
make test                # Run the full suite
make test-fast           # Run library unit tests
make test-changed        # Run tests touched by the diff
make test-all            # Run the full suite, including guest fixtures
make coverage            # Write an HTML line-coverage report
make check               # Type-check
make fmt                 # Format sources
make lint                # Run clippy
make quality             # Format check, clippy, the full suite, and the isolation guard
make clean               # Remove target/
```

## Licença

Nenhuma licença foi escolhida ainda.
