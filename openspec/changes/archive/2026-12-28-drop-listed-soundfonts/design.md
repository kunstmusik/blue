## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/tools/SoundFontViewerPanel.tsx` at `1b733fb30`.

The two dark utility panels use a file tree and a SoundFont header chooser. The Electron reference supports file drop on that header. Capture the receiving title, hint and loaded preset list with matching dark viewport and zoom when available.

## Design

Electron supports file drop on the SoundFont header and opening an SF2 from File Manager. Compare the two panels and receiving drop area with matched captures. GPUI uses a typed File Manager payload for in-app drag. Inspect the listed regular file on the bounded viewer worker and reject stale results.

## Constitution and license review

Existing source license and dependencies. No new assets, runtime, packaging or production Node requirements.
