## Context

Electron’s `packages/blue-app/src/main/live-mixer-reconciliation.ts` retires nonreactivatable effects and creates a new processor on restoration. Its `packages/blue-app/src/main/live-routing-workflow.integration.test.ts` also covers deleting the containing Subchannel, a separate workflow. Use the existing Rust cold delay and saved delay checks as references.

## Goals / Non-Goals

Remove the original enabled delay at Subchannel Pre on the single saved path. Restore it with its own key, code and parameter-free stereo definition. Do not broaden routing, grant different bindings or move a new instance during this change.

## Decisions

Retain one authoritative receipt per session. Distinguish the original processor, its absence and a fresh processor after Undo. Compile both the initial and later handlers so a fading original never aliases a new instance. Process Master last. A prepared candidate cannot retire or install anything by itself. Validate topology and identity before delivery and after reconciliation. Preserve the existing project history command and dirty-state rules.

## Risks / Trade-offs

During rapid Undo a short retirement fade may be in flight. Never reuse a retired token or a rejected owner. Verify the original delay, transition, dry interval and restored first delayed samples. Refuse replacements, unsupported simultaneous changes and unconfirmed moves. Preserve the previous sound on rejection. Maintain the existing uncertain-delivery and capacity restrictions.

## UI scope

No visible change. The existing Mixer entry removal and Undo paths apply without an additional control. Use the existing Electron behavior and distinguish typed actions, headless input and physical audio.

## Constitution and license review

Original Rust and Csound generation under the existing Rust GPL-3.0-or-later scope. No new dependency, copied asset, XML change, privilege, platform API, runtime Node use or hardware access. Keep engine resource ownership in the host.
