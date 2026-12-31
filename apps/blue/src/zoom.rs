//! One application preference. GPUI Kit prepares every window from the
//! current theme, so a one-off Window::set_rem_size would be overwritten.
pub(crate) mod preferences;

use gpui_kit::{self as gpui, component::Theme, *};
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

#[cfg(any(test, feature = "zoom-probe"))]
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

#[cfg(any(test, all(feature = "visual-audit", target_os = "macos")))]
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
        // Close admission now. Wait only inside GPUI's bounded quit future.
        let worker = cx
            .global_mut::<Zoom>()
            .preferences
            .take()
            .and_then(Preferences::close);
        cx.background_executor()
            .spawn(async move { preferences::join(worker) })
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
    crate::menus::install(cx);
}
