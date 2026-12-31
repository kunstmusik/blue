## 1. Promote the desktop

- [x] 1.1 Move the editor and tests to `apps/blue-gpui`, rename the executable and local bundle, retire simulated project state and update launch commands.
- [x] 1.2 Keep the Cargo lockfiles and targets separate. Verify formatting, tests, Clippy, a native build and playback through the existing engine.

## 2. Make coverage visible

- [x] 2.1 Add `pnpm rust:corpus` with regression tests, bounded exceptions and source checks. Retain original versus canonical evidence.
- [x] 2.2 Verify native Rust, Node and Chromium via `pnpm rust:verify` and compare trusted offline renders.

## 3. Establish contributor workflow

- [x] 3.1 Update ownership and licensing guidance, archive legacy evidence in place and convert current contracts, measurements and follow-up work to OpenSpec.
- [x] 3.2 Configure independent CI jobs, consolidate build exclusions and check the resulting file inventory.
- [x] 3.3 Validate OpenSpec and the affected workspace, then archive the completed change and revalidate the archive.
