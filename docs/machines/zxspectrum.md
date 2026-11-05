# Sinclair ZX Spectrum

Preset `zxspectrum`. Clock 3_500_000 Hz. A 16 KiB ROM, 48 KiB RAM, a bitmap-plus-attribute display with a border, the shared Sinclair keyboard matrix, and a cassette on port `0xFE`. Keyboard and cassette latch may share the `sinclair` family where the API matches `zx80` and `zx81`. The ULA, the display file, and this port decode stay under `zxspectrum`. This page matches that map. The preset does not import another Sinclair preset's video types.

## Memory map

| Range | Size | Contents |
| --- | --- | --- |
| `0x0000`–`0x4000` | 16 KiB | ROM, read-only. |
| `0x4000`–`0x5800` | 6 KiB | Display file bitmap. |
| `0x5800`–`0x5B00` | 768 bytes | Attribute grid, 32×24. |
| `0x5B00`–`0x10000` | rest of RAM | System variables and program RAM through `0xFFFF`. |

Load alias `rom` is the 16 KiB at `0x0000`. Alias `ram` is `0x4000` for 48 KiB (`0x4000`–`0x10000`). The default load address is `rom`. There is no TTY. The preset requests screen `main` at 352×296.

Unmapped reads outside those ranges return `0xFF`. Memory contention does not delay the Z80. The floating bus is not modelled.

## Display file

The picture is a fixed VRAM window owned by the ULA.

- Bitmap at `0x4000`. One bit per paper pixel. Layout is the Spectrum thirds: three blocks of 64 lines, each third stored as 8 pixel-rows of 32-byte scanlines interleaved by character row. Byte address for paper pixel `(x, y)` is `0x4000 + ((y & 0xC0) << 5) + ((y & 0x07) << 8) + ((y & 0x38) << 2) + (x >> 3)`. Bit `7 - (x & 7)` is that pixel: `1` draws ink, `0` draws paper.
- Attributes at `0x5800`. Cell `(column, row)` is the byte at `0x5800 + row * 32 + column`, with `column` and `row` in `0..31` and `0..23`. That cell colours the 8×8 paper block whose top-left paper pixel is `(column * 8, row * 8)`.

### Attribute byte

| Bits | Field |
| --- | --- |
| 0–2 | Ink colour index 0–7. |
| 3–5 | Paper colour index 0–7. |
| 6 | Bright. When set, both ink and paper use the bright palette. |
| 7 | Flash. When set, ink and paper swap every 16 frames. |

Colour indices: `0` black, `1` blue, `2` red, `3` magenta, `4` green, `5` cyan, `6` yellow, `7` white. Bright raises the channel levels; black stays black.

## Video

50 Hz. Cycles per frame are `3_500_000 / 50` = 70_000. On each frame boundary the ULA paints screen `main` and pulses the Z80 maskable INT once so the ROM can leave the copyright screen.

Paper is 256×192. The border is 48 pixels left, 48 right, 48 top, and 56 bottom. The framebuffer is therefore 352×296. Paper sits at pixel origin `(48, 48)` inside that frame. The border colour is bits 0–2 of the last write to port `0xFE` (same palette index as attributes, without bright).

A ROM-less test writes a bitmap byte and an attribute and sees one solid 8×8 cell of ink on paper inside the paper region.

## Keyboard

Port read with low byte `0xFE`. The row is the address line among A8–A15 that is low. Data bits 0–4 are active low (0 = pressed). Bit 6 is EAR (see Cassette). Bits 5 and 7 read as 1 when unused by this page.

| Line low | D0 | D1 | D2 | D3 | D4 |
| --- | --- | --- | --- | --- | --- |
| A8 | CAPS SHIFT | Z | X | C | V |
| A9 | A | S | D | F | G |
| A10 | Q | W | E | R | T |
| A11 | 1 | 2 | 3 | 4 | 5 |
| A12 | 0 | 9 | 8 | 7 | 6 |
| A13 | P | O | I | U | Y |
| A14 | ENTER | L | K | J | H |
| A15 | SPACE | SYMBOL SHIFT | M | N | B |

No key down returns `1` on the five low bits. The matrix is the `sinclair` family matrix. A Spectrum bridge maps the PC layout onto CAPS SHIFT / SYMBOL SHIFT legends: letters, digits, Space, and Enter are one-to-one. Left Shift is CAPS SHIFT. Right Shift and Control are SYMBOL SHIFT. Host punctuation holds the matching SYMBOL SHIFT chord (`.` is SYMBOL SHIFT and M, `,` is N, `"` is P, `'` is 7, `;` is O, `:` is Z, `-` is J, `=` is L, `+` is K, `/` is V, `?` is C, `*` is B, `@` is 2). Host Shift plus a digit is SYMBOL SHIFT and that digit (`!` `@` `#` `$` `%` `&` `'` `(` `)` `_`), not a CAPS chord. CAPS+digit edit keys stay on the dedicated host keys: Backspace is CAPS SHIFT and 0 (DELETE), Left/Down/Up/Right are CAPS SHIFT and 5/6/7/8, and Clear is CAPS SHIFT and 1 (EDIT). A host text character does not press a key. Letters and digits stay down until the host key comes up.

## Port `0xFE`

Low-byte decode. Write bits 0–2 select the border colour. Bit 3 is MIC out. Bit 4 is the EAR/speaker level the guest drives. Read returns the keyboard row in bits 0–4 and EAR in bit 6.

## Cassette

Slot `cassette`. Container MJCS from `docs/shared/cassette-images.md`. EAR (input) idle is high. MIC (output) stores the bit the guest writes on port `0xFE`. Play feeds EAR through bit 6 of a port `0xFE` read. `.tap` and `.tzx` are not accepted on this preset.
