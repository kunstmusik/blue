# Mixer actions, project history and live audio

This contract covers FR-001–FR-012 in the [feature specification](../spec.md).

## Ownership and scope

`ProjectSession` and `ProjectHistory` own the current document and its ledger. The Mixer, effect
interfaces, and project Library show committed authoring state from `BlueData`. The active audio
generation owns the adopted effect graph, control bindings, and any retiring effect tails. Main
reconciles the current committed state with that generation and publishes runtime outcomes separately
from the authoring snapshot.

Use the existing Mixer gestures on any effect chain on a source strip, subchannel, or Master, in
both pre- and post-fader positions. Apply the same contract in ordinary Score playback (whole CSD
and qualified Runtime Score), standalone Clips, and shared Score and Clips. Render on Play applies it
while the corresponding performance owns audio. Always On also applies it to prepared, parked project
audio, including after Transport Stop. With audio off, the action only changes the project. The next
audio start builds from the current project. Offline render and the exclusive Blue Live path retain
their existing behavior.

## Action, history, and audio result

Every changed project action below has one semantic history entry. The label describes the user's
action, and the relevant whole gesture is one entry. A canonical no-op, a cancelled draft or drag,
and a rejected document preparation leave the ledger and dirty state intact.

| User action | Canonical mutation and history label | Audio reconciliation |
| --- | --- | --- |
| Confirm **Add New Effect** | A local dialog produces one `addEffectFromLibrary` patch with the new effect definition and entry ID. Use **Add Mixer Effect**. Dismissing the dialog discards its draft. | Prepare a new owner at the insertion point. Only an applied graph switch inserts it into the signal path. A new entry whose authored state is disabled has no audible contribution. |
| Drop a library effect or **Paste** | The unified Library transfer validates its source and the target document/session, revision, chain, and insertion location. Paste inserts after selection or at the end. Paste and library drop create a new project entry using the existing copy rules. Use **Paste Mixer Effect** or **Add Mixer Effect**. | Prepare a distinct owner with the newly authored entry's enabled state. Completed cut and subsequent paste are two project actions, including across strips. |
| **Duplicate** | `duplicateChainEntry` inserts an independent effect after the original. Use **Duplicate Mixer Effect**. Redo restores the identity assigned on the initial duplicate. | Prepare a distinct owner and control bindings. The source keeps its own state and mappings. |
| **Push Up**, **Push Down**, or drag within a chain | `reorderChainEntry` or `moveChainEntryAcrossChains` moves the identified entry to the validated destination. Use **Reorder Mixer Effect**. | Change processing order at one graph switch and keep the effect's owner and state. |
| Drag across pre/post or strips | One `moveChainEntryAcrossChains` commits both source removal and destination insertion with the same entry identity. Use **Move Mixer Effect**. | Switch both chain positions together. Preserve the effect's owner and state. It processes once at the new position. |
| **Remove** or **Cut** | `removeChainEntry` or the Library's prepared cut transaction removes the entry and its location. Use **Remove Mixer Effect** or **Cut Mixer Effect**. For Cut, publish the clipboard only after canonical removal commits. | Switch the active chain to its dry feed past the former slot and retire the removed owner with the tail policy below. |
| **Copy**, select an entry, or open its interface | Clipboard, selection, or window state only. Opening the interface still settles pending patches first. | Graph and controls keep their current values. |
| Change parameter values in the effect interface | Use canonical `updateEffect` BSB patches with the existing history gesture metadata and a label naming the control. | Resolve the adopted binding by effect, widget, and value component. Apply values without rebuilding the effect and reconcile restored values on Undo/Redo. |
| **Undo** or **Redo** | Restore the saved endpoint through `ProjectHistory`, with its exact entry identities, locations, order, values, references, and save checkpoint semantics. Reconcile the replayed endpoint in the current audio generation. | Reapply the same insert, move, retirement or value rules. Undoing an insertion uses the removal policy. Restoring a detached effect uses the live owner if its compatible tail is still active, or prepares a fresh owner if it retired. |

Validate an index-based reorder against the captured selected entry and current chain. Resolve project
effect controls and window requests by current document and entry identity after a move. A relocated
effect remains the same interface owner. Removal and project replacement revoke requests and previews
from an obsolete editor. Dismissing a detached Mixer only releases that view's local gesture and
subscriptions. Canonical action and audio reconciliation belong to main after acceptance.

Send creation, removal, relocation, enable/disable, or routing changes retain their established
behavior. Effect enable/disable and edits or replacements of an existing effect definition also
retain their established behavior. Correcting a failed insertion can prepare the corrected entry as
an insertion while it has no adopted owner. A mixed paste or batch containing a send topology change
may commit to the document, but live audio keeps the prior graph for the entire batch. Keep a deferred gesture atomic. A later independent edit with resolvable audible owners and anchors can sound immediately while the rejected gesture remains authored. A dependent edit waits until its parent is corrected or undone. An acknowledgement for another edit must not clear that status or activate excluded topology or definitions. An effect moving past an existing Send changes the point where that unchanged Send sees
the signal.

Record subchannel and Send topology changes on their own commit, Undo and
Redo, including an empty subchannel with no effect owner. Compare authored
insertion sites with the running mixer. A new site or Send is pending until
Project Audio starts with the new routing. Keep the existing graph active.
Do not attribute the routing difference to a subsequent effect or instrument
edit. Independent live channel writes continue through the runtime writer.
They must not trigger a Score rebuild or block Apply for an unchanged source
route. Mixed edits that change Score dependencies retain the normal checks.

The project Library may use its approved prepared structural mutation adapter. Both that adapter
and typed Mixer patches must report mixer intent on commit, Undo, and Redo. Derive the necessary work
from the committed or restored mixer endpoint and the adopted graph. Keep only compact replay intent
alongside history's reversible data. A generic orchestra structural fallback loses effect intent.

## Identity, values, and retirement

- Use the document-scoped mixer entry ID to correlate an effect across moves and history. Channel
  ID, chain, and insertion index identify its current location. Name, position, `blueEffectN`, and
  compiled parameter channel names may change or repeat. Runtime ownership is scoped to the active
  audio generation and its adopted binding version.
- Bind a value by effect entry ID, BSB widget ID, and the relevant value component. Components include
  scalar values, selection values supported by the existing widget, X/Y coordinates, and an individual
  slider bank index. Resolve each write against that effect's adopted, compatible control mapping.
  Prefer the owning parameter ID where an existing mapping provides it. Compiled channel names are
  outputs of binding resolution. Prevent fallback by global name, ordinal, or old compilation variable
  for these effect writes. Route any effect preview and dedicated interface write through the same
  main-owned fence. Avoid concurrent legacy raw channel writes on the adopted path.
- Before effect adoption, initialize its binding from the latest accepted values for its compatible
  definition. Keep existing automation bound to the owning effect and parameter across a move, and
  sample restored or newly adopted automation at the active musical position using the existing
  automation rules. An acknowledgement from an older candidate must never overwrite a newer
  accepted value. While an effect is pending or failed, write only to an existing compatible adopted
  binding for that exact owner and component. Take values for a pending owner with no adopted binding
  from the latest committed state. They remain in the document if preparation fails. A detached tail
  receives no further interface or automation writes.
- An adopted removal switches the chain to the dry feed immediately. The removed owner receives
  zero input and contributes its existing tail at the former stage's output for up to 10 seconds,
  with a fade over the final 10 milliseconds. Measure the deadline in audio time from detachment.
  A quiet block does not prove that a delay or reverb has finished. Retire early only when the
  effect is known incapable of producing further output.
  Undo before retirement resumes the same compatible owner with live input and ends the separate
  tail contribution. After retirement, Undo restores the same project entry with a fresh runtime
  owner initialized from the restored authoring state. Repeated Undo/Redo never duplicates processing
  or inherits an obsolete tail deadline. Audio Off, project replacement, and audio generation teardown
  retire the owning generation's resources.

Existing effect XML carries authored definition, widgets, parameter IDs and values, enabled state,
and chain order. Java `Channel` and `Effect` write those fields without an effect instance ID.
The sidecar entry ID and runtime state require no new XML fields, migration, or Library format. When
the same definition or widget IDs appear in multiple effects, each project entry owns independent
bindings. Opening a file creates a new document scope. Save and Save As settle accepted authoring
edits and write canonical `BlueData` even while the audible graph differs. Authoring settlement and
receipts must allow saving to finish while audio preparation remains pending. The save checkpoint
follows successful file publication. A runtime acknowledgement cannot change the file, dirty state,
or ledger.

## Ordering and feedback

| Owner and event | Required result |
| --- | --- |
| `ProjectHistory` rejects a stale, invalid, or over-budget preparation | Retain the pre-action document and ledger. Publish the existing authoring error. Start no audio work and publish no new Cut buffer. A valid authored effect with code that cannot compile fails at the audio preparation step. |
| Main receives a committed effect edit or replay | Schedule audio work with document/session, audio generation, and request identity. Carry the committed revision or equivalent mixer intent fence and the expected adopted graph version. A runtime preparation failure leaves the canonical mutation in history. |
| Audio work is preparing when another effect action, Undo, or Redo supersedes it | Revoke obsolete adoption and clean up its candidate. Reconcile the latest compatible endpoint, using the actual applied graph as the base. When Undo returns to the graph already heard, clear the obsolete pending work without a needless switch. |
| Audio acknowledges an applied switch | Publish the heard graph and bindings together using its applied version. An earlier acknowledgement cannot overtake a later adopted version, clear a newer request, or send a write to a retired binding. If an earlier switch already applied before supersession reached audio, use the actual applied version as the base for the next switch. |
| Preparation is rejected or the active generation fails to confirm adoption | Keep the last confirmed heard graph and display the cause for the current attempt. Fence uncertain results until the active generation confirms the applied version. A valid corrected edit or replay can reconcile again. An explicit reapply, if available, uses the current desired endpoint without creating history. |
| Generation ends or the document changes | Invalidate its requests, detach the runtime projection, and release its prepared, active, and retiring resources. Discard stale renderer or audio completions from the old scope. |

The Mixer can indicate a perceptibly pending change on its affected entry. After rejection, tell the musician which effect or chain is still sounding and how to correct or undo the edit. Routine adoption produces no banner. A removal can fail after its row disappears, so chain-level
feedback must remain available. Use visible text and an accessible announcement with a concise cause.
Clear the outcome on confirmed convergence or audio generation disposal. Use the existing editing,
Undo, and Redo controls. No debug panel, manual engine command, or restart step is part of the
supported live workflow.

## Acceptance checks

- Exercise Add New, library drop, Copy, Cut, Paste, Duplicate, Remove, Push Up/Down, same-chain drag,
  and cross-strip pre/post drag through their normal surfaces, including a detached Mixer. Verify one
  history entry per durable action, Copy and cancelled gestures preserve redo, and a stale drop or
  rejected insertion cannot mutate the ledger. Verify cut removal and paste undo independently.
- For each changed action, verify commit, Undo, and Redo restore chain order, stable entry and
  widget identities, expected canonical values and references, and dirty state versus the save
  checkpoint. Reopen the effect interface after Undo of removal and exercise an already-open
  interface across a move. Include equal-named effect instances and a mixed effect-plus-Send paste.
- Reject document preparation and assert zero native work, unchanged history and clipboard. Separately
  reject audio preparation, verify that the action remains undoable, and capture continued audio
  through the last applied graph. Save during both pending and failed adoption, reopen the resulting
  `.blue`, and verify it contains the intended project graph. A later accepted edit or replay must
  reconcile without restarting the engine.
- Hold and reorder fake preparation and adoption completions across commit, Undo, Redo, save, and
  document replacement. Cover an applied switch whose receipt arrives late, a superseded candidate
  that never applies, repeated acknowledgements, and teardown with work in flight. Verify resource
  release exactly once and that stale status never overwrites a newer outcome.
- With two effects sharing names and control tokens, exercise scalar, selection, XY, and slider bank
  controls as applicable. Verify the correct acknowledged binding after an insertion, move, and
  Undo/Redo. Hold preparation across a later value edit and verify adoption uses that value. Restore
  an automated effect mid-phrase and verify it reads the value at the current musical position. A
  delayed control write cannot touch a replacement owner or retired tail. Exercise one gesture across
  settlement and cancellation to prove canonical, dirty, and audible state recover together.
- Using pulse and sustained inputs, verify continuity, change in processing order, and a removed delay
  or reverb's immediate dry feed, zero-input tail, deadline, and fade. Verify Undo/Redo before and
  after retirement through both graph state and audio output. Verify that the performance, notes,
  transport position, and meter ownership survive the switch in whole-CSD Score, qualified Runtime
  Score, standalone Clips, and shared Score and Clips. Include Always On idle or stopped and Render
  on Play with audio open, then confirm the next cold start uses the saved authored graph.

## Implementation references

- [Mixer chain gestures](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx)
  and [chain menu](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/EffectsChainContextMenu.tsx)
- [Canonical Mixer patches](../../../packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts)
  and [Library project adapter](../../../packages/blue-app/src/main/unified-library/project-adapter.ts)
- [Project history](../../../packages/blue-app/src/main/project-history.ts),
  [gesture settlement](../../119-fix-implicit-state-machines/contracts/gestures-and-history.md), and
  [existing runtime reconciliation](../../../packages/blue-app/src/main/project-runtime-reconciliation.ts)
- [Effect control registry](../../../packages/blue-app/src/main/runtime-parameter-sync.ts) and
  [secondary effect editor requests](../../../packages/blue-app/src/main/secondary-editor-coordinator.ts)
