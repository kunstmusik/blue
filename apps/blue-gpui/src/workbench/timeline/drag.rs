//! Common coordinate and focus lifetimes for timeline pointer gestures.
//! Each command keeps its own revision-bound target and release semantics.
use super::{Axis, Timeline};
use gpui_kit::{Context, FocusHandle, Pixels, Subscription, Window};

#[derive(Clone, Copy)]
pub(super) struct DragSpace {
    pub(super) axis: Axis,
    pub(super) rem: Pixels,
}

impl DragSpace {
    pub(super) fn matches(self, rem: Pixels, header: f32) -> bool {
        self.rem == rem && self.axis.header == header
    }

    pub(super) fn past_threshold(self, distance: Pixels) -> bool {
        distance.abs() > self.rem * crate::style::rem_value(5.)
    }
}

/// Dropping the press also releases its listeners. A marker rename has its
/// own blur-to-commit behavior and deliberately does not install this guard.
pub(super) struct DragGuard {
    _blur: Subscription,
    _activation: Subscription,
}

impl DragGuard {
    pub(super) fn new(
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Timeline>,
        cancel: fn(&mut Timeline, &mut Context<Timeline>),
    ) -> Self {
        Self {
            _blur: cx.on_blur(focus, window, move |s, _, cx| cancel(s, cx)),
            _activation: cx.observe_window_activation(window, move |s, _, cx| cancel(s, cx)),
        }
    }
}
