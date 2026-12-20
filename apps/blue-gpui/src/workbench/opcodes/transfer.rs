use super::{OpcodeCommand, OpcodePanel, OpcodeSelection};
use crate::style::{palette, unit};
use blue_data::project::OpcodeDefinition;
use gpui_kit::{
    assets::IconName,
    base::Disableable,
    component::{
        Icon,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenuItem},
    },
    *,
};

pub(in crate::workbench) struct Clipboard(pub OpcodeDefinition);
impl Global for Clipboard {}

#[derive(Clone, Copy)]
pub(super) enum Transfer {
    Copy,
    Cut,
    Paste,
    Import(bool),
    Export(bool),
}

impl OpcodePanel {
    pub(super) fn accepts_transfer(
        &self,
        from: &OpcodeSelection,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.accepts_scope(from, window, cx)
            && !self.dirty(cx)
            && self.project.read(cx).can_set_range(cx)
    }

    pub(super) fn transfer_key(
        &self,
        command: Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.table_focus.is_focused(window)
            && let Some(from) = self.command_scope(window, cx)
        {
            self.transfer(command, self.selected_key(), &from, window, cx);
            cx.stop_propagation();
        }
    }

    fn transfer(
        &self,
        command: Transfer,
        target: Option<&str>,
        from: &OpcodeSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.accepts_transfer(from, window, cx) {
            return;
        }
        match command {
            Transfer::Import(csound) => self.import_file(csound, from.clone(), window, cx),
            Transfer::Paste => {
                if let Some(clipboard) = cx.try_global::<Clipboard>() {
                    let action = OpcodeCommand::Paste {
                        after: target.map(str::to_owned),
                        definition: Box::new(clipboard.0.clone()),
                    };
                    self.request_command(action, window, cx);
                }
            }
            Transfer::Cut | Transfer::Copy | Transfer::Export(_) => {
                let Some(row) = self.state().and_then(|state| {
                    state
                        .opcodes
                        .iter()
                        .find(|row| Some(row.id.as_str()) == target)
                }) else {
                    return;
                };
                let definition = OpcodeDefinition::from(row);
                if let Err(error) = definition.validate() {
                    crate::workbench::files::alert(
                        &format!("Cannot transfer this UDO. {error}"),
                        window,
                        cx,
                    );
                    return;
                }
                if let Transfer::Export(csound) = command {
                    self.export_file(csound, definition, from.clone(), window, cx);
                } else if matches!(command, Transfer::Cut) {
                    self.request_command(OpcodeCommand::Cut(row.id.clone()), window, cx);
                } else {
                    cx.set_global(Clipboard(definition));
                }
            }
        }
    }

    pub(super) fn import_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        Button::new("opcode-import")
            .debug_selector(|| "opcode-import".into())
            .ghost()
            .h(unit(26.))
            .px(unit(8.))
            .py_0()
            .font_weight(FontWeight::NORMAL)
            .text_size(unit(13.))
            .text_color(rgb(palette::BRIGHT))
            .accessibility_label("Import UDO")
            .disabled(
                self.state.is_none()
                    || !self.accepts_editor_commands(cx)
                    || self.dirty(cx)
                    || self.composing(cx)
                    || !self.project.read(cx).can_set_range(cx),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(4.))
                    .child(Icon::new(IconName::Import).size(unit(14.)))
                    .child("Import")
                    .child(Icon::new(IconName::ChevronDown).size(unit(14.))),
            )
            .dropdown_menu(move |menu, window, cx| {
                let Some(panel) = view.upgrade() else {
                    return menu;
                };
                let Some(from) = panel.read(cx).command_scope(window, cx) else {
                    return menu;
                };
                menu.item(item(
                    &view,
                    &from,
                    None,
                    Transfer::Import(false),
                    "Blue UDO (.blueUDO)",
                    true,
                ))
                .item(item(
                    &view,
                    &from,
                    None,
                    Transfer::Import(true),
                    "Csound UDO (.udo/.orc/.csd)",
                    true,
                ))
            })
    }
}

pub(super) fn item(
    view: &WeakEntity<OpcodePanel>,
    from: &OpcodeSelection,
    target: Option<&str>,
    command: Transfer,
    label: &'static str,
    enabled: bool,
) -> PopupMenuItem {
    let view = view.clone();
    let from = from.clone();
    let target = target.map(str::to_owned);
    PopupMenuItem::element(move |_, _| {
        div()
            .debug_selector(move || format!("opcode-transfer-{label}"))
            .child(label)
    })
    .accessibility_label(label)
    .disabled(!enabled)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |panel, cx| {
            panel.transfer(command, target.as_deref(), &from, window, cx);
        });
    })
}
