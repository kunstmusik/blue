## Why

One effect that cannot start should not prevent a composer from hearing an unrelated compatible insert on another Mixer chain. It must also be clear which edits are still waiting.

## What Changes

- Send one verified, disjoint insertion during a locally excluded placement sequence. Leave the unavailable effect, dependent move and paste waiting.
- Preserve that insertion while a later explicit removal or correction releases the original edits in order.
- Check each receipt, retain the last confirmed sound on refusal and make interruption explicit.

## Capabilities

### Modified Capabilities

- `host-execution` — Permit a disjoint insertion during ordered Score editing.

## Impact

GPUI's ordinary Score live Mixer queue, result notices and controlled desktop tests. No new command or wire format. Uses the portable placement proof in `project-independent-mixer-paste`.
