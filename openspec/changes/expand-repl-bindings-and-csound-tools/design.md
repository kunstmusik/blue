## Context

Consoles run only with the script permission of `add-script-permission-prompt` and an editable project. Electron builds the bindings in `packages/blue-app/src/main/repl-console-coordinator.ts` as a JSON copy: properties, global orchestra and score, tables and scratch pad. It does not expose the Score and changes to the copy never reach the project.

## Decisions

### Read-only copy

The desktop builds the binding data from the committed document at each evaluation. The host receives it as data and creates the objects in the runtime. Project text is never placed in source code. Changing a binding in a console has no effect on the project, as in Electron. Names, fields, nesting and the trailing separator of `blueProjectDir` match Electron, including an unsaved project. One case has no counterpart: Electron opens an example as a saved copy, while GPUI keeps an example or import without a file. GPUI then gives no `filePath` but still gives the source folder as `blueProjectDir`.

The data has a size limit. Over the limit, evaluation is refused with a message instead of being cut. A result that belongs to an earlier project session is discarded.

Consoles do not run Process on Load by themselves. This is an existing difference from Electron.

### Insertion menus

The menus use Electron's grouping, order and text. Inserting replaces the selection and is one undo step. The entries are absent in editors that are not Csound and disabled in read-only editors.

Machine code, External objects, the snippet editor and the read-only generated views do not have the menu yet, unlike Electron. In a dialog only the Blue submenus appear, because the Code Repository chooser cannot open over a dialog.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/editors/CsoundEditorContextMenu.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the context menu with the Blue Variables submenu open, in the dark theme at 100% zoom. The operating system draws this menu in GPUI, so its capture needs the running application.

## Testing

- Differential test: one fixture project produces the same binding JSON in both applications.
- Runtime tests: hostile project text stays data, changes do not reach the project, size limit, stale session.
- Editor tests: disabled states, insertion and undo.

## Constitution and license review

- The JavaScript console keeps its bounded runtime without modules or host services. The bindings are plain data.
- All three consoles keep the existing script permission prompt.
- Menu tables come from existing project sources. No manual text is copied. No dependency, asset or C++ source changes.
