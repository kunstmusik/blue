//! Share the native command list with the separate menu row on Linux and Windows.
use crate::style::palette;
use crate::zoom::{ActualSize, ZoomIn, ZoomOut};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        input,
        menu::DropdownMenu,
    },
    *,
};

pub(crate) const PLAYBACK_MENU: &str = "Playback";
pub(crate) const FOLLOW_PLAYBACK: &str = "Follow Playback";
pub(crate) const LOOP_RENDERING: &str = "Loop Rendering";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PlaybackChecks {
    pub follow: bool,
    pub looping: bool,
}

impl Global for PlaybackChecks {}

/// Only the active workbench publishes state to the shared macOS menu.
pub(crate) fn sync_native(checks: PlaybackChecks, cx: &mut App) {
    if cfg!(any(target_os = "macos", test))
        && cx
            .try_global::<PlaybackChecks>()
            .copied()
            .unwrap_or_default()
            != checks
    {
        cx.set_global(checks);
        #[cfg(target_os = "macos")]
        if !cx.is_test() {
            crate::macos::sync_playback_checks(checks);
        }
    }
}

pub(crate) fn application() -> [Menu; 5] {
    with_checks(PlaybackChecks::default())
}

fn with_checks(checks: PlaybackChecks) -> [Menu; 5] {
    [
        Menu::new("Blue").items([MenuItem::action("Quit Blue", crate::Quit)]),
        crate::workbench::files::menu(),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Undo Project Edit", crate::UndoProject),
            MenuItem::action("Redo Project Edit", crate::RedoProject),
            MenuItem::action("Apply Project Edits", crate::ApplyProject),
            MenuItem::action("Discard Draft", crate::DiscardProject),
        ]),
        Menu::new("View").items([
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Actual Size", ActualSize),
            MenuItem::separator(),
            MenuItem::action("Output", crate::ShowOutput),
            MenuItem::action("Toggle Bottom Dock", crate::ToggleBottomDock),
            MenuItem::action("Toggle Right Dock", crate::ToggleRightDock),
            MenuItem::action("Reset Layout", crate::ResetLayout),
        ]),
        Menu::new(PLAYBACK_MENU).items([
            MenuItem::action("Play or Stop", crate::ToggleCsd),
            MenuItem::separator(),
            MenuItem::action("Previous Marker", crate::PreviousMarker),
            MenuItem::action("Next Marker", crate::NextMarker),
            MenuItem::action("Rewind to Start", crate::Rewind),
            MenuItem::action(FOLLOW_PLAYBACK, crate::ToggleFollow).checked(checks.follow),
            MenuItem::action(LOOP_RENDERING, crate::ToggleLoop).checked(checks.looping),
        ]),
    ]
}

const MENU_HEIGHT: f32 = 2.;
pub(crate) const ROW_REM: f32 = if cfg!(target_os = "macos") {
    0.
} else {
    MENU_HEIGHT
};

pub(crate) fn row(window: &mut Window, cx: &mut App, checks: PlaybackChecks) -> Div {
    // The popover builds while GPUI is rebuilding the dispatch tree. Capture
    // enabled commands on the last complete frame, before focus moves.
    let commands = window.use_keyed_state("menu-commands", cx, |_, _| (None, Vec::new()));
    let state = commands.clone();
    let capture = move |window: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| {
            *state = (window.focused(cx), window.available_actions(cx));
        });
    };
    let click = capture.clone();
    let compact = window.viewport_size().width / window.rem_size() < 20.;
    let mut row = div()
        .capture_any_mouse_down(move |_, window, cx| click(window, cx))
        // Enter and Space are consumed by the popover before raw key handlers.
        .capture_action(move |_: &gpui_kit::base::actions::Confirm, window, cx| capture(window, cx))
        .flex()
        .flex_none()
        .items_center()
        .h(rems(MENU_HEIGHT))
        .bg(rgb(palette::SURFACE));
    for (index, id, title) in [
        (1, "blue-file", "File"),
        (2, "blue-edit", "Edit"),
        (3, "blue-view", "View"),
        (4, "blue-playback", PLAYBACK_MENU),
    ] {
        let title = if compact { "Menu" } else { title };
        let commands = commands.clone();
        let button = Button::new(id)
            .ghost()
            .label(title)
            .accessibility_label(title)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
                let (target, actions) = commands.read(cx);
                let size = window.viewport_size();
                let mut menu = menu
                    .when_some(target.clone(), |menu, focus| menu.action_context(focus))
                    .scrollable(true)
                    .max_w(size.width * 0.95)
                    .max_h(size.height * 0.75);
                for (i, group) in with_checks(checks).into_iter().enumerate().skip(1) {
                    if compact {
                        menu = menu.label(group.name);
                    } else if index != i {
                        continue;
                    }
                    for item in group.items {
                        match item {
                            MenuItem::Action {
                                name,
                                action,
                                checked,
                                ..
                            } => {
                                let available = actions.iter().any(|a| a.partial_eq(&*action));
                                menu = if action.as_any().is::<crate::ToggleFollow>()
                                    || action.as_any().is::<crate::ToggleLoop>()
                                {
                                    menu.menu_with_check_and_disabled(
                                        name, checked, action, !available,
                                    )
                                } else {
                                    menu.menu_with_disabled(name, action, !available)
                                };
                            }
                            MenuItem::Separator => menu = menu.separator(),
                            _ => {}
                        }
                    }
                }
                menu
            });
        row = row.child(div().debug_selector(move || id.into()).child(button));
        if compact {
            break;
        }
    }
    row
}

#[cfg(test)]
mod tests;
