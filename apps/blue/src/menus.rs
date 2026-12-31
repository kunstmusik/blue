//! Share the native command list with the separate menu row on Linux and Windows.
mod command;

use crate::style::palette;
use crate::workbench::registry::PanelKey;
use crate::zoom::{ActualSize, ZoomIn, ZoomOut};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        input,
        menu::{DropdownMenu, PopupMenu},
    },
    *,
};
use std::{ffi::OsString, path::PathBuf, rc::Rc};

pub(crate) const PROJECT_MENU: &str = "Project";
pub(crate) const FOLLOW_ON_START: &str = "Enable follow playback on render start";
// Follow uses raw key-down to distinguish repeats. GPUI cannot infer a
// shortcut label for this action from its global binding table.
pub(crate) const FOLLOW_PLAYBACK: &str = if cfg!(target_os = "macos") {
    "Follow playback by scrolling score (⌘⇧F)"
} else {
    "Follow playback by scrolling score (Ctrl+Shift+F)"
};
pub(crate) const LOOP_RENDERING: &str = "Toggle Loop Rendering";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PlaybackChecks {
    pub follow: bool,
    pub follow_on_start: bool,
    pub looping: bool,
}

impl Global for PlaybackChecks {}

#[cfg(any(target_os = "macos", test))]
impl PlaybackChecks {
    pub(crate) fn native_items(self) -> [(&'static str, bool); 3] {
        [
            (FOLLOW_PLAYBACK, self.follow),
            (FOLLOW_ON_START, self.follow_on_start),
            (LOOP_RENDERING, self.looping),
        ]
    }
}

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

// Track raw OsString spellings so reordering or replacing paths that only differ
// by `.` or repeated separators still refreshes the menu (Path::eq ignores them).
struct SyncedRecents(Option<Vec<OsString>>);

impl Global for SyncedRecents {}

pub(crate) fn install(cx: &mut App) {
    if !cx.has_global::<SyncedRecents>() {
        cx.set_global(SyncedRecents(None));
        cx.observe_global::<crate::recents::RecentProjects>(sync_recents)
            .detach();
    } else {
        cx.global_mut::<SyncedRecents>().0 = None;
    }
    sync_recents(cx);
}

pub(crate) fn sync_recents(cx: &mut App) {
    if !cx.has_global::<SyncedRecents>() {
        return;
    }
    let paths = crate::recents::paths(cx);
    let matches_synced = cx
        .global::<SyncedRecents>()
        .0
        .as_deref()
        .is_some_and(|synced| {
            synced.len() == paths.len()
                && synced
                    .iter()
                    .zip(paths)
                    .all(|(left, right)| left.as_os_str() == right.as_os_str())
        });
    if matches_synced {
        return;
    }
    cx.global_mut::<SyncedRecents>().0 =
        Some(paths.iter().map(|p| p.as_os_str().to_owned()).collect());
    // GPUI 0.3.0's macOS set_menus appends to its private menu_actions table,
    // so we deduplicate recents updates here and keep PlaybackChecks in-place
    // via crate::macos::sync_playback_checks.
    cx.set_menus(application_for(cx));
}

#[cfg(test)]
pub(crate) fn application() -> [Menu; 9] {
    with_checks(PlaybackChecks::default(), &[])
}

pub(crate) fn application_for(cx: &App) -> [Menu; 9] {
    let checks = cx
        .try_global::<PlaybackChecks>()
        .copied()
        .unwrap_or_default();
    with_checks(checks, crate::recents::paths(cx))
}

fn with_checks(checks: PlaybackChecks, recents: &[PathBuf]) -> [Menu; 9] {
    [
        Menu::new("Blue").items([
            MenuItem::action("About Blue", crate::ShowAbout),
            MenuItem::separator(),
            MenuItem::action("Settings…", crate::ShowSettings),
            MenuItem::separator(),
            MenuItem::action("Quit Blue", crate::Quit),
        ]),
        crate::workbench::files::menu(recents),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Apply Project Edits", crate::ApplyProject),
            MenuItem::action("Discard Draft", crate::DiscardProject),
        ]),
        Menu::new("View").items([
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Actual Size", ActualSize),
            MenuItem::separator(),
            MenuItem::action("Zoom Panel Group", crate::ToggleGroupZoom),
            MenuItem::separator(),
            MenuItem::action("Toggle Left Dock", crate::ToggleLeftDock),
            MenuItem::action("Toggle Bottom Dock", crate::ToggleBottomDock),
            MenuItem::action("Toggle Right Dock", crate::ToggleRightDock),
        ]),
        Menu::new(PROJECT_MENU).items([
            MenuItem::action("Generate CSD to Screen", crate::ShowDiskCsd),
            MenuItem::action("Generate Realtime CSD to Screen", crate::ShowRealtimeCsd),
            MenuItem::action("Generate CSD to File…", crate::ExportGeneratedCsd),
            MenuItem::action("Render/Stop Project", crate::RenderStopProject),
            MenuItem::action("Play, Pause, Resume or Stop", crate::ToggleCsd),
            MenuItem::action("Audition ScoreObjects", crate::AuditionScoreObjects),
            MenuItem::separator(),
            MenuItem::action(FOLLOW_PLAYBACK, crate::ToggleFollow).checked(checks.follow),
            MenuItem::action(FOLLOW_ON_START, crate::ToggleFollowOnStart)
                .checked(checks.follow_on_start),
            MenuItem::separator(),
            MenuItem::action("Navigate to Next Marker", crate::NextMarker),
            MenuItem::action("Navigate to Previous Marker", crate::PreviousMarker),
            MenuItem::action("Rewind to Start", crate::Rewind),
            MenuItem::separator(),
            MenuItem::action("Edit Tempo Map…", crate::EditTempoMap),
            MenuItem::action("Edit Time Signature Map…", crate::EditMeterMap),
            MenuItem::action("Add Marker", crate::AddMarker),
            MenuItem::separator(),
            MenuItem::action(LOOP_RENDERING, crate::ToggleLoop).checked(checks.looping),
        ]),
        Menu::new("Script").items([
            MenuItem::action(
                "Reinitialize JavaScript Interpreter",
                crate::ReinitializeJavaScript,
            ),
            MenuItem::action(
                "Reinitialize Python Interpreter (Jython)",
                crate::ReinitializeJython,
            ),
        ]),
        Menu::new("Tools").items([
            MenuItem::action("Code Repository Editor", crate::OpenCodeRepository),
            MenuItem::action("Effects Library", crate::OpenEffectsLibrary),
            MenuItem::action("Missing Audio Assets…", crate::OpenMissingAudioAssets),
            MenuItem::action("Blue Share", crate::OpenBlueShare),
            MenuItem::action("FTable Converter", crate::OpenFTableConverter),
            MenuItem::action(".csound7rc Editor", crate::OpenCsoundOptions),
        ]),
        window_menu(),
        Menu::new("Help").items(
            std::iter::once(MenuItem::action("Blue Manual", crate::ShowManual)).chain(
                (!cfg!(target_os = "macos"))
                    .then(|| MenuItem::action("About Blue", crate::ShowAbout)),
            ),
        ),
    ]
}

fn window_menu() -> Menu {
    let groups = ["Editors", "Properties", "Output", "REPL"].map(|group| {
        MenuItem::submenu(
            Menu::new(group).items(
                PanelKey::ALL
                    .into_iter()
                    .filter(|key| *key != PanelKey::LibraryItem && key.menu_group() == group)
                    .map(|key| MenuItem::Action {
                        name: key.title().into(),
                        action: key.action(),
                        os_action: None,
                        checked: false,
                        disabled: false,
                    }),
            ),
        )
    });
    Menu::new("Window").items(groups.into_iter().chain([
        MenuItem::separator(),
        MenuItem::action("Reset Windows", crate::ResetLayout),
    ]))
}

pub(crate) fn bind_panel_shortcuts(cx: &mut App) {
    let bindings = PanelKey::ALL
        .into_iter()
        .filter_map(|key| {
            let shortcut = key.shortcut()?;
            Some(KeyBinding::load(shortcut, key.action(), None, false, None, cx).unwrap())
        })
        .collect::<Vec<_>>();
    cx.bind_keys(bindings);
}

const MENU_HEIGHT: f32 = 2.;
pub(crate) const ROW_REM: f32 = if cfg!(target_os = "macos") {
    0.
} else {
    MENU_HEIGHT
};

// Keep the Body label and its full hit area. Trim the menu's vertical
// padding to Kit's extra-small button height in short windows.
fn button_height_rem(height: Pixels, rem: Pixels) -> f32 {
    if height / rem < crate::style::rem_value(240.) {
        crate::style::rem_value(20.)
    } else {
        MENU_HEIGHT
    }
}

pub(crate) fn row_rem(height: Pixels, rem: Pixels) -> f32 {
    ROW_REM.min(button_height_rem(height, rem))
}

pub(crate) fn row(window: &mut Window, cx: &mut App, checks: PlaybackChecks) -> Div {
    row_with_preview(window, cx, checks, None)
}

pub(crate) fn row_with_preview(
    window: &mut Window,
    cx: &mut App,
    checks: PlaybackChecks,
    preview: Option<Entity<crate::panels::Output>>,
) -> Div {
    // The popover builds while GPUI is rebuilding the dispatch tree. Capture
    // enabled commands on the last complete frame, before focus moves.
    use crate::style::BlueButton;
    let commands = window.use_keyed_state("menu-commands", cx, |_, _| {
        (None, Rc::<[Box<dyn Action>]>::default(), false, None)
    });
    let state = commands.clone();
    let capture = move |window: &mut Window, cx: &mut App| {
        state.update(cx, |state, cx| {
            let can_open_recent = window.is_action_available(
                &crate::OpenRecentProject {
                    path: PathBuf::new(),
                },
                cx,
            );
            *state = (
                window.focused(cx),
                window.available_actions(cx).into(),
                can_open_recent,
                preview
                    .as_ref()
                    .filter(|output| output.read(cx).focus.is_focused(window))
                    .map(Entity::downgrade),
            );
        });
    };
    let click = capture.clone();
    let viewport = crate::window_frame::content_size(window);
    let compact = viewport.width / window.rem_size() < 38.;
    let height = rems(button_height_rem(viewport.height, window.rem_size()));
    let mut row = div()
        .capture_any_mouse_down(move |_, window, cx| click(window, cx))
        // Enter and Space are consumed by the popover before raw key handlers.
        .capture_action(move |_: &gpui_kit::base::actions::Confirm, window, cx| capture(window, cx))
        .flex()
        .flex_none()
        .items_center()
        .h(height)
        .bg(rgb(palette::SURFACE));
    for (index, id, title) in [
        (1, "blue-file", "File"),
        (2, "blue-edit", "Edit"),
        (3, "blue-view", "View"),
        (4, "blue-project", PROJECT_MENU),
        (5, "blue-script", "Script"),
        (6, "blue-tools", "Tools"),
        (7, "blue-window", "Window"),
        (8, "blue-help", "Help"),
    ] {
        let title = if compact { "Menu" } else { title };
        let commands = commands.clone();
        let trigger = window
            .use_keyed_state(("menu-trigger", index), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let button = Button::new(id)
            .track_focus(&trigger)
            .ghost()
            .compact()
            .h(height)
            .blue_label(title)
            .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, cx| {
                let (target, actions, can_open_recent, output) = commands.read(cx).clone();
                let mut menu = bounded_popup(menu, window)
                    .when_some(target.clone(), |menu, focus| menu.action_context(focus));
                let context = command::CommandContext {
                    target,
                    trigger: trigger.clone(),
                    output,
                };
                let recents = crate::recents::paths(cx);
                for (i, group) in with_checks(checks, recents).into_iter().enumerate().skip(1) {
                    if compact {
                        menu = menu.label(group.name.clone());
                    } else if index != i {
                        continue;
                    }
                    menu = popup_items(
                        menu,
                        group.owned().items,
                        &actions,
                        &context,
                        can_open_recent,
                        window,
                        cx,
                    );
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

pub(crate) fn bounded_popup(menu: PopupMenu, window: &Window) -> PopupMenu {
    popup_with_minimum(menu, window, 128.)
}

pub(crate) fn popup_width(window: &Window) -> Pixels {
    (window.viewport_size().width * 0.95).min(window.rem_size() * 31.25)
}

/// Kit only auto-scrolls menus with more than 20 entries. Even fewer
/// choices can overflow when a narrow desktop is zoomed.
pub(crate) fn popup_with_minimum(menu: PopupMenu, window: &Window, minimum: f32) -> PopupMenu {
    let width = popup_width(window);
    menu.min_w(
        crate::style::unit(minimum)
            .to_pixels(window.rem_size())
            .min(width),
    )
    .scrollable(true)
    .max_w(width)
    .max_h(window.viewport_size().height * 0.75)
}

fn item_disabled(
    action: &dyn Action,
    disabled: bool,
    actions: &[Box<dyn Action>],
    can_open_recent: bool,
) -> bool {
    let available = if action.as_any().is::<crate::OpenRecentProject>() {
        can_open_recent
    } else {
        actions.iter().any(|a| a.partial_eq(action))
    };
    disabled || !available
}

fn popup_items(
    mut menu: PopupMenu,
    items: Vec<OwnedMenuItem>,
    actions: &Rc<[Box<dyn Action>]>,
    context: &command::CommandContext,
    can_open_recent: bool,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    for item in items {
        menu = match item {
            OwnedMenuItem::Action {
                name,
                action,
                checked,
                disabled,
                ..
            } => {
                let disabled = item_disabled(&*action, disabled, actions, can_open_recent);
                if action.as_any().is::<crate::ToggleFollow>()
                    || action.as_any().is::<crate::ToggleFollowOnStart>()
                    || action.as_any().is::<crate::ToggleLoop>()
                {
                    // Only Kit's named checkable builder exposes both an explicit
                    // unchecked state and an accessible name, including when disabled.
                    menu.menu_with_check_and_disabled(name, checked, action, disabled)
                } else {
                    let item = context.item(name.into(), action, menu.focus_handle(cx));
                    menu.item(item.disabled(disabled))
                }
            }
            OwnedMenuItem::Submenu(submenu) => {
                let actions = actions.clone();
                let context = context.clone();
                menu.submenu(submenu.name, window, cx, move |menu, window, cx| {
                    popup_items(
                        bounded_popup(menu, window),
                        submenu.items.clone(),
                        &actions,
                        &context,
                        can_open_recent,
                        window,
                        cx,
                    )
                })
            }
            OwnedMenuItem::Separator => menu.separator(),
            OwnedMenuItem::SystemMenu(_) => menu,
        };
    }
    menu
}

#[cfg(test)]
mod tests;
