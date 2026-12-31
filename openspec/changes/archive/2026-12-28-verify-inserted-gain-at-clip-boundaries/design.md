## Context

Electron's live Mixer integration in packages/blue-app/src/main/live-mixer-playback.integration.test.ts compares current project time and signal. The shared Rust launcher can keep the Score participating after Clips stop.

## Decisions

Use an existing controlled 120 BPM launcher with an isolated tone and silence between attacks. Verify the original launch and automation owner, an acknowledged Stop All Clips on a running Score, the current project beat at the quantized boundary and the measured stereo gain afterward. Choose a curve whose value there differs from its initial value. Separate this from parking the whole transport, which rewinds on the next launch.

## Risks and verification

Do not infer a correct gain from a successful reservation. Check the crossing against the actual grid and measure quiet and sounding windows. Check run and gain owner continuity. Reuse opt-in tests and null capture. A discrepancy keeps this case open until fixed. Rollback can remove the new test independently.

## UI scope

No visible change. This verifies an existing command below the desktop.

## Constitution and license review

Original Rust and existing local test fixtures within current scopes. No new dependency or grants.
