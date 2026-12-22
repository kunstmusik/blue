# Design: Correct shared meters and Send previews

## UI scope

No visible change. The Mixer panel, its meters and its controls keep their appearance. The change corrects which readings and amounts reach them and reuses the existing notice text area.

## Constitution and license review

Original Rust inside the existing GPL-3.0-or-later scope. No new dependency, asset, Node use, wire format or C++ change, so inventories and notices stay the same. Rechecked Principle III: a cancelled preview must restore the committed value. Rechecked Principle IV: observations belong to the active run and pass. Rechecked Principle V: fixes start from failing tests and records state only what is verified.

## Findings and causes

1. **Scope.** Metering needs `mixer.enabled && mixer.meters`. An enabled mixer always produces `mixer_gate_bindings`, and `select_shared`, `prepare_shared_score` and `start_score_with_clips` refuse gates because the ordinary writer owns them. Stock, plain shared and Clips generation also refuse an enabled mixer. Live Orchestra requires a disabled mixer. Only powered Project Audio therefore reads shared meters. Electron's shared session owns those gates and fader controls (`packages/blue-app/src/main/shared-project-playback.ts` at `f21c53ef0`), so this remains a parity gap.
2. **Refused preview.** The error arm of `Delivery::apply_routed` clears the preview and `changed`. The dropped lease then no longer matches, so accepted writes of the gesture are never undone. Clearing `changed` can also erase a cancel made while the write was in flight.
3. **Input edits.** `Player::meter_matches` compares the layout's startup revision with the document. An accepted input edit advances the launcher status only, so the panel resets on every poll.
4. **Superseded revision.** `Queue::deliver_routing` returns before it records `applied_routed` when a newer edit arrived, although the engine applied the older revision.
5. **Transitions.** `command_clips` retires readings without first draining the subscriber, and `Pass::observe` publishes the window that arrived with the observation that rotates the pass.

## Decisions

- **Restore after refusal.** A refusal clears the preview only when it is still the one whose value was refused, and never writes `changed`. While `sounding_routed` differs from the target, later drains retry the committed amounts. The limit is eight drains in which no Send could be restored. A refused preview keeps the existing notice. A refused restore stays silent until the limit, then a notice says the sounding Send level can differ until the next Play. An applied routing revision ends the retry. A refused restore never ends a gesture on another Send. Looping passes have no routed Sends, so they need no handling. `Unresolved` still ends playback.
- **Applied amounts.** `deliver_routing` records the applied graph's amounts whenever the engine confirms the revision, before the supersession check. Reporting stays suppressed for a superseded revision.
- **Layout match.** The launcher handle keeps the revision it started with. `meter_matches` accepts a layout from that revision when the running status is at the current document revision. It must stay false for an ordinary fallback, another document, a retired session and any edit that changes the mixer layout.
- **Transition drain.** At each retirement point after an acknowledged command, the host reads the frames already queued on the subscriber, up to the subscriber's high-water mark, and then retires. PUB and REQ are separate sockets, so a frame still in transit can arrive later. The pass rotation in GPUI therefore also discards the window of the observation that starts a new pass. A powered session keeps rendering after Park or completion, and the engine gives both a new run, so the same rotation covers natural completion.
- **Test inputs.** Metering tests use a project whose mixer is enabled. Tests that need a disabled mixer say so in their name.
- **Records.** Evidence is corrected in place where it states something untrue, with a dated note. The archived change keeps its original text.

## Testing

- Delivery tests that refuse the second write of a gesture, one of several targets, every restore, and a write raced by a cancel.
- A superseded applied revision followed by a refused one, then a restore.
- Selection and launcher tests with an enabled, metered mixer that assert the ordinary writer and its layout.
- `meter_matches` before and after an input edit, after a mixer edit and after stop.
- A scripted peer that queues frames before a Park and Stop reply on a powered session, and a pass rotation that carries a window.
