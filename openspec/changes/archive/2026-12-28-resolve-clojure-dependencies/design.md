## Context

`rust/crates/blue-host/src/java.rs` refuses Clojure scripts when the project lists libraries. The Blue Java helper already contains the loader that Electron uses, `packages/blue-java/src/main/java/com/kunstmusik/bluejava/clojure/ClojureLibraryLoader.java`. It accepts strict names and versions and uses Maven Central and Clojars.

Clojure itself already needs the user's permission from `add-script-permission-prompt` or the launch option `--java-jar`. That stays. This permission never starts Java by itself. It uses the same prompt and store. When an action needs both permissions, one prompt asks for both and names the libraries.

## Decisions

### Permission

When a Clojure script is about to run and the project lists libraries that are not allowed yet, Blue asks. The prompt names every library with its version and the two repositories, and says that the libraries are programs from the internet that run on this computer. The choices are:

- Don't Allow, which is the default and the Escape action.
- Allow Once, until the project is closed.
- Always Allow for This Project.

Always Allow is stored in the application's settings, never in the project file. It belongs to the project's file path and the exact list of names and versions. A changed list, a copied project or a moved file asks again. The settings list these projects and can remove them. An unsaved project offers only Don't Allow and Allow Once.

The prompt appears for a user action: Play, Test, a Live trigger or a console evaluation. A render, a Repeat beat or an MCP or OSC request without permission fails with a message and opens no prompt.

### Loading

Libraries load once in each script session, before the first Clojure script, on the existing worker. Cancellation and time limits apply. A library that cannot be downloaded fails the script with the library's name. Downloaded files stay in the helper's usual Maven cache and work offline later.

Python and JavaScript are unaffected.

## Electron UI reference

- Source: `packages/blue-app/src/renderer/components/workbench/panels/ProjectPropertiesPanel.tsx`
- Revision: `fff17d9bf`
- Capture baseline: Electron downloads without asking and has no prompt. The prompt and the settings list are compared with the existing GPUI prompts and settings for style, in the dark theme at 100% zoom.

## Testing

- Permission tests: each choice, a changed version, a moved or copied project, removal in the settings and no prompt for unattended requests.
- Host tests with a scripted helper: no Java or network call before permission, load once per session, failure of one library, cancellation and timeout.
- An opt-in test that downloads one small library with the real helper.

## Constitution and license review

- Permission comes from the user in Blue and never from a project file.
- Users download the libraries. Blue does not ship them, so notices and packaging do not change.
- Existing GPL and MIT project sources only. No dependency, asset or C++ source changes.
