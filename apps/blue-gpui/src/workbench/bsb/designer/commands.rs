use super::*;
use blue_data::project::BsbWidgetType;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

const TYPES: [(&str, BsbWidgetType); 15] = {
    use BsbWidgetType::*;
    [
        ("Group", Group),
        ("Knob", Knob),
        ("Horizontal Slider", HSlider),
        ("Horizontal Slider Bank", HSliderBank),
        ("Vertical Slider", VSlider),
        ("Vertical Slider Bank", VSliderBank),
        ("CheckBox", CheckBox),
        ("Label", Label),
        ("Dropdown List", Dropdown),
        ("SubChannel Dropdown List", SubChannelDropdown),
        ("File Selector", FileSelector),
        ("XY Controller", XyController),
        ("Line Object", LineObject),
        ("Text Field", TextField),
        ("Value", Value),
    ]
};

#[derive(Clone)]
struct Target {
    surface: WeakEntity<BsbSurface>,
    binding: Binding,
    frame: Frame,
    path: Vec<String>,
    selection: Vec<String>,
}

impl Target {
    fn item(&self, label: String, edit: BsbEdit) -> PopupMenuItem {
        let target = self.clone();
        let name = label.clone();
        PopupMenuItem::element(move |_, _| div().child(name.clone()))
            .accessibility_label(label)
            .on_click(move |_, window, cx| {
                if !target.frame.current(window, cx) {
                    return;
                }
                let _ = target.surface.update(cx, |s, cx| {
                    if s.frame.get() == Some(target.frame)
                        && s.designer.path == target.path
                        && s.designer.selection == target.selection
                        && s.designer.active
                        && s.current(&target.binding, window, cx)
                    {
                        s.design_edit(&target.binding, edit.clone(), window, cx);
                    }
                });
            })
    }
}

impl BsbSurface {
    pub(super) fn design_menu(
        &mut self,
        mut menu: PopupMenu,
        press: Option<(Frame, Point<Pixels>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let (Some(binding), Some(frame), Some(grid)) = (
            self.binding.clone(),
            self.frame.get(),
            self.interface.as_ref().map(|i| i.grid),
        ) else {
            return menu;
        };
        if !self.designer.active
            || !frame.current(window, cx)
            || !self.current(&binding, window, cx)
            || self.settle_field_press(window, cx)
        {
            return menu;
        }
        self.cancel(cx);
        if let Some((pressed, pointer)) = press {
            if pressed != frame {
                return menu;
            }
            let pos = frame.point(pointer);
            self.designer.anchor = pos;
            if let Some(id) = self
                .designer
                .hit(self.siblings(), pos)
                .map(|i| i.widget.id.clone())
            {
                if !self.designer.selection.contains(&id) {
                    self.designer.selection = vec![id];
                }
            } else {
                self.designer.selection.clear();
            }
            cx.notify();
        }
        let pos = self.designer.anchor;
        let target = Target {
            surface: cx.weak_entity(),
            binding,
            frame,
            path: self.designer.path.clone(),
            selection: self.designer.selection.clone(),
        };
        if !target.selection.is_empty() {
            return menu.item(target.item(
                "Remove".into(),
                BsbEdit::RemoveWidgets {
                    widgets: target.selection.clone(),
                },
            ));
        }
        let (x, y) = geometry::snap(pos, grid);
        let parent = target.path.last().cloned();
        let widget = self.next_design_id();
        for (name, kind) in TYPES {
            menu = menu.item(target.item(
                format!("Add {name}"),
                BsbEdit::AddWidget {
                    widget: widget.clone(),
                    parent: parent.clone(),
                    kind,
                    x,
                    y,
                },
            ));
        }
        menu
    }

    fn next_design_id(&mut self) -> String {
        loop {
            self.designer.next_id += 1;
            // The interface root is intentionally absent from the flat layout.
            // Namespace creation IDs across document and app lifetimes too.
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let key = format!("blue-widget-{stamp:x}-{}", self.designer.next_id);
            if !self.layout.iter().flat_map(|l|&l.items).any(|item|{
                item.widget.id==key || matches!(&item.widget.kind,BsbKind::SliderBank{sliders,..} if sliders.iter().any(|s|s.id==key))
            }){return key;}
        }
    }

    pub(super) fn design_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(binding), Some(grid)) = (
            self.binding.clone(),
            self.interface.as_ref().map(|i| i.grid),
        ) else {
            return;
        };
        let mods = event.keystroke.modifiers;
        if !self.designer.active
            || !self.focus.is_focused(window)
            || self.field.is_some()
            || mods.platform
            || mods.control
            || mods.alt
            || !self.current(&binding, window, cx)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            self.cancel(cx);
            self.designer.selection.clear();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.designer.dragging() || self.designer.selection.is_empty() {
            return;
        }
        let (x, y) = if grid.snap {
            (grid.width.max(1) as f32, grid.height.max(1) as f32)
        } else {
            (1., 1.)
        };
        let delta = match key {
            "backspace" | "delete" => {
                cx.stop_propagation();
                self.design_edit(
                    &binding,
                    BsbEdit::RemoveWidgets {
                        widgets: self.designer.selection.clone(),
                    },
                    window,
                    cx,
                );
                return;
            }
            "left" => (-x, 0.),
            "right" => (x, 0.),
            "up" => (0., -y),
            "down" => (0., y),
            _ => return,
        };
        cx.stop_propagation();
        let positions = geometry::movement(self.siblings(), &self.designer.selection, delta, grid);
        if !positions.is_empty() {
            self.design_edit(&binding, BsbEdit::MoveWidgets { positions }, window, cx);
        }
    }
}
