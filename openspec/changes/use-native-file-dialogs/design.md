## Context

Blue calls GPUI's `prompt_for_paths` in 20 places and `prompt_for_new_path` in 8. About 180 test lines simulate the answers through GPUI's test platform. An [upstream pull request](https://github.com/zed-industries/gpui/pull/885) adds a starting folder and was unreviewed on 2026-12-23. A type filter was [requested](https://github.com/longbridge/gpui-kit/issues/4962) without a pull request.

## Decisions

### One module

`file_dialog.rs` takes the owning window, the kind of dialog (open files, open folder or save), title, types, starting folder and suggested name. It returns the same result as today: paths, cancelled or an error. Every caller uses it, and no other file names `rfd` or GPUI's prompts. Blue can therefore return to GPUI when it has both features.

In tests the module calls GPUI's prompts, so the existing simulated answers keep working. It also records the request, so that tests can check types and folders.

### Starting `rfd`

- `AsyncFileDialog` with the owning window as parent. The blocking interface is not used.
- The parent handle is taken while the window is borrowed. The dialog itself starts from a main-thread task after GPUI has released its state. Users of GPUI Kit have reported a [panic](https://github.com/longbridge/gpui-kit/issues/1352) when a dialog runs inside an update.
- `default-features = false` with `xdg-portal` and `wayland`. GTK stays out of the build. On Linux `rfd` loads `libdbus` at run time and falls back to `zenity`.

### Types

- Each dialog gets Electron's names and extensions where Electron has the same dialog, and the types that its reader accepts otherwise.
- Extensions match without regard to case.
- An All Files choice appears where Electron has one. macOS shows no type menu in an open dialog, so such a dialog accepts every file there.
- The readers keep their own checks. A type filter is no validation.

### Starting folder

- A save dialog keeps the folder and name that it uses today.
- An open dialog starts in the folder of the current value, when it has one, or otherwise in the folder last used for that kind of file in this session, or in the project's folder. Without any of these the system decides. Nothing is saved to disk.
- A folder that does not exist is left out. The path is made canonical, and a Windows path loses its `\\?\` prefix, because open `rfd` reports describe folders that are ignored otherwise.

### Save

The existing rules for extensions, existing files and links stay. A suffix added by the system dialog is not added again.

## Failure handling

- Cancel changes nothing, as today. A stale reply is discarded by the existing owner checks.
- `rfd` returns the same answer for Cancel and for a dialog that could not be opened. On Linux without a portal and `zenity`, the dialog would silently not appear. Blue checks for this case first where it can, and shows the message that GPUI shows today.
- `rfd` can panic on macOS when the system returns no panel ([report](https://github.com/PolyMeilex/rfd/issues/259)). One reported cause is an application bundle without an identifier. The packaged application is checked for its identifier. This remains a known risk.

## Electron UI reference

- Source: `packages/blue-app/src/main/main.ts`
- Revision: `fff17d9bf`
- Capture baseline: the dialogs belong to the system and are outside renderer capture. The titles, types and starting folders are compared in a table of all 28 dialogs.

## Testing

- The existing picker tests through the module.
- Types and starting folder of each dialog against the table.
- Starting folder: missing, relative, linked and Windows forms.
- A source check that no other file calls GPUI's prompts or `rfd`.
- By hand on macOS: open, filter, folder, save, cancel, a second use and a closed parent window. Linux and Windows need the owner.

## Constitution and license review

- Platform review: `rfd` is maintained, covers macOS, Linux and Windows, and avoids platform bindings by hand. GPUI's dialogs lack both features.
- Principle VI: `rfd` is MIT. Its license text enters the notices, and `rust/licenses/gpui.json` records it and every package that it adds.
