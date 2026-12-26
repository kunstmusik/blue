## Scope and ownership

Continue `compose-through-desktop-controls` by calling `controls::reopened` once in the opt-in test. Keep its directory, Workbench and clean ProjectEditor alive. Use simulated toolbar clicks for Play and Stop, Cmd/Ctrl+R for replay and Cmd/Ctrl+Shift+F9 for each Render to Disk. Only the OS picker responses substitute paths. Keep the separate prepared study and its Electron comparison in `compare-exchanged-composition-audio`.

Player owns both managed runs. Install the existing paced null capture before each start. Wait for actual progress and retire the stopped run before replay. Verify metering and finite, non-silent stereo master samples on replay. Require Csound 7, BLUE_ENGINE_PATH and BLUE_ZMQ_LIBRARY. Keep the real-device guard intact.

## Expected sound and publication

At 120 BPM through beat 2 and 60 BPM thereafter, the nested roll plays 440 Hz from 0.25 to 0.5 seconds and a fifth above it from 1 to 1.5 seconds. The second assignment plays 550 Hz from 2 to 2.125 and 2.5 to 2.625 seconds. Reuse `authoring.rs::verify_wave` for stereo PCM16 at 44,100 Hz, equal channels, duration within 64 frames, pitch within one positive crossing per sampled interval and silence within one PCM unit in the intervening windows.

The offline worker owns staging and publication. Hold the second validated WAV at the existing test barrier, create a competing destination with no overwrite and click Cancel. Require worker observation, retirement and staging cleanup. Retry to a fresh name, measure again and compare the first WAV, competing bytes, project file and clean editor. The barrier controls timing only. It does not cancel or publish.

## UI scope

No visible change. Existing transport and render surfaces receive simulated input. Use `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` as the transport reference. Record blocked Electron steps separately. Keep physical interaction, native pickers and listening open unless directly verified.

## Constitution and license review

Original GPL-3.0-or-later desktop tests under LICENSING.md using existing Blue helpers and disposable files. No new runtime, build or packaging dependencies, Node requirements, helper operations, native integrations, bundled material or notice changes. Preserve project history, host permission boundaries and the managed server lifecycle.
