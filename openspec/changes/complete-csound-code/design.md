## Context

`apps/blue-gpui/src/csound/completion.rs` offers UDOs of the instrument, effect, project and code, local variables and Blue names. The scanned opcode list and the table of categories and manual pages come from `add-csound-opcode-catalog`. Electron completes a fixed opcode catalog with bundled descriptions and syntax lines. It does not complete widget keys. Java Blue does.

## Decisions

### Opcodes

- The rows come from the same list as the Opcodes menu. Completion never waits for a scan. Until a scan succeeds, the bundled names are offered.
- A row inserts the opcode name alone. Csound's type codes are not valid arguments, so inserting a form would leave code that does not compile.
- The popup shows generated information: every form that the installed Csound accepts, and the category.
- UDOs, local variables and Blue names stay ahead of opcodes with the same prefix.
- An empty prefix offers no opcodes, because the list has more than a thousand rows.

### Widget keys

- After `<`, the editor offers the replacement keys of the widgets in the instrument or effect that owns the code, next to the Blue variables. A widget with several keys offers each of them.
- The keys come from the same typed source as code generation, so completion cannot offer a key that generation does not replace.
- Another instrument's or effect's keys are never offered. An unsaved effect draft uses the draft's own interface.
- The existing check that tells a placeholder from a less-than sign also applies to keys.

### Manual help

- The editor's help first looks for a visible UDO or Blue name. For an opcode with a known manual page it then reads that page.
- Blue reads a page only when the user asks for help on an opcode. Typing, moving through the completion list and opening a menu send nothing. The request has no project text, name or identity. The manual's server sees the page name and the computer's address.
- The address is built only from the saved manual address and a page name in the table. Code in a project cannot choose an address.
- An `https:` page is read with `ureq`, which Blue Share already uses, with a time limit, a size limit and no redirect to another host. A `file:` page is read directly with the same size limit and must be inside the manual folder.
- The page's article is reduced to headings, paragraphs, lists, tables and code as plain structured text. Scripts, styles, images, forms and embedded content are dropped. Links are shown as text, except one Open Manual link that uses the existing command.
- Help waits up to one second for the page and then shows the generated information. A page that arrives later is kept for the next request. Changed text, focus or manual address discards the reply.
- Pages are kept in memory for the session with a fixed total size. Nothing is written to disk. A failed page is tried again after a minute.
- A Read Opcode Help from the Manual setting is on by default on the General page. While it is off, Blue sends no request. The project owner approved the request and this default on 2026-12-23.

### Completion popup

The Kit popup fixes the information of each row when it opens, and replacing the rows moves the selection back to the first one. The popup therefore shows generated information, followed by the manual's first paragraph when the page is already in memory. It does not change while it is open.

### Licensing

The Csound manual is under the GNU Free Documentation License. Blue displays the page that the user's address serves and does not store or distribute it. No manual text enters the repository, tests or packages. Tests use invented pages.

## Failure handling

- No connection, a missing page, a page without an article, a large page or an invalid address: help shows the generated information and one line that says the manual could not be read. No dialog appears.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/editors/{csound-java-blue-completions.ts,csound-opcode-help.ts}`
- Revision: `fff17d9bf`
- Capture baseline: the completion list for `osc` and the help of `oscili`, in the dark theme at 100% zoom.

## Testing

- Opcode rows, order, prefix, fallback, stale scan and insertion with one undo.
- Widget keys of each widget kind against code generation, scope between owners, effect drafts and comparison expressions.
- Pages from a local test server and a temporary folder: success, time-out, late reply, redirect, size limit, missing article, hostile markup and folder escape.
- A count of requests shows that typing and completion send none.
- Completion rows for a full catalog stay within the existing keystroke budget, measured by work counts.

## Constitution and license review

- Principle IV: no script or audio runs.
- Principle VI: no manual text is copied. The HTML reader must be a package that the desktop already contains, or an extra dependency needs approval.
