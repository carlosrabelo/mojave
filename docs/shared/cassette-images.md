# Cassette images

A cassette image is a sequence of EAR samples. Play feeds those samples into the machine's EAR input. Record appends samples of the MIC output into a new image. The slot that holds the image is the cassette slot from the removable-media document.

While no cassette image is attached, EAR stays at the idle level that machine's document names. Idle EAR is high (`1`) on every preset that has a cassette today.

## Byte layout

The file is little-endian. Version `1` is the only version this project reads or writes.

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | Magic. The ASCII bytes `M`, `J`, `C`, `S`. |
| 4 | 1 | Version. Must be `1`. |
| 5 | 3 | Reserved. Must be `0`. |
| 8 | 4 | `sample_count`, unsigned. Number of EAR samples in the payload. |
| 12 | 4 | `sample_rate_hz`, unsigned. Must be greater than `0`. |
| 16 | `ceil(sample_count / 8)` | Payload. |

Each sample is one EAR level: `0` is low, `1` is high. Sample `0` is bit 7 of the first payload byte. Sample `1` is bit 6 of that byte. Sample `7` is bit 0. Sample `8` is bit 7 of the next byte. When `sample_count` is not a multiple of 8, the unused low bits of the last payload byte are `0` and are not samples.

A file whose magic or version is wrong, whose reserved bytes are not zero, whose `sample_rate_hz` is `0`, or whose payload is shorter than `ceil(sample_count / 8)` bytes is rejected on attach. The slot keeps the image it already had.

## Rate

One sample lasts `guest_cpu_clock_hz / sample_rate_hz` guest CPU cycles, truncated toward zero. When that quotient is `0`, the sample lasts `1` guest cycle.

The transport counts those cycles from `Machine::step` through the same `tick` path every other device already sees. Host wall time does not move the tape.

## Position and level

Position is the index of the next sample to present. It is an integer in `0 ..= sample_count`.

- Attach of a valid image sets position to `0`, stores the samples, and leaves the transport paused. EAR becomes the idle level until play presents a sample.
- When play presents sample `i`, EAR becomes that sample's level and position becomes `i + 1`.
- When position equals `sample_count`, play does not advance. EAR keeps the last level play presented. An image with `sample_count` of `0` never presents a sample; EAR stays idle while playing.
- Eject clears the image and returns EAR to idle.

## Controls

The host, through the session, drives four controls. They do not open the file themselves; attach already bound the bytes.

### Play

The transport is playing. While playing, each completed sample period presents the sample at the current position when position is still less than `sample_count`. Play on an empty cassette slot is an error. Play while already playing leaves the transport playing. Play while recording is an error and leaves the recording image unchanged.

### Pause

The transport stops advancing. EAR holds the level it already has. Pause on an empty cassette slot is an error. Pause while already paused leaves the transport paused. Pause while recording ends the recording the same way a stop-record would: the recorded samples stay attached, position is the recorded `sample_count`, the transport is paused, and EAR returns to idle.

### Rewind

Position becomes `0`. The play-or-pause state does not change. EAR does not change until the next sample is presented. Rewind on an empty cassette slot is an error. Rewind while recording is an error and leaves the recording image unchanged.

### Record

Record replaces the slot's image with a new empty image whose `sample_rate_hz` is the rate the caller passes, which must be greater than `0`. Position starts at `0`. The transport is recording.

While recording, each completed sample period appends one sample equal to the current MIC bit and advances position by one. EAR stays idle for the whole recording. The header's `sample_count` is the number of samples appended so far.

Record on a machine with no cassette slot is an error. Record while already recording leaves the transport recording. A second Record call does not discard the samples already taken.

Stopping a recording is Pause (see above). After that pause, the slot holds a complete version-1 image with the recorded payload, and a later Play can present those samples.
