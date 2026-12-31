//! A preview owns one focus subtree for one opening, including its header.
//! Rails remains the authority for what is visible. Focus checks only request
//! the same guarded dismissal as an outside press.
use super::Workbench;
use gpui_kit::{component::WindowExt, *};

// Custom base::Popup lists do not inherit Kit's PopoverContent context.
pub(super) const PANEL_POPUP: &str = "BluePanelPopup";

pub(super) struct PreviewFocus {
    pub(super) scope: FocusHandle,
    pub(super) splitter: FocusHandle,
    pub(super) resize: Option<super::rail::PreviewResize>,
    departure: Option<Subscription>,
    transient: Option<Subscription>,
    queued: bool,
}

impl PreviewFocus {
    pub(super) fn new(cx: &App) -> Self {
        Self {
            scope: cx.focus_handle(),
            splitter: cx.focus_handle(),
            resize: None,
            departure: None,
            transient: None,
            queued: false,
        }
    }
}

impl Workbench {
    pub(super) fn begin_preview_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut focus = PreviewFocus::new(cx);
        let session = focus.scope.clone();
        focus.departure =
            Some(
                cx.on_focus_out(&focus.scope, window, move |this, _, window, cx| {
                    // Activation has a separate observer, even if a modal currently
                    // holds keyboard focus outside our subtree.
                    if window.is_window_active() && this.preview_focus.scope == session {
                        this.check_preview_focus(window, cx);
                    }
                }),
            );
        self.preview_focus = focus;
    }

    pub(super) fn retire_hidden_preview(&mut self, cx: &App) {
        if self.preview_focus.departure.is_some() && self.slideout(cx).is_none() {
            self.preview_focus = PreviewFocus::new(cx);
        }
    }

    pub(super) fn preview_interaction_active(&self, window: &mut Window, cx: &mut App) -> bool {
        window.has_active_dialog(cx)
            || window.has_active_sheet(cx)
            || window.has_active_prompt()
            || crate::file_dialog::active_dialog(window, cx).is_some()
            // A Kit popover remains a dispatch descendant of its trigger,
            // even where it extends beyond the preview's pointer bounds.
            || (window.is_window_active()
                && self.preview_focus.scope.contains_focused(window, cx)
                && window.context_stack().iter().any(|context| {
                    context.contains("PopoverContent") || context.contains("PopupMenu") || context.contains(PANEL_POPUP)
                }))
    }

    pub(super) fn check_preview_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_focus.queued || self.preview_focus.departure.is_none() {
            return;
        }
        let Some((id, ..)) = self.slideout(cx) else {
            return;
        };
        let session = self.preview_focus.scope.clone();
        self.preview_focus.queued = true;
        // A detached frame can be the last reader of Workbench. Pin the
        // check to the actual owner instead of following that reader.
        let owner = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            _ = owner.update(cx, |this, cx| {
                this.settle_preview_focus(id, session, window, cx);
            });
        });
    }

    fn settle_preview_focus(
        &mut self,
        id: component::dock::PanelId,
        session: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preview_focus.scope != session {
            return;
        }
        self.preview_focus.queued = false;
        if !Self::owns_window(window, cx) || self.rails.read(cx).active(id).is_none() {
            return;
        }
        self.preview_focus.transient = None;
        if let Some(dialog) = crate::file_dialog::active_dialog(window, cx) {
            // Await the actual result (including cancellation). A native
            // sheet can deliver it just before reactivating its parent.
            self.preview_focus.transient =
                Some(
                    cx.observe_release_in(&dialog, window, move |this, _, window, cx| {
                        if this.preview_focus.scope != session {
                            return;
                        }
                        if window.is_window_active() {
                            this.check_preview_focus(window, cx);
                            return;
                        }
                        let owner = cx.weak_entity();
                        let session = session.clone();
                        window.on_next_frame(move |window, cx| {
                            _ = owner.update(cx, |this, cx| {
                                if this.preview_focus.scope == session {
                                    this.check_preview_focus(window, cx);
                                }
                            });
                        });
                    }),
                );
        } else if window.is_window_active() && session.contains_focused(window, cx) {
            // Focus returned before delivery.
        } else if self.preview_interaction_active(window, cx) {
            // Follow focus through nested portals until the interaction
            // returns to the pane or settles on another control.
            if let Some(destination) = window.focused(cx) {
                self.preview_focus.transient =
                    Some(cx.on_blur(&destination, window, move |this, window, cx| {
                        if this.preview_focus.scope == session {
                            this.check_preview_focus(window, cx);
                        }
                    }));
            }
        } else {
            self.dismiss_slideout(window, cx);
        }
    }
}

#[cfg(test)]
mod tests;
