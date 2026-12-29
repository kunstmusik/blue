//! The window modal owns the font draft. Only confirmation submits an edit.
mod form;

#[cfg(test)]
mod tests;

use super::{Binding, BsbSurface};
use crate::style::BlueButton;
use crate::{
    style::{palette, unit},
    workbench::{
        PanelKey, Workbench,
        effects::definition::Draft,
        locations::{self, Slot},
    },
};
use blue_data::project::{BsbEdit, BsbFont, BsbKind, BsbProperty, BsbWidget};
use form::{Chooser, WatchHost};
use gpui_kit::{
    component::{
        WindowExt,
        button::{Button, ButtonRounded, ButtonVariants},
        dialog::DialogEntrance,
        dock::DockArea,
    },
    *,
};

#[derive(Clone)]
struct Target {
    binding: Binding,
    path: Vec<String>,
    widget: String,
}

impl Target {
    fn matches(&self, surface: &BsbSurface) -> bool {
        surface.designer.active
            && !surface.designer.grid_tab
            && surface.binding.as_ref() == Some(&self.binding)
            && surface.designer.path == self.path
            && surface
                .designer
                .selected()
                .is_some_and(|item| item.widget.id == self.widget)
    }
}

#[derive(PartialEq, Eq)]
struct DockLocation {
    area: EntityId,
    slot: Slot,
    slideout: bool,
}

fn dock_location(
    owner: &Workbench,
    panel: PanelKey,
    cx: &App,
) -> Option<(DockLocation, Entity<DockArea>)> {
    let id = owner.pane_for(panel, cx)?.entity_id().into();
    let rails = owner.rails.read(cx);
    let area = rails
        .host(id)
        .map_or_else(|| owner.area.clone(), |(_, area)| area);
    let slideout = rails.active(id);
    let slot = slideout.or_else(|| locations::locate(area.read(cx), id))?;
    Some((
        DockLocation {
            area: area.entity_id(),
            slot,
            slideout: slideout.is_some(),
        },
        area,
    ))
}

struct Scope {
    surface: WeakEntity<BsbSurface>,
    target: Target,
    host: AnyWindowHandle,
    dock: Option<DockLocation>,
    root: EntityId,
}

impl Scope {
    fn in_host(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
    }

    fn current(&self, surface: &BsbSurface, window: &Window, cx: &App) -> bool {
        self.in_host(window, cx)
            && self.target.matches(surface)
            && surface.current(&self.target.binding, window, cx)
            && self.dock.as_ref().is_none_or(|expected| {
                surface.owner.upgrade().is_some_and(|owner| {
                    dock_location(owner.read(cx), surface.source.dock_panel(), cx)
                        .is_some_and(|(dock, _)| &dock == expected)
                })
            })
    }
}

pub(super) fn button(view: &BsbSurface, cx: &mut Context<BsbSurface>) -> AnyElement {
    let target = view.binding.as_ref().and_then(|binding| {
        let item = view.designer.selected()?;
        widget_font(&item.widget)?;
        Some(Target {
            binding: binding.clone(),
            path: view.designer.path.clone(),
            widget: item.widget.id.clone(),
        })
    });
    Button::new("bsb-choose-font")
        .debug_selector(|| "bsb-choose-font".into())
        .blue_label("…")
        .accessibility_label("Choose Font")
        .ghost()
        .compact()
        .flex_none()
        .h(unit(26.))
        .w(unit(28.))
        .px_0()
        .py_0()
        .rounded(ButtonRounded::Small)
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(palette::SIDEBAR))
        .text_color(rgb(palette::FOREGROUND))
        .on_click(cx.listener(move |surface, _, window, cx| {
            if let Some(target) = &target {
                open(surface, target.clone(), window, cx);
            }
        }))
        .into_any_element()
}

fn widget_font(widget: &BsbWidget) -> Option<&BsbFont> {
    match &widget.kind {
        BsbKind::Group { font, .. } | BsbKind::Knob { font, .. } | BsbKind::Label { font, .. } => {
            Some(font)
        }
        _ => None,
    }
}

fn open(
    surface: &mut BsbSurface,
    target: Target,
    window: &mut Window,
    cx: &mut Context<BsbSurface>,
) {
    if (!surface.source.is_definition() && window.has_active_dialog(cx))
        || !target.matches(surface)
        || !surface.current(&target.binding, window, cx)
        || surface.file_pick.is_some()
        || surface.settle_field_press(window, cx)
    {
        return;
    }
    let Some(font) = surface
        .designer
        .selected()
        .and_then(|item| widget_font(&item.widget))
        .cloned()
    else {
        return;
    };
    let (Some(root), Some(owner)) = (
        crate::window_content_id(window, cx),
        surface.owner.upgrade(),
    ) else {
        return;
    };
    let (dock, watch) = match &surface.source {
        crate::workbench::bsb::Source::Definition { draft, .. } => {
            let Some(draft) = draft.upgrade() else {
                return;
            };
            (None, WatchHost::Definition(draft))
        }
        _ => {
            let Some((dock, area)) = dock_location(owner.read(cx), surface.source.dock_panel(), cx)
            else {
                return;
            };
            (Some(dock), WatchHost::Instrument { owner, area })
        }
    };
    let scope = Scope {
        surface: cx.weak_entity(),
        target,
        host: window.window_handle(),
        dock,
        root,
    };
    surface.cancel(cx);
    let source = cx.entity();
    let form = cx.new(|cx| Chooser::new(scope, &source, watch, font, window, cx));
    let dialog_view = form.clone();
    let dialog = window.open_dialog(cx, move |dialog, window, _| {
        let confirm = dialog_view.downgrade();
        let cancel = confirm.clone();
        crate::style::dialog(dialog)
            .title("Choose Font")
            .centered()
            .entrance(DialogEntrance::None)
            .w(unit(420.).to_pixels(window.rem_size()))
            .close_button(false)
            .p(unit(20.))
            .rounded(unit(8.))
            .bg(rgb(palette::SURFACE))
            .border_color(rgb(palette::SURFACE_EDGE))
            .text_color(rgb(palette::BRIGHT))
            .on_ok(move |_, window, cx| {
                let _ = confirm.update(cx, |form, cx| form.confirm_key(window, cx));
                false
            })
            .on_cancel(move |_, window, cx| {
                let _ = cancel.update(cx, |form, cx| form.finish(false, window, cx));
                false
            })
            .child(dialog_view.clone())
    });
    form.update(cx, |form, cx| form.opened(dialog, window, cx));
}
