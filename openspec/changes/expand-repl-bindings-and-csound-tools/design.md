## Context

Consoles run only with the script permission of `add-script-permission-prompt` and an editable project. Electron builds the bindings in `packages/blue-app/src/main/repl-console-coordinator.ts` as a JSON copy: properties, global orchestra and score, tables and scratch pad. It does not expose the Score and changes to the copy never reach the project.

## Decisions

### Read-only copy

The desktop builds the binding data from the committed document at each evaluation. The host receives it as data and creates the objects in the runtime. Project text is never placed in source code. Changing a binding in a console has no effect on the project, as in Electron. Names, fields, nesting and the trailing separator of `blueProjectDir` match Electron, including an unsaved project.

The data has a size limit. Over the limit, evaluation is refused with a message instead of being cut. A result that belongs to an earlier project session is discarded.

Consoles do not run Process on Load by themselves. This is an existing difference from Electron.

### Open Manual

The opcode at the caret is found with the lookup that completion uses. Its page opens through the same path as the existing manual command: the local book when it has the page, otherwise the public manual page in the browser. The address is built from known opcode names only, so editor text cannot form an arbitrary address. The entry is disabled when there is no known opcode.

### Insertion menus

The menus use Electron's grouping, order and text. Inserting replaces the selection and is one undo step. The entries are absent in editors that are not Csound and disabled in read-only editors.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/editors/CsoundEditorContextMenu.tsx`
- Revision: `fff17d9bf`
- Capture baseline: the context menu with one insertion submenu open, in the dark theme at 100% zoom.

## Testing

- Differential test: one fixture project produces the same binding JSON in both applications.
- Runtime tests: hostile project text stays data, changes do not reach the project, size limit, stale session.
- Editor tests: opcode lookup, disabled states, insertion and undo.

## Constitution and license review

- The JavaScript console keeps its bounded runtime without modules or host services. The bindings are plain data.
- All three consoles keep the existing script permission prompt.
- Menu tables come from existing project sources. No manual text is copied. No dependency, asset or C++ source changes.
