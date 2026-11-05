# NES

Preset `nes`. Clock 1_789_773 Hz (NTSC). A 6502 with decimal mode forced off, 2 KiB work RAM, the PPU from the catalog, the APU from the catalog, two controllers, and a cartridge slot. Chip register bits stay in the PPU and APU documents. This page names the CPU map, interrupt wiring, controller ports, the iNES fields this preset reads, and which mappers attach accepts.

## Memory map

| Range | Size | Contents |
| --- | --- | --- |
| `$0000`–`$07FF` | 2 KiB | Work RAM. |
| `$0800`–`$1FFF` | | Mirror of `$0000`–`$07FF`. |
| `$2000`–`$2007` | 8 | PPU registers. |
| `$2008`–`$3FFF` | | Mirror of `$2000`–`$2007`, every 8 bytes. |
| `$4000`–`$4013` | | APU channel registers. |
| `$4014` | 1 | OAM DMA (PPU). |
| `$4015` | 1 | APU status / channel enables. |
| `$4016` | 1 | Controller 1 (read bit 0) and both-pad strobe (write bit 0). |
| `$4017` | 1 | Controller 2 (read bit 0). A write goes to the APU frame counter. |
| `$4020`–`$5FFF` | | Unused on this preset; reads return `0xFF`. |
| `$6000`–`$7FFF` | | Unused on this preset (no cartridge WRAM); reads return `0xFF`. |
| `$8000`–`$FFFF` | 32 KiB | Cartridge PRG. Mapper 0 places 16 KiB PRG at `$8000` and mirrors it at `$C000`, or places 32 KiB PRG across `$8000`–`$FFFF`. |

The PPU's pattern and nametable fetches are the cartridge CHR and the 2 KiB CIRAM. Nametable mirroring follows the cartridge header. There is no TTY. Screen `main` is 256×240. The program arrives by attaching a cartridge. `--load-bin` still writes guest memory and is not how a game is started. There is no load alias for a ROM file; the default load address is unused for carts.

## CPU

The core is the 6502 from the catalog with decimal mode forced off: flag `D` stays clear, and `SED` does not set it. Unofficial NMOS opcodes stay present. Reset, NMI, and IRQ vectors are the usual `$FFFC` / `$FFFA` / `$FFFE` words in PRG.

## Interrupts

The PPU NMI pin is the 6502 NMI. The APU frame IRQ is the 6502 IRQ.

## Video and audio

60 Hz NTSC. Each CPU cycle advances the PPU by three dots. Register fields live in the PPU document. The APU steps once per two CPU cycles. Register fields live in the APU document. Host audio playback is out of scope.

## Controllers

A write to `$4016` with bit 0 set latches both pads. Bit 0 clear starts the shift. A read of `$4016` bit 0 is pad 1. A read of `$4017` bit 0 is pad 2. Other bits of those reads return 0. The shift order is A, B, Select, Start, Up, Down, Left, Right. After eight reads, further reads return 1.

A bridge maps host keys onto those buttons while held. Letters and punctuation do not type into the guest. Controllers are buttons only.

| Pad | A | B | Select | Start | Up | Down | Left | Right |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `Z` | `X` | Right Shift | Enter | ↑ | ↓ | ← | → |
| 2 | `N` | `M` | `,` | `.` | `I` | `K` | `J` | `L` |

## Cartridge

Slot `cartridge`. Container `.nes` (iNES) from `docs/shared/disk-and-cartridge.md`. The slot starts empty. Attach binds the image; eject clears the PRG and CHR maps so those reads float the way an empty bus already does.

### iNES header

This preset reads a 16-byte header and the PRG and CHR payloads that follow. It does not read NES 2.0 extended size fields beyond the two size bytes below.

| Offset | Field |
| --- | --- |
| 0–3 | Magic: ASCII `N`, `E`, `S`, then `0x1A`. |
| 4 | PRG ROM size in 16 KiB units. Mapper 0 accepts `1` (16 KiB, mirrored) or `2` (32 KiB). |
| 5 | CHR ROM size in 8 KiB units. Mapper 0 accepts `0` (8 KiB CHR RAM, zero-filled at attach) or `1` (8 KiB CHR ROM from the file). |
| 6 | Flags. Bit 0 is nametable mirroring (`0` horizontal, `1` vertical) when bit 3 is clear. Bit 1 (battery) is ignored. Bit 2 (512-byte trainer) must be clear. Bit 3 (four-screen) must be clear. Bits 4–7 are the low nibble of the mapper number. |
| 7 | Flags. Bits 4–7 are the high nibble of the mapper number. Bits 0–3 are ignored except that a NES 2.0 identifier does not change the sizes this preset uses. |
| 8–15 | Ignored. |

Mapper number is `(byte7 & 0xF0) | (byte6 >> 4)`. This preset implements mapper 0 (NROM) only.

### Attach checks

After the shared iNES length check:

- A mapper other than 0 returns `unsupported mapper` and leaves the previous image in place.
- PRG size other than 1 or 2, CHR size other than 0 or 1, a set trainer bit, or a set four-screen bit returns `invalid nes image` and leaves the previous image in place.

### Other mappers

These mapper numbers are named here so attach can reject them with `unsupported mapper` until a later change implements them: 1 (MMC1), 2 (UNROM), 3 (CNROM), 4 (MMC3), 7 (AOROM). Any other non-zero mapper is rejected the same way.
