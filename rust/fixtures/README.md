# Rust project fixtures

[properties-audit.blue](properties-audit.blue) adapts the Blue GPL-3.0-or-later
[Sine example](sine.blue) identified below. It adds original project notes and
multiline settings for the GPUI and Electron renderer captures. No playback is needed.

[clips-repeat-audit.blue](clips-repeat-audit.blue) is an original Blue
GPL-3.0-or-later visual fixture based on Blue’s own GenericScore loop tests.
The GPUI and historical Electron panels share one Track and one repeating
Clip. Both audits use simulated playback status and require no audio device.

[mixer-stereo-gain.blue](mixer-stereo-gain.blue) adapts the GPL-3.0-or-later
[Mixer insert study](mixer-insert-study.blue) below. Its single Master Post
gain has two independent knobs with the parameters serialized right first.

[live-private-gain.blue](live-private-gain.blue) adapts Blue’s GPL-3.0-or-later
[automation gain study](automation-gain.blue) with one Master Post UDO. The held
stereo tone exposes changes of level and phase through edits and replay.
The empty Room Subchannel also qualifies the same fixture for routed playback.

[live-private-filter.blue](live-private-filter.blue) adapts the GPL-3.0-or-later
[private gain study](live-private-gain.blue) above. A local Classic opcode
low-pass filters the left channel at 800 Hz and leaves the right channel dry.
The effect also supplies the isolated transfer in the running Mixer checks.

[live-delay.blue](live-delay.blue) is a Blue-authored GPL-3.0-or-later
stereo study using the XML conventions of [automation-gain.blue](automation-gain.blue).
Two independent cross-feedback delays surround an unequal gain. A pulse at each
block and a continuous ramp expose order and timing changes. SHA-256
`b027bab4b2001fac677e506109d2d68cf812d6401b7e72281dc2607a2498c8b2`.

[resource-piano-roll.blue](resource-piano-roll.blue) is a synthetic Blue
GPL-3.0-or-later project with two same-name PianoRoll definitions, a text
peer, two linked Instances of the second roll and an independent copy. Its
tone instrument uses the same self-contained setup as the Blue Live study.

[blue-live-pattern.blue](blue-live-pattern.blue) combines the Live Space setup
below with Pulse from [exchange-study.blue](exchange-study.blue). Its two
same-name PatternObjects have different IDs and enablement.

[blue-live-piano-roll.blue](blue-live-piano-roll.blue) adapts Blue’s
GPL-3.0-or-later Clips source study and live-two-tap mixer for two independent
same-name Blue Live PianoRoll cells, one disabled, with a saved set, a text
peer and an empty destination. It requires no external assets.

[clip-source-piano-roll.blue](clip-source-piano-roll.blue) adapts Blue’s
GPL-3.0-or-later Pattern source study for two independent same-name Clips
PianoRolls with different starts, a text peer, a Stop cell and an empty scene.
It uses the same self-contained instrument and requires no external assets.

[pattern-source-piano-roll.blue](pattern-source-piano-roll.blue) is an original
GPL-3.0-or-later model fixture for direct PianoRoll sources, repeated triggers,
crossed row identities and the placement-only editor boundary.

[score-layer-context.blue](score-layer-context.blue) combines the sine study
and the mixer Track fixture listed below under Blue’s existing terms. It
uses two same-name nested PolyObjects, an empty group, linked Tracks without
media, and a Pattern source for desktop history and menu comparisons.

[project-udos.blue](project-udos.blue) is an original GPL-3.0-or-later study.
It overloads AdjustLevel with classic and modern definitions. Use the same
input for Electron, portable history and GPUI editing checks.

[instrument-udos.blue](instrument-udos.blue) is an original GPL-3.0-or-later study.
A project definition and two independent instrument definitions share ToneGain.
Generic and BlueSynthBuilder callers play separate 440 Hz tones at 0 and 0.4
seconds, each lasting 0.2 seconds. The expected peak amplitudes are 0.1 and
0.15. The BSB caller uses one explicit gain parameter. The fixture requires
no audio files or scripts. SHA-256 `325c043271b14ef7b886b720ef0da0cfb17c0eb4ffa108c5ae002f83b605e07b`.

[scheduled-piano-roll.blue](scheduled-piano-roll.blue) is an original GPL-3.0-or-later
shared Score study. The 48 kHz stereo fixture keeps a C4 sounding as E4 moves
from beat 9 to beat 11. G4 and D4 share a later attack.

The scheduled transport tests also read the native engine’s
[shared playback wire cases](../../native/blue-engine/tests/fixtures/shared-playback-wire.tsv)
under the [engine MIT license](../../native/blue-engine/LICENSE.txt).
The isolated Rust source export includes both files.

`automation-gain.blue` is an original GPL-3.0-or-later test derived here from
the insert study. The six-beat sine has half amplitude on the right. Its Master
gain retains a disabled −6 to −18 dB ramp. Assign `study-gain` to enable it.

[mixer-track-audio-interleaved.blue](mixer-track-audio-interleaved.blue) derives
from `mixer-track-audio.blue` under the same license. Its first Track interleaves
two mono clips and two GenericScores. The first clip uses authored seconds with
a 120 BPM tempo. The clips reference the same generated media as the base study.

[structured-bsb-two-copy-rust.blue](structured-bsb-two-copy-rust.blue) is an
original GPL-3.0-or-later Rust-canonical two-copy `BlueSynthBuilder` study
derived from `mixer-insert-study.blue` by pasting two independent copies of
`Nested Synth`, recalling nested preset `High` on Copy 1, and editing Copy 1's
`VoiceTone` body to multiply frequency by `2`. Two score events target
the copied instruments. The portable
`library_instruments_effects` test asserts byte-for-byte equality with
`blue-data`'s canonical serializer, and `rust/parity/library-interop.mjs` loads
and re-saves it through live Electron `@blue/data`. SHA-256
`841c267a210ed67eb5b7c655ea9a4e9cd73ef5bb59fb47d57598403110ec0a7f`.

The portable tests, desktop tests and live differential checks use these shared
projects. They contain Blue-authored test data under
[GPL-3.0-or-later](../../LICENSE). This directory records the paths relative to the
repository root and the SHA-256 of each exact input. The source links point to the
revision before relocation.

| Fixture | Source at `f4017b047` | SHA-256 |
| --- | --- | --- |
| [`rust/fixtures/bsb-controls.blue`](bsb-controls.blue) | [`rust/crates/blue-data/tests/bsb-controls.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/rust/crates/blue-data/tests/bsb-controls.blue) | `84f81f7c86670dc49a44e207b77a9fc2816d09dce939d92dd07c51de4aef2128` |
| [`rust/fixtures/mixer-insert-study.blue`](mixer-insert-study.blue) | [`rust/crates/blue-data/tests/mixer-insert-study.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/rust/crates/blue-data/tests/mixer-insert-study.blue) | `c5acfb7d75293382fa2edf55c2cd80711726974d5232fa6eab72debf5c65a6d6` |
| [`rust/fixtures/mixer-track-audio.blue`](mixer-track-audio.blue) | [`rust/crates/blue-data/tests/mixer-track-audio.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/rust/crates/blue-data/tests/mixer-track-audio.blue) | `05d13dda41d2c905f3da1a0745f8cac9d1e832a8b0b743ff98d0312b2b292666` |
| [`rust/fixtures/scripted.blue`](scripted.blue) | [`rust/parity/scripted.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/rust/parity/scripted.blue) | `141095a8669a5f5048d983d982d1d17e960da893c4671a51cd2465276affb361` |
| [`rust/fixtures/sine.blue`](sine.blue) | [`skills/blue-projects/assets/example.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/skills/blue-projects/assets/example.blue) | `5aa4cb1bda9456faf10ad2fed085ed245d028b15e424cad378dad98fafe32f3f` |
| [`rust/fixtures/targets.blue`](targets.blue) | [`rust/crates/blue-data/tests/targets.blue`](https://github.com/kunstmusik/blue/blob/f4017b047c1ab8e19723fdc7f73c2245a976990f/rust/crates/blue-data/tests/targets.blue) | `cc16522ae1b815da7b011d8eaa718165cb0a8aab333a4f6dcc5b7b28b41f3596` |

The [skill example](../../skills/blue-projects/assets/example.blue) keeps its own
copy and [license](../../skills/blue-projects/LICENSE). Its bytes are identical
to `sine.blue`. The two audio clips in `mixer-track-audio.blue` refer to
`mono.wav` and `stereo.wav`. The audio tests generate those relative files in a
temporary project directory or resolve them through the test host. The BSB
control study's `tone.wav` is an authored selector value used by the control
tests. Both fixture types retain their original path text.

The licensed [example corpus](../../examples) and the Electron copies remain in
their original locations. The full differential checks still use both trees.

[exchange-study.blue](exchange-study.blue) combines the Blue-authored
bsb-controls, scheduled-piano-roll and scheduled-track-excerpt studies
under GPL-3.0-or-later. Its original Pattern, meter map and gain line
exercise desktop exchange. The desktop test generates source.wav in a
disposable project folder. The input contains no scripts.

[mixer-volume-9a56ed36af.xml](mixer-volume-9a56ed36af.xml) is synthetic
output of the Blue TypeScript Mixer writer at 9a56ed36af. It uses Channel
1 at −6 dB with volume 0.5 and Master at 0 dB with volume 0.75. The
two level IDs are source-1 and master. The input contains no scripts.
The digest covers the writer’s XML string, including the final newline.
It excludes the extra line break added by the console.

[mixer-precision-0ecaf5ad3.xml](mixer-precision-0ecaf5ad3.xml) is the
unmodified XML string from the Blue Mixer writer at 0ecaf5ad3. This
synthetic study uses one source at −6 dB and a post-fader Send to Master
at 0.25. Their disabled linear lanes have two points at times 0 and 2,
ending at −3 and 0.75 respectively. No user project was executed.

[scheduled-stretch-boundaries.blue](scheduled-stretch-boundaries.blue) derives
from the repository's [scheduled-track-excerpt.blue](scheduled-track-excerpt.blue).
The opt-in comparison generates the synthetic stereo source in an isolated
directory, with different pitches on either side of the selected region.
