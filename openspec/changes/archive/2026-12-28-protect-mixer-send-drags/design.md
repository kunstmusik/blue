## Context

Electron packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx validates the project session, channel, tap and entry in handleInternalDrop before applying a move. Native drag ownership differs in GPUI.

## Decisions

Keep the drag a transient preview. The pending press observer expires before GPUI can arm a move on a missing button. An armed drag holds a lifetime marker for the source panel only. The chain handles keyboard activation independently of background clicks. The Mixer owns its source and destination until release or cancellation. Validate the project, revision, current row and pending drafts before publication. Do not let a late pointer release turn cancellation into a move.

## Risks and verification

Distinguish a valid transfer from Escape, loss of the pointer gesture and a change during the drag. Check the project, selection, clipboard and history independently. Separate simulated events from physical device behavior.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.
