## Context and checks

Phase 11 covers starting, opening, saving and closing in GPUI. The constitution review before research and after design keeps canonical data in the portable document, file staging in the desktop and durable edits in ProjectHistory. This uses original GPL-3.0-or-later code and an original Blue template under the existing license and component notices. The macOS veto uses [objc2 0.6.5](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md), already locked via GPUI. MIT is compatible with this GPL scope. Keep its notice in the local bundle. No new schema, serialized extension or external execution mechanism.

Java Blue `3ca3f40579c48a023299a68130d8ab6b9e950974`, `blue-projects/.../BlueProjectManager.java`, creates new projects, sends a first save to Save As, adds the extension and updates the project directory after writing. Electron `d88265794`, `packages/blue-app/src/main/application-menu.ts`, exposes New, Open, Close, Save and Save As. The Rust app keeps its explicit editing contract for existing projects. The starter provides one directly editable musical example because the desktop cannot yet insert instruments or score objects. The CSD demo stays available separately.

## Decisions and lifecycle

- New and Open create independent windows. Each Workbench owns its player and Preview. Its history owns the only mutable document. Opening a bad file produces diagnostics in the new window. The launching window remains available. No global quit shortcut may bypass project close guards.
- Use native GPUI dialogs. Limit selection to .blue paths and create missing extensions at the desktop boundary. A pending picker belongs to its originating window. A late result cannot write after the window or its captured edit state changes. Cancellation makes no edit. Do not enable Java on New, Open or retarget.
- Apply the live draft through the normal patch before writing, preserving undo after a failed write. First Save and Save As stage canonical XML beside an unused destination, flush and publish without clobber. This intentionally restricts replacement compared with Java. Use ordinary Save to replace the original under its existing byte and metadata checks. Only successful publication updates the baseline, path and title. Moving a project stops playback and refreshes generation. Media stays in place and relative resources resolve from the new project location.
- Save of raw Csound buffers, reopening recent projects, automatic asset relocation and external command permissions remain out of scope. Independent workbench windows provide the first editing workflow while a richer project navigator is pending.

## Close and cancellation review

| Event                                    | Owner and outcome                                                                                                                                                                                                               |
| ---------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Open or Save As requested                | Workbench owns one pending picker. The save prompt also captures revision and draft values in Preview.                                                                                                                          |
| Cancel, stale answer or failed selection | Clear the pending state. A closed workbench cannot consume the answer. A changed draft cannot be written.                                                                                                                       |
| Commit followed by save                  | Cancel old generation and audio before file I/O. With no edits, only successful Save As invalidates playback.                                                                                                                   |
| Close or Quit                            | Each window checks its project or standalone source. Confirmation is bound to the captured draft. Cancel leaves that window open.                                                                                               |
| macOS application termination            | The platform delegate asks before terminating. Cancel that request and queue the same close guards. After the final close, remove the veto and request ordinary termination. Forced process exits remain outside this contract. |

The pinned GPUI 0.3.0 backend only receives `applicationWillTerminate:`, too late to protect edits from Dock Quit. Install the optional `applicationShouldTerminate:` method on its own application delegate before it is instantiated. Never replace another implementation. Recheck the selector and return ABI on upgrades.

## Verification

Exercise native picker simulations and focused editor shortcuts in GPUI. Use disposable files for collisions, dirty history and save/reopen. Check the app build, zoom, document lifecycle, OpenSpec and repository hygiene. Record desktop evidence and remaining interactive checks with the capability.
