## Context

Electron packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx adds Sends at the end of the selected chain. Electron Move chooses a destination chain and drag can choose gaps. Rust also offers explicit Move positions for keyboard users and asks before removal to protect edits. Electron Delete removes the entry immediately. MixerSendDialogs.tsx edits amount as a percentage. Channel faders use dB.

## Decisions

Use the committed Mixer model and existing controls. Distinguish a stable owner that moves from a newly allocated copy. Check visibility and command ownership at the focused chain, project history after publication and ordinary text editing.

## Risks and verification

Check before, between and after distinguishable rows, cancellation and unrelated shortcuts, Undo, Redo, dirty state and selection. Verify amount and fader commands separately. Keep Send drag and drop cancellation and measured live sound in later slices.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.
