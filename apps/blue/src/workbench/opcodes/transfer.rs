use super::{OpcodeCommand, OpcodePanel, OpcodeSelection};
use crate::style::{BlueTypography, TextRole};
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
use crate::workbench::library_transfer::{self as library, ProjectDrag};
use blue_host::libraries::LibraryType;

impl Clipboard {
    pub(in crate::workbench) fn publish(self, cx: &mut App) {
        library::copy(
            library::Transfer::detached(LibraryType::Udo, self.0.name.clone(), self.0.to_xml()),
            cx,
        );
        cx.set_global(self);
    }
    pub(super) fn read(cx: &App) -> Option<OpcodeDefinition> {
        let value = library::current(cx)?;
        if value.kind != LibraryType::Udo {
            return None;
        }
        OpcodeDefinition::from_xml(&value.xml).ok()
    }
}
impl OpcodePanel {
    pub(super) fn row_drag(&self, id: String, name: String, cx: &Context<Self>) -> ProjectDrag {
        let owner = cx.weak_entity();
        let revision = self.revision(cx);
        ProjectDrag::new(LibraryType::Udo, name, move |window, cx| {
            let entity = owner.upgrade()?;
            let panel = entity.read(cx);
            let scope = panel.command_scope(window, cx)?;
            if !panel.accepts_transfer(&scope, window, cx) || Some(scope.revision) != revision {
                return None;
            }
            let row = panel.state()?.opcodes.iter().find(|row| row.id == id)?;
            let definition = OpcodeDefinition::from(row);
            definition.validate().ok()?;
            let source = panel.project.clone();
            Some(
                library::Transfer::detached(
                    LibraryType::Udo,
                    definition.name.clone(),
                    definition.to_xml(),
                )
                .guarded(move |cx| {
                    source.read(cx).transport().is_some_and(|t| {
                        t.patch.document == scope.document && t.patch.revision == scope.revision
                    })
                }),
            )
        })
    }
    pub(super) fn drop_udo(
        &mut self,
        value: &library::Transfer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if value.kind != LibraryType::Udo || !value.valid(cx) {
            return;
        }
        let Some(scope) = self.command_scope(window, cx) else {
            return;
        };
        if !self.accepts_transfer(&scope, window, cx) {
            return;
        }
        match OpcodeDefinition::from_xml(&value.xml) {
            Ok(definition) => {
                self.request_command(
                    OpcodeCommand::Paste {
                        after: self
                            .state()
                            .and_then(|state| scope.add_anchor(state))
                            .map(str::to_owned),
                        definition: Box::new(definition),
                    },
                    window,
                    cx,
                );
            }
            Err(error) => crate::workbench::files::alert(&error.to_string(), window, cx),
        }
    }
}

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
            let target = if matches!(command, Transfer::Paste) {
                self.state().and_then(|state| from.add_anchor(state))
            } else {
                self.selected_key()
            };
            self.transfer(command, target, &from, window, cx);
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
                if from.clipboard_generation == library::generation(cx)
                    && let Some(clipboard) = Clipboard::read(cx)
                {
                    let action = OpcodeCommand::Paste {
                        after: target.map(str::to_owned),
                        definition: Box::new(clipboard),
                    };
                    self.request_command(action, window, cx);
                }
            }
            Transfer::Cut | Transfer::Copy | Transfer::Export(_) => {
                if self.rows.ids.len() > 1 {
                    return;
                }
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
                    Clipboard(definition).publish(cx);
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
            .blue_text(TextRole::Body)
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
                    .child(crate::style::control_text("Import"))
                    .child(Icon::new(IconName::ChevronDown).size(unit(14.))),
            )
            .dropdown_menu(move |menu, window, cx| {
                let menu = crate::menus::bounded_popup(menu, window);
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
        crate::style::popup::label(label).debug_selector(move || format!("opcode-transfer-{label}"))
    })
    .accessibility_label(label)
    .disabled(!enabled)
    .on_click(move |_, window, cx| {
        let _ = view.update(cx, |panel, cx| {
            panel.transfer(command, target.as_deref(), &from, window, cx);
        });
    })
}
