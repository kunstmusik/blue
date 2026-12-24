## Context

Electron's `openExampleProject` keeps a managed library in its user data folder. The first use offers a copy. Later uses compare the bundled files with the copy, offer an update and keep files that the user changed. The file selector starts in the copy, and only a file inside it is accepted. The library has staged generations, a journal and recovery.

GPUI shows a list of 31 paths from `assets/examples.txt`, reads the file from the application and opens an unsaved draft.

## Decisions

### The user's copy

- The examples are copied to `examples` in the folder that `config_dir()` gives. Electron's library is separate and stays untouched.
- The first use copies without a question. The copy is in Blue's own folder and replaces nothing. Electron asks first.
- Files are staged beside the destination and moved into place when all are written. A failed or interrupted copy leaves no partial library and is tried again at the next use.
- A record beside the library keeps the hash of each bundled file as it was copied.
- Copying and hashing run away from the interface.

### Updates

When the bundled files differ from the record, Blue asks **Update Examples** or **Keep Current**. Keep Current is remembered for that bundled version. An update follows Electron's result for each file:

- A new bundled file is added. A name that the user already uses is left alone.
- A file that still has its recorded hash is replaced.
- A file that the user changed or deleted stays as the user left it.
- A file that Blue no longer bundles stays.

Each file is replaced atomically, and the record is written last. An interrupted update is therefore finished by the next one, without Electron's journal and generations. An open project from the library is a user file. If the disk copy changes, the existing changed-file rule at Save applies.

### File selector

- The selector starts in the library and shows `.blue` files. Another folder is allowed, because the file then opens as any other project does. Electron refuses it.
- GPUI's selector takes no starting folder or file filter. `rfd` 0.18.0 (MIT) offers both on macOS, Linux and Windows. It is used here alone. Platform code by hand is rejected under the cross-platform service rule. The change needs the owner's approval for this dependency, and its features must bring in no GTK package on Linux.
- Until it is approved, only the library and the package contents can be built.

### Opening

The chosen file opens through the ordinary project open, with its path, recent projects entry, Save and Revert. Script permission stays as for any project. The draft path for examples and the list dialog are removed. The welcome screen uses the same command.

### Examples with their own licenses

The bundle gains the 36 projects of `pieces` and the files they use, with `THIRD_PARTY_NOTICES.md`. The project owner approved this on 2026-12-23. Gyre is CC BY-NC 3.0 and Triune is CC BY-NC-SA 3.0, so a commercial distribution needs separate permission. The notice file is copied to the user's library too. The `LICENSING.md` row and the packaging check name them.

## Failure handling

- No bundled examples: the existing library opens, or a message says that none were found.
- No space, no permission or an unsafe entry such as a link in the library folder: a message names the path, and nothing is changed.
- A cancelled selector changes nothing. A stale reply after the window changed is ignored.

## Electron UI reference

- Source: `packages/blue-app/src/main/open-example-project-flow.ts` and `packages/blue-app/src/main/example-library/service.ts`
- Revision: `fff17d9bf`
- Capture baseline: the update question in the dark theme at 100% zoom. The file selector belongs to the system.

## Testing

- First copy, interrupted copy, second use without a copy, and an unwritable folder.
- Update of new, unchanged, edited, deleted, colliding and removed files, Keep Current, and an interrupted update.
- Links and paths that leave the library.
- Open, Save, reopen and Revert of an example with an audio file.
- Every bundled project in the catalog exists, opens and has its assets and notices.

## Constitution and license review

- Principle IV: opening an example runs no script and no audio.
- Principle VI: the terms above are recorded with the bundle.
