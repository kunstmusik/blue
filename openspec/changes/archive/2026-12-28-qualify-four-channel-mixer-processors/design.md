## Context

Use packages/blue-app/src/main/live-mixer-project.ts for the two width checks and live-mixer-playback.integration.test.ts for the wider Score reference. Build on 310c's fixed four-lane layout and the existing reusable Instr bank.

## Decisions

Share ordered Master Post execution, owner identity, bypass, retirement and revision handling. Generate every lane from the verified width. Admit a bounded complete set of independent literal gains or identity assignments. Refuse incomplete, incompatible and ambiguous code before installation, including mismatched disabled effects. Never interpret stereo data as wider output. Preserve original control validation and fallback.

## Risks and verification

Check both width directions, incomplete code and stale or altered candidates. Compare independent lane PCM on the same controlled ordinary Score, including adoption and removal with Undo. Keep active automation, saved processors, other sites, shared and desktop-specific workflows separate. Withdraw admission if any lane or host ownership check fails.

## UI scope

No visible change. No new desktop surface.

## Constitution and license review

Original Rust and synthetic tests within existing licenses. No new dependencies, platform services or assets.
