//! Keep Kit's tab-list semantics and movement events. Blue supplies the panel
//! title (including its guarded close button and menu) and drop geometry.
use super::{
    super::{Pane, movement::DragLabel},
    overflow::Overflow,
};
use gpui_kit::{
    component::{
        ActiveTheme,
        dock::{AnyDrag, DragPanel, PanelHandle, TabGroupContext},
        tab::{Tab, TabBar},
    },
    prelude::FluentBuilder,
    *,
};
use std::rc::Rc;

pub(super) fn tabs(
    group: &TabGroupContext,
    overflow: &Overflow,
    window: &mut Window,
    cx: &mut App,
) -> TabBar {
    let group = Rc::new(group.clone());
    let count = group.panels().len();
    let mut bar = TabBar::new("tab-bar").selected_index(group.active_ix());
    for (index, panel) in group.panels().iter().enumerate() {
        let id = panel.panel_id(cx);
        let title = panel
            .view()
            .downcast::<Pane>()
            .map_or_else(|_| panel.panel_name(cx), |pane| pane.read(cx).title);
        let label = match PanelHandle::of(panel) {
            Some(handle) => handle.title(window, cx),
            None => div().child(title).into_any_element(),
        };
        let focus = overflow.clone();
        let select = group.clone();
        let mut tab = Tab::new()
            .debug_selector(move || format!("dock-tab-{index}"))
            .aria_label(title)
            .child(label)
            .on_key_down(move |event, window, _| {
                // The enclosing Kit list moves focus on bubble. Reveal its
                // destination without selecting or consuming the key here.
                if let Some(next) = destination(event, index, count) {
                    focus.reveal(next, window);
                }
            })
            .on_click(move |_, window, cx| select.select_tab(index, window, cx));
        if group.is_panel_closable(id, cx) {
            let close = group.clone();
            tab = tab.on_aux_click(move |event, window, cx| {
                if event.is_middle_click() {
                    cx.stop_propagation();
                    close.close(id, window, cx);
                }
            });
        }
        if group.is_draggable()
            && let Some(payload) = group.drag_panel(index, cx)
        {
            let source = overflow.clone();
            tab = tab.on_drag(payload, move |drag, offset, _, cx| {
                cx.stop_propagation();
                drag.set_drag_offset(offset);
                if let Some(bounds) = source.tab_bounds(index) {
                    drag.set_preview_size(bounds.size);
                }
                cx.new(|_| DragLabel(title))
            });
        }
        if group.is_droppable() {
            tab = drop_target(tab, &group, index, overflow);
        }
        bar = bar.child(tab);
    }

    let tail = div()
        .id("tab-bar-empty-space")
        .self_stretch()
        .flex_grow_1()
        .when(group.is_droppable(), |tail| {
            let items = group.clone();
            tail.drag_over::<DragPanel>(|style, _, _, cx| style.bg(cx.theme().tokens.drop_target))
                .on_drop(move |drag: &DragPanel, window, cx| {
                    place(&group, drag, count, window, cx);
                })
                .on_drop(move |item: &AnyDrag, window, cx| {
                    items.drop_item(item.clone(), None, window, cx);
                })
        });
    bar.last_empty_space(tail)
}

fn destination(event: &KeyDownEvent, index: usize, count: usize) -> Option<usize> {
    if event.keystroke.modifiers.modified() {
        return None;
    }
    match event.keystroke.key.as_str() {
        "home" => Some(0),
        "end" => Some(count - 1),
        "left" => Some((index + count - 1) % count),
        "right" => Some((index + 1) % count),
        _ => None,
    }
}

fn drop_target(tab: Tab, group: &Rc<TabGroupContext>, index: usize, overflow: &Overflow) -> Tab {
    // Use the same midpoint for the insertion cue and the drop. The trailing
    // half of the final tab remains available even when the tail is zero wide.
    let cue = overflow.clone();
    let target = overflow.clone();
    let panels = group.clone();
    let items = group.clone();
    tab.drag_over::<DragPanel>(move |style, _, window, cx| {
        let style = style.border_color(cx.theme().drag_border);
        if cue
            .tab_bounds(index)
            .is_some_and(|bounds| window.mouse_position().x >= bounds.center().x)
        {
            style.border_l(px(0.)).border_r_2()
        } else {
            style.border_l_2().border_r(px(0.))
        }
    })
    .on_drop(move |drag: &DragPanel, window, cx| {
        let Some(bounds) = target.tab_bounds(index) else {
            return;
        };
        let after = window.mouse_position().x >= bounds.center().x;
        place(&panels, drag, index + usize::from(after), window, cx);
    })
    .on_drop(move |item: &AnyDrag, window, cx| {
        items.drop_item(item.clone(), None, window, cx);
    })
}

fn place(
    group: &TabGroupContext,
    drag: &DragPanel,
    boundary: usize,
    window: &mut Window,
    cx: &mut App,
) {
    // The pointer names a boundary in the current row. Kit detaches the
    // source before applying the requested slot, shifting later slots by one.
    let shifts = group.panels()[..boundary]
        .iter()
        .any(|panel| panel.panel_id(cx) == drag.panel());
    let slot = boundary - usize::from(shifts);
    group.drop_panel(drag.clone(), Some(slot), true, window, cx);
}
