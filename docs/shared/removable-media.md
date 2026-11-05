# Removable media

A machine has zero or more media slots. Each slot has a name and one kind: `cassette`, `diskette`, or `cartridge`. The machine fixes the name and the kind. The caller names the slot.

Attaching an image binds a host file to that slot. Guest RAM stays as it was. `--load-bin` remains the action that copies a host file into guest memory. One slot's image does not change another slot.

The session opens the path. SDL and Qt call the same session functions and pass the slot and the path through. The guest core does not open files.

## Slots

A name matches one slot on that machine. A machine with no slots rejects every name. A machine that has no cartridge slot rejects a cartridge attach for that reason: the slot is absent.

These presets own these slots. A later machine adds its own slots in its machine document.

| Preset | Slot | Kind |
| --- | --- | --- |
| `z80` | — | — |
| `m6502` | — | — |
| `m6507` | — | — |
| `trs80m1l1` | `cassette` | `cassette` |
| `trs80m1l2` | `cassette` | `cassette` |
| `trs80m3` | `cassette` | `cassette` |
| `trs80m3` | `diskette` | `diskette` |
| `zx80` | `cassette` | `cassette` |
| `zx81` | `cassette` | `cassette` |
| `zxspectrum` | `cassette` | `cassette` |
| `c64` | `cassette` | `cassette` |
| `c64` | `diskette` | `diskette` |
| `nes` | `cartridge` | `cartridge` |
| `sms` | `cartridge` | `cartridge` |

A cartridge slot, on a machine that has one, maps the attached image at the address that machine's contract names (`Contract.cartridge`). Attach binds the bytes into that window. Eject clears the window so reads float the way an empty bus already does. That map is the slot's behavior. It is still not a write into guest RAM.

Image byte layouts, cassette motion, and diskette or cartridge containers are separate documents. This page is attach, eject, and which slots exist.

## Session

`attach(slot, path)` reads `path` and binds those bytes to `slot`.

`eject(slot)` drops the bound image.

`slot_state(slot)` reports the slot name, its kind, and the bound path. An empty slot has a name and a kind and no path.

- An unknown slot returns `unknown media slot '{slot}'`. The other slots stay as they were. `attach`, `eject`, and `slot_state` all use that error.
- A path that cannot be read returns `failed to read {path}: {source}`. The slot keeps the image it already had. An empty slot stays empty.
- A successful `attach` on an occupied slot replaces that image with the new bytes and the new path.
- `eject` on a known empty slot succeeds and leaves the slot empty.
- `eject` on an occupied slot succeeds, drops the bytes and the path, and leaves guest RAM unchanged.
