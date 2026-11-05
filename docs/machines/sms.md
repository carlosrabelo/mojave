# Sega Master System

Preset `sms`. Clock 3_579_545 Hz (NTSC). A Z80, 8 KiB work RAM, the Master System VDP from the catalog, the SN76489 from the catalog, two controllers, and a cartridge slot. Chip register bits stay in the VDP and SN76489 sources. This page names the CPU map, interrupt wiring, I/O ports, controller bits, and which `.rom` sizes attach accepts. A PAL clock of 3_546_893 Hz is not this preset.

## Memory map

| Range | Size | Contents |
| --- | --- | --- |
| `0x0000`–`0x8000` | up to 32 KiB | Cartridge ROM when a 32 KiB image is attached. |
| `0x0000`–`0xC000` | up to 48 KiB | Cartridge ROM when a 48 KiB image is attached. |
| `0xC000`–`0xE000` | 8 KiB | Work RAM. |
| `0xE000`–`0x10000` | 8 KiB | Mirror of `0xC000`–`0xE000`. |

Unmapped cartridge reads (empty slot, or addresses past the attached image) return `0xFF`. There is no TTY. Screen `main` is 256×192. The program starts from the cartridge. `--load-bin` still writes guest memory and is not how a game is started. There is no load alias for a ROM file; the default load address is unused for carts.

This first version maps a single 32 KiB or 48 KiB image with no paging. Writes that would page a larger cart (the usual mapper control bytes in the top of the RAM mirror) are stored and do not change the ROM mapping until a later change adds paging.

## CPU

The core is the Z80 from the catalog. Reset fetches the cartridge entry at `0x0000`. The maskable INT is level-triggered from the VDP. Pause is a separate NMI.

## Interrupts

The VDP frame interrupt pin and the VDP line interrupt pin are ORed as the Z80 maskable interrupt. Pause on the console raises NMI.

## Video and audio

60 Hz NTSC. The machine owns the VDP so `tick` runs. Register fields live in the VDP sources. Data port `0xBE` and control port `0xBF` use low-byte decode.

The machine owns the SN76489 so `tick` runs. The PSG clock is 3_579_545 Hz. Writes go to ports `0x7E` and `0x7F` (low-byte decode). A PSG read returns `0xFF` from the chip. Host audio playback is out of scope.

## Controllers

Ports `0xDC` and `0xDD`, low-byte decode. Bits are active low (`0` = pressed, `1` = released). Unrelated bits read as `1`.

### Port `0xDC`

| Bit | Control |
| --- | --- |
| 0 | Pad 1 Up |
| 1 | Pad 1 Down |
| 2 | Pad 1 Left |
| 3 | Pad 1 Right |
| 4 | Pad 1 Button 1 |
| 5 | Pad 1 Button 2 |
| 6 | Pad 2 Up |
| 7 | Pad 2 Down |

### Port `0xDD`

| Bit | Control |
| --- | --- |
| 0 | Pad 2 Left |
| 1 | Pad 2 Right |
| 2 | Pad 2 Button 1 |
| 3 | Pad 2 Button 2 |
| 4–7 | Unused on this preset; read as `1`. |

Pause is not a port bit. While the host Pause key is held, the machine raises NMI.

A bridge maps host keys onto those buttons while held. Letters and punctuation do not type into the guest. Controllers are buttons only.

| Pad | Up | Down | Left | Right | Button 1 | Button 2 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | ↑ | ↓ | ← | → | `Z` | `X` |
| 2 | `I` | `K` | `J` | `L` | `N` | `M` |

| Control | Host key |
| --- | --- |
| Pause | Enter |

## Cartridge

Slot `cartridge`. Container `.rom` from `docs/shared/disk-and-cartridge.md`. The slot starts empty. Attach binds the image at `0x0000`; eject clears the map so those reads return `0xFF`.

### Attach checks

After the shared `.rom` length check (non-empty file):

- Length other than 32768 or 49152 bytes returns `invalid rom image` and leaves the previous image in place.

### Paging

Sega mapper control writes and other bank-switch schemes are out of scope. Bytes written to the mapper control region are kept in work RAM (or the mirror) and do not remap the cartridge window in this preset.
