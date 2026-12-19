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

use super::super::{Clipboard, CutContent, CutSelection};

#[derive(Clone)]
enum Command {
    Edit(BsbEdit),
    Clipboard(&'static str),
}

impl Target {
    fn alignment(
        &self,
        layout: &Layout,
        name: &'static str,
        x: bool,
        style: selection::Alignment,
    ) -> PopupMenuItem {
        match selection::arrange(layout, &self.selection, x, style) {
            Some(edit) => self.item(name.into(), edit),
            None => PopupMenuItem::element(move |_, _| div().child(name)).disabled(true),
        }
    }

    fn item(&self, label: String, edit: BsbEdit) -> PopupMenuItem {
        self.command(label, Command::Edit(edit))
    }

    fn command(&self, label: String, command: Command) -> PopupMenuItem {
        let target = self.clone();
        let name = label.clone();
        PopupMenuItem::element(move |_, _| {
            let selector = format!("bsb-widget-{name}");
            div()
                .debug_selector(move || selector.clone())
                .child(name.clone())
        })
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
                    match &command {
                        Command::Edit(edit) => {
                            s.design_edit(&target.binding, edit.clone(), window, cx)
                        }
                        Command::Clipboard(key) => {
                            s.clipboard_action(key, window, cx);
                        }
                    }
                }
            });
        })
    }
}

pub(super) struct Menu {
    target: Target,
    group: bool,
    layout: Rc<Layout>,
    origin: (i64, i64),
    widget: String,
}

impl BsbSurface {
    pub(super) fn design_menu(
        &mut self,
        press: Option<(Frame, Point<Pixels>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Menu> {
        let (Some(binding), Some(frame), Some(grid)) = (
            self.binding.clone(),
            self.frame.get(),
            self.interface.as_ref().map(|i| i.grid),
        ) else {
            return None;
        };
        if !self.designer.active
            || !frame.current(window, cx)
            || !self.current(&binding, window, cx)
            || self.settle_field_press(window, cx)
        {
            return None;
        }
        self.cancel(cx);
        if let Some((pressed, pointer)) = press {
            if pressed != frame {
                return None;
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
        Some(Menu {
            target,
            group: self
                .designer
                .selected()
                .is_some_and(|i| matches!(i.widget.kind, BsbKind::Group { .. })),
            layout: self.designer.layout.clone()?,
            origin: geometry::snap(pos, grid),
            widget: self.next_design_id(),
        })
    }
}
impl Menu {
    pub(super) fn render(
        self,
        mut menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Menu {
            target,
            group,
            layout,
            origin: (x, y),
            widget,
        } = self;
        let n = target.selection.len();
        if n > 0 {
            let remove = if n == 1 {
                "Remove".into()
            } else {
                format!("Remove ({n})")
            };
            menu = menu
                .item(target.item(
                    remove,
                    BsbEdit::RemoveWidgets {
                        widgets: target.selection.clone(),
                    },
                ))
                .separator()
                .item(target.command("Cut".into(), Command::Clipboard("x")))
                .item(target.command("Copy".into(), Command::Clipboard("c")))
                .separator()
                .item(target.item(
                    "Make Group".into(),
                    BsbEdit::MakeGroup {
                        widgets: target.selection.clone(),
                        group: widget,
                    },
                ));
            if group {
                menu = menu.item(target.item(
                    "Break Group".into(),
                    BsbEdit::BreakGroup {
                        group: target.selection[0].clone(),
                    },
                ));
            }
            if n >= 2 {
                use selection::Alignment::*;
                let aligned = target.clone();
                let measured = layout.clone();
                menu = menu
                    .separator()
                    .submenu("Align", window, cx, move |mut sub, _, _| {
                        for (name, x, style) in [
                            ("Left", true, Start),
                            ("Right", true, End),
                            ("Top", false, Start),
                            ("Bottom", false, End),
                            ("Horizontal Center", true, Center),
                            ("Vertical Center", false, Center),
                        ] {
                            sub = sub.item(aligned.alignment(&measured, name, x, style));
                        }
                        sub
                    });
                if n >= 3 {
                    menu = menu.submenu("Distribute", window, cx, move |sub, _, _| {
                        sub.item(target.alignment(&layout, "Horizontal", true, Distribute))
                            .item(target.alignment(&layout, "Vertical", false, Distribute))
                    });
                }
            }
            return menu;
        }
        menu = menu
            .item(
                target
                    .command("Paste".into(), Command::Clipboard("v"))
                    .disabled(cx.try_global::<Clipboard>().is_none()),
            )
            .separator();
        let parent = target.path.last().cloned();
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
}
impl BsbSurface {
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

    pub(super) fn clipboard_action(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(binding) = self.binding.clone() else {
            return false;
        };
        if !self.designer.active
            || self.designer.dragging()
            || self.field.is_some()
            || !self.current(&binding, window, cx)
        {
            return false;
        }
        match key {
            "c" | "x" if !self.designer.selection.is_empty() => {
                let widgets = self.designer.selection.clone();
                let Some(history) = self.project.read(cx).history() else {
                    return false;
                };
                match history
                    .document()
                    .copy_bsb_widgets(&binding.target, &widgets)
                {
                    Ok(xml) => {
                        if key == "x" {
                            use blue_data::project::{ArrangementEdit, ProjectOperation};
                            let op = history.document().arrangement_patch(ArrangementEdit::Bsb {
                                target: binding.target,
                                edit: BsbEdit::RemoveWidgets { widgets },
                            });
                            cx.emit(CutSelection(
                                ProjectOperation::Arrangement(op),
                                CutContent::Widgets(xml),
                            ));
                        } else {
                            cx.set_global(Clipboard(xml));
                        }
                    }
                    Err(error) => crate::workbench::files::alert(&error.to_string(), window, cx),
                }
            }
            "v" => {
                let Some(data) = cx.try_global::<Clipboard>() else {
                    return false;
                };
                let xml = data.0.clone();
                let Some(grid) = self.interface.as_ref().map(|i| i.grid) else {
                    return false;
                };
                let (x, y) = geometry::snap(self.designer.anchor, grid);
                let parent = self.designer.path.last().cloned();
                let seed = self.next_design_id();
                self.design_edit(
                    &binding,
                    BsbEdit::PasteWidgets {
                        parent,
                        xml,
                        seed,
                        x,
                        y,
                    },
                    window,
                    cx,
                );
            }
            _ => return false,
        }
        true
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
            || mods.alt
            || !self.current(&binding, window, cx)
        {
            return;
        }
        let key = event.keystroke.key.as_str();
        if mods.platform || mods.control {
            if !mods.shift && !self.designer.dragging() {
                if key == "a" {
                    self.designer.selection =
                        self.siblings().iter().map(|w| w.id.clone()).collect();
                    cx.notify();
                    cx.stop_propagation();
                } else if self.clipboard_action(key, window, cx) {
                    cx.stop_propagation();
                }
            }
            return;
        }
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
