# Diskette and cartridge images

This page names the containers a diskette or cartridge slot may hold. Attach binds the host file's bytes to that slot. It does not write guest RAM. The machine that owns the slot decodes sectors, tracks, mappers, and base addresses. Cassette images are a separate document.

## Slot API

A diskette slot accepts only a diskette container. A cartridge slot accepts only a cartridge container. The slot name is the one from the removable-media document. The kind is fixed by that slot.

`attach(slot, path)` chooses the container from the final path extension, case-insensitive:

- The extension must be one this page lists for that slot's kind. Otherwise attach returns `unsupported media container '{ext}'` and leaves the previous image in place. An empty slot stays empty.
- The file must open and must satisfy the container's size rule below. A short or overlong file returns `invalid {container} image` and leaves the previous image in place.
- A successful attach replaces any image already in the slot. Position and transport state for that slot start empty: no sector is selected, and a cartridge map uses the new bytes only.

`eject(slot)` drops the bound bytes. A diskette controller that was reading that image returns to the empty-slot status the machine document names. A cartridge map becomes unmapped: reads of that range return the bus float the machine already uses for an empty slot.

`slot_state(slot)` reports the bound path when an image is present. The container type is implied by the path's extension.

SDL and Qt call these same session functions. They do not open the file themselves.

## Diskette containers

| Extension | Container | First preset |
| --- | --- | --- |
| `.dsk` | JV1 sector image | `trs80m3` |
| `.d64` | Commodore 1541 disk image | `c64` |

No other diskette extension is accepted.

### JV1 (`.dsk`)

A JV1 image is a raw sector dump with no header. Sectors are 256 bytes. The byte order is track 0 sector 0, then the rest of that track in sector order, then track 1, and so on. Side 0 is the only side in the first version.

Model III accepts a single-sided image of exactly 40 tracks × 18 sectors × 256 bytes (184320 bytes). Sectors are numbered 1–18. The byte at file offset `(track * 18 + (sector - 1)) * 256` is the first byte of that sector. See `docs/machines/trs80m3.md`.

### D64 (`.d64`)

A `.d64` is the container the `c64` disk slot will use. The 1541 track and sector layout, and how much of the serial bus is real, stay in that machine's document. Attach accepts a `.d64` whose length is exactly 174848 bytes (35 tracks) or 196608 bytes (40 tracks). Decoding those bytes is not part of this page.

## Cartridge containers

| Extension | Container | First preset |
| --- | --- | --- |
| `.nes` | iNES ROM | `nes` |
| `.rom` | Raw cartridge ROM | `sms`, `msx1` |

No other cartridge extension is accepted. A machine without a cartridge slot still rejects the slot name before the extension is checked.

### iNES (`.nes`)

An iNES image begins with a 16-byte header whose first four bytes are ASCII `N`, `E`, `S`, `0x1A`. The header names PRG size, CHR size, mirroring, and the mapper. The `nes` machine document names which header fields it reads and which mapper numbers attach accepts. This page only requires that header magic and a payload long enough for the PRG and CHR sizes the header claims.

### Raw ROM (`.rom`)

A `.rom` is the cartridge bytes with no header. The machine document names the legal sizes and the guest address where the image is mapped. Attach accepts any `.rom` whose length is greater than zero; an unsupported size is rejected by that machine's attach check with `invalid rom image`, leaving the previous image in place.
