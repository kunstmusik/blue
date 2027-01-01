//! Dock sizes retain their design values while projected into the available window.
pub(super) mod splitter;

use super::{
    DockExtent, Playback, Workbench, locations, rail::dock_height_and_rail_size, registry::PanelKey,
};
use gpui_kit::{
    base::PANEL_MIN_SIZE,
    component::{
        ActiveTheme,
        dock::{DockPlacement, NodeId, PanelId},
    },
    *,
};

/// SplitPane keyboard distances in logical pixels, including the Shift multiplier.
pub(super) fn split_step(shift: bool) -> f32 {
    if shift { 96. } else { 24. }
}

/// Reserve the second pane's minimum first, as in Electron's SplitPane.
/// A constrained dock can reduce the first pane without changing its saved size.
pub(super) fn first_pane(extent: f32, free: f32, first: f32, second: f32) -> f32 {
    let max = (free - second).max(0.);
    extent.clamp(first.min(max), max)
}

impl Workbench {
    pub(super) fn default_extents(playback: &Playback, cx: &App) -> [DockExtent; 3] {
        [
            DockExtent::new(DockPlacement::Right, 310.),
            DockExtent::new(
                DockPlacement::Bottom,
                match playback {
                    Playback::Project(p) if p.read(cx).history().is_some() => 245.,
                    Playback::Project(_) => 175.,
                    _ => 275.,
                },
            ),
            DockExtent::new(DockPlacement::Left, 200.),
        ]
    }

    pub(super) fn reflow(&mut self, window: &mut Window, cx: &mut App) {
        let viewport = crate::window_frame::content_size(window);
        // A theme notification can arrive before Kit has updated the window's rem.
        let rem = cx.theme().font_size;
        let scale = crate::style::scale(rem);
        let previous = self.geometry.replace((viewport, scale));
        let old_scale = previous.map_or(scale, |(_, factor)| factor);
        let same_geometry = previous == self.geometry;
        if !same_geometry {
            // A gesture measured against the previous viewport, zoom or rail
            // layout cannot resume even if those dimensions later return.
            self.preview_focus.resize = None;
        }

        let rails = self.rail_items(cx);
        let rail_extent = |placement, extent| {
            if rails.iter().any(|(_, edge, _)| *edge == placement) {
                extent
            } else {
                px(0.)
            }
        };
        let (body_height, rail) = dock_height_and_rail_size(
            viewport,
            rem,
            self.project_message_height(viewport.height, rem, cx),
        );
        let width = (viewport.width
            - rail_extent(DockPlacement::Left, rail.width)
            - rail_extent(DockPlacement::Right, rail.width))
        .max(px(0.));
        let bottom_rail = rail_extent(DockPlacement::Bottom, rail.height);
        let height = body_height - bottom_rail;
        // The rail shares the bottom tools' budget. Keep the center's first
        // authored row reachable when zoomed, even with the editor open.
        let center_share = (body_height * 0.5).min(height - PANEL_MIN_SIZE).max(px(0.));

        let forms = [PanelKey::Orchestra, PanelKey::ProjectProperties].map(|key| {
            self.pane_for(key, cx)
                .map(|pane| PanelId::from(pane.entity_id()))
        });
        let score_editor = self
            .pane_for(PanelKey::ScoreEditor, cx)
            .map(|pane| PanelId::from(pane.entity_id()));
        self.area.update(cx, |area, cx| {
            let reserve = |available: Pixels| (px(100.) * scale).min(available * 0.5);
            let center_width = reserve(width);
            // Keep a tab, a source line and its status strip visible when
            // an even split would squeeze out the editor.
            let score_editor_min = score_editor
                .filter(|&id| {
                    locations::locate(area, id)
                        .is_some_and(|slot| slot.placement == DockPlacement::Bottom)
                        && locations::selected(area, id)
                })
                .map_or(px(0.), |_| {
                    // At high zoom, the editor's tabs and ruler can use an
                    // entire half of a short viewport before drawing any notes.
                    (px(96.) * scale).min((height - PANEL_MIN_SIZE).max(px(0.)))
                });
            // At high zoom the score editor's preferred minimum can leave
            // only the center tab bar. Share the height with the active
            // form so its controls remain reachable above the editor.
            let browsing_form = forms.into_iter().flatten().any(|id| {
                locations::locate(area, id)
                    .is_some_and(|slot| slot.placement == DockPlacement::Center)
                    && locations::selected(area, id)
            });
            let score_editor_min = if browsing_form {
                score_editor_min.min(height - center_share)
            } else {
                score_editor_min
            };
            let center_height = match self.playback {
                Playback::Project(_) if browsing_form => center_share.min(px(100.) * scale),
                Playback::Project(_) => reserve(height).min(height - score_editor_min),
                _ => reserve(height).max((px(84.) * scale).min(height)),
            };
            area.set_center_min_size(size(center_width, center_height), cx);

            for extent in &mut self.extents {
                let placement = extent.placement;
                let Some(actual) = area.dock_size(placement) else {
                    extent.applied = None;
                    continue;
                };
                if extent.applied.is_some_and(|last| last != actual) {
                    // A direct Kit resize becomes the new user preference.
                    extent.desired = actual;
                    extent.resized_at = Some(old_scale);
                }
            }

            let open = self
                .extents
                .each_ref()
                .map(|extent| area.is_dock_open(extent.placement));
            let projected = self.extents.each_ref().map(|extent| {
                let available = if extent.placement == DockPlacement::Bottom {
                    height
                } else {
                    width
                };
                let size = match extent.resized_at {
                    Some(at) => extent.desired * (scale / at),
                    None if extent.placement == DockPlacement::Bottom
                        && score_editor_min > px(0.) =>
                    {
                        (extent.desired * scale).min(height - center_share)
                    }
                    None => (extent.desired * scale).min(available * 0.5),
                };
                let size = if extent.placement == DockPlacement::Bottom {
                    size.max(score_editor_min)
                } else {
                    size
                };
                size.max(PANEL_MIN_SIZE)
            });

            // Two visible side docks share the same horizontal budget. Keep
            // the same proportion of each user's requested space above Kit's
            // minimum until the viewport is large enough for both.
            let visible_sides = self.extents.iter().zip(projected).zip(open).filter_map(
                |((extent, size), open)| {
                    (open && extent.placement != DockPlacement::Bottom).then_some(size)
                },
            );
            let side_budget = width - center_width;
            let side_scale = fit_to_budget(visible_sides, side_budget);

            for ((extent, projected), open) in self.extents.iter_mut().zip(projected).zip(open) {
                let placement = extent.placement;
                let Some(actual) = area.dock_size(placement) else {
                    continue;
                };
                let size = if placement == DockPlacement::Bottom {
                    if same_geometry
                        && extent.applied.is_some()
                        && extent.resized_at.is_some_and(|at| {
                            // Returning from a form via a Kit tab must undo a
                            // temporary clamp, but keep a user's smaller size.
                            actual >= score_editor_min || actual == extent.desired * (scale / at)
                        })
                        && (!browsing_form || actual <= height - center_height)
                    {
                        // Kit has already settled a splitter resize. Keep it
                        // through its own notification and later tab selections.
                        extent.applied = Some(actual);
                        continue;
                    }
                    projected.min(height - center_height)
                } else if open && side_scale < 1. {
                    PANEL_MIN_SIZE + (projected - PANEL_MIN_SIZE) * side_scale
                } else {
                    projected.min(side_budget)
                }
                .max(PANEL_MIN_SIZE);
                if size != actual {
                    area.set_dock_size(placement, size, window, cx);
                }
                extent.applied = area.dock_size(placement);
            }
        });
    }

    pub(super) fn resize_group(
        &mut self,
        id: PanelId,
        delta: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) {
            return;
        }
        let area = self.area.read(cx);
        let Some(slot) = locations::locate(area, id) else {
            return;
        };
        let Some(actual) = area.dock_size(slot.placement) else {
            return;
        };
        let Some(index) = self
            .extents
            .iter()
            .position(|extent| extent.placement == slot.placement)
        else {
            return;
        };
        self.extents[index] = if let Some(delta) = delta {
            let scale = crate::style::scale(cx.theme().font_size);
            let extent = &self.extents[index];
            let baseline = if extent.applied == Some(actual) {
                extent.desired / extent.resized_at.unwrap_or(1.)
            } else {
                actual / scale
            };
            DockExtent {
                placement: slot.placement,
                desired: (baseline + px(delta)).max(PANEL_MIN_SIZE / scale),
                resized_at: Some(1.),
                applied: None,
            }
        } else {
            Self::default_extents(&self.playback, cx)
                .into_iter()
                .nth(index)
                .unwrap()
        };
        self.reflow(window, cx);
    }

    pub(super) fn toggle_group_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !Self::owns_window(window, cx) {
            return;
        }
        let area = self.area.read(cx);
        if area.is_zoomed() {
            self.area
                .update(cx, |area, cx| area.set_zoomed_out(window, cx));
        } else if let Some(node) = self.focused_group(window, cx) {
            self.area
                .update(cx, |area, cx| area.set_zoomed_in(node, window, cx));
        }
    }

    fn focused_group(&self, window: &Window, cx: &App) -> Option<NodeId> {
        let area = self.area.read(cx);
        let selected = || {
            self.panes().filter_map(|pane| {
                let id = PanelId::from(pane.entity_id());
                locations::selected(area, id)
                    .then(|| locations::locate(area, id))
                    .flatten()
                    .map(|slot| (pane, slot))
            })
        };
        selected()
            .find(|(pane, _)| pane.focus_handle(cx).contains_focused(window, cx))
            // When the toolbar or menu itself has focus, use the selected
            // editor instead of a hidden handle from the last layout.
            .or_else(|| selected().find(|(_, slot)| slot.placement == DockPlacement::Center))
            .or_else(|| selected().next())
            .map(|(_, slot)| slot.node)
    }
}

fn fit_to_budget(sides: impl Iterator<Item = Pixels>, budget: Pixels) -> f32 {
    let (minimum, requested) = sides.fold((px(0.), px(0.)), |(minimum, requested), size| {
        (minimum + PANEL_MIN_SIZE, requested + size)
    });
    if requested <= budget || requested <= minimum {
        1.
    } else {
        (budget - minimum).max(px(0.)) / (requested - minimum)
    }
}

#[cfg(test)]
mod tests {
    use super::locations;

    #[test]
    fn pane_minima_hold_at_exact_fit_and_project_into_smaller_docks() {
        for (first, second) in [(60., 50.), (80., 100.), (220., 200.), (240., 200.)] {
            let free = first + second;
            assert_eq!(super::first_pane(0., free, first, second), first);
            assert_eq!(super::first_pane(0., free + 5., first, second), first);
            assert_eq!(
                super::first_pane(500., free + 5., first, second),
                first + 5.
            );
            assert_eq!(
                super::first_pane(500., free - 10., first, second),
                first - 10.
            );
            assert_eq!(super::first_pane(500., second - 1., first, second), 0.);
        }
    }

    use crate::{
        test_support::{TARGETS, open_score},
        workbench::registry::PanelKey,
        zoom::{ActualSize, ZoomIn},
    };
    use gpui_kit::{
        self as gpui, App, Focusable, TestAppContext,
        base::PANEL_MIN_SIZE,
        component::dock::{DockLayout, DockPlacement, PanelId, panel_handle},
        px, size,
    };

    #[gpui::test]
    fn shortcut_zooms_focused_groups_and_restores_after_resize(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        let area = view.update(|_, cx| shell.read(cx).area.clone());
        for (key, placement, selector) in [
            (
                PanelKey::ProjectProperties,
                DockPlacement::Center,
                "project-properties",
            ),
            (PanelKey::Output, DockPlacement::Bottom, "output-status"),
        ] {
            view.update(|window, cx| window.dispatch_action(key.action(), cx));
            view.run_until_parked();
            let node = view.update(|window, cx| {
                let shell = shell.read(cx);
                let pane = shell.pane_for(key, cx).unwrap();
                assert!(pane.focus_handle(cx).contains_focused(window, cx));
                let slot = locations::locate(area.read(cx), pane.entity_id().into()).unwrap();
                assert_eq!(slot.placement, placement);
                slot.node
            });
            view.simulate_keystrokes("shift-escape");
            view.run_until_parked();
            view.update(|_, cx| assert_eq!(area.read(cx).zoomed_group(), Some(node)));
            assert!(view.debug_bounds("dock-tab-0").is_some());

            view.simulate_resize(size(px(720.), px(560.)));
            view.dispatch_action(ZoomIn);
            view.run_until_parked();
            view.update(|_, cx| assert_eq!(area.read(cx).zoomed_group(), Some(node)));
            view.simulate_keystrokes("shift-escape");
            view.run_until_parked();
            view.update(|_, cx| assert_eq!(area.read(cx).zoomed_group(), None));
            assert!(view.debug_bounds(selector).is_some());
            view.dispatch_action(ActualSize);
            view.run_until_parked();
        }
    }

    #[gpui::test]
    fn two_side_docks_share_constrained_width_and_recover_exact_sizes(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, TARGETS, true);
        view.dispatch_action(crate::ShowProperties);
        view.run_until_parked();
        let (area, left, right) = view.update(|window, cx| {
            let workbench = shell.read(cx);
            let area = workbench.area.clone();
            let orchestra = workbench.pane_for(PanelKey::Orchestra, cx).unwrap();
            let left = PanelId::from(orchestra.entity_id());
            let right = PanelId::from(
                workbench
                    .pane_for(PanelKey::Properties, cx)
                    .unwrap()
                    .entity_id(),
            );
            area.update(cx, |area, cx| {
                area.set_dock(
                    DockPlacement::Left,
                    DockLayout::tabs().panel_view(panel_handle(orchestra), cx),
                    window,
                    cx,
                );
            });
            shell.update(cx, |workbench, cx| {
                workbench.reflow(window, cx);
                workbench.resize_group(left, Some(200.), window, cx);
                workbench.resize_group(right, Some(90.), window, cx);
            });
            (area, left, right)
        });
        let sizes = |cx: &App| {
            let area = area.read(cx);
            [
                area.dock_size(DockPlacement::Left).unwrap(),
                area.dock_size(DockPlacement::Right).unwrap(),
            ]
        };
        view.run_until_parked();
        assert_eq!(cx.read(sizes), [px(400.), px(400.)]);

        let narrow = px(480.);
        view.simulate_resize(size(narrow, px(600.)));
        view.dispatch_action(ZoomIn);
        view.run_until_parked();
        view.update(|_, cx| {
            let [left, right] = sizes(cx);
            assert!(left >= PANEL_MIN_SIZE && right >= PANEL_MIN_SIZE);
            assert!(left + right + area.read(cx).center_min_size().width <= narrow + px(0.01));
        });

        let [before, _] = cx.read(sizes);
        view.update(|window, cx| {
            shell.update(cx, |workbench, cx| {
                workbench.resize_group(left, Some(32.), window, cx);
            });
        });
        view.run_until_parked();
        assert!(cx.read(sizes)[0] > before);

        view.dispatch_action(ActualSize);
        view.simulate_resize(size(px(1300.), px(920.)));
        view.run_until_parked();
        assert_eq!(cx.read(sizes), [px(432.), px(400.)]);
        view.update(|window, cx| {
            shell.update(cx, |workbench, cx| {
                workbench.resize_group(left, None, window, cx);
            });
        });
        view.run_until_parked();
        assert_eq!(cx.read(sizes), [px(200.), px(400.)]);
        view.update(|_, cx| assert!(locations::selected(area.read(cx), right)));
    }
}
