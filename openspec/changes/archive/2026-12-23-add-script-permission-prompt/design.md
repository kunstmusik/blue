## Context

`ProjectSession` holds two script permissions, `javascript` and `java`, set only by `parse_input` in `apps/blue-gpui/src/main.rs`. Everything that runs a script already reads them: Play, Test, Blue Live, Clips, consoles and rendering. Saving to another path clears them. This change adds a second way to set them and does not add another place that runs scripts.

`resolve-clojure-dependencies` and `add-mcp-editing-and-playback` also ask the user. This change comes first and owns the prompt and the stored project permissions that the Clojure change extends.

## Decisions

### Two permissions

JavaScript, and Python and Clojure, are separate permissions, as they are today. JavaScript runs in an isolated interpreter without files or network. Python and Clojure run in Java with the rights of the user's account, so they can read, change and delete files. The prompt says which of the two it asks for and what that means. When one action needs both, one prompt lists both and the answer applies to both.

### When Blue asks

Blue asks when a user action needs a script whose permission is missing: Play, Render to Disk, Freeze, Test, a Blue Live or Clips launch, or a console evaluation. The need is known before any host starts, from the same check that refuses today. Opening, editing or saving a project never asks.

Requests without a user at Blue never ask: a Repeat beat, OSC and MCP. Only the part that needs the script is left out or refused, with a message that says why.

Play asks only for what the Score itself runs. A scripted clip does not hold up Play or OSC Play; without its permission the Score plays alone and Output says that shared Clips are unavailable. Launching a clip when nothing is playing asks. While Project Audio runs without clips, a launch does not ask and does not restart the input: it says that clips were left out, because their scripts are not allowed or the Java helper is missing, and that turning Project Audio off and on tries again. Turning on Project Audio asks for clip and On Load scripts, but Don't Allow or a missing helper still starts it with input only. OSC On/Off starts it the same way without a question.

One prompt is open at a time for each project. It belongs to the window that started the action. After Allow, the action continues once with the project as it is then. If the project was closed or replaced, or the action was stopped, nothing continues. Playback that is already running goes on while the prompt is open. A permission granted later applies from the next action and never restarts a running pass.

### Choices

- Don't Allow, which is the default and the Escape action. The next user action asks again.
- Allow Once, until this project is closed or its window ends.
- Always Allow for This Project.

An unsaved project offers only the first two.

### What is remembered

Always Allow is stored in the application's settings folder, never in the project file, so a downloaded project cannot allow itself. An entry holds the project's canonical path, the kind of permission and a fingerprint of the project's scripts of that kind.

When the project opens and the fingerprint matches, the permission is active without a prompt. When the scripts were changed outside Blue, Blue asks again and says that they changed. Saving in Blue updates the fingerprint of an allowed project. A copy, a moved file or Save As to another path starts without permission, as it does today. The fingerprint uses SHA-256 from `sha2`, which `blue-host` already depends on, and covers every script of that kind in the project, including scripts in library objects, note processors, instruments and On Load code. A damaged or unreadable store allows nothing.

The user's own edits in Blue keep the permission. A script written by an MCP client does not: it ends the permission for that kind, including Allow Once, until the user is asked again. `add-mcp-editing-and-playback` implements and tests this when it adds MCP edits.

### Java helper

The path comes from, in this order, `--java-jar`, a path that the user chose in the settings, the helper shipped with the application and, in a development checkout, `packages/blue-java/target/distribution/blue-java.jar`. A project never supplies it. If there is no helper or no Java, the prompt is replaced by a message that says what is missing and opens the setting. Choosing a helper gives no project permission.

Shipping the helper with the packaged application is a separate packaging decision with its own license inventory and is not part of this change.

### Settings and status

A Scripts page in the settings holds the helper path and the list of allowed projects with a Remove button for each. Removing an entry also ends the permission in an open window. A script that is already running finishes. The project's status shows whether scripts are allowed and lets the user withdraw it.

### Launch options

`--javascript` and `--java-jar` keep their meaning: they allow scripts for the named project in that run, without a prompt and without storing anything.

### Messages

Refusals no longer tell the user to restart Blue with an option. They name the script and say how to allow it. `blue-host` keeps its own command-line text.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/settings/GeneralSettings.tsx`
- Revision: `fff17d9bf`
- Capture baseline: Electron runs scripts without asking and has no prompt. The prompt is compared with existing GPUI prompts and the Scripts page with Electron's settings layout, in the dark theme at 100% zoom.

## Testing

- Permission tests: each choice, both kinds in one prompt, Escape, a second request while the prompt is open, a closed or replaced project, Save As, a copied project, an unsaved project and removal while open.
- Store tests: matching and changed fingerprint, a save in Blue, a damaged file, and a script of each kind hidden in every place that can hold one.
- Every action that can run a script asks first and makes no host call before the answer. Repeat, OSC and MCP open no prompt.
- The running pass continues while the prompt is open and after each answer.
- Launch options behave as before and store nothing.
- Java lookup order, a missing helper and missing Java.
- An opt-in test plays a project with a Python object after Allow Once.

## Constitution and license review

- Principle IV: permissions stay explicit, independent and scoped to one project. They come from the user in Blue and never from a project file. JavaScript keeps its isolated interpreter. External commands stay refused.
- XML and `ProjectHistory` are unchanged. A permission is not undoable and does not mark a project as edited.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.

## Implementation notes

- The prompt is an in-window dialog, not `window.prompt`. On macOS the native prompt cannot make Don't Allow answer both Return and Escape, and the fallback renderer has no keyboard handling. Don't Allow is focused, Return and Space choose the focused button, and Escape and a lost dialog refuse. The message about a missing helper is the same kind of dialog, so that it does not deactivate the window and cancel Repeat.
- Always stores the fingerprint of the scripts in the file as loaded or last saved, not of unsaved edits. A later Save by the user updates it.
- Render needs come from a dry run that records host calls. If the dry run fails, every stored script counts. The host still refuses anything the grant does not cover.
- Allow Once lasts until the window closes. Save As under another path clears all permissions, so the first Save of an untitled project does too.
- A waiting action is dropped if playback has started by the time of the answer, so an answer never replaces a running pass.
- The `--java-jar` path outlives its permission, as a place to look for the helper. Revert grants Java again only while the launch permission still holds.
- A Save that changes remembered scripts without an Always permission, as after a launch option, forgets the entry. Nothing new is stored.
- A permission that cannot be stored becomes Allow Once, and Output says so. The store is locked between processes, read again before writing, and left alone when another version wrote it.
- `java` comes from absolute `PATH` entries only.
