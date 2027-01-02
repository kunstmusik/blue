# Blue desktop workbench

This is the main Blue application, built with Rust and GPUI. Use it to edit
projects and standalone Csound text and play either through Blue Engine.
For a prebuilt version see [test installers](packaging/README.md).
See the [desktop workbench specification](../../openspec/specs/desktop-workbench/spec.md)
and [Rust data library](../../rust/README.md) for supported behavior.

[Run](#run) · [Projects](#work-with-projects) · [Recovery](#recover-unsaved-work) · [Score](#browse-the-score) · [Audio](#play-audio) · [Script permissions](#allow-project-scripts) · [Checks](#checks) · [Verification records](../../openspec/specs/desktop-workbench/evidence.md#desktop-verification-index)

## Run

With rustup first on your PATH, run Cargo in `apps/blue` to select the
[pinned desktop toolchain](rust-toolchain.toml). The desktop build needs a C
compiler for QuickJS and native GPUI tools. On macOS install Xcode with Metal
support. On Windows use the MSVC toolchain and Windows SDK. On Linux see the
[desktop CI packages](../../.github/workflows/desktop-checks.yml), including
ALSA, Fontconfig, Wayland, XCB and xkbcommon development headers.

```sh
cargo run --locked
cargo run --locked -- ../../rust/fixtures/sine.blue
cargo run --locked -- --edit-project /path/to/study.blue
```

These commands launch Welcome, open a read-only example or edit a project,
respectively. See [Play audio](#play-audio) for the separate engine setup.
The app itself builds without pnpm. For [cross-workspace checks](../../rust/README.md#run-from-the-repository-root)
and mixed rustup and Homebrew installations, the root scripts also select
the matching toolchain.

```sh
pnpm rust:ui
pnpm rust:ui rust/fixtures/sine.blue
pnpm rust:ui /path/to/piece.csd
```

For a bug report, open **About Blue** or copy the startup line from the
terminal. Both show the version, Git hash, build mode, platform and architecture.
The first 12 digits identify the commit at build time. Local edits are not
reflected in that hash. Builds without Git metadata show `unknown`. If you
add Git metadata to an existing source archive, run `cargo clean -p blue-gpui`
from `apps/blue` before rebuilding to refresh the cached revision.
Normal launches write this line to standard error. Command-line compilation
and package probes keep their existing output.

## Repeat desktop visual checks

For the 296-state zoom and text matrix, use the [rendered typography audit](audit/README.md). It separates actual font selection and paint attempts from visible pixels. The smaller panel comparison remains available below.

On macOS with an active graphical session, use the pinned toolchain from the repository root. Keep the executable named `Blue` so macOS identifies the application correctly. The older `blue-gpui` development executable may still exist in a reused target directory.

```sh
node rust/toolchain.mjs gpui build --locked --features visual-audit --bin Blue
capture=$(mktemp -d /private/tmp/blue-views.XXXXXXXX)
HOME=$(mktemp -d /private/tmp/blue-home.XXXXXXXX) apps/blue/target/debug/Blue --visual-audit "$capture"
wc -l "$capture/capture.tsv"
node rust/toolchain.mjs gpui build --locked --bin Blue
```

Use a new absolute empty directory each time. A failure may leave partial images. Only a successful run publishes the 55-line manifest, including its header. The tool checks effective zoom, active panel, command dispatch, nonuniform pixels and dimensions. It uses temporary settings, a copy of the sine fixture, offscreen native windows, no library helper and an isolated File Manager home. Libraries therefore shows unavailable storage. The earlier four-root comparison used a disposable database. This opt-in feature is excluded from ordinary builds.

For paired script samples, use `--script-audit` in place of `--visual-audit` above. Run `node rust/parity/desktop-audit/scripts.mjs "$reference"` with another empty absolute directory for the Electron renderer. The four views compare the same 500-unit editor in dark windows at 1200 × 900 and 900 × 768, 100% zoom and 2× scale. Neither editor runs the sample code.

Compare both directories with [the panel review](../../openspec/specs/desktop-workbench/panel-review.md). In Electron use a fresh disposable profile, Reset Windows, dark appearance, the same project, and the Window commands. Match logical content sizes 1200 × 768 at 100% and 900 × 650 at 120%. Compare the same selection, content, display scale and runtime state. Inspect text baselines, cut-off controls, dividers and focused tabs. Record differences in the capability evidence. A manifest alone cannot verify the resulting pixels, keyboard behavior, native menus or physical displays.

Run `pnpm rust:ui:verify` for the independent checks on toolbar and ruler bounds, zoomed dock menus, accessible names, toggle states and the keyboard path to dock commands. These run without refreshing a visual baseline.

## Blue Share

From an editable project choose **Tools → Blue Share**. Choose Instruments, Effects or SoundObjects. Use **Import** to browse the latest submissions or a category, check the author and description, and add an independent copy to the user library. This uses the existing library database and does not edit the project.

Use **Manage** to sign in for this app session. **Export** prepares a saved user library item. Choose a category, review the public description and confirm before publishing. Remove only your own submissions from **Manage** after checking the selected item. If delivery is uncertain, refresh My Submissions for that resource type and load through the final page before deciding whether to retry. **Sign Out** clears the local session.

## Library storage

In an editable project use **Window → Properties → Libraries** for the shared user tree. Search or filter by type and select an item to inspect it. Open **Project SoundObjects** with **F4** to inspect definitions stored in that project. Both panels can float. Opening the user panel starts the native library service and can trigger migration. Opening Project SoundObjects alone does not start it.

Select a direct PianoRoll in Project SoundObjects to edit its notes in Library Item. Undo and Redo operate on the roll while you edit. **Next Draft** returns to a parked edit. **Save** in Library Item updates all linked Instances together as one project action. Independent copies keep their own notes. Save the project separately to write the file. Changes to linked Score phrases are heard on the next Play.

Use the user tree’s context menu to create a folder, rename, duplicate, move, reorder or delete an entry. Cut waits for Paste. Use **Save** in Library Item to write an edited resource to SQLite. **Revert** reloads its saved revision. Selecting another item keeps a dirty draft in this window. Use **Next Draft** to return to it.

Select a PianoRoll in the user library to edit notes in the **Notes** tab. It uses its own beat grid. Undo and Redo stay local while you work in that grid, even with no more edits to undo. Save updates the library entry only. Earlier copies in projects stay independent. If another window saved first, you can keep your draft open or reload the saved revision. A conflict never triggers an automatic retry.

In a user BlueX7, choose **Algorithm**, enter **Key Transpose** in semitones (−24 to +24) and set **Feedback** from 0 to 7. Automated values are read only. Save stores these values and comments together. Previously inserted instruments retain their own settings. At high zoom, scroll to the field, then use Cmd/Ctrl+S to save without leaving it.

In a user GenericScore, choose **Test** or press Cmd/Ctrl+T in the code editor to inspect generated score text. Test uses your pending values in a temporary score at beat zero. It leaves the saved library item, project and playback alone. Use **Cancel Test** while it runs, or Escape to return from the result. If you edit and test again before the first calculation finishes, Blue shows only the latest requested result. The XML tab still shows the saved resource.

In a user BlueSynthBuilder instrument or an effect with controls, open **Interface** to adjust a manually bound knob. Drag or use the keyboard. Escape cancels a drag. While the knob has focus, Undo and Redo stay with this item. Save writes the knob changes, item text and private opcode edits together. Revert reloads the saved item. Your current project and previously inserted copies keep their sound. Insert the saved item again to use the new values. Automated and unbound knobs and other control types are read-only here.

For a user BlueSynthBuilder instrument or effect, open **UDO** and select an existing declaration. Arrow keys select a row and Enter focuses its editor. **Code** and **Comments** belong to that declaration. The parent Comments tab is separate. Save publishes the changed item fields and all private code together. Revert discards them together. Names, signatures and order are read-only here. A project copy changes only when you explicitly edit that copy.

Before closing, reverting or quitting, Blue counts the current editor and
any drafts parked in that project window. **Save All** saves them one at a
time. A conflict stops the operation. Changes already saved stay saved.
**Discard** drops these drafts even if you later cancel the separate project
decision. **Cancel** on the library prompt keeps the drafts. Save shared
project definitions in the project file after applying them. Project Save and Undo are independent of these operations. The XML tab shows the saved source.

Copy a stored item and paste it into the corresponding UDO list, Orchestra arrangement, mixer chain or Score layer. You can also drag a loaded row onto the destination. If the row is still loading, retry the drag or use Copy. Escape cancels the drag or a pending Copy in the tree. A successful Copy stays independent of later library edits. Selecting a row keeps keyboard focus in the tree. Activate Library Item to edit with the keyboard. Inserting a library effect enables it. Dragging an existing project insert preserves bypass.

Drag a Library effect to the upper half of a Mixer effect or Send row to insert before it. At the midpoint or below, the copy follows that row. The highlighted edge shows the insertion position regardless of selection. Drop in empty chain space to append. With a Library effect copied, right-click a row and choose **Paste Library Effect Before**, or focus the chain, select a row and press Cmd+Shift+V on macOS or Ctrl+Shift+V elsewhere. Ordinary Paste still inserts after the selected row.

Copy in the other direction to store an independent item. Cut in the user tree moves within that store. For shared SoundObjects, use **F4**. Paste into that panel to create a definition. Paste a definition into Score and choose **Copy Instance** to follow future edits or **Copy Independent** for a separate object. Project-bound dependencies can limit these choices. Saving an edited definition changes the project through Undo history. Save the project to persist it.

Libraries share Electron’s `Blue` userData directory. The Rust host opens
`blue_libraries.sqlite` directly using its native repository and the same
schema and migration rules as Electron. The same directory holds
`blue-libraries-state.json` and the startup and lifetime coordination files
(`.startup.sqlite` and `.lease.sqlite`). Preserve these files while either
app is open. Quit older Electron builds before migrating or recovering a
profile. Those builds do not take the new locks. Java import reads the four
legacy sources in `~/.blue` and preserves the originals.

Use the Libraries menu to review a file import or a Java configuration
directory, or export the current type or all four libraries. Check target
paths before confirming. Save or revert pending Library Item edits first.
If another window saved the item, Cancel keeps your draft. Resolve conflict
lets you reload the latest saved version and discard your draft. Saving a
user library item writes to SQLite independently of saving the project.

If opening fails, retry after closing other clients. For a damaged database
you can restore a backup or create a fresh library after confirmation.
Recovery preserves the damaged files. To import Java libraries again,
use the directory import action after recovery.

Unified Libraries and Blue Share run natively in Rust inside `blue-host`
(`unified-library` feature) with no Node.js runtime or external helper required.

For a disposable profile set **both** `BLUE_VERIFY_USER_DATA_PATH` and
`BLUE_LIBRARY_LEGACY` to separate absolute temporary directories. The
first redirects the database and sidecar. The second redirects legacy XML
discovery. Never use the normal profile for manual migration tests.

The storage protocol limits each UTF-8 message to 16 MiB. Larger existing
payloads remain on disk and cannot be inspected through this client.
After a lost write reply, reopen and verify the item before retrying.

## App zoom

Choose **View** in the menu bar. On macOS use
**Cmd +**, **Cmd −** and **Cmd 0** for Zoom In, Zoom Out and Actual Size.
Use **Ctrl** on other platforms. Each step changes the zoom by ten percentage
points, from 50% to 300%. Actual Size returns to 100%.

App zoom leaves project data, local magnification and undo history alone.

Blue stores the percentage in `Blue/zoom-percent`
under the user's configuration directory. On macOS this is
`~/Library/Application Support`, on Windows `%APPDATA%` and elsewhere
`$XDG_CONFIG_HOME` or `~/.config`. Missing or invalid values start at 100%.
A failed save prints a diagnostic and keeps the selected zoom for this session.

## Fonts and project text

Blue loads the original Java Blue Roboto family and a separate Latin
Roboto SemiBold face for tabs into GPUI before opening the first window. No system installation is required. Code and engine
output keep the separate monospace font. Project-authored BSB fonts stay
in the document. See the [font checks and remaining BSB work](../../openspec/specs/desktop-workbench/evidence.md).

## Work with projects

Launch without a path to see the welcome screen. Choose **New Project**,
**Open a .blue Project**, or a name under **Recent Files**. The project opens
for editing in the same window. Opening a project here allows no scripts by itself.
Cancelling the picker or choosing an unreadable file leaves the screen open.

You can select several projects at once. Blue asks about recovery copies
and reports errors one file at a time. When a project is already open,
Blue tells you if it is in this window or offers to switch to its window.
For a different project, choose **Open in New Window** or **Replace
Current Project**. Replacement checks for unsaved work first. From Welcome,
the first project opens directly. **File → Previous Project** and **Next Project**
cycle through project windows and skip detached panels.

Set **Settings → General → Work Directory** to choose a default folder for
Open and Save As. Use a full path, or leave it blank. The project’s own
Save As suggestion, a recovery location and the current session’s last
project folder take precedence. This setting does not authorize audio or scripts.

**Recent Files** appears after the first successful editable open or save.
It shows up to ten distinct project paths, newest first. Move over a row and
choose **×** to remove it from the list. The file stays on disk. Read-only
previews, Csound files and unnamed projects stay out of this list.
The desktop stores paths in `Blue/recent-projects` in the same
configuration directory as [app zoom](#app-zoom).

**New Project** starts **Untitled** with one blank Track and an empty arrangement.
Use **Orchestra** to add an instrument and the **Score Manager** gear on the ruler to
organize groups and layers. Right-click a layer for **Add SoundObject**.
The sample in `samples/Untitled.blue` has a five-note score and a quiet
sine instrument for trying playback. The sample scales its score to four beats. Changing a single note's duration
can change its share of the phrase while the overall length stays fixed.

| File command  | macOS       | Windows and Linux |
| ------------- | ----------- | ----------------- |
| New Project   | Cmd+N       | Ctrl+N            |
| Open…         | Cmd+O       | Ctrl+O            |
| Save          | Cmd+S       | Ctrl+S            |
| Save As       | Cmd+Shift+S | Ctrl+Shift+S      |
| Close Project | Cmd+Shift+W | Ctrl+Shift+W      |
| Close Window  | Cmd+W       | Ctrl+W            |

On macOS, use **File** in the system menu bar. On Windows and Linux, use
**File** in the menu row above the transport. In very narrow windows the
row collapses to **Menu**.
From an open document, **New Project** creates a separate window.
You can launch Blue with several local paths or file URIs. Relative paths start
in the caller’s working directory. Supply runtime options for one project at a time.
Opening a positional `.blue` path from the command line remains read-only unless you add
`--edit-project`. The default layout shows Project Properties for read-only projects
and Score for editable projects. The File menu opens projects for editing without allowing any scripts.

To generate the full project's disk CSD without opening a window, use
`Blue --compile piece.blue --output piece.csd` or `Blue -c piece.blue -o piece.csd`.
Omit the output option for a sibling `.csd`. Choose a new file in an existing
directory. This command will not replace a previous export. Script and media
access still require explicit options on this invocation.

**Close Project** returns to Welcome if this is the last project. **Close
Window** closes the window. When a project has edits, choose **Save**,
**Don't Save** or **Cancel**. **Quit** asks about one project at a time,
including edits in its detached panels. Cancelling or failing to save
stops Quit. Projects already closed stay closed.

In Linux prompts, use **Tab** and **Shift+Tab** to move between choices.
**Enter** or **Space** activates the highlighted choice on release. **Escape**
chooses Cancel when available. Use **Page Up** and **Page Down** for long messages.

The first Save and **Save As** require an unused filename. Blue adds `.blue` if
you omit the extension. After success, ordinary **Save** updates that file.
Save As keeps undo history, leaves playback running and turns off any Java
opt-in. A running pass keeps the folder it was compiled in, and the next Play
uses the new one. Save As leaves external resources in place. Check relative paths when changing directories.
If a saved file has changed outside Blue, use Save As to keep a separate copy.

### Recover unsaved work

After a project change reaches Undo History, Blue waits about three seconds
for a pause before writing a private copy in the Blue profile's `Recovery`
folder. Continuous edits schedule a snapshot after about fifteen seconds.
A slow write can take longer. Unapplied text in an editor, ongoing gestures
and edits made since the most recent snapshot can still be lost. Use Save
to keep a specific version.

For a saved, writable project Blue also tries to create `song.blue~` beside
`song.blue`. These copies contain the complete project and can sync with
the folder. Blue leaves existing, replaced or externally changed backups
alone. Once the project is saved, undone to the saved state or explicitly
discarded, Blue removes its own copies. If a copy was abandoned by a crash,
the next launch offers **Later**, **Recover** or **Discard Copy** for the
private copy. When opening a project, a newer unclaimed `.blue~` also
offers recovery. Blue never removes that foreign file for you.

You can also choose a `.blue~` copy through the regular **Open** picker on
Welcome or in the File menu, or drop it onto Blue. Blue identifies it as a
recovery copy even if the original is newer. If a recent project is missing,
Blue checks for a surviving copy beside it. Choose **Cancel** to leave it
alone or **Recover** to open it. Active, changed or unreadable copies cannot
be recovered through this prompt.

The recovered project is marked modified. The first Save opens **Save As**.
Blue suggests the original name and folder for a sibling backup. If the
original still exists, choose another `.blue` filename. Recovering or saving
does not remove the sibling or add the backup to Recent Projects.

Recovery opens a new unsaved project without the original's script or
audio permissions. Use Save As, preferably in the original folder if the
project uses relative paths. Check media references before playing.

If a missing Examples folder conflicts with installation records, choose
**Restore Previous Examples** to copy the old library or **Install Fresh
Examples** to start from the bundle. Only available options appear. Cancel
keeps the original records and files.

### Reviewing temporary CSDs

After project recovery, Blue can offer to remove CSDs left by interrupted
playback or renders. **Keep Files** is the default. **Show in Folder** lets
you inspect a listed file. **Delete Listed Files** applies only to that list.
Cancel stops the review.

Blue checks its own inactive, unchanged snapshots in `CsdSnapshots` inside
its settings folder. When a saved project opens, it also checks that folder
once for older `tempCsd` files with a numeric suffix. Older Blue versions
did not mark ownership. Keep anything you might have created or still need.
Blue skips recent files, locked files and shared system temporary roots.
It leaves old unmarked `blue-*.csd` files, projects and recovery copies alone.

## Edit Csound text

**File → Open Example Project** copies the bundled examples (including
`pieces` and `THIRD_PARTY_NOTICES.md`) into `Blue/desktop/examples` inside your
configuration directory on first use, tracks
the copied hashes in `examples-record.json`, and opens the system file selector
in that folder. When a newer Blue ships different bundled examples, Blue offers
**Update Examples** or **Keep Current**; updates never overwrite your edited
files, additions, or deletions, and Keep Current is remembered for that bundled
version. Selected files open as ordinary editable projects with Save, Revert,
and Recent Projects.

**Import CSD** and **Import ORC/SCO** open an unsaved project in a new window.
Keep paired files in one directory. Review imported settings before playback.
Relative paths use the source folder until the first save. Copy linked assets
if you save elsewhere. **Revert** discards changes to a saved project after
confirmation and reloads its current disk contents.

Right-click in a Csound editor and choose **Opcodes** to insert an opcode with
its argument types, such as `a oscili k, k, j, o`. The letters are Csound's
type codes, and `...` stands for a long run of one code. Blue asks the engine
and Csound library in **Settings → Realtime Render** for the list when a Csound
editor first receives focus. Until that succeeds the menu holds a bundled list
and inserts the name alone. After a failure Blue asks again when you change one
of those paths or restart it.

**Open Manual** shows the manual page of the opcode at the caret in your
browser. It is disabled when Blue knows no page for that word. Set the manual
address under **Settings → General**. It accepts `https:` and `file:`
addresses. The default is `https://csound.com/manual`.

Use **Project → Generate CSD to Screen** (Cmd/Ctrl+Shift+G) for the disk profile or **Generate Realtime CSD to Screen** for playback settings. Both open a read-only dialog. Press Escape to return to the project. **Render to Disk and Play** (Shift+F9) starts the Audio Player after a successful render. **Render to Disk and Open** runs the Render and Open Command from **Settings → Disk Render**, or reveals the completed file in the system file manager when none is set.

Use **Project → Generate CSD to File** (Cmd/Ctrl+G) to save the disk CSD.
**File → Render to Disk** (Cmd/Ctrl+Shift+F9) runs Blue Engine on a snapshot
of the project. Choose a new file, or configure a new output path in
Project Properties and turn off **Ask on Render**. Blue leaves existing
files untouched. Cancel before publication to discard the temporary output.

**Settings → Disk Render** sets the file and sample format, header options
and the Render and Open Command. A known extension such as `.flac` or
`.aiff` selects that format for one render. Formats follow the installed
Csound library. SD2 needs macOS. Render to Disk and Play always uses WAV.
In the command, `$outfile` stands for the completed file. Quote names that
contain spaces, for example `open -a "Audio Editor" $outfile`. Blue starts
the program directly, without a shell.

A project's **Disk Advanced Settings** follow these options. With **Disk
Complete Override**, the project supplies every option and names its own
file with `-o`. Message Level and Advanced Settings in Settings only seed
new projects. Freeze still writes 16-bit WAV and refuses projects with
advanced disk options or a complete override.

To **Freeze** a top-level GenericScore, PatternObject, TrackerObject or supported
Instance, save the project and open it with `--audio-root` set to its
directory. Right-click the object in the main Score and choose **Freeze
SoundObject**. Blue writes a new mono or stereo WAV beside the project.
The initial profile excludes enabled Mixer processing, Global Score,
always-on instruments and processed layers. **Unfreeze SoundObject** restores
the original even if the WAV is missing. Undo and Unfreeze leave the
recording on disk for other references and saved versions.

With recording access, a Frozen SoundObject shows the WAV waveform in its Score bar. Right-click it and choose **Refresh Waveform** after replacing a file. The preview stops at the end of the shorter of the placement and the recording.

Shift-click several supported objects, right-click the selection and choose
**Freeze/Unfreeze ScoreObjects**. Each frozen object returns to its source
and each unfrozen object gets a new WAV. Blue renders them one at a time. The progress dialog shows each item in order and identifies the current object. **Staged** means the recording is ready, but the project still has to accept the whole batch.
If a render fails or you cancel, the selection stays unchanged. One Undo
restores the entire batch.

To add the first recording, save the project, right-click an empty part of
a Track and choose **Add AudioClip…**. If Blue needs audio access, choose
**Choose Folder…**. With **Copy Imported Media** enabled, select the folder
containing the saved project. Otherwise select the folder containing the
recording. Then choose the WAV. Cancelling the WAV picker keeps the folder
available for this project session. Cancelling the folder request grants
nothing. When reopening the project, approve the folder again to see Track
waveforms or specify it with `--audio-root`.

Right-click a clip and choose **Relink Audio File…**
to repair a missing or changed mono or stereo WAV. Choose **Refresh Waveform**
to read its peaks again. A tooltip identifies missing recordings and sampled
previews of large files.

To keep Score Track imports with a saved project, use the project directory
as the audio root and enable **Copy Imported Media** in Project Properties.
**Add AudioClip…** and **Relink Audio File…** then copy the selected WAV
into the project media directory. An identical existing file can be reused.
Different content gets a numbered name. Undo leaves imported files available
for redo and saved versions. Turn copying off to reference an authorized
recording in place.

For several missing files, choose **Tools → Missing Audio Assets** in a
saved editable project. Browse for replacements within the audio root and
choose **OK**. Blue relinks matching paths in the Score, Project SoundObjects, Clips and Blue Live in one undo step. It includes disabled Live cells, nested objects and originals inside Frozen objects. Empty rows stay unresolved. This repair references existing files directly. Repairing a Blue Live recording does not enable triggering recorded audio.

Drag a clip within or between eligible Tracks, drag its ends to trim or use the two upper handles to set fade lengths. Hold Shift to bypass snap. Escape cancels a drag. Trimmed excerpts and fades require the project clock without competing Score sections or note processors.

Select a Track clip to open its **Score Object Editor**. Set **Source In**
and **Source Out** in seconds to choose an excerpt. If the project does
not store a recording length, enter **Source Out** first. For an Original
excerpt, **Duration** changes its length while keeping its playback start
fixed. **Source BPM** or **Beats** calibrates a clip for tempo sync.
Switch to **Re-Pitch** to let pitch follow playback speed.

Use the waveform zoom controls or scroll over the waveform to magnify the
overview. Scroll horizontally or hold Shift while scrolling to pan. These
controls do not change the Score zoom or the recording.

Click the waveform away from a boundary to place a source cursor. **Left** and **Right** move it one frame while the waveform has focus. For an excerpt or loop, choose **Set Downbeat** or press **D** to move Source In to the cursor. Source Out stays in place. Undo returns to the previous range.

Focus a source boundary in the lower waveform. **Left** and **Right** move that edge by 10 ms, or 1 ms with **Shift**. Use **Option** on macOS or **Alt** on Linux and Windows for one frame of the original recording. Tab moves from In to Out. Each press is one edit. If a replacement is shorter than the saved range, correct Source Out in the fields before trimming on the waveform.

Choose **File → Open CSD Demo** for the editable Glass.csd example. Supplying a
UTF-8 source file opens just that file. **Play** uses the CSD buffer.
The source status strip hides in very short windows to preserve editing space.
Standalone orchestra, score and other text files have syntax inspection
with playback disabled. Source edits stay in memory. Blue prompts before discarding them on close.

**Output** shows engine diagnostics and reports Tree-sitter status for standalone files. Inspection pauses above
128 KiB. Csound compilation can still fail after a clean parse.

The log follows new messages when you are near the bottom. Scroll up to read earlier lines.
Drag across text or double-click a word, then press Cmd/Ctrl+C to copy the
selection. You can select the status, log and Project Messages separately.
With the log focused, use Cmd/Ctrl+A to select its current text. New messages stay outside that selection. Press Escape to release it
and return to the bottom to resume following. **Copy All** includes newer messages.
**Clear** (Cmd/Ctrl+L) clears the engine view. Old messages can expire as the log fills.

When Blue reports compatibility warnings on Open, choose **View Messages**.
**Output → Project Messages** keeps the load details for the current document
even after clearing the engine log. Use **Copy All** to copy just those
warnings. If the window is too short for a separate notice, open **Output**
to see the count on the Project Messages tab.

## Edit project UDOs

In an editable project, choose **Window → Editors → UDOs**. Choose **Add**
to insert a Modern definition after the selection or append it to an empty
list. Shift-click to select a range. Cmd/Ctrl-click toggles individual rows.
Right-click the selection for **Push Up**, **Push Down** or **Remove**.
Groups stay in authored order. Blue checks for surviving calls before removal.
Add and keyboard Paste insert after the last selected row. Select one row
to edit, duplicate, copy, cut or export it. Drag the divider to resize the list.

In **Libraries**, open a UDO and choose **Classic** or **Modern** in the
style menu. The conversion uses your current draft. Resolve any signature
errors before trying again. **Save** updates the library item and **Revert**
restores its saved version. The project keeps its own definitions.

Use **Import** to read a Blue definition (`.blueUDO`) or the declarations in a
Csound `.udo`, `.inc`, `.orc` or `.csd` file. A rejected declaration cancels the
whole import. Right-click a row and choose **Export** to write a new file.
Choose a fresh filename. Blue XML preserves the comments and signature.
Csound export writes the declaration for use in an orchestra.

With the table focused, use Cmd/Ctrl+C, X or V to copy, cut or paste a UDO
across projects, instruments and effect drafts. The UDO clipboard is separate
from text. Paste gives the copy a fresh identity and can add a suffix to
avoid a name conflict. Effect edits stay in the dialog until **OK**.

Press **Ctrl+Space** in a Csound editor to see matching UDO signatures.
Local declarations take precedence over identical project signatures.
The editor also scans the current code buffer for definitions up to 128 KiB.
Overloads appear separately. Escape closes suggestions first. Use **F1** for
help on a known name. In a Generic or BlueSynthBuilder instrument body,
right-click and choose **Insert Code Repository Snippet…** to replace the
selection with saved text. Use Undo in the editor to reverse the insertion.

Select by signature when two definitions share a name. The name, output,
inputs, Code and Comments form one definition. A 500 ms typing pause, Enter
in a signature field, changing rows or saving commits a valid definition.
Escape in the editor cancels an unfinished edit. With multiple cursors, the first Escape
returns to one cursor. Undo and redo follow project history after publication.
Play again to hear a changed definition.

Correct signature errors before changing the list or **Style**. If Blue cannot
convert a declaration safely, edit it manually. **Test Opcode** previews
the current draft as read-only Csound source. It does not start playback.

Blue checks for known callers
and can decline destructive changes when it cannot resolve references.
In **Orchestra**, open **UDO** on a Generic, BlueSynthBuilder, Python or
JavaScript instrument to edit the selected assignment’s local definitions.
For nonempty scripts, use **Import** or paste a definition with its final
name and signature. Blue can edit its body and comments but guards against
renaming, changing signatures or removing a definition that generated code
might call. Switching instruments
applies the current UDO draft when valid. Resolve competing drafts in their
own editors before saving. The [instrument study](../../rust/fixtures/instrument-udos.blue)
plays two tones through different local definitions of ToneGain.
The [project UDO study](../../rust/fixtures/project-udos.blue) contains two
AdjustLevel overloads for trying the editor.

## Create and exchange instruments

Open **Orchestra** with Cmd/Ctrl+2. Use **+ Add** to create a Generic
Instrument or BlueSynthBuilder. Right-click a Generic row and choose
**Convert Generic to BSB** to retain its code, comments, globals and
local UDOs. New and converted builders start in Edit Mode when selected.
Reopened projects start in performance mode.

**Replace with Generic** clears an eligible instrument while retaining
its assignment. Undo restores the previous instrument. **Cut** removes
an eligible row and puts an independent copy on Blue’s clipboard. Paste
uses the numeric gap after the chosen row. Blue rejects changes that
would break known references. Resolve pending edits before trying again.

Choose **Export…** and **Import…** from the row menu for standalone
Generic and BlueSynthBuilder `.binstr` files. An import gets a new
number and appears after the clicked row even if there is no numeric
gap. To replace an existing export, select its full filename explicitly
and confirm. Project automation lanes are separate from these files.

## Arrange the workbench

Use **Window → Editors**, **Properties** and **Output** to bring a tab forward or reopen it. Orchestra and UDOs open on demand. On macOS use Cmd, elsewhere Ctrl.

| Panel                   | Shortcut         |
| ----------------------- | ---------------- |
| Score                   | Cmd/Ctrl+1       |
| Orchestra               | Cmd/Ctrl+2       |
| UDOs                    | Cmd/Ctrl+3       |
| Tables                  | Cmd/Ctrl+4       |
| Global Orchestra        | Cmd/Ctrl+5       |
| Global Score            | Cmd/Ctrl+6       |
| Project Properties      | Cmd/Ctrl+7       |
| Score Object Properties | F3               |
| Score Object Editor     | Cmd/Ctrl+Shift+E |
| Output                  | Cmd/Ctrl+Shift+O |

Use **Project Properties** (Cmd/Ctrl+7) for Project Information, Realtime,
Disk Render, Media and Clojure. F3 still opens Score Object Properties.
Leave a field or save to commit a valid value. Escape cancels an edit. Render rates,
channel counts and enabled 0dBFS settings affect generated CSD. Stored
command flags, media preferences and Clojure dependencies do not grant
access, start a runtime or change machine-wide preferences.

Use **Tables**, **Global Orchestra** and **Global Score** to edit project-wide
Csound text. Blue groups typing into undo steps after a 500 ms pause or when
you leave the editor. **Play** and **Save** include valid edits immediately.
Only **Save** writes the project file. Global Orchestra offers project UDO
completion. Instrument globals stay independent.

With **Project Audio** on, press **Cmd+Enter** on macOS or **Ctrl+Enter**
in Global Orchestra, Global Score or Blue Live’s Live Code to evaluate code.
A selection takes priority. Otherwise Blue uses an enclosing instrument or
opcode definition in orchestra code, or the current line. Check **Output**
for errors. Evaluation can change the running performance without changing
the project. Undo cannot take back a submitted command. Editing and saving
text never submit it for evaluation.

Use **Float** or **Float Group** on a project tab to move its live view into a native window. **Dock** returns one tab and **Dock Group** returns the group. The Window menu and panel shortcuts find an existing floating tab even when another tab covers it. A floating frame’s close button or Cmd/Ctrl+W closes its panels. Reopen them from **Window**. A pending project decision or invalid field can prevent a transfer. The project window still owns playback and the save-before-close prompt. Standalone Source stays in its document window.

When panel tabs overflow, click an edge chevron or scroll over the tabs to browse without switching panels. Scroll down for later tabs and up for earlier ones. Horizontal swipes work too. With a tab focused, use Left, Right, Home or End to move focus and Enter to select. To move a tab to the end of a full row, drop it on the right half of the last tab.

Drag tabs to move or split groups. For auxiliary panels, drop on the left, bottom or right edge, including an empty edge. Hold Shift during an edge drag to move the whole group. A lone tab has a drag grip. Right-click the tab title or open the group menu for move and minimize commands. Labels run down the left edge and up the right edge. Scroll each edge to reach more tabs. Click a minimized or collapsed tab to preview just that panel over your work. Click it again, click outside, or move focus to a different control or window to hide it. Menus and file pickers belonging to the panel can stay open. Correct or cancel a rejected field before leaving. Use **Dock** to pin that panel or the restore button to reopen the group. Toggling a dock preserves tabs you minimized separately.

Drag the inner edge of a preview to resize it without moving the dock underneath.
Press Escape during a drag to cancel. Blue remembers each panel’s preview height
at the bottom and its width on each side. A pinned panel uses the group size.
**Reset Windows** also clears remembered preview sizes.

Use **View → Zoom Panel Group**, Shift+Escape or the Kit maximize control to expand and restore a group inside the workbench. This leaves application zoom and OS fullscreen unchanged. **View** toggles dock visibility. **Window → Reset Windows** keeps editor buffers and undo stacks. Closing a panel retains its view for this project window. Inline fields follow their usual validation on blur. Finish or cancel a rejected field before leaving the panel. Cmd/Ctrl+W in the main window still follows the document close policy.

Blue remembers the layout for the next window of the same kind, including after a restart.
A floating panel returns to its saved dock when you choose **Dock**. Use
**Window → Reset Windows** to bring the panels back to the main window and
start with the defaults next time. This keeps your current edits and app zoom.

Editable projects, read-only previews and standalone sources use separate
`workbench-project.json`, `workbench-preview.json` and `workbench-source.json`
preferences in the same `Blue` directory as [app zoom](#app-zoom).
The layout stays outside the `.blue` file and its undo history. If a preference
is unreadable or incompatible, Blue opens the default layout.

## Preview and edit Blue projects

Opening a UTF-8 `.blue` file shows compatibility warnings in **Output**
and tries to generate a read-only realtime CSD. A load or generation error
prevents playback. Project scripts do not run until you [allow them](#allow-project-scripts). In edit mode a
successfully loaded project still supports title edits, undo, redo and save
when it has no instruments, no GenericScore or no playable CSD.
Reopen the file to pick up external changes.

Save replaces the opened file with canonical XML, which may include
migrations and new parameter IDs. To edit a copy from the repository root,
run the following commands.

```sh
project_dir="$(mktemp -d)"
cp rust/fixtures/targets.blue "$project_dir/study.blue"
pnpm rust:ui --edit-project "$project_dir/study.blue"
```

### Browse the score

For editable projects, the central **Score** tab shows sound objects by layer.
Overlapping objects stack within their layer so each can be picked separately.
Double-click a PolyObject to see its local beats. **Back** returns to its parent. Use the **Root** or ancestor dropdown to return directly to that level.
Click a GenericScore block to focus its text in **Score Object Editor**.
The root timeline uses the project's horizontal scale, normally 100 logical
pixels per beat. Very long scores and negative start positions use a bounded
scale. Hold **Alt** (Option on macOS) and scroll over the timeline to zoom
around the pointer. At the project root, **Ruler** also offers **Zoom Score In**
and **Zoom Score Out**. Scroll normally for later beats or other layers.
Local zoom leaves the saved project and application zoom unchanged. Choose **Project → Generate Realtime CSD to Screen** to inspect the current playback code.

The Score shows authored source material. Pattern rows show steps that trigger
their source objects. Tracks show placed clips with waveform previews for
[authorized recordings](#use-local-track-audio).

Use **Project Properties → Project Information** to edit **Title** and check
the file path, Java runtime and audio folder. Select **Window → Output → Output**
for compatibility warnings and project diagnostics.

### Edit score object properties

Click a placed GenericScore, PolyObject, PatternObject or PianoRoll to inspect its **Score Object Properties**
in the right dock. Double-click a group to work inside it. Change the name,
start, duration, color or time behavior. The end follows the start and
duration. The time display can show frames without changing the saved unit.
Use the repeat control to start with the current duration, or enter zero
to clear the repeat point.

Press Return or move focus to apply a valid value. Correct an incomplete
entry before saving, or cancel it with Escape. **Undo** and **Redo** restore
the saved timing units as well as the value. Stop always remains available.

### Paint a PatternObject

Click a placed PatternObject to open its grid in **Score Object Editor**.
Click a step to toggle it. Drag from an empty step to add notes or from
a filled step to erase them. Release over the grid to commit one undoable
stroke. Escape or release outside the grid to cancel. Scroll to see other
rows or beats. Shift-scroll moves horizontally.

Select a row to edit its **Pattern Score**. Change the name beside that
label or double-click the row name. Return confirms a name and inserts a
line break in the score. Escape cancels the current field. Switching rows
or saving commits a valid edit. Click **M** to mute or unmute the row.

Use the arrows below the list to move the selected row. **+** adds a
blank row at the end. **−** removes the current row. If you remove every
row, **+** still works.

Set **Beats** or **Sub** to a whole number from 1 to 64. Return confirms
and Escape cancels. Changing Beats keeps the first steps that still fit
and appends silence when growing. **Changing Sub clears all steps**.
Undo restores them. These controls edit placed patterns only. Pattern
layer group sources and library references are separate.

Toggle **Follow playback by scrolling score** with Cmd+Shift+F on Mac or Ctrl+Shift+F elsewhere when outside a text field. The Project menu option for following on render start is independent.

### Test or audition a Score Object

Choose **Test** in GenericScore, PianoRoll, PatternObject, PolyObject, Machine, JMask or Tracker to inspect generated score text without starting playback. GenericScore and JMask also accept **Cmd/Ctrl+T**. Tracker keeps its Tie shortcut. Scripted objects need their authorized runtimes. For External objects, review the command and input text before choosing **Test**. Review the [separate command permission](#allow-project-scripts) first.

Select SoundObjects in the Score and choose **Project → Audition ScoreObjects** or **Cmd/Ctrl+Shift+A**. This plays a temporary selection once. Press a Score object or the empty canvas to stop an active standalone audition and start editing with the same press. The ruler and popups do not interrupt it. A selection inside a scaled or repeated parent keeps its timeline timing. Stop active playback and release live input first. If Project Audio is idle, you can choose **Render separately** to let audition use the device. Project Audio resumes after the audition finishes if the project is still current. **Stop** keeps it off. A single Track AudioClip can also be auditioned with an authorized recording. Pattern layer sources remain unavailable for this command.

For individual notes, turn on **Project Audio** and press a pitch in the Piano Roll header. Release the pointer or press Escape to end the note. This requires an instrument available to Project Audio.

### Basic sound objects

Choose **Add SoundObject** on a Score layer and select Comment, External or AudioFile. Click an existing block to edit it. AudioFile links a mono or stereo WAV under the approved audio root. For a saved project, turn off Copy Imported Media before linking. The Csound tab edits post-processing code. External stores command and score text without launching it.

### Score lines

Add a LineObject or ZakLineObject, then use **+** in the line list. Click to add points, Alt-click to insert on the curve, drag to move and right-click to remove an interior point. Escape cancels a drag. Enter commits a field. Scroll the options row to reach Resolution and Color in narrow docks. Zak channel and space edits save to XML. Zak lines write to the authored channels during playback and rendering. Supply the matching `zakinit` in Global Orchestra and a reader instrument to hear the curve. Partially clipped transformed groups can require a timing mapping that Blue diagnoses as unsupported.

### JMask and Tracker

Add JMask or TrackerObject from a SoundObject layer. Select the object to edit parameters or the Tracker grid. JMask offers Constant, Random, Oscillator, Segment, Item List and Probability. Select **Seed** before using random draws. Edit the generator and its mask, quantizer or accumulator, then choose **Test** to preview the resulting notes. Use Undo to reverse a completed edit. Lists and tables show 16 entries at a time. Heap produces repeatable permutations whose order may differ from Electron. Hover over a graph point to read its time in beats and value. The label follows the constrained point during a drag. Escape cancels the drag.

In Tracker, right-click a track header and choose **Edit Track Properties** to add, reorder or configure columns. Select a column type to edit its scale or number range. Save the column settings and then save the track. Enable **Use Keyboard Notes** and focus a pitch cell to play in notes with the Z and Q rows. Use Cmd/Ctrl+Shift+Up or Down to change the octave and **?** for shortcuts. Keyboard Notes follows the typed letter on the current layout. Note entry and Delete stop advancing one step before the end. Move down explicitly to edit the last row. Press Enter to submit a text cell or Escape to discard it. **Test** shows the generated score.

### Machine and private automation

Choose Machine from Add SoundObject. Select Audio, Score or Both to switch the visible tabs. Changing output retains inactive code. **Interface** uses the same designer and presets as a BSB instrument. **Edit Mode** changes the layout. Turn it off to perform. **Edit Code** separately unlocks source and private UDO editing.

On **Automation**, choose the parameter and enable it. Click to add a point or Alt-click to insert on the curve. Drag points to move them. Escape cancels a drag. For precise entry use one normalized position and value per line, separated by a comma. Leave the field to commit valid points. The other enabled lines show behind the selected line. During playback a cursor shows the position within a top-level placement. In performance mode a gesture writes at the playhead or render start.

Machine knobs, presets, undo, redo and automation curves are heard while Play runs, including on a held note. Removing or disabling a curve hands the sound back to the knob at once. Each placement keeps its own controls, so editing a copy leaves the original unchanged. Adding, moving or deleting objects is heard on the next Play. Changes to Machine code or UDOs, the widget layout, output mode or language, Score text that uses a control, or a Machine that was not part of the pass when Play started are saved, and a notice says that they are heard on the next Play. A loop keeps the code it started with, unless it was applied. If a repeat cannot start with applied code, it repeats the previous instrument and the editor shows why. Edit Mode, the code lock, comments and stored presets are only saved.

In the Machine editor, **Modified** compares your instrument draft with the version in use. **Applying** follows the version you sent. Keep editing while you wait. A newer draft shows **Modified** and you can send it once the earlier request finishes. **Failed** identifies a rejected change. **Next Play** means you need to start a new pass to hear it. Dismissing a message keeps its status visible. Saving the project and undoing edits leave the current sound in place.

**Apply to Audio** in the Machine header sends changed instrument code and private UDOs to the running pass without stopping it. It first commits an open code draft. Sounding notes finish with the old code and the next note uses the new code. It is enabled for Audio and Both Machines that sound in a running ordinary pass. A dot marks pending changes and a spinner shows work in progress. Restoring the sounding code clears the indicator. Code that the engine rejects, or that fails to start in a trial, leaves the old instrument sounding and shows the reason. Added or removed controls, project or global code, tables, project UDOs, audio settings, mixer channels, renumbered instruments, held or turned-off Score notes, `ihold`, macros other than Csound’s own constants, preprocessor directives, other global variables, and code that defines instruments or opcodes, starts other instruments at initialization, runs external commands or writes files need Stop and Play, and the message says so. The trial start runs other initialization once more, including writes to global variables, channels and tables. After an instrument has been applied, Csound errors, also from other instruments, no longer end that run and remain in the console. If the engine does not answer in ten seconds, the instrument is shown as unconfirmed until it answers or the pass ends. The message can be dismissed and shown again. Shared-clock, launcher and Project Audio passes do not take replacements.

A project with a pattern row that holds a Machine with controls does not play, with either output. A Both-output Machine with controls also cannot be repeated, and its enabled curves cannot sit inside an Instance or a transformed PolyObject. Powered Project Audio does not play a Score that contains Machines. **Test** previews score text without starting playback. Scripted scores require the corresponding trusted runtime. Escape during Test preserves the text draft.

### Scripted SoundObjects

Blue highlights Python and JavaScript as you type, even before you grant permission to run a script. The same colors appear in instrument bodies, library drafts, Blue Live cells, Machine Script mode and Python note processors. External source follows its syntax setting. Older files without that setting use Python. Commands, comments in separate fields, console input and transcripts stay plain.

Use Add SoundObject for Python or JavaScript, or select an existing Clojure placement. Edit the source and Process on Load in the object editor. Blue groups source edits after a 500 ms pause or when you leave the field. **Test** (Cmd/Ctrl+T) evaluates the current Python or Clojure draft in a fresh helper. Only the selected script’s enabled Process on Load runs before its score. Cancel stops the request. Test leaves project history and playback unchanged. If scripts are not allowed yet, Blue [asks first](#allow-project-scripts).

### Note processors

Select a supported placement to edit **Note Processors** in **Score Object Properties**.
Scroll below Repeat Point if necessary. Use ▲ and ▼ to reorder, **+** to add and
**−** to remove. Right-click the list or press Shift+F10 for clipboard actions,
Clear, Import and Save As. Each accepted change is undoable. On an Instance,
these controls edit the placement and leave the shared definition alone.

Use the Root chevron or the N control on an eligible group or layer, or right-click a supported object and choose Edit Note Processors. Add and reorder rows to set generation order. Copy, Cut and Paste work across processor dialogs. Import appends a copy of a project preset. **Save As** followed by **OK** or Enter saves the preset as its own undo step. **Save** applies the current chain. **Cancel** discards pending chain edits and keeps any preset already saved.

Enable **Use Seed** for RandomAdd and RandomMultiply before rendering. The seed is a signed 64-bit integer. Enter beat and value pairs for LineAdd and LineMultiply, or beat and positive tempo pairs for TimeWarp. Tuning shows the embedded ratios. External scale paths are retained but cannot be resolved during playback. Python’s **Edit Code** opens a separate draft. Save or press Cmd/Ctrl+Enter to copy it into the chain draft. Running Python requires the optional Java helper.

### Score selection transforms

**Export…** keeps the SoundObject’s authored time units. A standalone XML file has no project tempo, meter or sample rate. If the default reader (4/4, 60 BPM and 44.1 kHz) would shift a start, duration or repeat point, Blue explains the problem before you choose a file. Use beat units for the affected timing, including objects inside a group, and try again. Check the destination timing map when importing into another project.

Copy one AudioClip in this project, then right-click a Track clip or a
selection of Track clips and choose **Replace with AudioClip in Buffer**.
Each replacement keeps its destination start and position in the Track.
A plain clip takes the destination duration. An excerpt retains its source
bounds, so it can change the length. The command is unavailable if the
selection mixes kinds or the new timing cannot be represented safely.
Undo restores the previous clips together. Copying a clip grants no access
to its audio file.

On Tracks, Shift-click SoundObjects and AudioClips or drag a rectangle around them. Right-click either selected item for **Follow the Leader**, **Reverse**, **Align** or **Shift…**. Shift-click toggles on release. Shift-drag keeps the existing unsnapped gesture. Use **Shift…** to move the mixed selection by a signed number of beats. Mixing Tracks and ordinary Score layers in one arrangement is unavailable.

On Tracks, Reverse mirrors the occupied intervals and Align Center uses the center of the entire span. Both use the original widths. An Original-speed excerpt can span more or fewer beats after moving across a tempo change. Follow the Leader places each next item at the preceding item's new end.

Shift-click SoundObjects on one score surface to select a group. Right-click a selected object to align starts, centers or ends, follow the leader, reverse start positions, shift by signed beats or group the objects in a PolyObject. Shift refuses positions before zero. Each applied command is one undo step. Grouping creates new nested identities. Undo restores the original objects and their identities.

**Set Subjective Time to Objective Time** measures GenericScore notes, PolyObjects and linked definitions. Other objects retain their duration. If a group needs a script or recording, first allow the corresponding runtime or audio folder for this project. The command measures the selected groups in the background and applies the result as one undoable change. Escape cancels it. Changing selection or starting a competing edit also cancels it. It never runs External commands or initializes unrelated scripts elsewhere in the project. Copy one SoundObject to replace compatible placements while keeping their timing. **Paste as PolyObject** preserves gaps between rows.

Use **Convert to Machine** on a Python or External object to transfer its source without running it. Python On Load and External syntax settings do not transfer. Copy a BlueSynthBuilder instrument and use **Paste BSB As Machine** to create an independent audio Machine with fixed initial controls.

### Edit piano roll notes

With the Notes grid focused, use **Cmd/Ctrl+=** or **Cmd/Ctrl+-** to change horizontal magnification and **Cmd/Ctrl+Down** or **Cmd/Ctrl+Up** to increase or decrease row height. These dimensions save with the roll and support Undo. Application zoom stays unchanged.

Click a placed PianoRoll in the score to open **Notes**. Try the first
layer at beat 5 in [pianoRoll.blue](../../examples/soundObjects/pianoRoll.blue).
Its scale has 13 degrees. The row below 8.00 is degree 12 of the previous
octave.

Shift-click empty space to add a note, or Shift-drag to set its length.
The press sets the pitch and the local start. A click adds one snap step
or, with snapping off, five pixels at 100% zoom. New notes use the
roll's field defaults and template. Adding a note preserves the previous
selection.

Click a note to select it. Shift-click other notes to add or remove them
from the selection, or drag a rectangle from empty space. Click empty
space to clear the selection. With the roll focused, Cmd/Ctrl+A selects
all notes, including offscreen ones. Delete or Backspace removes the
selected notes in one edit.

Drag the middle of a note left or right for timing and
up or down for pitch. Drag either end to resize that edge while keeping
the opposite edge and pitch fixed. Dragging a selected note moves or
resizes the entire group. The highest and lowest notes limit pitch changes,
and the shortest note limits how far the whole group can shrink. The pointer switches to a horizontal
resize cursor over either edge. Short notes keep their middle movable.
The roll uses its own snap interval. Moving preserves the offset from
the grid. Resizing uses a minimum duration of five pixels at 100% app
zoom, independent of view zoom. Release over the visible grid to
commit one undoable edit, or press Escape to cancel. Scroll through
pitches and Shift-scroll through time. If space is tight, expand the
bottom dock to see the template and snap setting.

Use Cmd/Ctrl+C to copy the selection and Cmd/Ctrl+X to cut it. Click the
destination in the grid and press Cmd/Ctrl+V, or Cmd/Ctrl-click empty
space to paste directly. The earliest note sets the start time. The first
note selected sets the destination pitch. Right-click to choose **Copy**,
**Cut**, **Paste**, **Remove** or **Select All** at that position without
changing the selection.

You can paste into another placed roll in the same project window. Before
clicking in that roll, the destination defaults to beat zero and 8.00. Note
copies are independent of the system and score clipboards. Paste preserves
pitch intervals in scale steps, template overrides and fields by definition
position. If the destination has too few fields, a value outside its range
or a pitch outside the roll, the whole paste is rejected.

#### Set the roll grid and rulers

Click **Snap** or press Alt+S while the roll has focus to toggle snapping.
Use the arrow next to **Snap** to choose a step. You can change the step
while snap is off. This changes the grid and gestures inside this roll
without changing the score's snap setting.

Open **Ruler** to choose a primary format and optionally enable a second
row. **Use Global Ruler Settings** follows the project's formats and keeps
the local choices for later. The ruler starts at the beginning of the
roll. Click **OK** to apply both rows in one edit. **Cancel** or Escape
discards the dialog. If the second row is hidden, expand the bottom dock.

#### Edit a note template or field value

Select one note and check **Override** to edit its copy of the template.
Press Enter, leave the field or save to apply the change. Escape cancels a
draft. Uncheck **Override** to use the shared template again. An empty
template or one identical to the shared template also restores inheritance.

If the roll has [additional fields](#additional-fields), choose a field
below the pitch labels. Drag a pin up or down to change the value, or
hold Cmd/Ctrl and drag a note vertically. Select multiple notes to adjust
their values together. Release to make one undoable edit or press Escape
to cancel. Drag the divider to resize the lane. Expand the bottom dock
if there is too little room for both the notes and the lane.

Use the field name in angle brackets, such as `<gain>`, in the template
to hear the new value on the next playback.

### Edit piano roll properties

Open **Properties** next to **Notes** to change the instrument ID, note
template, base frequency, pitch generation (Frequency, PCH or MIDI) or
transposition. Scroll inside the form to reach the lower rows. Use **...** next
to **Scale** to choose a UTF-8 Scala file (`.scl`, up to 1 MiB and 4096
intervals). Right-click the scale name to reset to 12TET. Both actions set
the base frequency to 261.625565 Hz and can be undone.

The first degree is unison and the last interval is the repeating period.
Changing tuning keeps each note's octave and degree. If a note has no row
anywhere in the new grid it stays in the project, outside the selection.
Undo or choose a wider scale to edit it again. MIDI pitch generation is
independent of the tuning.

Press Enter or leave a field to apply it in one undo step. Saving applies
the current field first. Escape cancels uncommitted text. Correct or cancel
invalid input before changing rolls or saving. Base frequency must be
positive and transposition must be a whole number. A template that would
turn an explicit note override into an inherited value on reload is rejected.
Instrument IDs and templates preserve tabs and line breaks when you edit
or paste text. Use **Project → Generate Realtime CSD to Screen** after editing an instrument or
template.

#### Additional Fields

Scroll to **Additional Fields** in the roll's **Properties** tab.
**+ Add Field** creates a continuous field with a range of 0 to 1 and
initializes every existing note to the default value of 1.

Edit **Name**, **Type**, **Min**, **Max** and **Default** in the table.
Changing the default affects new notes. A discrete field requires integer
values. The editor rejects a change that would round or clip an existing
value. The red **×** removes a field and its values. Undo restores both.

New names must be nonblank and contain no control characters. You can edit
the numeric settings of an older field with a tab in its name without
renaming it.

Remove references such as `<gain>` from the roll and its note templates
before renaming or removing that field. A template containing nested
placeholders can also prevent a structural change. Pasting a copied phrase
back into the same roll follows reordered columns by name. If the original
columns can no longer be matched, copy the notes again.

### Audition a passage

The root score shows the project's primary ruler and an optional second ruler.
You can compare beats and measures with clock time, seconds, samples or SMPTE
timecode. The second row is for reading only. Right-click the Score ruler and choose **Ruler Configuration…** to set the primary ruler, optional secondary ruler and SMPTE format. These choices are saved with the project and support Undo. Changing the display leaves existing event times alone.

Right-click the playhead readout in the toolbar to choose a format for each line or follow its matching ruler. The secondary line can be turned off. These display choices belong to this window. Choosing a different SMPTE rate changes the shared project format. Each piano roll has its own
[ruler settings](#set-the-roll-grid-and-rulers). You can [edit markers and the snap grid](#mark-a-passage-and-set-the-grid).

In an editable project, click the primary ruler above the root score to set
the green start line and clear the end. Drag in either direction to select a
passage. The gold line marks the end. Hold Shift to bypass project snapping.
At high timeline magnification, hold the pointer near either edge of the
visible ruler while dragging to scroll. The time cards preview the drag.
Escape restores the previous range. Nested
PolyObjects show local beats and leave the project range alone.

The transport groups Previous Marker, Next Marker, Rewind, Play, Stop,
Follow (**F**) and Loop on the left. The marker buttons fall back to the
beginning and end of the score. Rewind clears the selection and returns to
beat zero. Use the **Project** menu when high zoom hides a control.
With Score focused, use `[` and `]` for previous and next marker.
Cmd/Ctrl+L toggles Loop. Shift+Cmd/Ctrl+W closes the owning project,
including from a floating panel. Cmd/Ctrl+W closes the current window.

- **Play** starts the committed range. **Stop** also cancels pending generation.
  Cmd+R on macOS or Ctrl+R elsewhere toggles playback.
  F9 starts, joins or stops project playback and resumes a paused run.
  Pending starts and disk renders ignore F9.
- **Follow** keeps the orange playhead in view. Toggle it with Cmd+Shift+F or
  Ctrl+Shift+F. This setting belongs to the window.
- **Loop** starts a fresh pass after a natural completion with positive progress
  and zero Csound errors. Each pass uses the same prepared Score, range and
  automation. There can be a gap between passes. Host generation runs once per Play.
- **Playhead** uses the project's two ruler formats, normally beats and time.
  **Selection** shows the start, end and length in the primary format.
  Three dashes mean no range is selected. Hover for exact beat positions.
  At narrower widths the displays move above the controls. In the smallest
  windows, hover over Playhead for the selection details.

Changes to the range or Loop are undoable and saved with the project. The current pass keeps its range
and loop settings. The next Play uses the new settings.
The server reports processed audio frames. The device buffer can delay
audible output relative to the playhead. See [engine setup](#play-audio)
if a project or its meters cannot start.

### Use code utilities

**Tools → Code Repository Editor** opens the same SQLite tree as Electron.
Right-click a group to add entries. Save publishes the tree. Keep Editing
returns to an unsaved draft. On first use Blue can import the legacy
codeRepository.xml. Use Retry after repairing a failed migration. Import
replaces the saved tree after confirmation. Export writes the saved tree
to a new file. If another editor saves, reload and review before discarding
your draft. Capture selected code or insert a saved snippet from instrument
code, Global Orchestra, Global Score or Tables. For **Add to Code Repository**,
review the selection, edit the name and choose a destination group. If another
writer saves, reload groups and confirm the destination before adding again.

**FTable Converter** converts score f-statements to ftgen
text. Both editable fields survive closing the converter in this project window. A malformed row leaves the previous output intact.

**.csound7rc Editor** changes the selected user configuration file only
on Save. An external edit blocks replacement.

Use **Window → REPL** in an editable project. The first command asks you to
[allow scripts](#allow-project-scripts). Submitted code runs with your account's permissions. Each console has its own
interpreter. Enter runs the command, Shift+Enter starts another line, and
Up/Down browse history. Closing the panel or moving it to another window
retires the interpreter. JavaScript is allowed separately from Python and Clojure.

### Set application defaults

Open **Blue → Settings** on macOS or **File → Settings** elsewhere with
Cmd/Ctrl+Comma. Edit author, mixer and realtime or disk audio defaults for
new projects. Playback follow applies to new windows. Reset Panel changes
the selected section of the draft. Cancel restores saved values. Apply writes
`Blue/desktop-settings.json` and leaves open documents alone. Blue imports validated earlier Rust settings on first use. It leaves the Electron beta’s `program-settings.json` untouched.

In **Realtime Render**, choose **Check Engine and Csound** to test the draft paths without starting playback. Use absolute paths to override the engine or library. Empty fields use the environment and installed defaults. Choose **Rescan Audio Devices**, select a driver, then choose its output. Apply affects the next managed project run. If a device disappears or its reported identity changes, rescan and select it again. Standalone CSD, file playback and disk output remain separate.

In **Settings → MIDI**, check a device and click **Apply**. Blue connects immediately and remembers up to eight inputs across launches. Clearing a checkbox and applying releases that device’s held notes. **Rescan** refreshes the list and retries disconnected inputs without interrupting healthy ones. Blue checks both identity and name. If a name changed, verify the device before clearing and reselecting it. When upgrading, only previously enabled inputs with **Connect at startup** checked connect automatically.

**About Blue** reports the desktop crate version and platform. **Help → Blue
Manual** opens the local book in the system browser. Run
`quarto render docs/manual --to html` before packaging to include the book
and its GFDL notice.

### Local control services

**Enable OSC** in **Settings → OSC** and **Enable MCP** in **Settings → MCP**
are off by default. Each applies at once, independently of Apply or Cancel, and
starts its server with Blue while it is on. Each request or message goes to the
project that is active when it arrives. **Apply Port** saves the preferred port
(1024 through 65535) and moves a running server to it. If that port is busy, a
running server stays where it is. When a server starts and its port is busy,
Blue tries up to 31 higher ports and the status shows the port in use. OSC
senders must then use that port. An MCP client that still uses the preferred
port may be sending the access key to the program that holds it: rotate the
credential and copy the configuration again.

While OSC is on, any device on your network can start and stop playback and
move the saved start position, which marks the project as changed. Each such
message adds its own undo step. OSC has no password and listens for UDP on every IPv4 interface. It matches the seven Score and Blue Live address prefixes listed in Settings in order, including addresses with additional trailing text. Matching is case-sensitive. Supported arguments are validated and ignored. Messages without an open project are dropped.

MCP listens on the loopback address only. Its access key is kept in the system
credential store, never in Blue's settings. Without a store, the key lasts until
Blue quits, and **Retry** reads the store again. A saved key that is locked or
unreadable is never replaced: use **Retry** or **Rotate Credential**. **Copy
Credential** and **Copy Client Config** put text on the system clipboard. The
Cursor, OpenCode and Antigravity configurations contain the key, which works
until you rotate it. Rotating does not reach another running copy of Blue: it
accepts the old key until it is restarted.

The tools `get_project_summary`, `list_score_objects`, `get_instrument` and
`generate_csd`, and the matching resources, read committed project data.
`list_score_objects` takes a `layer` with a summary's `layerGroupPath` and
`layerIndex`, an optional `start` and `end` half-open beat range, and `offset`
and `limit` (default 100, maximum 500). Check the receipt before combining
pages. `generate_csd` runs no script, Java or external command and reports a
project that needs one. It does not read audio files, so it also reports a
project whose CSD needs them. Reads never ask for permission and run no code.
Engine status leaves out console text.

Seven more tools change, play or render the active project. Each takes the
receipt the client last read, and is refused when the project has changed since.
They need one of three permissions: **Edit project**
(`update_instrument_code`, `upsert_instrument`, `update_score_object`,
`set_project_properties`), **Control playback** (`transport_play`,
`transport_stop`) and **Render to disk** (`render_to_disk`). The first call that
needs one asks in the project's window: **Don't Allow** (the default, and
Escape), **Allow Once** for that call, or **Allow Until MCP Stops**. No answer
within 60 seconds, a client that leaves, or an end of the server or project
refuses. After a refusal the same permission is refused without a question for
30 seconds. Nothing is saved: stopping MCP, rotating the key, moving the port,
another project becoming active or closing Blue withdraws everything.
**Settings → MCP** shows the three permissions, withdraws them and can allow
them ahead. Calls are refused while Blue shows a dialog, such as a finished
render's, and edits also while an editor has changes that are not applied.

An edit can contain Csound code, which runs when the project plays, perhaps at
once, and can write files or start commands. The edit question always says so.
The playback and render questions warn when editing is allowed or when any
client has edited this project since the MCP server run began, also with **Allow
Once** or a permission that was withdrawn later. The render question names the
new file and where it goes. A client's name is what it says it is.

Each edit is one step in Undo History. A healthy pass keeps playing after an edit. It is heard
live where the running pass can take it, and otherwise on the next Play, which
the result says. Instrument code sent to a running pass can still be refused by the
engine, and the result says so too. A pass that is still being prepared starts as
it was asked for. A Score that is sounding, looping or not, goes on after a
permission is withdrawn; press Stop to end it.
`update_score_object` moves an object that has no editable properties, such as
an Instance, but refuses to rename or resize it. Scripts run for MCP only as
they are already allowed, and a script that a tool adds or changes needs
permission again.

`transport_play` answers when the engine plays or has refused, and
`transport_stop` says whether anything was stopped. Withdrawing the permission,
stopping MCP, another project becoming active or the client leaving cancels a
Play that is still preparing, a Score join that the engine does not have yet and a
render that has not published its file.

`render_to_disk` takes a plain new `.wav` name, never a path, and writes to the
project folder or, with `destination: "choose"`, a folder you pick. It never
replaces a file, shows the usual progress with **Cancel**, and runs no
after-render command. A project with a disk command override or disk advanced
settings is refused.

### Inspect recordings and SoundFonts

In an editable project, choose **Window → Output → File Manager**. Expand a
folder, save a favorite or refresh a listing. Double-click a WAV file to start
an independent preview or an SF2 file to inspect its instruments and presets.
Both tools are also available from **Window → Properties**.

**Audio File Player** supports mono and stereo PCM or floating-point WAV.
Use the waveform to seek. Pause and resume restart playback from the selected
position. Loop can leave a gap between passes. Close the tab to stop the
preview and release its temporary copy. Previewing a file grants no project
access to its folder. **SoundFont Viewer** reads header data and supports
copying values. It does not synthesize the selected preset.

### Drop files into the project

Drag one file from the File Manager or your operating system.

- A WAV on a root Track layer adds a clip at the snapped beat. It needs audio
  folder access and follows the copy-to-media project setting.
- A WAV on a Clips bin replaces the bin with a one-shot audio clip. Clip
  playback does not play Score audio clips yet.
- `.binstr` goes on the Orchestra arrangement, `.blueUDO` or `.udo` on the UDO
  list, `.blueObject` or sound object XML on a Score layer, and effect `.xml` or
  `.effect` on a Mixer effect chain. Blue checks the content and inserts a copy.
- A `.blue` project opens in its own window without script or audio grants.

Each drop is one Undo step. Undo keeps a copied recording in the media folder.
A refused drop, or a project change while a file is still being read, changes
nothing. To give a Track an instrument, drag it from a library onto the note
icon in the Track header, or use **Paste** in that icon's menu.

In Focused MIDI mode, click the Track name, header background, lane or
instrument button to direct future notes to that Track. Shift-clicking
another name extends the selection and directs future notes there.
Mute, Solo, automation, resizing and keyboard layer navigation leave
the MIDI target alone. A held note releases on its original instrument.

Double-click the instrument button to edit the Track in a separate window.
During ordinary Play with a single GenericInstrument Track, one direct PianoRoll, fixed tempo, no Orchestra assignments and the mixer off, use **Apply to Audio** or press Cmd/Ctrl+Shift+Enter in the instrument body. Confirmed edits affect later notes. Held notes keep their original voice. If Blue refuses the change, correct the code and try again. The button appears only when the active pass has a confirmed Track version and the code differs. Use Play again for other project changes.

**Modified** compares the draft in this window to the version playing.
**Applying** belongs to the submitted text. You can keep typing, but wait
for the result before applying a second edit. **Failed** stays with the
refused text. Dismissing the explanation leaves the badge visible.
**Next Play** means this pass cannot take the change.

Replacing the instrument updates that window. Closing the editor automatically
adds any remaining valid Track instrument text to project history.
Other code drafts stay open. Finish a conflicting field or dialog first.
**Save** still gathers the project's pending edits. Closing a Track does
not send its code to a running engine. Use **Apply to Audio** before
closing to hear it on a supported pass, or start playback again.

### Use Scratch Pad and Undo History

Open **Window → Properties → Scratch Pad** with F5 for multiline project notes.
Word Wrap is saved in the project. Save or leave the field to commit the text.
Escape cancels an unfinished edit.

**Window → Properties → Undo History** lists the latest edits first, with UTC times,
the saved edit if it remains in history and a **Current** divider after Undo.
Use **Undo** and **Redo** to move through the project’s history.

Blue keeps up to 200 complete actions and an estimated 64 MiB per project across undo and redo. The oldest actions expire first. An edit too large to fit stops before changing the project. Cancel to keep the history, or choose **Allow Once** and repeat that same edit in the same window within 30 seconds. Applying the edit clears both stacks. Save a copy first if you need a way back.

### Mark a passage and set the grid

Choose **Project → Add Marker** (Cmd/Ctrl+M) at the playhead or render start.
Shift+F4 opens **Window → Properties → Markers**. Edit a label, time or display
format. **Start** moves the render start and **Del** removes that cue.
SMPTE displays frames while the project stores the position in milliseconds.

On the root score, use **Ruler → Markers** to show the marker row.
Shift-click in that row to add a cue. Drag a flag to move it, double-click
its name to rename it, or right-click it to remove it. Enter accepts a name
and Escape cancels. Clicking away accepts the name before another gesture.
A plain click on the empty marker row sets the render start.

Use **Snap** to switch the grid on or off. The adjacent arrow selects a grid
value. Hold Shift during a move to bypass snapping. Time and sample grids use
the initial tempo. Frame snapping follows the project clock. The SoundObject
layers and tempo graph show the active grid. At a dense setting Blue hides
some lines for readability. Every subdivision remains available for snapping.
Marker edits,
row visibility and grid changes are saved in the project and support undo.
Starting a drag on the edited object, using Mute, Solo or the time ruler, and starting ordinary Score playback apply pending project text first. Invalid text stays available for correction.

Use **Edit Tempo Map** for beat positions, BPM and ramps, and **Edit Time Signature Map** for changes by bar. The Score tempo line also supports direct edits. Undo and redo apply to the project.

### Edit a layer

Double-click the blank strip below the last layer name in an editable
top-level group to append a layer there. Hover to reveal **+**.
Double-click a Sound group name to edit it in Score Manager. Press Enter to
apply or Escape to cancel. The **N** beside the group name edits its note
processors. Use the **Root** menu when the default heading is hidden.
The **N** on a layer edits only that layer.

Click a layer header to select it. Use Up or Down to move the selection
and hold Shift to extend it. Alt+Up or Alt+Down (Option on macOS) moves
the selected rows together one position within their top-level group.
Undo restores the previous order.

Right-click a layer name to insert above or below, push or remove rows.
Right-click outside a selection to act on just that row. For removal,
review the counts and choose whether to delete newly empty top-level
groups. The blank strip below the rows also has a group menu. Inside an
editable PolyObject, layer commands affect only its own children.

On a Pattern row, **Edit Sound Object** and **Properties** select a
GenericScore source or enter a PolyObject. Other embedded editor types
show a message when they cannot open.

Double-click the layer name to rename it. Use **M** to mute or **S** to solo.
In Audio mode with an active mixer, a track controls the linked channel.
A missing link disables those buttons. A rename that would change another
instrument’s mixer routing is rejected.

Choose the color square to pick a preset, adjust hue, saturation and
lightness or enter a hex color such as `#4477AA`. This changes the default
for new phrases. To recolor existing items, right-click the row and use
**Apply Layer Color to All Clips**. This changes immediate items on that row
or the single Pattern source. For frozen items it changes the visible clip only.
Unfreeze restores the original color. It leaves nested contents and other selected
rows alone. If any required item cannot change, the entire edit is refused.

Drag the bottom of a selected Sound or Track header to resize the selected
rows together. Each row stops independently at 22 or 660 logical pixels.
A selection containing a fixed Pattern row cannot resize as a group.
Right-click for presets, a custom height or a reset. **Change Default for
New Layers** leaves existing rows alone until you choose **Apply Default
to Group**.

With a handle focused, use Up or Down for one pixel, Shift for ten, Home
or End for the limits, and Enter or Space to open the menu. These keys
and Cmd+wheel on macOS or Ctrl+wheel elsewhere resize just the hit row. Overlapping phrases can expand the visible row without
changing its saved height. Pattern rows have no height control. Escape
cancels an active drag or unfinished input.

### Move or resize a phrase

Drag a GenericScore horizontally to move it or vertically to change its layer. Drag its left or right
edge to resize it. Hold **Shift** to bypass the snap grid. The phrase still uses
the time precision saved in the project. Double-click a PolyObject to edit its local
layers. Hover over a bar to inspect its type, start and duration.

Release inside the score to apply one undoable edit. **Escape** cancels the
preview. Pattern sources, including their children, do not support placement edits.

### Paint a Pattern Layer Group

Click an empty cell to switch it on, or a filled cell to erase it. Drag to
paint or erase a range on the starting row. Escape cancels the preview.
Release to record one undoable edit. Right-click the spacer under the
group and choose **Set Step Length…** to change the number of beats per
cell. Existing cells keep their indices. Changes sound on the next Play.
Use **Edit Sound Object** or **Properties** on a row header to open its
source. For a PatternObject, edit the inner grid, rows and scores there.
All triggers on this row use that grid. Changing it leaves the outer
triggers in place. Use project playback to hear the result. Standalone
Test is unavailable for an embedded grid.

For a row with a **PianoRoll** source, **Edit Sound Object** on its header
or **Properties** on any cell opens the Piano Roll in Score Object Editor.
Note and property changes apply to every trigger on that row. They leave
the on/off pattern and other rows alone. Use Undo to revert one edit or
Escape to cancel a drag. Use project playback to hear the phrase in context.
Standalone Test and note audition are unavailable for the embedded source.

Right-click a cell for **Cut**, **Copy**, **Paste**, **Delete** and
**Properties**. Properties opens the row source, even on an empty cell.
Copying a step copies its active flag. Pasting on a different row uses
that row’s own source. The Pattern clipboard is private to the project
session and leaves text and Score object clipboards alone. Use Cmd/Ctrl+C,
X or V and Delete on a focused cell. A drag through several steps does
not select a keyboard destination.

### Arrange several phrases

Right-click blank space on a Sound layer or Track. **Select Layer** selects
that row’s objects and clips. **Select All Before** includes items ending
at or before the clicked beat. **Select All After** includes items starting
at or after it. Both search the current Score view, including offscreen
rows, and ignore snapping. Pattern cells and nested contents stay separate.
A selection that includes several items and an audio clip cannot be moved,
copied or auditioned as a group.

Shift-click GenericScores to add or remove them. Drag a rectangle from
empty score space to select phrases. Hold Shift to extend the selection.
Click an empty area to clear it. Drag a selected phrase to move the group
in one step. The first beat snaps once. Other phrases keep their offsets
to the precision of their own time units. Escape cancels the preview.

Right-click a phrase for **Copy**, **Cut** or **Remove**. Right-click an
empty destination for **Paste**, or Cmd-click it (Ctrl-click on other
platforms). While the score has keyboard focus, use Cmd/Ctrl+C, X or V
and Delete or Backspace. Click a blank part of the destination row before
using the paste shortcut. Text fields keep their own shortcuts.

The score clipboard belongs to this project window. It retains detached
phrases after a cut. A paste starts at the chosen beat and top row,
preserving gaps. Each destination must accept a GenericScore. Select
siblings in the visible score or inside one PolyObject. Pattern sources
are excluded. Undo restores the group as well as its original placement.

### Add, duplicate or remove a phrase

Right-click an empty part of a sound layer or track and choose **Add SoundObject**
→ **GenericScore**. With Snap enabled, a new phrase starts at the grid line at
or before the pointer. It lasts four beats and inherits the layer color.

Right-click a GenericScore and choose **Duplicate** to place an independent copy
at its end in the same layer. Choose **Remove** to delete the clicked phrase.
Undo restores the original phrase, position and identity. These commands work
inside PolyObjects.
Removing the last phrase leaves the editor empty until a phrase is added or restored.

If an edit grows the project beyond the XML reader's limits, Save leaves the
previous file intact. Undo the addition or reduce the score before retrying.

### Edit score code

**Score Object Editor** opens below the timeline, beside **Output**. The
header shows the selected object's number and name. Long lines scroll
horizontally to keep Csound note columns aligned. Select the block or its
row again to reveal the editor after hiding or moving its tab. The pane stays
in its dock when the project has no phrases.

Blue groups typing into one undo step after a 500 ms pause. Switching
objects keeps valid edits with the original object. You can edit its name or
timing while working on the score text. Use Undo in the focused editor for
local text changes or project Undo to reverse a committed change.

### Edit an instrument

Open **Orchestra** with Cmd/Ctrl+2 and select an assignment. A tick in **Use**
marks an enabled instrument. Drag the divider or use its arrow keys to resize.
Narrow panes stack the arrangement over the editor. Scroll to reach the rest
of a small pane when zoomed in.

For a GenericInstrument, choose **Instrument**, **Global Orc**, **Global Sco**
or **Comments**. The **UDO** tab edits this instrument’s embedded opcodes.
In `samples/Untitled.blue`, change `aTone poscil aEnv, p4` to `aTone poscil aEnv, p4 * 0.5`. **Project → Generate Realtime CSD to Screen** shows the updated body. The next playback
sounds an octave lower. Editing does not replace code in a running engine.

Choose **+ Add → Python Instrument** or **JavaScript Instrument** to author
script source. Each has local **UDO**, **Global Orc**, **Global Sco** and
**Comments** tabs. Opening, changing or transferring an instrument does
not run its code. For a trusted Python instrument, see [Test and Java playback](#play-a-trusted-java-project).
[JavaScript generation](#play-a-trusted-javascript-project) shares the current compile’s interpreter with the score.

Use **+ Add → BlueX7** to create a DX7 voice. Choose **Voice & Global** for the
algorithm and operator switches, **Operators** or **Pitch Envelope** for envelopes,
and **Csound** for post-processing.
**Import SysEx…** accepts a 163-byte single dump or a 4,104-byte bank. Confirm
the single voice or select a bank slot to replace the voice and its post code.
Bank selection keeps the current output switches. A single dump enables all six.
The assignment, instrument name, comment and parameter bindings stay in place.
Undo restores the prior voice. An import during playback does not stop it.
During managed Project Play, automated BlueX7 controls are read-only and
show the latest confirmed engine reading. They show the saved value when
no current reading is available and after Stop. The display does not change
the stored voice. A pitch setting can affect the next note only.

For an existing BlueSynthBuilder, **Interface** opens in performance mode.
Dragging a bank slider keeps control of that member until release, even if
you move across another slider. Changing app zoom cancels the drag.
Try the [control study](../../rust/fixtures/bsb-controls.blue)
on a copy. Drag Gain around the dial or use Tab and the arrow keys. Escape
cancels an active drag. Choose **Presets → Dynamics → Loud** to change several
values at once. One Undo restores the previous settings. Automated controls
keep their automation.

A healthy pass continues when a control changes. If Blue loses track of
engine state, it stops the affected pass and keeps committed edits.
A number is heard at once, or on the
next note if the instrument reads it only when a note starts. Text, file and
drawn line values are saved and heard on the next Play, and a notice says so.
Mixer faders, mute, solo, effect bypass and Send on/off are heard at once.
Turning the mixer on or off, enabling instruments and muting or soloing
non-audio layers take effect on the next Play. Panning settings can update
during ordinary stereo Score playback when panning was enabled at the start. An effect
that is off at Play does nothing until you turn it on. If it cannot start then,
it stays bypassed and playback continues. If its code cannot compile, or it
uses a command, event or device opcode that must not run twice, it is heard on
the next Play.

Drag sliders, individual bank members or the XY pad. Tab through the pad’s
available axes. The highlighted guide shows which axis has focus. Horizontal
arrows adjust X and vertical arrows adjust Y. Home, End, Page Up and Page
Down affect only the focused axis. Dragging requires both axes to be writable. Double-click a
slider readout to type a value. Click text or a path to edit it. Press Enter
to accept, or Escape to cancel. The file button opens a native picker.
For an unlocked line, click to insert a point, drag to move it and right-click
an interior point to remove it. Hold Alt or Option when inserting to start on
the curve. Use the arrows under the graph to choose a line.

A group can grow to fit its children and their readouts. Editing a control
preserves the group’s stored minimum size. See the [group measurements and
control checks](../../openspec/specs/desktop-workbench/evidence.md#phase-47-performance-controls).

Turn on **Edit Mode** to design the interface. Right-click empty space to add
a control or paste a copy. Select a control to edit its **Properties**. Use
the **Grid** tab to change spacing and snapping. Double-click a group to work
inside it and follow the breadcrumbs back out. Shift-click or drag a selection
box around siblings, then right-click the selection to align, distribute or
group them. Drag a control or a resize handle and press Escape to cancel.
Switch off **Edit Mode** to play with the resulting controls.

Use **Presets → Add Preset** to capture the current settings. Change a control
and click **Update** to replace the current preset. **Synchronize Presets**
fills missing settings from the interface and removes settings for names that
have disappeared. In **Manage Presets**, drag entries to move them, double-click
or press F2 to rename and right-click for commands. Export a preset or folder
as a `.preset` file. Import it on a folder to create an independent copy.

Under **Code**, choose **Instrument**, **Always On**, **Global Orc** or
**Global Sco**. **Comments** shares the same editor. **UDO** edits local
definitions. The property sheet also edits bank counts, dropdown items and
line definitions. These change the code or the design and
are heard on the next Play.
Other instrument classes keep their data.

### Manage the arrangement

Choose **+ Add → Generic Instrument**. Click the row outside the input fields
and checkbox to select the new instrument. Adding an instrument keeps the
previous selection when there is one. Use **Use** to enable or disable a row.

Click **Instr ID** or **Instr Name** to edit. Press Enter or leave the field
to commit, or Escape to cancel. Choose an unused positive number or a name
that starts with an ASCII letter and contains only ASCII letters, digits and
underscores. The table trims surrounding whitespace and keeps the same
assignment selected when the order changes.

Right-click a row to **Copy**, **Paste** or **Remove**. Copy takes an
independent snapshot of a GenericInstrument, BlueSynthBuilder or BlueX7.
Paste uses an available numeric ID after the clicked row. It is disabled
when there is no gap. With the table focused, Cmd/Ctrl+V pastes after the
selection. Focus a text field for ordinary text paste.

**Check references after renumbering or removing an instrument.** Blue
guards against unsafe changes to linked mixer channels, Tracks and automation.
References in score text, Piano Roll and tracker objects remain unchanged.
Update those references before playing the project.

### Work with mixer inserts and channel gates

Use **Shift+F5** or **Window → Output → Mixer** in an editable project.
Projects with the mixer enabled also have a Mixer tab on the bottom rail.
Use the toolbar **Enabled** toggle to enable or bypass the mixer, and click
**Extra render time** to edit the render tail in score beats (Enter or blur
commits, Escape cancels). Double-click a linked Track group header to rename
both the mixer list and its associated score Track Layer Group atomically.
Unnamed Track strips display italic `Track N` captions that restart per list.

Use **M** to mute and **S** to solo each non-master strip. **Master** provides
**M** alone. In Audio mode, linked Track headers and Mixer strips edit the same
channel flags while Event flags stay separate. When solo excludes a source's dry
output, the mute hint explains whether its send can still reach Master.
A muted Subchannel can block an included send. When the mixer is bypassed, strip
gate buttons are disabled with an explanation and score headers control Event
flags.

Drag an effect or Send to an insertion line above or below a row, or drop
on empty chain space to append. This moves the original, including its controls,
between compatible strips and Pre or Post. Press Escape to cancel. To place it
with the keyboard, choose **Move Effect** or **Move Send** with **Alt+M**,
then Tab to the destination and press Space. **Alt+Up** and **Alt+Down**
push one position. Right-click to bypass or remove the entry. A library
drop still makes an independent copy. Some changes take effect on the next Play.
Choose **Add Send** or focus a Pre or Post chain and press Insert or
**Alt+Enter**. Pick a Subchannel or Master to create the send. Master cannot
originate one. Double-click a send or press Enter to change the destination
or adjust the linear amount. Space toggles bypass. Escape cancels the current
gesture. Closing keeps accepted changes. Automation locks manual adjustment.

**Move Send** (**Alt+M**) preserves the parameter and automation across strips
and taps. Duplicate or Copy and Paste within the project keeps the authored
amount and curve on a new manual parameter. Cut is unavailable. A copied send
follows a renamed Subchannel. Copy again if that Subchannel was removed and replaced.
If a source strip started routed stereo Score playback with just one eligible Send,
move it between Pre and Post on that strip to hear the change as you play.
On a supported stereo Score with dynamic routing, add a Send during playback
and wait for the new routing to take effect. You can assign Score automation
to that Send and edit its points while the note continues. The curve follows
the current playhead. Remove the assignment to hear the stored amount and
regain manual control. Undo and Redo follow the same changes.

With a compatible engine, that Send can play alongside automation on a new
Subchannel’s level and, with panning enabled, Balance. The Score chooser
offers level and Send. Balance playback supports an assigned line, but the
chooser does not yet offer it.

Once the engine has confirmed those curves, you can add a parallel Subchannel
or Send and adjust it during ordinary Score playback. Moving the automated
Send or changing the signal path that feeds it can require replay. If Blue
defers a level change, undo that change or restore the last confirmed levels
before changing the routes. A group edit affecting several automation lines
can also require the next Play.

For shared Project Audio, give each supported stereo Orchestra instrument
its own Mixer strip. Link it explicitly or give it a unique name matching
the instrument number. Linked strips can have custom names and appear in
any order. The shared Mixer reserves a strip for Master within its
256-strip limit, including Subchannels. The engine also checks available
resources.

You can use several Track instruments, alone or alongside Orchestra
instruments. Keep each strip linked to its Track, even if its label is
blank in a Track group. After replacing a Track instrument, use Stop
and Play again if the running Mixer can no longer match its writers.
Leave panning off and start with empty effect chains for the following
manual layouts. You can route the main output of a source or Subchannel
to another Subchannel. Every path must end at Master. Use the exact
Subchannel names and avoid feedback, even on muted strips.

Starting with Clips, you can reopen several manual Sends on either tap
of a source or Subchannel. They can feed the same downstream Subchannel.
Each keeps its own amount and enabled state. Avoid feedback even when a
Send is disabled or turned down to zero. For more than two Pre Sends on
a source, start with Clips before joining the Score.
You can leave Subchannels idle. Preview an amount, cancel the preview or
edit a Send while a Clip plays. Wait for playback to start before
changing the Send’s routing or enabled state.

During supported shared playback you can assign automation to a Send or
Subchannel level added during that run. Wait for the new path to become
active first. On engines with startup Send automation, you can also assign a
curve to a saved manual Send. Keep it enabled at its original position. A held Clip follows the Score clock through a Score join.
Once both curves are confirmed, you can add and adjust an independent
parallel path. Undo restores the earlier routing. If an edit arrives while a
curve or a mute change is still waiting for confirmation, Blue may leave
that edit for the next playback. Undo the blocked edit before retrying it.
If the transport is parked, the curve stays at the parked beat. Remove the
assignment to restore the stored value.

You can also power on with one or two saved Sends already automated.
Enable both Sends to use a pair and route them to the same empty
Subchannel. Assign a separate line to either or both. With two Sends
and at least one assignment, the Subchannel level can
also have a line on engines supporting shared launcher automation. Edits
to that level line take effect when you restart Project Audio. Shared
audition is unavailable in that configuration. Keep other automation
off. Both the Score and Clips need playable notes. This shared setup uses no audio bins or
scripts. Blue installs assigned curves at the parked beat before a Clip
sounds. You can release one line during playback, save and reopen.
The released Send stays manual and the other keeps following its curve.
Power may offer live input alone if Score and Clips cannot share the engine.

There’s also a Clips-first setup for a saved delay. Use one or two
Orchestra sources, one enabled Post Send, and one Subchannel. Put a
single enabled stereo delay in that Subchannel’s Pre chain. It must
have two independent delay lines, left then right, each multiplying
its own input by a constant before the delay. Keep each gain between
−1 and 1 and each delay between a block and one second. Use manual
controls and no extra effects, parameters or private opcodes.

In that setup, you can switch the Send to Master and back while the
delay finishes sounding. Bypass the delay separately. You can also add one
empty Subchannel feeding Master and one new manual Send to it. Changes
to that path leave the saved delay on its original Subchannel.

With just the original path active, you can also drag the enabled
delay from Subchannel Pre to Master Post and back. Keep the Send and
its destination unchanged during the move. Undo returns the delay
to its previous position. If Blue defers a move, undo it before
trying again.

You can remove the enabled delay at its original Subchannel Pre
position. Once that removal has reached the engine, Undo restores the
effect with an empty delay line. To keep the queued audio, bypass the
effect instead. Keep the original Send and Subchannel in place.
Once the previous delay has faded out, you can move the restored
delay to Master Post and back without losing its new echoes. If you
move it too soon, undo the move, wait for the fade and try again.

A delay outside that format can still run in the compiled Mixer, with route changes
waiting for the next Play.

Click the output under a strip to choose a
Subchannel or Master. A warning marks an unresolved or ambiguous destination.
Select the intended Subchannel by its current name to repair a legacy spelling.
Feedback checks include disabled sends and sends set to zero.

To try live routing, open a copy of the [gain study](../../rust/fixtures/automation-gain.blue).
The tone lasts six beats. For a longer trial, extend the note and its Score
object before Play. Add one Subchannel and set its fader to −12 dB.
Leave the source and Subchannel routed to Master, with stereo output,
empty effect chains, manual levels, looping and panning off, and no mutes
or solos. Start Play,
then change the source output to the Subchannel. The tone should drop by 12 dB.
Undo and Redo switch it back and forth. Output reports the applied frame.
This needs a Blue Engine with live mixer routing support. Changing a send
level keeps a healthy pass running.

In the [single Subchannel study](../../rust/fixtures/live-terminal-return.blue), both
the instrument output and its Send go through Room. During Score playback,
remove Room to hear both paths switch to Master together. Undo restores Room.
This works with one empty Subchannel, open paths, fixed Send owners and no active
panning, processors, automation or independent writes into the bus. A refused
transfer leaves the previous paths sounding. Replay to hear a new channel or a
more complex change to the Mixer layout.

A scheduled Score with a single eligible GenericInstrument can keep playing
through an Orchestra edit. On a direct output or a dry stereo strip feeding
Master without metering, **Apply to Audio** changes future notes. When you
clear **Use** or remove that assignment, held notes finish on the same path.
Once the engine confirms the edit, later attacks are skipped. Undo restores
the original assignment for future notes without replaying missed attacks
or applying source text you are still editing.

If you renumber, disable or remove an Orchestra instrument during ordinary
routed Score playback, Output explains that held notes and later Score notes
keep their original assignments for this pass. Reusing a number does not
give the new strip control of the old notes. Undo restores the original strip.

A Subchannel can receive the main output of one or more channels for a submix.
It can also receive Sends and serve as an effects return.
Choose **Add Subchannel** to create a strip routed to Master. Double-click
its name or press F2 to rename it. Enter or blur commits and Escape cancels.
Right-click the name or press Delete to remove the Subchannel. Confirming redirects
each incoming output and send to Master. Undo restores the Subchannel and its inserts.
Blue may refuse a change that would break a linked track, writer, channel
choice or automation curve. Finish pending edits first. Changes are heard on
the next Play.

Drag a fader relative to its current level or focus it and use the arrow keys
for 0.1 dB steps. Shift+Arrow and Page Up or Page Down move 1 dB. Home sets
−96 dB and End sets +12 dB. Double-click the rail to reset to unity or the
number to enter a precise value. Enter or blur commits and Escape cancels.
Manual levels remain editable under bypass. Automation owns its assigned
faders. Use **M** for silence. These changes keep a healthy pass running.

Open the Mixer gear and select **Enable Panning**. Choose 0, −3, −4.5 or
−6 dB and optionally boost off-center signals. Watch for clipping with boost.
**Balance** attenuates a side without applying the pan law. **Stereo Pan**
stores position and width. As the center approaches an edge, the available
width narrows without changing the saved width. **Dual Pan** allows the
left and right positions to cross. Use arrows for 0.01 steps, Home and End
for the limits or double-click to reset a control. Automation locks its
own parameter. Turning panning off preserves the settings.

With panning enabled at the start of an ordinary stereo Score pass, you can change a compiled strip’s mode, the pan law and boost while listening. On a supported stereo Score that starts with empty chains, you can keep adjusting those strips while adding Subchannels and Sends. You can adjust Balance on a new Subchannel in that pass. Its Pre and Post Sends both take the signal before Balance. Shared playback and switching a new Subchannel to Stereo Pan or Dual Pan need a new Play. A refused setting keeps the previous value.

On an ordinary stereo Score with an empty Mixer and a verified mono Track,
you can insert one independent stereo gain on that Track’s Pre or Post chain.
The panner switches to stereo during insertion and returns to mono after
the last fade block on removal. This requires panning on and no Sends,
Subchannels or active strip automation. Scheduled Track playback keeps its
existing reader. The live gain switch applies to ordinary playback only.

Right-click a **Pre** or **Post** chain and choose **Add New Effect**.
The draft starts in Edit Mode with two inputs, two outputs and Modern style.
**OK** appends and selects the new effect. **Cancel** leaves the chain alone.

With the list focused, use **Cmd/Ctrl+D** to duplicate a selected effect
or **Cmd/Ctrl+C**, **Cmd/Ctrl+X** and **Cmd/Ctrl+V** to copy, cut and paste.
Paste inserts after the selection in that chain or appends when there is
no selection. Each copy has independent controls. The project clipboard
follows a detached Mixer and survives undo. It expires on project close or
replacement. A rejected cut keeps the previous copy. Text fields keep their
own shortcuts.

Double-click an effect or press Enter on its row to open the interface.
A second request focuses the same window. Each insert has its own controls
even when two effects have the same name. Changes share the project's
history. For ordinary insert chains, replay to hear the change. To try two instances, open
[the insert study](../../rust/fixtures/mixer-insert-study.blue)
and compare the Gain controls on either side of Master.

To try live insertion, open a copy of the [gain study](../../rust/fixtures/automation-gain.blue).
Start Play with looping off, panning disabled and empty stereo mixer chains.
While the tone plays, add one effect to **Master → Post** with this code.

```csound
aout1 = ain1 * 0.25
aout2 = ain2 * 0.25
```

Confirm the effect, then try bypass, Undo or Redo. Output reports the applied
frame. This requires a Blue Engine with qualified live mixer startup. Blue can
start with ordered stereo copy, swap, gain or grouped sum and difference
processors. Startup effects and new installations have separate limits.
Startup playback has been tested with 48 effects. Sixteen reusable positions
serve new processors across the Mixer. A bypassed or fading processor can
still hold a position, and the engine also limits cumulative compilation. Try `(ain1 + ain2) * 0.5` and `(ain1 - ain2) * 0.5`
as the two output expressions. Replay for unsupported processor or automation changes.

For the [Master Pre sample study](../../rust/fixtures/live-mixer-sample.blue), use a disposable project copy and start Blue with `--audio-root PATH` for a folder containing a mono WAV named `present.wav` at 48 kHz. Extend the tone and its Score duration for the exercise. Cut the reader before Play. With panning and looping off and the stereo rack empty, start ordinary Score playback and paste it back on **Master → Pre**. The left channel mixes the recording into the tone. The right channel keeps the original tone.

If the file is missing, Undo the paste, put the recording in the authorized folder and Redo. The performance uses a private copy once the reader starts. This exercise covers the study's specific looped reader. It does not enable arbitrary file-reading code or saved reader startup.

On a compatible ordinary Score pass that starts with ordered routing and no
effects, paste one gain with linear or STEP automation into **Pre** or
**Post** on a Source, Subchannel or Master. Keep the original routing.
A gain placed before a Send changes what the Send hears. Moving an
already sounding automated gain to another position requires replay.
STEP holds each level until the next point. Both shapes follow the current
playback time. The automated line can use decimal steps such as 0.10. The
knob moves continuously after you remove automation. If a step could take
the gain outside 0–1, Blue defers the insertion until replay.
Undo removes the inserted gain and Redo of
the latest eligible paste follows the curve at the later time. Its knob stays
locked to automation. After the paste takes effect, assign the parameter to a
Score layer and move a point. Point edits, Undo and Redo follow the current
playback time. Remove Automation returns the gain to its saved knob value
over ten milliseconds. Undo resumes the line at the current playback time.
Once the gain is released, drag its knob to hear the level. Escape restores
the previous value. Releasing the knob commits one edit. Undo and Redo
update the same processor. Reassign the parameter to resume its retained line.
If Blue defers a change, play again to hear it.

When Score and Clips share playback, you can paste one compatible stereo
gain into **Master Post**. Start with no effects, keep the routing unchanged
and use one continuous linear automation line beginning at beat zero, with
no value steps. The gain follows the current project beat. Undo removes it.
Redo uses the beat playing when the gain returns. Replay to hear edits to
the line or a change back to manual control.

On a supported stereo Score, start with an empty chain or with compatible
stereo effects already in place. Add a two-channel trim before or after a Send. Moving it ahead
of the Send changes what the Send hears. Duplicate the trim and move the
copy to a Subchannel to control that path independently. Bypass, remove,
Undo and Redo follow the selected copy. If Blue declines an edit, the last
confirmed mix continues. You can still turn off a manual Send when the
pending effect is the only obstacle. Restore the previous chain or replay
the Score before turning that Send on again.

Try [the live delay study](../../rust/fixtures/live-delay.blue) during Score
playback. Select the first delay under Master Post, press Alt+Down to move
it past the gain and try Undo and Redo. Each delay keeps its own echoes.
Bypassing a processor pauses its history until it is enabled again.
This live path covers the study's specific fixed stereo cross-feedback
delay and eligible gains. You can add a matching delay to a running eligible
Master Post chain, duplicate it and hear the second set of echoes. After a
removal reaches the engine, Undo restores the settings with fresh echoes.
Bypass instead to keep the existing delay memory. If the engine runs out
of slots it keeps the last working chain. Play again to start fresh.
Other delay designs and user opcodes can require another Play.

For a stereo Score with just one supported delay under Master Post and no
Sends or Subchannels at startup, move that delay to a source strip while it
rings. Add a Subchannel and Send, then move the delay before or after the
Send, or onto the Subchannel. Moving it, including Undo and Redo of the
move, keeps its echoes. Bypass pauses the delay after the fade. Enable it
again to resume the stored echoes. Deleting it ends that instance.

For a live code edit, open the [private gain study](../../rust/fixtures/live-private-gain.blue)
and start Play. Under Master Post, open **Edit Effect Definition** for Post gain.
In **UDO**, change the multiplier in ScalePost from `0.5` to `0.25`. Choose **OK**
to halve the level or **Cancel** to leave it alone. Undo and Redo also update
the running gain. This works for a single isolated stereo gain with a private
mono opcode and no parameters. Other bodies can wait until the next Play.

If you move an effect out of a running Master Post rack to a chain that
cannot take it live, the original rack keeps sounding. Other bypass
changes in that rack wait too. Return the effect or start playback again
to use the new order. Independent level changes can still be heard.

During ordinary Score playback that starts with an empty rack, paste a
supported stereo gain with one manual knob into Master Post. Once Blue
confirms the effect, drag the knob in its active interface to preview.
Press Escape to restore the sound or release to commit one edit. Older
engines without ordered previews apply the value on release. This path
does not install automation during playback. You can duplicate the gain or
paste another supported gain in the same Master Post chain. Each knob
controls its own effect, even when the names match. Bypass one to hear
the other in isolation.

For separate left and right levels, try the [stereo gain study](../../rust/fixtures/mixer-stereo-gain.blue)
as a copy source. Paste its Master Post gain into a compatible Score pass
that started with an empty rack. The two manual knobs adjust the two
channels independently. Bypass switches the whole effect.

On a compatible stereo Score that started with an empty rack, move either
inserted manual gain between Pre and Post on a source, Subchannel or
Master. Move the gain above a Send to change
both the main signal and the signal going to the Subchannel. Move it below
the Send to adjust only the main signal. Undo and Redo change the running
order too.

A stereo Master Post gain can also use a single manual knob already in
the effect when Play starts. For a knob named `gain`, the two lines are
`aout1 = ain1 * <gain>` and `aout2 = ain2 * <gain>`. Start with the
effect enabled. Adjust the knob, bypass it or move it among eligible
Post effects. An installed gain can hand its existing control to Score
automation. If the engine declines a value during handoff, Blue keeps
manual writes from taking over the curve and may withhold an unmute or
repeat. Correct the automation or start a new Play. Adding or replacing
a knob, changing its binding or installing a new rack with automation
can require another Play.

One enabled Master Pre effect with the same two gain lines and a manual
knob can stay in place while you change eligible Post effects. Adjust its
gain or bypass it during ordinary Play. Moving it to another position
or routing the mix through a live graph requires replay.

For a supported stereo Score starting with an empty Mixer rack, direct outputs to Master and no Subchannels or Sends, add a Subchannel during Play. Route the source to it, or add a Pre or Post Send. Once Blue confirms a new route, drag the Subchannel fader or Send amount to hear a preview. Cancel to restore the committed mix or release to keep the edit. Undo and Redo use the same playback pass. If a route cannot be confirmed, the last accepted mix stays in use and Blue reports the problem.

The [send study](../../rust/fixtures/live-send-study.blue) exercises level, bypass
and destination changes on an existing post-fader send. The [two-tap study](../../rust/fixtures/live-two-tap.blue) adds one pre-fader send on the source. Lower the source fader to hear the Pre Send on its own. Both Sends support level, bypass and destination changes on this routed pass. A routed source can start with up to two manual Pre Sends. Adjust either Send independently. With both taps occupied, moving a Send between taps requires replay. On these preconfigured studies, adding a destination after Play also requires replay. Until then the last confirmed path keeps sounding.
See the [live playback checks](../../openspec/specs/host-execution/evidence.md#phase-149-live-mixer-and-instrument-revisions)
for the supported routing and scheduled BlueSynthBuilder profiles.

Right-click an effect and choose **Edit Effect Definition** to change its name,
input and output counts, style, interface, Csound code or comments. In
**Interface**, switch on **Edit Mode** to design the controls. The **UDO** tab
lets you add, edit, reorder and preview this effect’s local opcodes. Update callers in **Code** before accepting a renamed definition. **Cancel** discards both edits. **OK** applies the whole draft as one
undo step. **Cancel** discards it. If the project changes in another window
or Save As changes the path, cancel and reopen the definition.

### Read mixer levels

Open **Mixer Settings** with the gear and check **Enable Meters**. Enable
the Mixer and press **Play** to measure the next performance. A new project
has meters selected and the Mixer enabled unless changed in Settings. Older projects without meter
settings open with meters off.

The bar shows RMS level. The light marker holds a sample peak for one second.
A red indicator latches for two seconds at or above 0 dBFS. The number holds
the loudest peak on any output for this pass. **-inf** means idle or below
the display floor. A dash means readings are unavailable. After an interruption, fresh readings start a new peak and clip history. When outputs
outnumber screen pixels, each visible column shows the loudest values and
any overload among its neighboring outputs.

Click the meter or the number, or focus either and press **Enter** or **Space**,
to clear the strip's peaks and clip indicators. Playback and saved settings
stay unchanged. Right-click or press **Shift+F10** for **Clear Meter**,
**Disable Meters** or a profile choice.

- **Peak/RMS** gives more space to levels above −20 dBFS.
- **Peak/RMS Linear** spaces decibels evenly from −60 to +6 dBFS.
- **K20**, **K14** and **K12** mark zero at −20, −14 and −12 dBFS RMS.
  These are visual references. Peak numbers and clipping stay in dBFS.
  Monitor calibration is separate.

Profile and enablement changes are undoable and saved in the project.
A running pass goes on with the old settings and says so. The next **Play**
has the new ones. See the [engine requirements](#play-audio) if readings are unavailable.

### Edit and save

Edit a phrase, instrument or project code directly. Blue groups continuous
typing into an undoable change after half a second of inactivity or when
you leave the field. You can edit Score Object Properties while working on
the phrase. Switching targets, saving and starting a new Play use the latest
valid text immediately. Complete any marked input or correct invalid values
before continuing. Only Save writes the project file.

A change that a running pass cannot take is heard on the next Play. For live
instrument replacement, open the
[scheduled Piano Roll study](../../rust/fixtures/scheduled-piano-roll.blue)
and start Play. In Orchestra, change the oscillator frequency from `p4`
to `p4 + 550`. Click **Apply to Audio** (the circular arrow) or press
Cmd/Ctrl+Shift+Enter in the instrument body. Blue commits that draft to
the project and asks the running performer to change future attacks.
Held notes keep their sound. Save, Undo and Redo alone
leave the sounding instrument unchanged. You can save first and apply later.

**Modified** means the visible code differs from the version confirmed for
this instrument in the current session. There is no audio badge or action
while audio is off, during the first load, for an instrument the engine has
never received, or when the code matches. The window title tracks file changes independently.
A saved project shows `Blue - study.blue`. An edit adds ` - [modified]`
until you save or return to the saved version. Before the first save,
the title reads `Blue - New Project - [UNSAVED PROJECT]`. On macOS the
close button also shows the native edited dot for pending changes.
Save keeps any audio difference. A fresh Play uses your latest edits.
**Applying** means Blue is waiting for the performer. With **Failed**,
correct the code and try again. **Next Play** explains why the change
requires a new performance. Reverting to the sounding code clears the
Modified label even if the project still has unsaved changes.

When you launch Clips first, **Apply to Audio** can also update eligible
numeric GenericInstruments with their own stereo Mixer strips. Select
one instrument at a time. Applying one leaves other **Modified** bodies
pending. Leave panning off, use direct oscillator outputs and keep the
note fields each instrument needs. After Stop, launching a Scene from a
powered project uses the committed sources. Blue starts a fresh session
if any committed body still differs from its sounding version.
Input-only playback cannot take a live replacement.

This works for a scheduled Score with one eligible numeric GenericInstrument
or fixed-control BlueSynthBuilder assignment and the mixer off. A direct
stereo BlueSynthBuilder with one eligible manual knob can also use this
during Play. Change the knob on Interface and send new instrument code
from Code. The knob affects held and future notes. The new code applies to
future notes. Changing the knob, its binding or automation in the designer
may require a new Play. Finish competing drafts, text composition or code
completion before applying.

When Java is enabled, the next Play regenerates the CSD. **Edit → Undo** and **Redo** operate on the focused text buffer
or the owning project. An empty local input history protects the project.
Blue records text buffers settled together as one history entry.
**Save** applies pending edits and writes the project. It refuses symlinks,
read-only files and detected external changes. Failed saves retain history.
Closing with unsaved work asks for confirmation.

To check the copy above, select **2 · Sine Phrase** and change 550 to 660.
Click the first row and verify it still has 440. Switch back to check that
the second editor still has 660. Undo and redo
should restore 550 and 660 in the generated CSD. Save and reopen the copy
to verify both rows. With audio available, play the project and check the
second tone changes after replay. A running pass keeps the old score text.

The project panel uses rem units. Each score row resolves its two-rem
height once for the GPUI element that both paints and handles clicks.
There are no fixed pixel dimensions or new hairlines in the selector.
The headless selection test changes the theme baseline from 14 to 18 px
and clicks the rendered row centers without adjusting editor zoom.

On macOS use Cmd+S to save, Cmd+Z to undo and
Cmd+Shift+Z to redo. Elsewhere substitute Ctrl for Cmd. Windows also
accepts Ctrl+Y for Redo.

### Author scenes and clips

Open **Window → Editors → Clips**. If there are no Tracks, use **Add Track Layer**. Choose **Create Scene** and use a bin's menu to create a GenericScore, PianoRoll or PatternObject. Use the scene menu to edit its name and color, duplicate it, move it or remove it. A scene and its clips go at once; Undo restores them. Drag a clip to move it. Editing a GenericScore changes the clip's local text.

For a PianoRoll bin, press Enter, double-click or choose **Edit Piano Roll**. The Score Object Editor takes focus so Delete removes selected notes. Use **Edit clip…** to change the name or color. Finish a rename or a Place in Score dialog before editing the notes in another window. Edits to an eligible playing loop take effect on repeat.

A blank bin means Keep Playing. A Stop marker releases its Track when that scene is launched. Launch Quantization and Launch Mode are project settings. Removing a Track removes its bins in the same undo step.

Copy a root Track item and paste it into a bin, or drag a library SoundObject there. Copy a bin with Option-drag on macOS or Ctrl-drag elsewhere. Dropping, moving or pasting onto a filled bin replaces it without asking; Undo restores it.

Copy or Cut on a clip also pastes into the Score and Blue Live, within the same project. A Score paste makes one pass of the clip, without its launch mode; pasting into another bin keeps the mode. Audio clips paste only on a Track layer. Blue Live takes only the sound objects it can hold, so no audio and nothing tied to project definitions or automation.

Drag a clip onto its Score Track, or choose **Place in Score** on a scene, to preview a finite passage. Type an insertion beat and optional duration, refresh the preview and resolve any collision before applying. Undo restores the whole passage in one step.

### Launch clips

Choose the triangle on a bin or scene, or select it and press Space. Escape cancels preparation or the selected pending launch. The Track stop and **Stop All Clips** follow Launch Quantization. An empty cell keeps playing, while a Stop marker releases that Track. The panel distinguishes queued requests from confirmed engine changes. If a clip restarts before an earlier Stop or Return reaches the engine, Blue can decline the stale action. Use the current Track control again to act on the new launch.

Try `rust/crates/blue-host/tests/fixtures/clips-launcher.blue` with the shared Blue Engine. Clips play the project's instruments (including BlueX7 and Track instruments), UDOs, function tables and mixer with its effects, Sends and buses, at one constant tempo. A bin can hold any sound object that produces numbered notes (a fraction such as `i1.5` names one instance), with note processors. Script bins, instruments and processors run only after you [allow scripts](#allow-project-scripts); starting clips asks, unless Project Audio is already running without them. Instrument knobs and mixer controls stay live while clips play, after later launches and after Return to Score. Other edits leave it sounding: it keeps the clips it compiled, and Play or a launch once it is silent compiles the project again. Play (Join Score) beside sounding clips joins what they compiled. If the Score can no longer share the recompiled Project Audio, Blue turns Project Audio off, says so and plays the project as usual; a clip launch is rejected with the reason and Project Audio stays on for input.

Every occupied bin must qualify, or nothing starts and the message names the part. A direct Machine bin can play literal Csound notes with **Score** output when the graph needs no scripts. A direct **Audio** Machine with a fixed BlueSynthBuilder instrument can also sound in a dry instrument-only Clips session. Each bin has its own voice. Stop and launch again to hear a changed instrument. This excludes controls, channel bindings, scripts, combined Score and Audio output and recorded scenes. With Clips playing first, you can join the Score and return a Track to a Machine placed directly on it. Use literal Csound notes, Score output and ordinary project instruments for the Score part. Its notes cannot address the private clip voice. Keep recordings out of this handoff. To edit a Machine’s note text, use the source project. The Clips panel currently edits its metadata. For **Original audio**, use stereo WAV excerpts on otherwise empty, unmuted Tracks at constant tempo. Each bin can loop independently. Launch a scene to start its Tracks together. Grant access to one folder containing all of the recordings, match the project sample rate and choose an explicit range and Trigger from Start. Choose One Shot or Loop. Loops must span a whole number of engine control periods, at least two. Check Playback describes prerequisites without opening the file. A fresh launch restarts the excerpt. Track Stop keeps the session. Use the main Stop before switching to Score, changing the recording or playing a revised loop. Save As withdraws access for new launches. Pause, effects, stretching and fades remain unavailable for this launch.

A mixed scene can add GenericScore or PianoRoll notes on separate Tracks. Use a single enabled GenericInstrument numbered 1 without global code, always-on code or embedded UDOs. Keep the Mixer off. All occupied cells must qualify, even to launch one bin. While a mixed scene plays, you can change notes in a repeating synth clip. The last accepted edit takes effect on a repeat, after any queued Track changes finish. Undo can restore the earlier notes. Both recordings keep playing. Stop and start again for a different recording, instrument, one-shot or layout, or to launch a new scene after editing.

Outside these profiles are nested or scripted Machines, private Machine instruments, line objects, instrument-making sound objects, tied or text note fields, Score statements in Global Score or Tables, and Score automation or Score note processors when the Score has notes. In a project without Score notes, an automated control holds its value at beat zero until the automation is removed. Start Play (not a clip) on a project with instrument or mixer controls to hear the arrangement alone with its automation.

### Switch between Clips and Score

Put notes on the project's root Tracks. Start with **Play**, then launch a clip on one Track. Use its **Return to Score** action for a quantized switch, or **Return to Score Now** at the next engine boundary. **Return All to Score** restores the arrangement across Tracks. A Track stop leaves that Track silent until you launch another clip or return it to Score.

You can also start with a clip or scene, then choose **Join Score** in Clips. Score joins the running clock and leaves overridden Tracks alone. The shared transport starts with the saved Score loop when there is a playable range. Marker navigation, Rewind and Loop affect this performance only.

On the shared transport, the primary control switches to **Pause** and then **Resume**. Resume before launching another scene or returning a Track. With Project Audio powered, **Stop** parks the session for replay. Turn off Project Audio to end it. Ordinary playback and unpowered Stop still end the performance.

While Clips and Score share a performance, **All Notes Off** releases managed input notes. **Stop All Clips** leaves the joined Score playing. The instrument fader affects notes using that instrument, including Blue Live and MIDI. A Subchannel fader changes the contribution through that Subchannel. Editing a fader with Project Audio off does not start playback.

Score, Clips and Project Audio can share live routing on a simple stereo
project. For Score, start at the beginning with no end marker or extra
render time. Unsupported layouts keep ordinary Score playback. For a simple example, use one numbered instrument
feeding its own dry Mixer strip, no panning or automation, and an empty
path to Master. Add a Subchannel and a Post Send while a Clip is held.
Undo removes the Send without restarting the Clip. You can also reopen a
saved Pre and Post pair on one or two empty Subchannels. Join Score and
keep editing the same mix. If Output reports that an edit could not be
applied, the previous mix keeps playing. Undo the edit, or stop playback,
turn Project Audio off and start playback again to use the current
project mix.

## Use local Track audio

When you open an editable, saved project with recordings, select **Choose Folder…**
to let Blue read recordings for this session. After reviewing any recovery copies
and temporary files, you can decline and keep editing. Try again later with
**Tools → Missing Audio Assets**. A missing or unreadable file can be relinked
there. Relinking is undoable. The chosen folder grants no script access.
Save As and Revert end access granted in the picker.

Blue looks for a relative recording beside the project, then in the chosen
audio folder. For a bare filename it also checks the project media directory
(default `media`) and the directory named by `SFDIR`, in that order.
Every file must still be inside the authorized folder. An absolute path
or local `file:` URI names one file directly. Moving the project or setting
an environment variable grants no additional access.

You can also supply a folder at launch.

```sh
pnpm rust:ui --edit-project --audio-root /path/to/wavs /path/to/project.blue
```

The directory applies only to this project. Relative files resolve inside
it. The app reads WAV headers in the background and checks playback files
again on **Play**. Reopening a project or using Save As requires a new grant.
The audio option works without Java. Both options may be supplied explicitly.

A linked track containing only verified mono clips with no active effects
gets **Mono Pan**. Other strips keep their stereo controls. Simple mono and
stereo Track clips can loop over the original source. Playback can start
within a loop. Ordinary Score playback also supports bounded excerpts and
fades. Missing or changed files can prevent playback. Review **Output** for
details. Mixer panning supports one or two project outputs.

Click a Track clip to open the lower Score Object Editor. With audio folder access, it shows the full recording and the portion in use. Use **Preview** to hear the selected placement with project-wide setup, and the transport Stop control to finish early. Use the timing fields for precise values and the Score handles for fades.

To stretch a WAV added with **Add AudioClip…**, right-click the clip,
choose **Fit to Beats…**, enter a positive beat count and choose **Fit**.
The first fit uses **Sync Speed**, which preserves pitch. Choose **Re-Pitch
Speed** in the clip menu to let the pitch follow the playback rate.
For example, doubling the playback time drops the pitch one octave.
**Original Speed** restores the original length of the selected passage.
Changing speed leaves the recording on disk untouched.

Calibration needs a known source end. On an older clip with no recording
length, enter **Source Out** first. Stretch playback requires constant tempo across the
clip, a mono or stereo recording and sufficient space in the Csound table
budget of 16,777,216 samples per render, including channels and padding.
Very short excerpts may require Re-Pitch. Reverse and additional clip
processing remain unsupported.

With audio access enabled, a single eligible audio-only Track at fixed tempo
can use up to 64 prepared clips. Overlapping clips play independently.
Blue prepares Sync and Re-Pitch excerpts in private WAVs for each run.
Starting partway through Sync uses ordinary playback to preserve the
analysis startup. Tempo steps and ramps also use ordinary playback for
Original clips. For Sync and Re-Pitch, ordinary playback and disk render can
use a constant-tempo interval between changes. Changes exactly at the start
or end are allowed. Stretched clips cannot cross a tempo change.

Prepared playback allows up to 64 MiB per source, 128 MiB of retained audio
and 128 MiB of staged reader files. Blue checks the authorized recordings
again before playback. If a source changes during preparation, press Play
again to use the replacement. Live Mixer controls and meters continue to
use ordinary playback.

## Allow project scripts

Opening a project runs no script. When you Play, render, freeze, Test, trigger, launch a clip or enter a console command that needs a script, Blue asks first. **Allow Once** lasts until you close the window. **Always Allow** (saved projects only) remembers the file and a fingerprint of its scripts; Blue asks again if another program changes them. Saving your own edits in Blue keeps it. **Don't Allow** is the default. Play asks only for scripts in the Score; a scripted clip asks when you launch it from silence. Turning on **Project Audio** still starts input if you refuse; a launch then says why clips were left out, and turning it off and on tries again. JavaScript and Python/Clojure are separate permissions. Downloading a project's Clojure libraries also requires approval of the listed libraries, versions and repositories.

**External commands** require separate permission. An External SoundObject or a Machine with External score generation can run shell commands with your account’s access to files and the network. Check the command preview and input text before allowing execution. Choose **Don't Allow** if you do not trust them. **Always Allow** requires a saved project with no unsaved External edits. Changing a command or its input text invalidates that permission. Editing a running clip never executes its new command at the loop boundary.

Allowed scripts run with no further question. Python and Clojure have your user permissions, including filesystem and network access, and can load other files, which the fingerprint does not cover. Allow only projects you trust. OSC and MCP never ask this; they report that the project must be allowed first. An MCP permission to edit, play or render gives no permission to run scripts.

**Settings → Scripts** lists remembered projects, with **Remove**, and holds the path of the Java helper. Project Properties shows the open project's permission and can withdraw it. Withdrawing External permission cancels pending and running External work. Audio already sent to the engine can continue playing.

In **Settings → Scripts**, you can enter an absolute path to a trusted Python
library folder. Apply the change and reopen the project. Packaged top-level
modules take precedence. Leaving it empty keeps the packaged search path.
An unavailable configured folder can prevent the shared Java helper from
starting, including for Clojure. Correct or clear the path and reopen.
This setting does not grant permission to run a script.

Python and Clojure need Java 17+ and Blue's helper. Blue looks for it in `--java-jar`, then the path in Settings, then beside the application, then (debug builds) in the checkout. To build it, run `pnpm --filter @blue/java-runtime build` with Maven installed.

## Play a trusted JavaScript project

To allow a trusted file for one run without being asked, launch from the repository root with

```sh
pnpm rust:ui --edit-project --javascript /path/to/trusted.blue
```

The grant applies only to this project. It is never saved. Revert, opening another file, or saving under a new path clears it. Omit `--edit-project` for read-only playback. Java and audio access require separate grants. Blue uses an in-process QuickJS interpreter, so only enable it for trusted code. Csound receives the generated text during rendering.

Each compile starts fresh and shares definitions between initialization, score and instruments. **Test** in a JavaScript SoundObject runs only its current draft, including its enabled Process on Load, in a separate fresh interpreter. Select **Window → REPL → JavaScript Console** to keep definitions between commands. **Script → Reinitialize JavaScript Interpreter** resets the active project’s open console. Cancel retires its worker.

JavaScript runs synchronously without Node, project globals, a module loader or host APIs. Queued Promise jobs are unsupported. Limits include 64 MiB of VM heap, a 256 KiB stack, 1 MiB per source or result, 16 MiB of combined generated text and at most 15 seconds per evaluation. The console accepts commands up to 16 KiB.

## Play a trusted Java project

With Java 17+ and Maven installed, build Blue's separate helper. To allow one trusted project for a run without being asked, use the repository root.

```sh
pnpm --filter @blue/java-runtime build
pnpm rust:ui --java-jar "$PWD/packages/blue-java/target/distribution/blue-java.jar" --edit-project /path/to/trusted.blue
```

Omit `--edit-project` for a read-only project. Jython and Clojure scripts have your user permissions, including filesystem and network access. This option is never saved. The [Java runtime](../../rust/README.md#trusted-java-projects) is separate from the app bundle.

Generating CSD and starting Play include valid project edits automatically.
Play compiles the committed snapshot in the background
and starts an owned engine session with the prepared Score and controls.
Stop, committing a change, undo, redo or closing the app cancels pending
generation. A failed attempt leaves a diagnostic in the project and
**Output**. The next Play starts a fresh session.

In the Python instrument editor, **Test** or **Cmd/Ctrl+T** evaluates
the current body with the same per-project Java grant. The result opens
as read-only Csound text. Each Test starts a fresh helper, so project
on-load definitions are unavailable in the preview. Cancel stops the
helper and discards its result.

## Perform with Blue Live

Choose **Window → Blue Live** or press Cmd/Ctrl+8. Select an empty Live Space cell and press Enter to add a GenericScore. Press Enter again to edit it. Right-click for the nine Add SoundObject choices, Rename, Cut, Copy, Paste and Remove. Use Cmd/Ctrl+C, X or V for a single object within the project. New or replaced cells start disabled. A copied or cut cell also pastes into a Clips bin as a one-shot clip. Blue groups cell score, script and Live Code edits after a 500 ms pause. Leaving the field, switching cells or tabs, starting Play or saving includes valid edits immediately. The cell menu controls whether it participates in **Trigger**. **Trigger Selected** plays one cell. Turn on Project Audio before playing. **Repeat** schedules the enabled cells according to Live tempo and beat count. All Notes Off cancels the current repeat.

Click a PianoRoll or PatternObject cell to select it for performance. Press Enter or Space, or choose Edit Piano Roll or Edit Pattern from its context menu, to work on notes or pattern rows in Score Object Editor. You can edit a disabled cell without enabling or playing it. Double-click still toggles the cell. Edits enter project history and affect the next explicit trigger. At high zoom, scroll Live Space to reach the grid.

In a small Pattern editor, Tab and Shift-Tab scroll the focused field or its caret into view. Trigger Selected and Trigger use the finished Pattern row edit. Finish composing text or correct invalid dimensions before triggering. The placement Test command stays with the Score.

A trigger accepts any cell that generates notes, including PatternObject, PianoRoll, JMask, Tracker, PolyObject and Instance cells with note processors. Unseeded random processors and JMask draws get a new seed for every batch. Preparation runs in the background. A newer trigger replaces one still being prepared. Wait for a pending trigger or playback start to finish before starting a separate selection audition. If Blue is handing audio over to that audition, wait before triggering cells or changing Repeat. Stop cancels the handoff. A batch already running its scripts finishes first, each within its time limit, and its notes are dropped. Escape cancels it at once. Stop, All Notes Off, Escape and turning off Project Audio discard it silently. Editing the project discards it and Blue says that the project changed, except when the edit only saves the Repeat setting. One failing cell rejects the whole batch. A batch holds up to 64 notes with up to 64 p-fields after p3, and a quoted string holds up to 1,024 bytes. The engine rejects a whole batch that names an instrument it does not have and reports it in the playback messages. A Machine placed directly in a cell can use **Score** output with literal Csound notes. Use an enabled, nonempty numbered Orchestra instrument from 1 to 32767. Keep scripts out of that batch, including in sibling cells and processors. Nested Machines and private Machine voices cannot join it. Audio, Frozen, Line and Zak objects and external Scala tuning files remain unsupported. External commands need separate permission. Repeat prepares each batch ahead of its beat. If one is not ready, Blue reports the skipped beat and uses the batch on a later beat.

Script cells and script note processors run only after you [allow scripts](#allow-project-scripts). Trigger and turning on **Repeat** ask. Repeat beats and OSC never ask. One script session lasts while Project Audio stays on. On Load runs once in it and script variables carry over between triggers and beats. In a JavaScript cell, top-level `let`, `const` and `class` names last for that run only. Use `var`, `function` or `globalThis` to keep a value, or declare it in On Load. A cell that starts with `"use strict"` keeps only `globalThis` properties. A new session starts after Project Audio is turned off, after On Load code changes, and after a script is cancelled, times out, leaves asynchronous jobs queued or fills the JavaScript heap. Saved sets recall enabled cells. Live Code is stored with the project. Use Cmd/Ctrl+Enter to explicitly evaluate Csound in the current Project Audio run. Typing or saving alone never evaluates Live Code.

## Import a MIDI file

Choose **File → Import MIDI File** and select a format 0 or 1 file with PPQ timing. Include the streams you want and set each instrument ID and note template. **Trim** moves leading silence to the object's start without moving the notes in the piece. Choose Track or SoundObject layers, then **Import** to open a separate unsaved project. Assign matching instruments before playing it. Cancel leaves the open project untouched.

## Play the virtual keyboard

Open **Window → Properties → MIDI Mapping** to set key and velocity mappings or load a Scala scale. Apply a constant with Enter or cancel with Escape. Turn on **Project Audio**, then open **Window → Output → Virtual Keyboard**. The default **Focused Target** follows a selected Orchestra assignment. Select the installed instrument before playing. A focused Track without a supported voice shows why it cannot play. Choose **Direct Channel** to route by channel instead. Its channel must match the qualified numeric input instrument (1–16) on a supported scheduled or Clips project. The **Routing** dropdown in either MIDI Mapping or Virtual Keyboard controls both hardware and on-screen notes for this project. Changing it leaves the saved project untouched. All Notes Off releases managed voices. Stop or turn off Project Audio to end the performance.

Check **Settings → MIDI** for device status and **MIDI Mapping** for the current route.

Physical MIDI 1.0 inputs stay connected across panel and window changes. Only the active project receives notes. Turn on Project Audio and select a playable instrument to hear them. Notes played while audio is off are never replayed. All Notes Off releases voices without disconnecting devices. After a lost connection use **Settings → MIDI → Rescan**.

Desktop builds use midir on Apple silicon, Linux and Windows. On macOS a separate instance of Blue receives each input, with a native CoreMIDI observer for device changes. Intel Mac input is unavailable because the receiver requires Apple silicon packet alignment. Linux builds require pkg-config and ALSA headers (`libasound2-dev` on Debian). Linux and Windows periodically check device identity. Linux remembers the ALSA port address and name. Identical hardware can reuse a port across launches. A rapid disconnect and reconnection at the same address or a driver overrun can go unnoticed. Use All Notes Off if a note sticks.

## Play audio

Right-click the **Project Audio** power button or use **Project Audio Mode**
in Realtime Settings. The preference applies across projects.

- **Render on Play** (default) releases the engine after playback stops.
- **Always On** keeps a shared Score or Clips session ready after Stop.
  You can select it during confirmed playback or Pause if managed input
  is available, or before your next compatible performance. Independent
  Score playback still ends at Stop or completion. Play starts a fresh pass.
  Scheduled playback keeps live note and Orchestra editing.
  Opening a project and choosing a mode never start audio on their own.

Click the power button to hold Project Audio manually or turn it off.
Switching to Render on Play releases an automatic hold once idle. A manual
hold lasts until you turn it off.

You can edit without audio. For project playback on macOS or Linux, install
double-precision Csound 7 and libzmq 4.3.5, and build a current Blue Engine from
the repository root.

```sh
pnpm --filter @blue/engine-native build
```

Set `BLUE_ENGINE_PATH` to override engine discovery. The app looks beside its
executable and in the checkout's platform-specific `native/blue-engine/dist`
directory. Blue Engine uses `LIBCSOUND_PATH` when supplied. The GPUI client
looks for the libzmq shared library in standard Homebrew or Linux locations.
Set `BLUE_ZMQ_LIBRARY` to its absolute path if the app cannot find it. The
local macOS bundle does not include these shared libraries.

Windows uses [authenticated loopback TCP](../../native/blue-engine/README.md#running).
Use a matching engine and a CURVE-capable libzmq 4.3.5 DLL. Native Windows
playback qualification is still pending. Unix defaults to private IPC.

Only play trusted files. Csound runs options and opcodes with your
permissions. Opening a file leaves audio stopped. Choose **Play** or press
Cmd+R on macOS or Ctrl+R elsewhere. Press the same shortcut or choose
**Stop** to end playback. **View → Output** shows the last 32 KiB of
diagnostics and opens on playback failure unless doing so would hide an editor with pending changes.

If a manually started project cannot reach its audio engine, Blue can retry
one startup timeout after the first child exits. **Recovering** and
**Recovered** appear in the Playhead card. If startup still fails, choose
**Restart Audio Engine** to try once more, **Show Diagnostics** to inspect
or copy the report, or **Cancel** to leave playback stopped. A restart
continues the waiting request. It does not re-evaluate scripts or replay an
uncertain engine command. For a Csound compile error, correct the score or
instrument and start a new Play.

**Project Play** uses the committed range and enabled Score automation.
Changes to curves, controls or the Score take effect on a fresh Play.
A project with the Mixer and meters enabled and a supported layout shows
[server meter windows](../../native/blue-engine/README.md#acknowledged-ordinary-mixer-windows).
These use Csound's actual full scale and preserve short peaks between
reads. If a required capability is unavailable, check **Output**, use a
current engine and try Play again. A compatible fixed Score can play once
through the standalone service when the engine reports a missing capability.
That fallback requires Loop off and no control, gate, panner or meter bindings.

A supported single-instrument PianoRoll can reschedule a future note during playback. Fixed BlueSynthBuilder controls are part of that startup. Changing a frozen value requires a new Play. Editable live controls and meters keep their ordinary playback path.

Eligible track-free projects can use shared transport while Csound performs the original Score. If the device refuses this mode before publication, Blue can use the ordinary plan. A lost playback acknowledgement ends that attempt. Check **Output** before pressing Play again.

**Standalone CSD** uses the separate `--run-csound` service and needs Csound
and Blue Engine. Edits to the CSD buffer take effect on the next run. The
working directory is the imported file's directory, but includes relative to
the snapshot may resolve in the system temporary directory. Each run owns its
child process and its own log.

To test a real loop and render a new instrument to a temporary WAV without
opening an audio device, set `BLUE_ENGINE_PATH` to the newly built executable
and run these tests from `apps/blue`.

```sh
cargo test --locked offline_project_repeats_one_snapshot_and_stops -- --ignored
cargo test --locked offline_arrangement_plays_the_authored_instrument_after_reopening -- --ignored
```

## Local macOS bundle

From this directory, run `sh macos.sh` after building Blue Engine.
The desktop uses native library storage. See [test installers](packaging/README.md) for GitHub builds and platform requirements.
The script stages the engine beside the debug binary and inside
`target/Blue.app`. The bundle uses [Blue’s local icon](assets/blue.icns) and stages [licenses and notices](notices.sh). Check the finished bundle with `sh notices.sh check "target/Blue.app/Contents/Resources/licenses"`. Follow the [distribution checklist](../../LICENSING.md#rust-dependency-and-bundle-review) before distributing binaries. Launch the bundle through Finder for the macOS app icon. Running the bare executable bypasses bundle metadata.

The script uses `BLUE_ENGINE_PATH`, the current worktree's
engine build or the main checkout's build. Rebuild after changing either
binary. The script leaves the bundle unsigned. For local ad hoc signing
and launch, run the following from this directory.

```sh
codesign --force --sign - "target/Blue.app/Contents/MacOS/blue-engine"
codesign --force --sign - "target/Blue.app"
open "target/Blue.app"
```

## Checks

To run the opt-in authoring, replay and WAV render check from the repository root on macOS with Csound 7, set `BLUE_ENGINE_PATH` and `BLUE_ZMQ_LIBRARY` to the absolute paths of the engine executable and libzmq 4.3.5. This test uses a disposable project and null audio.

```sh
node rust/toolchain.mjs gpui test --locked --features gpui-kit/test-support -- --ignored compose_from_welcome_save_reopen_play_and_render --test-threads=1
```

For the longer study, the test uses Welcome and the actual editor controls to compose, save and reopen before playing. It measures replay and two WAV renders with a cancelled render between them. It substitutes picker replies and captures audio to temporary files.

```sh
node rust/toolchain.mjs gpui test --locked --bin Blue --features gpui-kit/test-support -- perform_ui_authored_composition --ignored --test-threads=1 --nocapture
```

To verify a library instrument through Copy, Paste, Undo, Redo, Save, reopen and Render to Disk, use the same engine and point `LIBCSOUND_PATH` at the Csound 7 library. Run these commands from the repository root. The test uses temporary SQLite and project directories and writes a disposable stereo WAV.

```sh
node rust/toolchain.mjs gpui test --locked --features gpui-kit/test-support -- --ignored library_generic_instrument_save_reopen_and_render --test-threads=1
```

From the root, `pnpm rust:ui:verify` or `node rust/dev.mjs ui-verify` runs the locked desktop CI checks, including ordinary tests, formatting, Clippy (all default targets and the `Blue` binary with `zoom-probe`), and the default build. Use `pnpm rust:ui:test <filter>` during editing. No reference build or audio device is needed.

For editor changes use [session ownership](../../docs/modularization.md#rust-and-gpui-ownership), the [Electron comparison procedure](../../DESIGN.md#gpui-ports) and the [delivery checklist](../../openspec/delivery.md).

From this directory, run the standard checks.

```sh
cargo test --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
cargo clippy --locked --bin Blue --features zoom-probe,gpui-kit/test-support -- -D warnings
```

The first Clippy pass covers all default targets, including tests. The second checks the probe binary and explicitly enables `gpui-kit/test-support` to reuse the dependency features selected by the first pass. The ordinary build and runtime probe commands keep their original features.

For [zoom checks](../../openspec/changes/add-app-zoom/evidence.md), the
optional probe launches two real workbenches per process using temporary
preferences. The first command checks startup geometry and persistence.
The second also measures redraws and requires an awake, unlocked desktop
with both windows visible. Each command runs a seed launch and 100 restarts.

```sh
cargo run --locked --features zoom-probe -- --check-zoom-restarts 100
cargo run --locked --features zoom-probe -- --measure-zoom 100
```

The opt-in tests play the sine project and a quiet raw CSD on the default
audio device, stop a second run, and check diagnostics for an invalid edit.
Run them sequentially. The example uses the engine staged by `macos.sh`.
Set `BLUE_ENGINE_PATH` to an absolute executable path on other platforms.

```sh
BLUE_ENGINE_PATH="$PWD/target/debug/blue-engine" cargo test --locked real_ -- --ignored --test-threads=1
```

## Provenance

Original Blue code and Csound examples use the repository's
[GPL-3.0-or-later license](../../LICENSE). Bundled examples also include
`pieces` with [examples/THIRD_PARTY_NOTICES.md](../../examples/THIRD_PARTY_NOTICES.md)
(staged in the desktop bundle as `Examples-THIRD-PARTY-NOTICES.md` and copied
into the user's example library); note that Gyre (CC BY-NC 3.0) and Triune
(CC BY-NC-SA 3.0) carry noncommercial terms. `Cargo.lock` pins dependencies.
The app uses the following components.

- [Roboto 2.137](assets/fonts/NOTICE.txt), Copyright 2011 Google Inc., [Apache-2.0](../../LICENSES/Apache-2.0.txt). All 12 faces come unmodified from [Java Blue](https://github.com/kunstmusik/blue/tree/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-plaf/src/main/resources/blue/plaf/fonts).
- Roboto SemiBold 3.015, Copyright 2011 The Roboto Project Authors. Blue embeds the Latin upright 600 face from [@fontsource/roboto 5.3.0](https://registry.npmjs.org/@fontsource/roboto/-/roboto-5.3.0.tgz) as `assets/fonts/Roboto-SemiBold.ttf`. The [font notice](assets/fonts/NOTICE.txt) records the WOFF conversion and both SHA-256 digests. The converted font remains under [SIL OFL 1.1](assets/fonts/Roboto-SemiBold-OFL.txt). The upstream notice specifies no Reserved Font Names. Ship the copyright and full license with every copy.
- [objc2 0.6.5](https://github.com/madsmtm/objc2/tree/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/crates/objc2), Mads Marquart and contributors, [MIT](assets/objc2-MIT.txt). The macOS delegate routes Dock Quit through the window guards. Keep the MIT notice in the bundle and recheck the delegate when updating GPUI.
- [objc2-app-kit 0.3.2](https://github.com/madsmtm/objc2/tree/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/framework-crates/objc2-app-kit) and [objc2-foundation 0.3.2](https://github.com/madsmtm/objc2/tree/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/framework-crates/objc2-foundation), Mads Marquart and contributors. The macOS menu uses the same bindings as GPUI to update Follow and Loop checkmarks in place. Blue uses the [MIT option](https://github.com/madsmtm/objc2/blob/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/LICENSE.md) and bundles the [notice](assets/objc2-MIT.txt).
- [gpui_platform_apple 0.3.0](https://crates.io/crates/gpui_platform_apple/0.3.0), Apache-2.0, Copyright 2022–2025 Zed Industries, Inc. The native macOS font test uses the same Apple text backend as the app.
- [blue-data](../../rust/README.md#provenance), the local GPL-3.0-or-later
  project reader and compiler with the [Blue MIT notice](../../rust/LICENSE-blue-data-MIT).
- [GPUI Kit 1.2.0](https://github.com/longbridge/gpui-kit/tree/418ca9386eed10fc33e1d2bf778fb987180366b5)
  and [GPUI 0.3.0](https://crates.io/crates/gpui/0.3.0), Apache-2.0.
  Kit's bundled icons have a [local copy](assets/LICENSE-LUCIDE) of the [Lucide ISC and Feather MIT notices](https://github.com/longbridge/gpui-kit/blob/418ca9386eed10fc33e1d2bf778fb987180366b5/crates/assets/LICENSE-LUCIDE).
- [tempfile 3.27.0](https://crates.io/crates/tempfile/3.27.0), MIT or Apache-2.0, for CSD snapshots, staged project saves, zoom and recent file preferences, and isolated probes.
- [same-file 1.0.6](https://crates.io/crates/same-file/1.0.6), Copyright 2017 Andrew Gallant, under the [MIT option](../../rust/licenses/same-file-MIT.txt). The desktop uses this existing transitive dependency directly to verify file and directory identity during Track media import.
- [rfd 0.18.0](https://crates.io/crates/rfd/0.18.0), Copyright (c) 2022 Bartłomiej Maryńczak, [MIT](../../rust/licenses/rfd-MIT.txt). The desktop uses `rfd` (`default-features = false`, `xdg-portal`, `wayland`; no GTK) through `src/file_dialog.rs` for native open/save dialogs with type filters and starting folders.
- [Blue Engine](../../native/blue-engine/README.md), built separately from
  MIT source. The local Mac bundle stages the executable under Contents/MacOS.
  See its [third-party notices](../../native/blue-engine/THIRD_PARTY_NOTICES.md)
  for ZeroMQ, libsodium, Boost, and Csound. GPUI project playback loads a separate
  host-supplied libzmq 4.3.5 shared library under MPL-2.0. Csound and this
  client-side library are installed separately.
- [tree-sitter-javascript 0.23.1](https://github.com/tree-sitter/tree-sitter-javascript/tree/3a837b6f3658ca3618f2022f8707e29739c91364) and [tree-sitter-python 0.23.6](https://github.com/tree-sitter/tree-sitter-python/tree/bffb65a8cfe4e46290331dfef0dbf0ef3679de11) supply script grammars, JavaScript locals and Python highlights. Retain the [JavaScript](assets/tree-sitter-javascript-MIT.txt) and [Python](assets/tree-sitter-python-MIT.txt) MIT notices. [GPUI Kit 1.2.0](https://github.com/longbridge/gpui-kit/tree/418ca9386eed10fc33e1d2bf778fb987180366b5/crates/component/src/highlighter) supplies JavaScript highlight and injection queries under Apache-2.0.
- [Tree-sitter 0.27.3](https://crates.io/crates/tree-sitter/0.27.3), [MIT](assets/tree-sitter-MIT.txt), copyright 2018 Max Brunsfeld.
- [tree-sitter-csound 1.6.10](https://github.com/PasqualeMainolfi/tree-sitter-csound/tree/fb2ccc2f056b42108369ea0f87a03ed7180f394b),
  [MIT](assets/tree-sitter-csound-MIT.txt), copyright 2025 Pasquale Mainolfi. The editor registers the Rust
  binding's grammar and highlight query. It maps two capture names to Kit
  theme categories. Embedded language injections are disabled.

The [opcode table](assets/csound-opcodes.tsv) holds opcode names, categories and
page names from the [Csound manual](https://github.com/csound/manual/tree/6f17ce4f9255f0f574f27d5b0ac361d0e3875318)
(GNU FDL), with its [notice](assets/csound-opcodes-NOTICE.txt). It includes no
descriptions or syntax. To compare it with a checkout of that revision, run the
following from the repository root. Add `BLUE_WRITE_OPCODE_TABLE=1` to rewrite it.

```sh
BLUE_CSOUND_MANUAL_DIR=/path/to/manual node rust/dev.mjs ui-test --bins -- --ignored manual_checkout
```

The [macOS icon](assets/blue.icns) is a byte-for-byte copy of [Blue’s GPL-3.0-or-later artwork at abe0168c7](https://github.com/kunstmusik/blue/blob/abe0168c7481789f66693c3ff37261da846299a0/packages/blue-app/assets/blue.icns).

The local bundle also carries [foldhash 0.2.0](https://crates.io/crates/foldhash/0.2.0) under [Zlib](../../rust/licenses/foldhash-Zlib.txt) and the [BlueX7 source record](../../rust/crates/blue-data/resources/blue-x7-modern/provenance.json) with its [attribution](../../rust/crates/blue-data/resources/blue-x7-modern/ATTRIBUTION.md) and linked Apache license.

Before distributing binaries, review the [locked desktop inventory](../../rust/licenses/gpui.json) and
include corresponding source, license texts, copyrights and required notices
including those for the icon assets.
