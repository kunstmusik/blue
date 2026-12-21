## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvas.tsx` and `packages/blue-app/src/main/main.ts` at `bacd7e5cc`. Capture or inspect the Export command for one selected non-Instance, non-AudioClip SoundObject. The native picker and its result are verified separately from context-menu styling.

## Design

Use the existing standalone serializer for the scoped placement. Validate the originating project and selection after the picker and before atomic no-clobber publication. A cancelled picker changes nothing. BAR and automatic subdivision remain anchored to each meter segment. Host-assisted duration is a separate measurement lifecycle.

## Constitution and license review

Original code and tests in the existing desktop and portable scopes. No new dependencies, production Node use or bundled assets.
