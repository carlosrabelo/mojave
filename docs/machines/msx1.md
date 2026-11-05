# MSX1

Preset `msx1`. Clock 3_579_545 Hz. A Z80, four primary slots, the TMS9918A from the catalog, the AY-3-8910, the PPI 8255, a keyboard matrix on the PPI, a cassette on PPI port C, and a cartridge slot. Chip register bits stay in the TMS9918A, AY, and PPI sources. This page names the slot map, I/O ports, interrupt wiring, the keyboard matrix, cassette levels, and which `.rom` images attach accepts. Subslots, MSX2, and a disk ROM are not this preset.

## Memory map

Four primary slots, each 64 KiB. Pages are 16 KiB. Subslots are out of scope.

| Slot | Contents |
| --- | --- |
| 0 | 32 KiB BIOS ROM at `0x0000`–`0x8000`. The upper 32 KiB of the slot reads `0xFF`. |
| 1 | Cartridge from the media slot. Empty reads `0xFF`. |
| 2 | Empty. Every read returns `0xFF`. |
| 3 | 64 KiB RAM. |

Until the BIOS writes PPI port A, every CPU fetch and data access sees slot 0. Port A is an output: two bits per page, page 0 in bits 0–1 through page 3 in bits 6–7. That value is the primary slot number for that page. After reset the BIOS maps pages 0 and 1 to slot 0 and pages 2 and 3 to slot 3.

Load alias `rom` is the BIOS at `0x0000`. There is no RAM alias that bypasses the slots. The default load address is the cartridge base `0x4000` when a cartridge is attached; otherwise it is unused. `--load-bin` remains a raw write into the address the CPU currently sees. There is no TTY. Screen `main` is 256×192.

## CPU

The core is the Z80 from the catalog. Reset fetches the BIOS entry at `0x0000` in slot 0. The maskable INT is level-triggered from the TMS9918A IRQ pin.

## Interrupts

The TMS9918A IRQ pin is the Z80 maskable interrupt. There is no NMI on this preset.

## Video and audio

60 Hz. The machine owns the TMS9918A so `tick` runs and calls `onFrame` once per frame. Data port `0x98`, command port `0x99`, low-byte decode. Register fields live in the TMS9918A sources. Screen `main` is the 256×192 active area.

The machine owns the AY-3-8910 so `tick` runs. The AY clock is 3_579_545 Hz. Ports: `0xA0` select, `0xA1` write, `0xA2` read, low-byte decode. AY ports A and B are not wired; reads of those registers return `0xFF`. Host audio playback is out of scope.

## PPI

Mode 0. Ports `0xA8` (A), `0xA9` (B), `0xAA` (C), `0xAB` (control), low-byte decode. The machine owns the PPI.

| Port | Direction | Role |
| --- | --- | --- |
| A | Output | Primary slot select, two bits per 16 KiB page. |
| B | Input | Keyboard row, active low. |
| C bits 0–3 | Output | Keyboard row select (`0`–`10`). |
| C bit 4 | Output | Cassette motor (`1` = off). |
| C bit 5 | Output | Cassette write (MIC) level. |
| C bit 6 | Output | Unused on this preset; latched only. |
| C bit 7 | Input overlay | Cassette read (EAR). Idle is high. A port C read returns this bit from the transport even when the rest of port C is an output. |

## Keyboard

Port C low nibble selects the row. Port B returns that row, active low (`0` = pressed, `1` = released). No key down returns `0xFF` on port B for every row. Rows above `10` read as `0xFF`.

| Port B bit \ Row | 7 | 6 | 5 | 4 | 3 | 2 | 1 | 0 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 0 | 7 | 6 | 5 | 4 | 3 | 2 | 1 | 0 |
| 1 | ; | ] | [ | \ | = | - | 9 | 8 |
| 2 | B | A | DEAD | / | . | , | \` | ' |
| 3 | J | I | H | G | F | E | D | C |
| 4 | R | Q | P | O | N | M | L | K |
| 5 | Z | Y | X | W | V | U | T | S |
| 6 | F3 | F2 | F1 | CODE | CAPS | GRAPH | CTRL | SHIFT |
| 7 | RET | SELECT | BS | STOP | TAB | ESC | F5 | F4 |
| 8 | → | ↓ | ↑ | ← | DEL | INS | HOME | SPACE |
| 9 | num 4 | num 3 | num 2 | num 1 | num 0 | num / | num \* | num - |
| 10 | num . | num , | num + | num \* | num 9 | num 8 | num 7 | num 6 |

A bridge maps host keys onto those intersections while held. Letters, digits, Space, Return, Tab, Escape, the named modifiers, and the arrow keys are covered. Host Backspace is BS. Host Delete is DEL. Host Insert is INS. Host Home is HOME. Host F1–F5 are F1–F5. A host text character does not press a key. Other symbols use the chord those physical keys already form. Letters and digits stay down until the host key comes up. Numpad keys reach the numeric block on rows 9 and 10 when the host reports them.

## Cassette

Slot `cassette`. Container MJCS from `docs/shared/cassette-images.md`. Port C bit 4 is motor (`1` = off). Port C bit 5 is the write level the guest drives. Play feeds EAR samples into the tape path the BIOS reads through the PPI; idle EAR is high. The transport is the shared cassette from removable media.

## Cartridge

Slot `cartridge`. Container `.rom` from `docs/shared/disk-and-cartridge.md`. The slot starts empty. Attach binds the image in slot 1 starting at `0x4000`; eject clears the map so those reads return `0xFF`.

### Attach checks

After the shared `.rom` length check (non-empty file):

- Length other than 8192, 16384, or 32768 bytes returns `invalid rom image` and leaves the previous image in place.
- An image whose first two bytes are not `0x41 0x42` (`AB`) returns `invalid rom image` and leaves the previous image in place.

An 8 KiB image fills `0x4000`–`0x6000`. A 16 KiB image fills `0x4000`–`0x8000`. A 32 KiB image fills `0x4000`–`0xC000`. Bytes past the image in that window read `0xFF`.
