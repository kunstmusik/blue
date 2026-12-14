# Mixer editing and reconciliation contract

## Parameter copies

Java’s `Parameter` copy constructor retains the original parameter ID and compiled name. Blue preserves both for history snapshots. A user duplicate is a new control, so it receives a new ID and starts without a compiled binding. The live mixer can then bind it independently.

## Existing entry points

Use MixerPanel, ChannelStrip, EffectsChainContextMenu and the existing typed MixerPatch bridge for main and detached windows. Validate source session, channel, entry, target and value in main. Resolve names to IDs on a detached proposed mix and validate the complete final state before history mutation. The renderer uses the same validation for choices and accessible reasons. Reject new ambiguous bus symbols such as Room Return and Room_Return together. Keep valid spaces. Check all routes including disabled and zero taps, moves, paste and compound edits. Preserve existing legacy resource diagnostics. An unrelated edit must not silently repair or discard invalid legacy routing.

| Gesture | Required history and audible result |
| --- | --- |
| Add Subchannel | A fresh identity, empty Pre/Post and Master output. One action including creation of its controls, meters and potential future processing sites. |
| Add Effect, Move Effect, Remove Effect | Existing [effect contract](../../130-live-mixer-effects/contracts/mixer-history.md). A new compatible return accepts inserts without a new startup. A move preserves processor state even across a tap. |
| Add Send, Edit Send, Move Send, Copy Send, Remove Send | Choose the destination before the Add commit. Never preview a default Master route while choosing. Cancel has no effect. Preserve separate amount, automation, enabled state and ordered tap. A move retains identity. Copy uses the same project-scoped clipboard across workbench windows and replaces the previous Library item. Duplicate and paste create independent IDs and parameter owners without inheriting live Csound channel names. The new Send has no Score lane, so retain its points but disable automation and use its stored amount. Moving a Send retains its lane. Retarget stops sending to the old destination exactly when the new target starts. |
| Change Output | Replace the sole main path. Keep all Sends. A separate Send to the main destination still contributes. |
| Rename Subchannel | Update every Mixer reference in the same history entry. No identity or meter reset. Do not rewrite user code. |
| Remove Subchannel | Redirect each incoming output and Send to Master, retain amounts and position, retire the removed processing at adoption and smooth the output over 10 ms. Undo restores exact references with fresh processor state. |
| Change Send Amount | A continuous gesture previews against the confirmed owner and commits once. Cancel and no-op leave history and dirty state unchanged. Other faders, mute, solo, pan and automation keep existing semantics. |

Use existing semantic label conventions for the named operations. History restoration carries both before and after endpoints and identities. Test dirty → saved → undone → redone against saved content, including Save As and reopened XML. The sounding graph never overwrites the document.

## Window and engine boundary

- Use existing typed document patches, pending issue delivery and meter transport. Add a typed transient Send preview intent only where the current preview bridge cannot carry the owner. Its fields are document, session, base revision, strip ID, Send ID, gesture ID, phase and amount. Validate sender, membership, phase and range. Resolve generation in main. A preview cannot create history or overwrite automation. Use the [gesture table](../data-model.md#transitions) on focus changes, pointer loss and Escape.
- In both hosts, expose keyboard actions for Add, target selection, amount, enabled, reorder, move, rename, removal and history. Preserve focus by ID, falling back to the nearest surviving control. Use existing host portals, semantic type roles, live status and window-safe dismissal. Observe a single compact pending reason per affected group. No restart prompt for successful edits. Never report prepared as sounding.
- Disallow invalid proposals atomically. A valid project edit outside live capability remains authored. Name the affected route, reason and available correction or restart. A named instrument dependency requires correcting the authored reference before fresh playback. A new project or a superseded action cannot inherit a prior issue.
- Route changes enqueue automatically, independent of Apply to Audio. Never compile draft source to complete a route. Project unrelated live edits onto confirmed owners, then revalidate affected dependencies. Hold dependent gestures such as an insert on an absent return until their prerequisites are confirmed or included in one candidate. An unsupported insert cannot silently appear when a later Send succeeds. Defer gestures that require an unavailable audible predecessor.
- Main owns a single reconciliation sequence for topology, effect ownership and history per engine generation. Reuse the current Score, Clips and Orchestra owners. When their changes affect routing, coordinate against the same accepted bindings, recheck after asynchronous preparation and serialize conflicting publications. Do not restart the musical clock, cancel a queued handoff or change the selected instrument version.
- Bind meter feedback by confirmed revision, slot and incarnation. Discard unreadable or obsolete samples. New pending strips show no signal. Follow a surviving strip through rename and clear removed bindings in every window. Recovery replays only current non-automated control values on confirmed owners.
