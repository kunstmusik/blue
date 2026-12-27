## Context

FrozenSoundObject holds a WAV path, channel count and private original. An ordinary Sound Layer project need not have a Track clock. Repair discovery includes inactive originals and library items so its path list is unsuitable for drawing.

## Decisions

Project only the active wrapper's path and expected channel count on the keyed timeline, omitted from serialization. Publish distinct paths when rebuilding the timeline. Keep Track channel detection and detailed Track inspection separate. Share at most 32 overview entries across both kinds, with explicit refresh promoting a selected recording. Existing audio-only worker options, cancellation tokens and owner checks guard publication. Revoke old observations on grant changes, repair, replacement and close. Never grant access for a waveform or open the private object.

Draw each channel in the bar's measured bounds using elapsed project seconds relative to the placement, as in the Frozen media seek calculation. Use local beats in an opened PolyObject. Stop at the earlier of WAV end and wrapper end without repetition or rescaling. This is a local recording preview, not a simulation of ancestor transforms. Existing Track synchronization, looping and offsets stay separate. Reuse the bounded column renderer. Preserve missing, inaccessible and unsupported states as usable bars. Refresh explicitly for external byte changes. No filesystem watcher, history entry, new pointer target or edit. Rollback removes the projection, observation registration and overlay without migration.

## Electron UI reference

At 4b233e671 inspect packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/FrozenSoundObjectBar.tsx and its WaveformBody.tsx. Electron uses a pale wrapper, one-pixel beveled edges, a 16-unit selected header, peaks and foreground label. Retain Blue's authored wrapper color and Score selection contrast from Phase 202b, existing Subheadline label, scaled header and thin borders. Use the same Refresh Waveform wording and Body 13/16 menu treatment as Track clips, without a new icon or focus stop. Preserve disabled and selection rules. Leave empty audio tails clear rather than estimating private-original duration from metadata.

Baseline captures at 4b233e671. On macOS, dark Electron at 2× showed the same five-second stereo study as a Frozen lead on beat 1 lasting six beats. At 1200×768 and 100%, the light wrapper was 600×87 CSS units, with a 598×84 body inset one from the left and two from the top. The selected bar was white with a dark 16-unit name strip. At 900×650 and 120% the viewport showed the beginning of the same bar. Electron shades the portion beyond the original four-beat object. Compare rest and selection in GPUI without inferring the recording length from that object.

## Constitution and license review

Original GPL-3.0-or-later work in existing Rust and GPUI scopes. Electron is a behavior reference only. No copied code or assets, new build, packaging or runtime dependencies, Node integration, platform service, license or notice changes. Keep native paths within the existing audio grant on macOS, Linux and Windows. Report untested platforms separately. The typed history, private original, host and wire contracts remain unchanged.
