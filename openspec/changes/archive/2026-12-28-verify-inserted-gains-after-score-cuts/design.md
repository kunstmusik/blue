## Context

Electron's score-automation-runtime-sync.test.ts checks projection at beat four and restarting at zero. The Rust model checks cuts at a tempo boundary. Previous real insertion captures began at zero.

## Decisions

Use an ordinary Score with a known starting beat inside a segment. Keep elapsed capture frames distinct from authored beat time. Compute an independent gain expectation for the first adoption block and subsequent blocks, including an authored knot. Compare both channels while the same voice continues. Use the current guarded null-output harness and preserve the existing pass identity and control restrictions.

## Risks and verification

A restarted line, a duplicated voice, or the wrong clock can yield plausible settled output. Check the transition and later samples against the original authored signal. Keep fresh plan and stale clock assertions separate from PCM. Looping, paused shared playback and parked Clip clocks remain separate follow-ups. Revert the new test alone if the fixture proves unsuitable, retaining any demonstrated discrepancy as open.

## UI scope

No visible change. Host-level verification uses typed model operations and no physical device.

## Constitution and license review

Original tests using existing Rust fixtures and licensed engine, with Electron as a behavior reference. No new dependency, source import, Node runtime or platform authority.
