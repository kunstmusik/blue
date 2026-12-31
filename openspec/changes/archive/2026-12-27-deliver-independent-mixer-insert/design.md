## Context

Electron `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` near lines 2472 and 2710 waits for an independent Post effect while the Pre edits are blocked. Rust's ordered removal and correction previously required the exact same routing owner throughout. An independent effect changes that owner. The native worker also requires strictly increasing revisions.

## Goals and limits

Admit one independent paste after a proven blocked group in ordinary managed Score. Explicitly wait for its receipt before resolving. Defer multiple independent edits, earlier interleavings, native compile or initializer refusal, shared playback, competing edits and unproved dependencies. Never upload a full blocked project as a shortcut. No hardware output or execution grants.

## Decisions

Use the portable model's isolated routing projection. Keep the publication, runtime keys and real project history unchanged. Only observed, unused delivery slots may be consumed. The independent insertion consumes the first, correction if any the second, the move the third and the final group the authored resolution revision. Never lower the worker floor or invent a project action. A delivery slot alone cannot identify which edit was heard. Preserve the exclusion for other requests and describe the remaining work.

The desktop validates pass, previous owners, placement, eligibility, topology and queue availability. Only the worker's current matching complete receipt can establish the successor owner. No pointer substitution, elapsed time or revision watermark is proof of independent adoption. Stop, cancellation, supersession, refusal or replacement invalidate pending authority. Do not wait on the UI thread. Refuse the dependent tail when resolution arrives before the receipt. Preserve Master last. Roll back by declining the new proof and keeping all four changes for next Play.

## Verification and risks

Use scripted refusals and stale and incomplete replies. Compare real silent captures with an independent sample calculation, including the segment after the independent insertion and before resolution, every transition and the Master delay tail. Compare the final reopened disk render. Keep simulated tests distinct from actual audio and from UI interaction evidence.

## Electron UI reference

At 602ff4650, `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2699–2727 checks the warning alongside the independent change. Compare the Mixer context in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` and existing GPUI status presentation. Use the Phase 262 Mixer captures as a layout baseline. Matched injected status captures at both sizes are recorded in the host evidence. Live focus and platform behavior remain separate. Existing Output and status text only. Electron retains the unresolved owner after another effect succeeds. Explain partial progress in plain language using the existing presentation. No layout, control or typography changes.

## Constitution and license review

Original GPL-3.0-or-later Rust and tests within existing boundaries. Electron supplies behavioral reference only. No new runtime, build, packaging, Node.js or helper responsibility, permissions, network calls, platform integration, assets, notices or distribution changes.
