## Context

A project that requests local media copies should be able to import a Track recording without relying on the original path.

## Goals / Non-Goals

Respect the saved project's copy preference for Score Track media selection and record the resulting project-relative path. Exercise identical and different collisions, unsupported sources, cancellation, failure, undo and reopen.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Keep host copying and staged cleanup separate from project history. Use the existing native picker and Score presentation. No automatic moving or deletion of existing media.

## Risks / Trade-offs

Existing destination — When a different file occupies the intended path, import preserves existing content and selects a distinct name.

History — When the user undoes and redoes an imported recording, the media stays available for replay.

Failure — When preparation fails, the project and unrelated files remain unchanged.

## Constitution and license review

Original GPL-3.0-or-later work. Reuse same-file 1.0.6 (https://github.com/BurntSushi/same-file, MIT or Unlicense) from the locked dependency graph for host file identity. Preserve license inventory and bundled notices. No Node, Electron, packaging helper or service expansion.
