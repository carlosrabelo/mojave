# Contributing

Specs in `specs/` define behavior. This file records the two test filters and the preset layout rules those specs lock.

## Test filters

Foundation tests sit next to the module they lock. The library filter runs those tests and does not build the `guests` harness:

```bash
cargo test --workspace --lib
```

`make test-fast` is that filter. It does not run `guest_z80_nop_bin_matches_the_source`.

A guest test is a `#[test]` in `mojave/crates/mojave-core/tests/guests/main.rs` whose name starts with `guest_`. The guest filter runs that harness and does not run the foundation tests:

```bash
cargo test --workspace --test guests --features test-support
```

The filter is `--test guests`. The harness requires the `test-support` feature, so the command carries that flag. `make test-fast` does not build this harness. `make test-all` does, and it runs `guest_z80_nop_bin_matches_the_source`.

## Preset layout

A preset id is the registry string and the folder name. Preset ids are `z80`, `m6502`, `m6507`, `trs80m1l1`, `trs80m1l2`, `trs80m3`, `zx80`, `zx81`, `zxspectrum`, `c64`, `nes`, `sms`, and `msx1`.

Preset-owned paths are `machines/<id>/`, `devices/<id>/` when `<id>` is a preset id, and frontend files whose name contains that id. A family folder is the shared device folder for that family id. Chip folders are not preset-owned.

A name matches only as a whole Rust identifier or a whole path segment. `trs80m1l1` does not count as a use of `trs80m1`.

A file owned by preset `P` may name:

- `P` itself.
- The family id whose row below lists `P` as a member. A member may name that family id. `zxspectrum` is not a member of `sinclair` until this table says so. A member may not name a sibling preset: `zx80` may name `sinclair` and may not name `zx81`. `trs80m1l2` may name `trs80m1`. `trs80m3` may not name `trs80m1`.
- The generic layer: `device`, `memory`, `bus`, `port`, `cpu`, `machine`, `session`, `framebuffer`, `tty`, `screen`, and the CPU cores `z80`, `m6502`, `m6507`. Those three cores are also preset ids. Every preset may name them.
- A catalog chip folder: `vic_ii`, `sid`, `cia6526`, `ppu`, `apu`, `sms_vdp`, `sn76489`, `tms9918a`, `ay38910`, `ppi8255`.

| Family | Members |
| --- | --- |
| `trs80m1` | `trs80m1l1`, `trs80m1l2` |
| `sinclair` | `zx80`, `zx81` |

A family-owned file may name its member preset ids, the generic layer, and the catalog chips. It may not name a preset outside the family.

Adding a preset id, a family member, or a catalog chip updates the lists in `mojave/.make/isolation.sh` in the same change.

`make quality` runs the guard after the tests. `make check` does not. The guard prints `ISOLATION VIOLATION` and exits non-zero when a preset-owned or family-owned Rust file names a preset it may not name. An empty tree exits 0. Fixture files under `mojave/crates/mojave-core/tests/isolation/` lock the pass and fail cases. The repository scan does not treat that directory as preset folders.
