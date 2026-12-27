## Context

At 007e0ea3d Electron's [ChannelStrip](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx) passes the selected entry identity and destination slot to moveChainEntryAcrossChains. [Routing validation](../../../packages/blue-app/src/shared/mixer-routing-validation.ts) checks the proposed Send owner. Rust moveEntry assumes the current strip and moveSend chooses the end. The existing private move inverse records the original location and key.

## Decisions

1. Add moveEntryTo with target, channel, tap and index on the existing revision-bound Mixer patch. Preserve both old wire shapes. Resolve keys in the current document. The destination uses the slot before removal including the end. Subtract one only when moving forward within the identical chain.
2. Keep the original entry, including its parameter IDs, automation, embedded UDOs and runtime key. Use the existing Send routing validation and check effect destination constraints. Reject unsafe changes to authored UDO calls, including those caused by a change of return order. This is a deliberate safeguard beyond the Electron drop target check. Only a fully validated move may change the model and key index. History replays the private inverse without allocating a replacement key.
3. Preserve the existing qualified Master Post reorder classification. Other moves require the next Play. No change to live authority, clipboard copies, library transfer, selection or trusted replay rules.

## Electron UI reference

At 007e0ea3d, packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx supplies the gesture reference. Isolated Electron captures on macOS at 1200 × 768, 100% and 900 × 650, 120%, both at 2× display scale, show the Master strip fixed right. Dragging the first Delay below Gain in the delay study moves the selected row with no visible line in the captured hover. In the Send study Alt+M opens a centered Move Send list with reasons below blocked targets. These captures used a synthetic drag over the React handlers and no playback. They do not establish what the engine adopted.

Use the existing deferred status to say when the Master Post rack must wait. No change to the layout or available gestures. Compare the Electron reconciliation path in packages/blue-app/src/main/live-mixer-reconciliation.ts. The host and desktop compare against acknowledged owners even when a prepared deletion was refused. Independent eligible faders and Sends continue. See the next desktop slice for control captures.

## Constitution and license review

ProjectDocument owns the typed operation, revision, keys and private inverse. The host retains playback ownership. Original code and fixtures in the existing GPL-3.0-or-later Rust scope use Electron as a behavioral reference. No new runtime, build or packaging dependencies, Node services, native bindings, assets, permissions or notice changes.

## Generation checks

Ordinary rendering omits bypassed effects. Playback can include them behind closed gates. Compare both compilation orders using the playback compiler's width, string channel and initialization eligibility checks. Protect authored calls to generated blueEffect wrappers independently of embedded definitions. Reject an effect moved onto or beyond its raw output bus and check existing return writers when a Send changes render order. Follow literal calls transitively through project, global, instrument, Track, Machine and effect UDO definitions. Reuse the Csound declaration reader and active-code mask. Inspect every matching overload once and reject unresolved dynamic calls or unclassified global declarations conservatively. An unrelated unused project writer does not prevent the move. The checks inspect authored code without running scripts.
