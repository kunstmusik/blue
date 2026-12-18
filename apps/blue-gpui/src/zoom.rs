//! One application preference. GPUI Kit prepares every window from the
//! current theme, so a one-off Window::set_rem_size would be overwritten.
pub(crate) mod preferences;

use gpui_kit::{
    self as gpui,
    component::{
        Theme,
        button::{Button, ButtonVariants},
        input,
        menu::DropdownMenu,
    },
    *,
};
use preferences::{Level, Preferences};

gpui::actions!(blue, [ZoomIn, ZoomOut, ActualSize, ShiftedPlus]);

#[derive(Clone, Copy, PartialEq)]
struct Sizes {
    ui: Pixels,
    mono: Pixels,
}

impl Sizes {
    fn current(cx: &App) -> Self {
        let theme = Theme::global(cx);
        Self {
            ui: theme.font_size,
            mono: theme.mono_font_size,
        }
    }

    fn at(self, level: Level) -> Self {
        Self {
            ui: self.ui * level.factor(),
            mono: self.mono * level.factor(),
        }
    }
}

struct Zoom {
    level: Level,
    baseline: Sizes,
    preferences: Option<Preferences>,
}
impl Global for Zoom {}

pub(crate) fn percent(cx: &App) -> u16 {
    cx.try_global::<Zoom>()
        .map(|state| state.level)
        .unwrap_or_default()
        .percent()
}

// Other theme changes can override only one font size, leave both alone
// (e.g. a palette update), or install an entirely new pair. Compare each
// field to the last projection so our own notification is a no-op.
fn theme_changed(cx: &mut App) {
    let actual = Sizes::current(cx);
    let state = cx.global::<Zoom>();
    let expected = state.baseline.at(state.level);
    if actual == expected {
        return;
    }
    let baseline = &mut cx.global_mut::<Zoom>().baseline;
    if actual.ui != expected.ui {
        baseline.ui = actual.ui;
    }
    if actual.mono != expected.mono {
        baseline.mono = actual.mono;
    }
    project_theme(cx);
}

fn project_theme(cx: &mut App) {
    let state = cx.global::<Zoom>();
    let sizes = state.baseline.at(state.level);
    if sizes != Sizes::current(cx) {
        Theme::update(cx, |theme| {
            theme.font_size = sizes.ui;
            theme.mono_font_size = sizes.mono;
        });
    }
}

fn change(cx: &mut App, next: impl FnOnce(Level) -> Level) {
    let state = cx.global_mut::<Zoom>();
    let level = next(state.level);
    if state.level == level {
        return;
    }
    state.level = level;
    if let Some(preferences) = &state.preferences {
        preferences.save(level);
    }
    // Release the dispatching window's borrow before cancelling pointer
    // gestures. Kit splitters clear their private resize state on a move
    // without a pressed button. Never synthesize a click or drop.
    if cx.has_active_drag() {
        cx.defer(|cx| {
            for handle in cx.windows() {
                let _ = handle.update(cx, |_, window, cx| {
                    cx.stop_active_drag(window);
                    let motion = MouseMoveEvent {
                        position: window.mouse_position(),
                        modifiers: window.modifiers(),
                        pressed_button: None,
                    };
                    window.dispatch_event(PlatformInput::MouseMove(motion), cx);
                });
            }
        });
    }
    project_theme(cx);
}

fn view_items() -> [MenuItem; 3] {
    [
        MenuItem::action("Zoom In", ZoomIn),
        MenuItem::action("Zoom Out", ZoomOut),
        MenuItem::action("Actual Size", ActualSize),
    ]
}

pub(crate) fn view_menu(narrow: bool, cx: &App) -> impl IntoElement + use<> {
    Button::new("view")
        .ghost()
        .accessibility_label("View")
        .tooltip("View")
        .label(format!(
            "{}{}%",
            if narrow { "" } else { "View  " },
            percent(cx)
        ))
        .dropdown_menu_with_anchor(Anchor::TopRight, |menu, window, _| {
            let viewport = window.viewport_size();
            let mut menu = menu
                .scrollable(true)
                .max_w(viewport.width * 0.95)
                .max_h(viewport.height * 0.6);
            for entry in view_items() {
                if let MenuItem::Action { name, action, .. } = entry {
                    menu = menu.menu(name, action);
                }
            }
            menu
        })
}

fn menus() -> [Menu; 4] {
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
        ]),
        Menu::new("View").items(view_items()),
    ]
}

pub(crate) fn finish_writes(cx: &mut App) {
    drop(cx.global_mut::<Zoom>().preferences.take());
}

pub(crate) fn install(cx: &mut App, saved: Option<(Preferences, Level)>) {
    let (preferences, level) = saved.unzip();
    cx.set_global(Zoom {
        level: level.unwrap_or_default(),
        baseline: Sizes::current(cx),
        preferences,
    });
    project_theme(cx);
    cx.observe_global::<Theme>(theme_changed).detach();
    cx.on_app_quit(|cx| {
        // Drain the FIFO before GPUI tears down the process.
        finish_writes(cx);
        async {}
    })
    .detach();

    let [plus, shifted_equals, shifted_plus, minus, zero] = if cfg!(target_os = "macos") {
        ["cmd-+", "cmd-shift-=", "cmd-shift-+", "cmd--", "cmd-0"]
    } else {
        ["ctrl-+", "ctrl-shift-=", "ctrl-shift-+", "ctrl--", "ctrl-0"]
    };
    cx.bind_keys([
        KeyBinding::new(plus, ZoomIn, None),
        KeyBinding::new(shifted_equals, ShiftedPlus, None),
        KeyBinding::new(shifted_plus, ShiftedPlus, None),
        KeyBinding::new(minus, ZoomOut, None),
        KeyBinding::new(zero, ActualSize, None),
    ]);
    cx.on_action(|_: &ZoomIn, cx| change(cx, |n| n.step(1)))
        .on_action(|_: &ShiftedPlus, cx| change(cx, |n| n.step(1)))
        .on_action(|_: &ZoomOut, cx| change(cx, |n| n.step(-1)))
        .on_action(|_: &ActualSize, cx| change(cx, |_| Level::default()));
    cx.set_menus(menus());
}
