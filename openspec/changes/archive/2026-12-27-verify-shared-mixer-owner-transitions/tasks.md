## Implementation

- [x] 1.1 Compare Electron lifetime and launcher ownership with the GPUI transport, managed input and shared control writer. Record differences and unsupported cases.
- [x] 1.2 In `apps/blue-gpui/src/workbench/docking_test/server_playback/clips/session.rs`, exercise explicit power, join, return, a held Track, Blue Live and simulated input. Measure a held simulated MIDI note with the same lease before join, after join and after selective Track return. Verify strip 1 attenuation and Undo on all managed voices with Second unchanged, rapid Undo and Redo, preview release, All Notes Off, Stop All Clips, parked edits, replay, Off and stale leases. Check Clips-only transport identity, held instance and activation across join, joined transport identity, advancing beat through Stop All Clips, both parked channels for broadband silence, and a fresh Score token on replay within the original owner and lease.
- [x] 1.3 Exercise cold Clip launch after a powered-off edit, Undo after join, Stop and Redo with audio off. Verify worker fence release and stale lease rejection on both shutdown paths. Measure both stereo lanes and phase at each checkpoint. Save through the workbench, load the written XML in a new document and compare the edited Score to its Disk render.

- [x] 1.4 Compare the settled stereo PCM with an independent timed signal calculation against the Track launch clock, separately from the rendered final Score. Reject foreign and stale Blue Live commands at the input boundary, preserve the held preview and accept a current trigger once without restarting.

- [x] 1.5 Feed simulated disconnect and held-key overflow through the device loop with a real managed port and verify release, ready state, fresh input and uninterrupted Clip and preview audio. Compare the reported Track phase to the native activation receipt at each observation.

## Delivery

- [x] 2.1 Checks — Run named `docking_test::server_playback::clips::session::` paced-null tests with `--ignored --test-threads=1`, related launcher, input and transport suites, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Keep unavailable platforms and hardware separate.
- [x] 2.2 Licensing — Verify fixture and source ownership, unchanged licensing, dependency and packaging scope.
- [x] 2.3 Review — Independently challenge phase continuity, windows, owner retirement, stale input, fallback and unsupported configurations. Verify no new Node requirements or expanded helper responsibilities. Resolve findings and rerun checks.
- [x] 2.4 Evidence — Record results, limitations and remaining hardware needs in `openspec/specs/desktop-workbench/evidence.md`. Refresh the gesture matrix, parity inventory and roadmap.
