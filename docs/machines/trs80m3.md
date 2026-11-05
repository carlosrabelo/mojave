# TRS-80 Model III

Preset `trs80m3`. Clock 2_027_520 Hz. A 14 KiB ROM, 48 KiB RAM, lowercase video, Model III keyboard, 30 Hz interrupt, and idle disk and serial blocks. Its devices are its own. They do not import the Model I family.

## Memory map

| Range | Size | Contents |
| --- | --- | --- |
| `0x0000`–`0x37E0` | | ROM. |
| `0x37E0`–`0x37F0` | 16 | I/O latch window over the ROM image. |
| `0x37F0`–`0x3800` | 16 | ROM tail. |
| `0x3800`–`0x3C00` | 1 KiB | Keyboard. |
| `0x3C00`–`0x4000` | 1 KiB | Video RAM, 64×16. |
| `0x4000`–`0x10000` | 48 KiB | RAM. |

The ROM image is 14 KiB (`0x0000`–`0x3800`) with the latch window punched in. A read of an unused latch offset returns the ROM byte at that address. Load alias `rom` is `0x0000` for `0x3800` bytes, and the loader writes the image under the window so those ROM bytes still exist. Alias `ram` is `0x4000` through the end of memory. The default load address is `rom`.

## Latches

| Address | Read | Write |
| --- | --- | --- |
| `0x37E0` | ROM byte | cassette / drive-select latch, stored |
| `0x37E1` | ROM byte | disk drive 0 select, stored |
| `0x37E4` | ROM byte | cassette drive select, stored |
| `0x37E8` | `0x3F` when ready; bit 7 set means busy (`0xBF`) | printer data, stored, not printed |
| `0x37E9` | last printer byte | same store as `0x37E8` |
| `0x37EC` | FDC status | FDC command |
| `0x37ED` | FDC track | FDC track |
| `0x37EE` | FDC sector | FDC sector |
| `0x37EF` | FDC data | FDC data |

Any other offset in `0x37E0`–`0x37F0` reads the ROM byte and ignores writes. Cassette and drive-select latches store a write but a read still returns the ROM byte: the 14 KiB image executes `LD (4177),HL` and `JP 022E` through `0x37E0`–`0x37E4`, and `CALL 021B` at `0x37EB`. The printer at `0x37E8`–`0x37E9` is a live read overlay. The FDC overlays `0x37EC`–`0x37EF` the same way, and mirrors on ports `0xF0`–`0xF3`.

## Diskette

Slot `diskette`. Container `.dsk` (JV1). Single-sided. Forty tracks (0–39). Eighteen sectors per track, numbered 1–18 in the sector register. Each sector is 256 bytes. File offset is `(track * 18 + (sector - 1)) * 256`. Image length is exactly 184320 bytes.

Command `0x80` (read sector) loads that sector into the data register. Each read of `0x37EF` (or port `0xF3`) returns the next byte. Command `0xA0` (write sector) takes 256 data writes and stores them back into the image. Command `0x00` (restore) sets the track register to 0. A track or sector the image cannot satisfy sets not-found in the status register and does not change guest RAM except through later data reads. With no image attached, status bit 7 (not ready) is set.

## Ports

The block `0xE0`–`0x100` is attached with low-byte decode.

- `0xE0`–`0xE3`: read returns the interrupt status, active low (0 means the source is asserted). Write sets the mask. Bit 2 of the mask enables the 30 Hz real-time interrupt. A read of port `0xEC` clears the pending RTC bit. Reading `0xE0` does not.
- `0xE4`–`0xE7`: read returns NMI status, active low (0 means the source is asserted). Write bit 6 enables disk DRQ as NMI, bit 7 enables disk INTRQ as NMI. Disk index raises one NMI when the controller's index pulse is asserted and bit 7 was enabled.
- `0xEC`: write bit 2 selects 32-column mode when set and 64-column mode when clear. Write bit 3 selects the alternate character set when set. A read returns `0xFF` and clears the pending RTC interrupt. The other bits are stored and have no effect until a later spec names them.
- `0xE8`–`0xEB`: RS-232 stub. `0xE8` read is modem status `0xFF` after reset; write is a master-reset that restores that idle value. `0xE9` stores a baud byte. `0xEA` stores control and reads it back. `0xEB` write stores TX; read returns the last RX byte, 0 after reset. No bits move on the wire.
- `0xF0`–`0xF3`: FDC status/command, track, sector, and data (same registers as `0x37EC`–`0x37EF`).
- `0xF4`: unused. Reads return `0xFF`. Writes are ignored.

## Video

64 columns by 16 rows. The framebuffer is 512×192. Each cell is 8×12 pixels. Glyphs include lowercase: codes 0–127 select the Model III generator, which has distinct lower-case shapes. Codes 128–191 are 2×3 block graphics.

In 64-column mode the 2×3 blocks form a 128×48 grid. Port `0xEC` bit 2, when set, draws 32 double-width cells in the same 512×192 frame and the block grid becomes 64×48. This is not the Model I port `0xFF` bit.

## Keyboard

A read of `0x3800 | (1 << row)` returns a byte with a bit set where that key is down. Addresses `0x3900`–`0x3BFF` mirror that map: the low 8 bits select the same rows.

| Address | Bits 0–7 |
| --- | --- |
| `0x3801` | `@` A B C D E F G |
| `0x3802` | H I J K L M N O |
| `0x3804` | P Q R S T U V W |
| `0x3808` | X Y Z, then five unused bits that read as 0 |
| `0x3810` | 0 1 2 3 4 5 6 7 |
| `0x3820` | 8 9 `:` `;` `,` `-` `.` `/` |
| `0x3840` | ENTER CLEAR BREAK Up Down Left Right SPACE |
| `0x3880` | left SHIFT, right SHIFT, CONTROL, CAPS LOCK, F1, F2, F3, unused (reads 0) |

CAPS LOCK is a momentary key bit, not a software toggle. Either shift key is a modifier. CONTROL is a modifier chord. CAPS LOCK is reported while the key is down. Escape and Pause set BREAK. Host Ctrl+C holds that same key until `C` comes up. A tap that ends before the guest scans the row still reads as down on all-rows probes until the following read of that single row. A host text character does not press a key. A symbol is the chord those physical keys already form, the same positions as Model I. `"` is SHIFT and `2`.

## Clock and interrupt

The machine clock is 2_027_520 Hz. While interrupt-mask bit 2 is set, the RTC device raises a maskable Z80 `INT` every `2_027_520 / 30` cycles. While the bit is clear, the line stays inactive. The interrupt is level-triggered. It stays pending until the guest reads port `0xEC`. Writing the mask with bit 2 clear also drops the line.
