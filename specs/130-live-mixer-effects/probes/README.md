# Live mixer effect probes

These offline probes compare interleaved stereo float64 PCM at 48 kHz and `ksmps=16`. Each
comparison uses sample bytes with zero tolerance and no time shift. Frames are zero-based.

## Run

From the repository root, with the workspace dependencies installed, set `CSOUND_LIB` to the
shared library from a stock double-precision Csound 7 installation. For example, a macOS
installation may provide `/Library/Frameworks/CsoundLib64.framework/CsoundLib64`. The probes use
Python 3’s standard library. The send fixture also uses the workspace Node.js and pnpm toolchain.

```sh
probes=specs/130-live-mixer-effects/probes
probe_dir=$(mktemp -d)
pnpm --filter @blue/data build:cjs
node "$probes/make-send-project.cjs" "$PWD" "$probe_dir"
CSOUND7RC='' python3 "$probes/send-null.py" "$probe_dir/generated.csd" "$CSOUND_LIB"
CSOUND7RC='' python3 "$probes/cold_probe.py" "$CSOUND_LIB"
```

`CSOUND7RC=''` clears user Csound options for the run. The Node generator writes the ordinary Disk
CSD to `probe_dir`. The Python probes use temporary files for their WAV and generated CSD variants.

## Reordering across a send

The generator calls `BlueData.toDiskCSD()` for two sources, an echo, a send between the echo and
waveshaper, and an independent return and Master delay. The ordinary direct Disk CSD is the static
reference for both the direct calls with an edit selector held steady and the indexed calls with the
initial order held steady. The timed comparison uses a separate flat CSD whose score moves the
waveshaper before the echo and send at frame 384, then restores the initial order at frame 960.
Stock Csound renders that CSD to float64 WAV. The candidate independently changes the order from
the host at those same frames using the same indexed effect objects throughout.

## Cold insertion

The flat edit CSD directly calls effects and schedules the change at frame 384, while the echo is
still ringing. One indexed candidate preinitializes all the objects when playback starts.
The cold candidate starts with a genuinely empty slot and lacks the new UDO definition. The
host adds the definition at frame 352, and the mixer initializes that slot and selects the
new order at frame 384. The occupied-slot variant tries installing the new effect over an
already initialized, idle object to check whether results depend on the Csound build.

## Observed results

Reproduced from Blue revision `cb1604eb1853b83f881ef60908264430bb6ba121` on macOS arm64 with the
October Csound 7.0.0 release `67fc4649e57396bebae029249e789911b6483981` and the December Csound
build `1a2665f95a96996a24049d18a6bc7e8a24914693`. Both reported double samples.

| Comparison | Stereo frames | Result on both builds | PCM SHA-256 |
| --- | ---: | --- | --- |
| Send, static flat and static indexed versus ordinary direct Disk CSD | 3,088 | Exact | `7d20886fe72d06e3c61a9b5cfb516e1ac4632ac494a12bd234913a507490fccd` |
| Send, host-driven reorder versus flat CSD with timed score control | 3,088 | Exact | `4902c80143a96801a32590fa51ad0587bdc2b75cc7bd248f23f85c15879043e4` |
| Insertion, fresh empty slot and preinitialized objects versus flat edit CSD | 1,536 | Exact | `2b13452e103d525931875d612e3a44a6903b25b1b8ddfe8bea4a83a8e9287c4b` |

- The send negatives first differed on the left channel at frame 384 when the script omitted the
  edits, moved the send to the wrong tap, or replaced the ringing echo with a fresh instance.
- The insertion negatives first differed on the left channel at frame 384 when the script omitted
  the edit or replaced the ringing delay. Reusing the occupied, idle slot first differed at
  frame 400 on the October release (PCM SHA-256
  `0c4520c0360e67c6ea187d86be2cb7a21f31cab38064f716b52e892bee8a16b0`) and matched exactly on
  the December build. The init-only variant initializes the occupied registry once. On both
  builds its cold insertion matched all 1,536 frames of the flat reference. The original October
  case remains a negative control for a startup array write that runs again during performance.

The probes exercise one generated send strip and one hand-written cold-insertion chain. Product
qualification still needs the shipping Score and Clips playback path, removal and reclamation,
history and failure handling, and controlled device tests that measure callback deadlines. The
offline cold probe synchronously compiles a UDO with the performance loop under host control.

## Provenance

The send generator and comparison script come from Blue’s original realtime mixer research. The
cold host and three hand-written CSDs come from Blue’s original cold-effect experiment. The probe
files use the repository’s GPL-3.0-or-later default. The generator invokes the repository’s
MIT-licensed Blue model for its own Disk CSD, and the two hosts call the installed stock Csound
library through public APIs. The fixtures incorporate no third-party source, audio, or runtime.
[Repository licensing](../../../LICENSING.md)
