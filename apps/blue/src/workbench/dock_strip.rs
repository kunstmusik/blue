//! Kit owns the dock, splitters, content frames, drop feedback and zoom actions.
//! Supply a tab row per group so the overflow controls share its scroll handle.
mod overflow;
mod tabs;
mod toolbar;

use gpui_kit::{base::ResizeHandleContext, component::dock::*, *};
use std::{rc::Rc, sync::Arc};

pub(super) fn area(id: &'static str, window: &mut Window, cx: &mut App) -> Entity<DockArea> {
    let mut shared = None;
    let area = cx.new(|cx| {
        let skin = DockSkin::new(cx);
        shared = Some(skin.clone());
        let renderer = BlueDock {
            skin,
            area: cx.weak_entity(),
        };
        DockArea::new(id, None, window, cx).with_renderer(Rc::new(renderer))
    });
    // Skin changes notify the dock, which must already be registered.
    let skin = shared.expect("synchronous dock constructor");
    skin.set_panel_style(PanelStyle::TabBar, cx);
    skin.set_collapsed_tab_bar_visible(false, cx);
    area
}

struct BlueDock {
    skin: Rc<DockSkin>,
    area: WeakEntity<DockArea>,
}

impl DockAreaRenderer for BlueDock {
    fn tab_group_renderer(&self) -> Rc<dyn TabGroupRenderer> {
        Rc::new(Strip {
            kit: self.skin.tab_group_renderer(),
            area: self.area.clone(),
            overflow: overflow::Overflow::default(),
        })
    }

    fn closed_dock_extent(&self, placement: DockPlacement) -> Pixels {
        self.skin.closed_dock_extent(placement)
    }

    fn split_frame(
        &self,
        node: NodeId,
        axis: Axis,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.skin.split_frame(node, axis, window, cx)
    }

    fn render_split_handle(
        &self,
        handle: &ResizeHandleContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.skin.render_split_handle(handle, window, cx)
    }

    fn render_dock(
        &self,
        dock: &DockContext,
        content: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.skin.render_dock(dock, content, window, cx)
    }

    fn build_placeholder(
        &self,
        state: &PanelState,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Arc<dyn BasePanelView>> {
        self.skin.build_placeholder(state, window, cx)
    }
}

struct Strip {
    kit: Rc<dyn TabGroupRenderer>,
    area: WeakEntity<DockArea>,
    overflow: overflow::Overflow,
}

impl TabGroupRenderer for Strip {
    fn frame(&self, group: &TabGroupContext, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        self.kit.frame(group, window, cx)
    }

    fn content_frame(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Stateful<Div> {
        self.kit.content_frame(group, window, cx)
    }

    fn render_active_panel(
        &self,
        panel: AnyView,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        self.kit.render_active_panel(panel, group, window, cx)
    }

    fn render_drop_indicator(
        &self,
        indicator: DropIndicator,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        self.kit.render_drop_indicator(indicator, window, cx)
    }

    fn render_tab_bar(
        &self,
        group: &TabGroupContext,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(panel) = group.active_panel().and_then(PanelHandle::of) else {
            return self.kit.render_tab_bar(group, window, cx);
        };
        if group.is_collapsed()
            || group
                .panels()
                .iter()
                .any(|p| !p.visible(cx) || PanelHandle::of(p).is_none())
        {
            return self.kit.render_tab_bar(group, window, cx);
        }
        let view = panel.view();
        let active = overflow::ActiveTab {
            panel: view.entity_id(),
            index: group.active_ix(),
            rem_size: window.rem_size(),
            request: view
                .downcast::<super::Pane>()
                .map_or(0, |pane| pane.read(cx).tab_reveal),
        };
        let bar = tabs::tabs(group, &self.overflow, window, cx);
        let bar = toolbar::decorate(bar, group, panel, &self.area, window, cx);
        self.overflow
            .wrap(bar, active, group.panels().len())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
