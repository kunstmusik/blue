## Electron UI reference

Compare `packages/blue-app/src/main/disk-render-command.ts` and `packages/blue-app/src/renderer/components/settings/DiskRenderSettings.tsx` at `bacd7e5cc`. Electron selects a Program Settings format. GPUI uses the destination suffix in its existing native picker and keeps the progress dialog layout. Capture or inspect the configured format and its output path behavior.

## Design

Keep render setup owned by the existing job. Choose a supported container before launching the engine and validate bytes in staging before no-clobber publication. Freeze and the internal Audio File Player continue to use WAV. Raw commands and external-player selection remain separate host work.

## Constitution and license review

Original code and tests in the existing desktop and portable scopes. No new dependencies, production Node use or bundled assets.
