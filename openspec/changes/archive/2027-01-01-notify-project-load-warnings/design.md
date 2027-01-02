## Electron UI reference

At 5d9f5f082, packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts shows the project title, warning count, detail location and View messages in a warning toast. Its listener tests cover the action. The macOS GPUI debug screenshot baseline for a sine.blue copy with redundant PPQ 960 at 1200×833, dark, 2× and 100% zoom showed a 28-unit row above the Score tabs. Match the bottom-right placement in `packages/blue-app/src/renderer/main.tsx`. Use Kit's warning icon, close control and timeout, Blue Headline and Body, and a Callout button below the message for zoom. Keep clean loads quiet. Output retains the count after dismissal.

Kit's toast stack has a fixed pixel width. Bound its padding to 12 logical pixels and its icon gap to 8 so the label and button can scale within it. Below 12 rem of window height, omit the explanatory sentence. Keep the compatibility count and View Messages at all sizes. At regular sizes, put the action on a separate line to give its label room.

## Ownership and lifecycle

The active Workbench publishes once after attachment. Only that window's current document can activate the action. Replacement dismisses the old notification, including on return to Welcome. Keep the existing reveal guards, independent Project Messages log and copy behavior. Rejected and cancelled opens do not publish. Dock and rail calculations have no warning offset. Linux checks must not depend on toast timing.

## Constitution and license review

Original GPL-3.0-or-later desktop, test and documentation changes. No new dependencies, external services, Node helpers, bundled files or borrowed code. No changes to history, native permissions or project data.
