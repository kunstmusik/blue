## Decisions

Reuse the filtered project suite and its prerequisites. Before creating output, verify the exchange on native Rust and Node WASM against live TypeScript, including the returned XML, reverse edits and repeated realtime and disk generation. Separately pin all three disk scores per example for execution. Reject drift before the first engine launch. Preserve the host-free generation manifest and never derive execution permission from it.

Share the existing bounded offline renderer with the audio suite. Only the reviewed disk CSD goes to the engine with fixed WAV options in a disposable directory. Ignore saved project commands, MIDI settings and output names. Run no scripts or physical devices. Delete the temporary files on success or failure.

Compare the original TypeScript result with the level edit and then the returned edit. Require non-silent stereo PCM16 at 44,100 Hz and the expected frame count. In mixer.blue the onset moves from zero to 2/9 seconds after scaling. In blueLiveMidi.blue the release moves from 4.765625 to about 6.61748 seconds. Use energy windows to check reduced mixed level and the return of the delayed voice. For the held note check the 4 dB decrease, unchanged prefix, sustained energy from 6.3 to 6.6 seconds against the previous silence, then falling level before the mixer ends. The 1.4593267-second release extends the final render to 356188 frames, beyond the mixer end at 6.765625 seconds. Verify silence after seven seconds. The windows do not establish sample-exact onset or release times. Use byte equality of the full PCM for each handoff across all three implementations, excluding WAV metadata. Retain failures if DSP varies. No GUI, Chromium audio, physical playback or application-level exchange claim.

Revert the harness and documentation changes together to remove this optional comparison.

## UI scope

No visible change. Only an opt-in command and test helpers change.

## Constitution and license review

Original GPL-3.0-or-later harness work within rust/parity and reuse of its existing offline renderer. Read Steven Yi's packages/blue-app/assets/examples/features/{mixer,blueLiveMidi}.blue in place at 26d175de0 under the examples notices and LICENSING.md. No example or audio redistribution. No new runtime, build or packaging dependencies, Node requirement, platform integration, helper responsibility or notice changes. Preserve host isolation and live differential checks.
