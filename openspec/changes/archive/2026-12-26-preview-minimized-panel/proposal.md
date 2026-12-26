## Why

A composer who opens a collapsed tab to check Output can lose Score space when the entire bottom group reopens. The existing minimized rail can already lend one panel to an overlay, but leaving by keyboard or switching windows can leave it covering the Score. Phase 246 makes these temporary visits predictable.

## What Changes

- Preview only the activated tab of a collapsed auxiliary group. Keep the group collapsed and the underlying layout stable.
- Hide the preview when focus leaves it or the owning window, respecting owned controls, prompts and draft validation.
- Keep pinning one panel, restoring the group, closing and floating distinct from previewing.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Specify single-panel preview and dismissal across collapsed dock and minimized rail presentations.

## Impact

GPUI workbench presentation, focus routing and regression tests. No project, engine, dependency or layout format changes. Phase 245 owns label orientation and sizing.
