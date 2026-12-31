## Electron UI reference

Compare `packages/blue-app/src/shared/workbench-menu.ts`, `packages/blue-app/src/main/application-menu.ts` and `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` at `6023eadc5`. Match captures of the 26 shared panels on a read-only copy of the same sine study at 1200 × 768 / 100% and 900 × 650 / 120%. Inspect startup shell and visible, empty or unavailable states under dark macOS at 2×. Observe Electron native menu routes and its minimized rail, and simulate the corresponding available GPUI shortcuts.

## Design

Combine the source-backed panel audit with a Welcome-to-audio regression. Use disposable projects, simulated input for GPUI, an offscreen renderer and the same project for comparable visible states. Actual audio tests use a scoped native engine and null audio, and record teardown, WAV content and known gaps separately.

## Constitution and license review

The checks and original test code use established component licenses and the repository’s checked-in inputs. No dependency, runtime, payload, build packaging or Node policy change.
