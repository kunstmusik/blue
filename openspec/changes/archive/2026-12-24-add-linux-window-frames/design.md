## Context

Blue asks for frames drawn by the desktop. Some Wayland desktops, such as GNOME, refuse, and GPUI then reports client decorations. The toolkit draws a border and shadow in that case, but the application must place the toolkit's `TitleBar` itself, and Blue never does. The owner's photo of an Ubuntu laptop on 2026-12-23 shows it for the project window and for Settings. `Frame` in `frame_actions.rs` adds the application menu row on every system except macOS.

## Decisions

- One helper at the window root shows the toolkit's `TitleBar` when the window reports client decorations. It checks at each frame, because a desktop can change the mode. With desktop frames, on macOS and on Windows nothing changes.
- It serves every window: project, welcome, floated panel, effect, settings and about. It shows the same title that the window already sets, and the buttons that the desktop supports: minimize, maximize or restore, and close. Dragging moves the window and a double click maximizes it.
- Every resizable window can be resized from its sides and corners. The toolkit shows the cursor and asks the desktop to resize when its frame receives the press. The cause of the failure is found before a fix is chosen: either Blue's content takes the press first, or the desktop does not act on the request. A fix stays in Blue and does not patch the toolkit.
- Blue's content took the press first: the toolkit resizes only when a press bubbles up to its frame, and scrollbars and controls at a side kept it. Blue now covers the band above its content and asks for the resize itself. A press there also closes an open menu. Tiled, maximized and fixed-size windows have no band on the affected sides.
- The title bar is drawn above the toolkit's dialog layer, so a window with an open dialog can still be moved and minimized. Closing a project window or floated panel is then refused, as with the system's close button. The bar has the colors of the menu row.
- The toolkit centers a dialog in the whole window. Where Blue draws the frame, tall dialogs are limited to the space between two bar heights, so they start below the bar. In a window too low for that, a dialog keeps a usable height and may reach under the bar. The script permission dialog is not limited, so its warning always scrolls in view. Notifications start below it too. With desktop frames no size changes.
- An effect window is resized only when the size of its interface or the decoration mode changes, never while it is maximized, fullscreen or tiled.
- On Windows, Blue asks for the system frame, so Windows itself draws the title bar and resizes. The change confirms in the toolkit's source that no window opts out.
- Close goes through the existing close path, so questions about unsaved work still appear.
- A floated panel has no menu row. Its keyboard shortcuts keep working, because they are bound to actions. Commands that are only in the menu are used from the main window, as in Electron.
- The Linux build has no compiler warnings. The photo shows two that macOS builds do not report.
- Sizes follow the application zoom. Layouts are sized for the space below the title bar, and drops and hit targets follow element bounds. Dialogs and popups are still placed in the whole window. Dialog heights are limited as above, and a popup may cover the bar.

## Electron UI reference

- Source: `packages/blue-app/src/main/workbench-window-manager.ts`
- Revision: `fff17d9bf`
- Capture baseline: a floated panel without a menu row and a window with client decorations, in the dark theme at 100% zoom.

## Testing

- With simulated client decorations, each kind of window has one title bar with its title and buttons. With desktop decorations it has none.
- Close with unsaved work asks first. Maximize belongs to the toolkit's button and double click, which the test platform cannot run, so the owner checks it on Linux.
- With simulated client decorations, a press at each side and corner reaches the frame and never the content below it.
- A floated panel has no menu row, and Undo, Save and Play work there by keyboard.
- The owner checks the result on their Linux desktop. The toolkit's Linux code is not run by the tests on macOS.

## Constitution and license review

The title bar comes from the toolkit that Blue already uses. No handwritten platform binding, dependency, asset or C++ change.
