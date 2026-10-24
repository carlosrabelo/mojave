# TRS-80 Model I

Level I preset `trs80m1l1` and Level II preset `trs80m1l2`. Clock 1_774_080 Hz. Video, the keyboard matrix, printer status, and port `0xFF` are the Model I devices both presets share. This page repeats those maps. Level II includes 32 KiB of expansion RAM at `0x8000`.

## Level I memory map

| Range | Size | Contents |
| --- | --- | --- |
| `0x0000`–`0x1000` | 4 KiB | ROM. Guest writes do not stick. |
| `0x1000`–`0x37E8` | — | Unmapped. Reads float at `0xFF`. |
| `0x37E8` | 1 | Printer status. |
| `0x3800`–`0x3C00` | 1 KiB | Keyboard matrix. |
| `0x3C00`–`0x4000` | 1 KiB | Video RAM, 64×16. |
| `0x4000`–`0x5000` | 4 KiB | RAM. |

Load alias `rom` is `0x0000`–`0x1000`. Alias `ram` is `0x4000`–`0x5000`. The default load address is `rom`.

## Level II memory map

| Range | Size | Contents |
| --- | --- | --- |
| `0x0000`–`0x3000` | 12 KiB | ROM. Guest writes do not stick. |
| `0x3000`–`0x37E8` | — | Unmapped. Reads float at `0xFF`. |
| `0x37E8` | 1 | Printer status, same rule as Level I. |
| `0x3800`–`0x3C00` | 1 KiB | Keyboard, same matrix as Level I. |
| `0x3C00`–`0x4000` | 1 KiB | Video RAM, same 64×16 controller. |
| `0x4000`–`0x8000` | 16 KiB | Base RAM. |
| `0x8000`–`0x10000` | 32 KiB | Expansion RAM. |

Load alias `rom` is `0x0000`–`0x3000`. Alias `ram` is `0x4000`–`0x8000`. The default load address is `rom`.

Ports `0xE8`–`0xF0` (exclusive end) decode on the low byte. Reads return `0xFF`. Writes are stored and have no other effect.

## Video

64 columns by 16 rows. The framebuffer is 384×192. Each cell is 6×12 pixels. The preset requests screen `main` at that size. Each frame the video device redraws VRAM into that framebuffer.

Character codes 0–127 are uppercase glyphs from the Model I generator. Codes 128–191 are 2×3 block graphics. Codes above 191 display as a blank cell. The generator is data in the tree, not a file loaded at runtime.

## Printer status

A read of `0x37E8` returns `0x3F` when the printer is ready. Bit 7 is the busy flag: set it and the read becomes `0xBF`. Reset leaves the printer ready. A write stores the data byte and does not change the status while nothing is attached to consume it.

## Port `0xFF`

One port, low-byte decode off.

- Write bits 0–1: cassette output level, held for a later media spec. The bits are stored. Tape does not move.
- Write bit 2: cassette motor, stored only.
- Write bit 3: 0 keeps 64 columns; 1 selects 32-column mode.
- Read bit 7: cassette input. With no tape attached it reads as 1.
- Read bit 6: the inverse of write bit 3, so it reads as 1 while the screen is 64 columns.
- Other read bits are 0. After reset the idle read is `0xC0`.

32-column mode draws 32 cells of 12×12 pixels in the same 384×192 frame, using the even VRAM columns. Each source pixel is drawn twice across. The odd columns are not drawn.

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
| `0x3880` | SHIFT, then seven unused bits that read as 0 |

There is no CONTROL key and no CAPS LOCK. The device stores which bits are down. A host key stays down until that host key comes up. The grave key sets `@`. Escape and Pause set `BREAK`. Host Ctrl+C holds `BREAK` until `C` comes up. Backspace sets Left. Delete, Home, and Clear set `CLEAR`. A tap that ends before the guest scans the row still reads as down on all-rows probes until the following read of that single row. While the guest waits for the accepted key to be released, a newer tap stays stored and does not hold that wait open. A typed character is a separate chord. SDL and Qt do not enqueue that chord from a text event. `@` is the `@` key alone. `"` is SHIFT and `2`. A lowercase letter is that letter's key with SHIFT up. A read that selects more than one row does not finish the chord. The single-row read that covers the last row of the chord still returns those bits. The next read does not. A second character waits until that scan is finished.
