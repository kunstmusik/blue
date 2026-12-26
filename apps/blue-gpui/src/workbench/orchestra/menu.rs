//! Kit owns popup lifetime and focus. Each choice keeps the document and host
//! that supplied its stable assignment, even if the table is later reordered.
mod files;

use super::Orchestra;
use crate::style::{BlueTypography, TextRole};
use crate::{
    style::{palette, unit},
    workbench::{
        file_drop,
        file_manager::FileDrag,
        files::alert,
        library_transfer::{self, ProjectDrag, Transfer},
    },
};
use blue_data::project::{
    ArrangementEdit, ArrangementPatch, InstrumentClipboard, InstrumentTarget, ProjectOperation,
};
use blue_host::libraries::LibraryType;
use gpui_kit::{
    component::{
        button::{Button, ButtonRounded, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    },
    *,
};

/// Whether `window` shows the active Orchestra panel.
pub(in crate::workbench) fn owns_panel(
    owner: &super::super::Workbench,
    window: &Window,
    cx: &App,
) -> bool {
    let Some(pane) = owner.pane_for(super::super::PanelKey::Orchestra, cx) else {
        return false;
    };
    let id = pane.entity_id().into();
    owner.panel_window(id, cx) == window.window_handle() && owner.active_panel(id, cx)
}

#[derive(Clone)]
pub(super) struct Scope {
    window: AnyWindowHandle,
    root: EntityId,
    envelope: ArrangementPatch,
}

impl Scope {
    // Kit builds the popup before moving focus. Settle the active cell
    // first so that its eventual blur cannot invalidate a fresh menu.
    fn open(entity: &Entity<Orchestra>, window: &mut Window, cx: &mut App) -> Option<Self> {
        let owner = entity.read(cx).owner.upgrade()?;
        let ready = owner.update(cx, |w, cx| {
            w.owns_project_window(window, cx)
                && w.owns_instrument_host(entity.read(cx).track.as_deref(), window, cx)
                && w.settle_arrangement(window, cx)
        });
        if !ready {
            return None;
        }
        Self::new(entity.read(cx), window, cx)
    }

    pub(super) fn new(orchestra: &Orchestra, window: &Window, cx: &App) -> Option<Self> {
        let document = orchestra.project.read(cx).history()?.document();
        Some(Self {
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            envelope: document.arrangement_patch(ArrangementEdit::Add {}),
        })
    }

    pub(super) fn current(&self, orchestra: &Orchestra, window: &Window, cx: &App) -> bool {
        let Some(owner) = orchestra.owner.upgrade() else {
            return false;
        };
        owner
            .read(cx)
            .owns_instrument_host(orchestra.track.as_deref(), window, cx)
            && self.matches_host(orchestra, window, cx)
    }

    fn matches_host(&self, orchestra: &Orchestra, window: &Window, cx: &App) -> bool {
        Self::new(orchestra, window, cx).is_some_and(|current| {
            current.window == self.window
                && current.root == self.root
                && current.envelope.document == self.envelope.document
                && current.envelope.revision == self.envelope.revision
        })
    }

    pub(super) fn operation(&self, op: ArrangementEdit) -> ProjectOperation {
        let mut patch = self.envelope.clone();
        patch.op = op;
        ProjectOperation::Arrangement(patch)
    }
}

enum Choice {
    Edit(ArrangementEdit),
    Copy(String),
    Cut(String),
    Import(String),
    Export(String),
    LibraryPaste(ArrangementEdit, Transfer),
}

#[derive(Clone)]
struct InstrumentCopy {
    transfer: Transfer,
    local: Option<InstrumentClipboard>,
}

pub(in crate::workbench) struct CutInstrument {
    scope: Scope,
    target: String,
    clipboard: InstrumentCopy,
    clipboard_generation: u64,
}

impl EventEmitter<CutInstrument> for Orchestra {}

impl CutInstrument {
    pub(in crate::workbench) fn current(
        &self,
        orchestra: &Orchestra,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.scope.matches_host(orchestra, window, cx)
            && library_transfer::generation(cx) == self.clipboard_generation
    }

    pub(in crate::workbench) fn removal(&self) -> ProjectOperation {
        self.scope.operation(ArrangementEdit::Remove {
            target: self.target.clone(),
        })
    }

    pub(in crate::workbench) fn publish(
        &self,
        orchestra: &mut Orchestra,
        cx: &mut Context<Orchestra>,
    ) {
        let project = orchestra.project.read(cx);
        if project.transport().is_some_and(|transport| {
            transport.patch.document == self.scope.envelope.document
                && transport.patch.revision != self.scope.envelope.revision
        }) && project
            .instruments()
            .iter()
            .all(|row| row.id != self.target)
        {
            orchestra.publish_copy(self.clipboard.clone(), cx);
        }
    }
}

impl Orchestra {
    pub(super) fn add_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        div()
            .flex_none()
            .debug_selector(|| "orchestra-add".into())
            .child(
                Button::new("orchestra-add")
                    .ghost()
                    .compact()
                    .h(unit(26.))
                    .px(unit(10.))
                    .py_0()
                    .rounded(ButtonRounded::Small)
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .bg(rgb(palette::SURFACE))
                    .blue_text(TextRole::Body)
                    .text_color(rgb(palette::BRIGHT))
                    .accessibility_label("Add an instrument")
                    .child("+ Add")
                    .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, window, cx| {
                        let Some(scope) = view
                            .upgrade()
                            .and_then(|view| Scope::open(&view, window, cx))
                        else {
                            return menu;
                        };
                        add_instrument_choices(menu, &view, &scope, window)
                    }),
            )
    }

    pub(super) fn arrangement_menu(
        &self,
        row: Stateful<Div>,
        target: String,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        row.context_menu(move |menu, window, cx| {
            let Some(entity) = view.upgrade() else {
                return menu;
            };
            let Some(scope) = Scope::open(&entity, window, cx) else {
                return menu;
            };
            let orchestra = entity.read(cx);
            let project = orchestra.project.read(cx);
            let Some(row) = project.instruments().iter().find(|row| row.id == target) else {
                return menu;
            };
            let enabled = row.enabled;
            let supported = library_instrument(row);
            // Any assignment can anchor an import, including one whose class
            // cannot be copied. Match the picker’s draft checks here.
            let import_allowed = orchestra.copy_ready(&target, cx);
            let copy_allowed = supported && import_allowed;
            let paste = orchestra.paste_choice(Some(&target), cx);
            let replace = matches!(
                row.kind,
                "blue.orchestra.GenericInstrument" | "blue.orchestra.BlueSynthBuilder"
            )
            .then(|| {
                Choice::Edit(ArrangementEdit::ReplaceWithGeneric {
                    target: target.clone(),
                })
            });
            let remove = ArrangementEdit::Remove {
                target: target.clone(),
            };
            let enable = ArrangementEdit::SetEnabled {
                target: target.clone(),
                enabled: !enabled,
            };
            let convert = (row.kind == "blue.orchestra.GenericInstrument").then(|| {
                Choice::Edit(ArrangementEdit::ConvertGenericToBsb {
                    target: target.clone(),
                })
            });
            let add_view = view.clone();
            let add_scope = scope.clone();
            menu.min_w(window.rem_size() * 11.)
                .item(item(
                    "orchestra-toggle-enabled",
                    if enabled { "Disable" } else { "Enable" },
                    &view,
                    &scope,
                    Some(Choice::Edit(enable)),
                ))
                .separator()
                .submenu("Add Instrument", window, cx, move |menu, window, _| {
                    add_instrument_choices(menu, &add_view, &add_scope, window)
                })
                .item(item(
                    "orchestra-copy",
                    "Copy",
                    &view,
                    &scope,
                    copy_allowed.then(|| Choice::Copy(target.clone())),
                ))
                .item(item(
                    "orchestra-cut",
                    "Cut",
                    &view,
                    &scope,
                    copy_allowed.then(|| Choice::Cut(target.clone())),
                ))
                .item(item("orchestra-paste", "Paste", &view, &scope, paste))
                .separator()
                .item(item(
                    "orchestra-import",
                    "Import…",
                    &view,
                    &scope,
                    import_allowed.then(|| Choice::Import(target.clone())),
                ))
                .item(item(
                    "orchestra-export",
                    "Export…",
                    &view,
                    &scope,
                    copy_allowed.then(|| Choice::Export(target.clone())),
                ))
                .separator()
                .item(item(
                    "orchestra-replace-generic",
                    "Replace with Generic",
                    &view,
                    &scope,
                    replace,
                ))
                .item(item(
                    "orchestra-convert-bsb",
                    "Convert Generic to BSB",
                    &view,
                    &scope,
                    convert,
                ))
                .separator()
                .item(item(
                    "orchestra-remove",
                    "Remove",
                    &view,
                    &scope,
                    Some(Choice::Edit(remove)),
                ))
        })
    }

    pub(super) fn toggle_assignment(
        &mut self,
        target: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        let Some(row) = project.instruments().iter().find(|row| row.id == target) else {
            return;
        };
        let Some(scope) = Scope::new(self, window, cx) else {
            return;
        };
        cx.emit(scope.operation(ArrangementEdit::SetEnabled {
            target,
            enabled: !row.enabled,
        }));
    }

    pub(super) fn transfer_from_table(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        let primary = if cfg!(target_os = "macos") {
            modifiers.platform && !modifiers.control
        } else {
            modifiers.control && !modifiers.platform
        };
        if !primary || modifiers.alt || modifiers.shift {
            return;
        }
        let handled = match event.keystroke.key.as_str() {
            "c" => self.copy_selected(window, cx),
            "x" => self.cut_selected(window, cx),
            "v" => self.paste_selected(window, cx),
            _ => false,
        };
        if handled {
            cx.stop_propagation();
        }
    }

    pub(super) fn copy_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.copy_or_cut_selected(false, window, cx)
    }

    pub(super) fn cut_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.copy_or_cut_selected(true, window, cx)
    }

    fn copy_or_cut_selected(
        &mut self,
        cut: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.table_focus.is_focused(window) {
            return false;
        }
        let selected = self
            .project
            .read(cx)
            .selected_instrument()
            .map(str::to_owned);
        if let Some(target) = selected
            && let Some(scope) = Scope::new(self, window, cx)
        {
            let choice = if cut {
                Choice::Cut(target)
            } else {
                Choice::Copy(target)
            };
            self.choose(&scope, &choice, window, cx);
            return true;
        }
        false
    }

    pub(super) fn paste_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.table_focus.is_focused(window) {
            return false;
        }
        let selected = self.project.read(cx).selected_instrument();
        if let Some(choice) = self.paste_choice(selected, cx)
            && let Some(scope) = Scope::new(self, window, cx)
        {
            self.choose(&scope, &choice, window, cx);
            return true;
        }
        self.clipboard.is_some() || library_transfer::has_clipboard_value(cx)
    }

    fn paste_choice(&self, after: Option<&str>, cx: &App) -> Option<Choice> {
        if !self.accepts_library_insertion(after, cx) {
            return None;
        }
        if library_transfer::has_clipboard_value(cx) {
            let value = library_transfer::current(cx)?;
            if !self.accepts_transfer(&value, cx) {
                return None;
            }
            let edit = paste_library(&value, after)?;
            return Some(Choice::LibraryPaste(edit, value));
        }
        Some(Choice::Edit(ArrangementEdit::Paste {
            insert_after: after.map(str::to_owned),
            clipboard: self.clipboard.clone()?,
        }))
    }

    fn accepts_library_insertion(&self, after: Option<&str>, cx: &App) -> bool {
        let project = self.project.read(cx);
        project.can_set_range(cx)
            && project
                .history()
                .is_some_and(|history| history.document().can_insert_instrument_after(after))
    }

    fn accepts_transfer(&self, value: &Transfer, cx: &App) -> bool {
        value.kind == LibraryType::Instrument
            && self
                .project
                .read(cx)
                .transport()
                .is_some_and(|transport| value.can_paste_into(&transport.patch.document))
    }

    pub(super) fn copy_ready(&self, target: &str, cx: &App) -> bool {
        let local = self.opcodes.read(cx);
        self.project.read(cx).can_set_range(cx)
            && !self.field_dirty(cx)
            && !self.field_composing(cx)
            && !self.surface.read(cx).field_dirty(cx)
            && !(local.instrument_target() == Some(target) && local.dirty(cx))
    }

    fn copy_to_library(&self, target: &str, cx: &App) -> Option<Transfer> {
        if !self.copy_ready(target, cx) {
            return None;
        }
        let project = self.project.read(cx);
        let row = project.row_of(target)?;
        let copy = project
            .history()?
            .document()
            .copy_library_instrument(target)
            .ok()?;
        Some(Transfer::detached(
            LibraryType::Instrument,
            row.name.clone(),
            copy.xml().to_owned(),
        ))
    }

    fn prepare_copy(&self, scope: &Scope, target: &str, cx: &App) -> Option<InstrumentCopy> {
        let transfer = self
            .copy_to_library(target, cx)?
            .restrict_project_paste(scope.envelope.document.clone());
        let local = self
            .project
            .read(cx)
            .history()?
            .document()
            .copy_instrument(target)
            .ok();
        Some(InstrumentCopy { transfer, local })
    }

    fn publish_copy(&mut self, clipboard: InstrumentCopy, cx: &mut Context<Self>) {
        self.clipboard = clipboard.local;
        library_transfer::copy(clipboard.transfer, cx);
        cx.notify();
    }

    fn choose(
        &mut self,
        scope: &Scope,
        choice: &Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) {
            return;
        }
        match choice {
            Choice::Edit(op) => {
                if !matches!(op, ArrangementEdit::Paste { .. })
                    || !library_transfer::has_clipboard_value(cx)
                {
                    cx.emit(scope.operation(op.clone()));
                }
            }
            Choice::LibraryPaste(edit, value) => {
                if library_transfer::is_current(value, cx) {
                    cx.emit(scope.operation(edit.clone()));
                }
            }
            Choice::Copy(target) => {
                if let Some(copy) = self.prepare_copy(scope, target, cx) {
                    self.publish_copy(copy, cx);
                }
            }
            Choice::Cut(target) => {
                if let Some(clipboard) = self.prepare_copy(scope, target, cx) {
                    cx.emit(CutInstrument {
                        scope: scope.clone(),
                        target: target.clone(),
                        clipboard,
                        clipboard_generation: library_transfer::generation(cx),
                    });
                }
            }
            Choice::Import(target) | Choice::Export(target) => {
                self.pick_instrument_file(
                    scope,
                    target,
                    matches!(choice, Choice::Import(_)),
                    window,
                    cx,
                );
            }
        }
    }

    pub(super) fn arrangement_library_drop(
        &self,
        element: Stateful<Div>,
        anchor: Option<String>,
        source: Option<&InstrumentTarget>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let Some(history) = self.project.read(cx).history() else {
            return element;
        };
        let envelope = history
            .document()
            .arrangement_patch(ArrangementEdit::Add {});
        let view = cx.weak_entity();
        let validate = move |panel: &Self, window: &Window, cx: &App| {
            let scope = Scope::new(panel, window, cx)?;
            (scope.envelope.document == envelope.document
                && scope.envelope.revision == envelope.revision
                && scope.current(panel, window, cx))
            .then_some(scope)
        };
        let accepts = {
            let validate = validate.clone();
            let view = view.clone();
            let anchor = anchor.clone();
            move |value: &Transfer, window: &Window, cx: &App| {
                value.kind == LibraryType::Instrument
                    && view.upgrade().is_some_and(|owner| {
                        let panel = owner.read(cx);
                        validate(panel, window, cx).is_some()
                            && panel.accepts_transfer(value, cx)
                            && panel.accepts_library_insertion(anchor.as_deref(), cx)
                    })
            }
        };
        let apply = {
            let validate = validate.clone();
            let anchor = anchor.clone();
            move |panel: &mut Self,
                  value: &Transfer,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                if value.valid(cx)
                    && let Some(scope) = validate(panel, window, cx)
                    && panel.accepts_transfer(value, cx)
                    && panel.accepts_library_insertion(anchor.as_deref(), cx)
                    && let Some(edit) = paste_library(value, anchor.as_deref())
                {
                    cx.emit(scope.operation(edit));
                }
            }
        };
        // A list that still shows the same document says why nothing happened.
        let stale = {
            let document = history
                .document()
                .arrangement_patch(ArrangementEdit::Add {})
                .document;
            move |panel: &Self, window: &mut Window, cx: &mut App| {
                let Some(now) = Scope::new(panel, window, cx).filter(|now| {
                    now.envelope.document == document && now.current(panel, window, cx)
                }) else {
                    return;
                };
                let pending = now.envelope.revision == envelope.revision
                    && !panel.project.read(cx).can_set_range(cx);
                let message = if pending {
                    file_drop::PENDING
                } else {
                    file_drop::CHANGED
                };
                file_drop::refuse(message, window, cx);
            }
        };
        let file_drop = {
            let validate = validate.clone();
            let anchor = anchor.clone();
            move |panel: &mut Self,
                  dragged: Vec<std::path::PathBuf>,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                if validate(panel, window, cx).is_none() {
                    stale(panel, window, cx);
                    return;
                }
                let validate = validate.clone();
                let stale = stale.clone();
                let anchor = anchor.clone();
                file_drop::load(
                    dragged,
                    window,
                    cx,
                    |path| file_drop::read_text(path, INSTRUMENT_FILES),
                    move |panel, _, result, window, cx| {
                        // A newer revision or a closed list takes nothing.
                        let Some(scope) = validate(panel, window, cx)
                            .filter(|_| panel.accepts_library_insertion(anchor.as_deref(), cx))
                        else {
                            stale(panel, window, cx);
                            return;
                        };
                        let parsed = result.and_then(|xml| {
                            InstrumentClipboard::from_library_xml(&xml)
                                .map_err(|_| "The file is not a Blue instrument.".into())
                        });
                        match parsed {
                            Ok(clipboard) => cx.emit(scope.operation(ArrangementEdit::Paste {
                                insert_after: anchor,
                                clipboard,
                            })),
                            Err(error) => alert(&error, window, cx),
                        }
                    },
                );
            }
        };
        let dropped = apply.clone();
        let direct_hover = accepts.clone();
        let project_hover = accepts.clone();
        let element = file_drop::on_files(element, cx, file_drop)
            .can_drop(move |data, window, cx| {
                // A dropped file is read and checked after its release.
                file_drop::paths(data).is_some()
                    || library_transfer::drag_value(data, cx)
                        .is_some_and(|value| accepts(value, window, cx))
            })
            .drag_over::<FileDrag>(|style, drag, _, _| {
                instrument_file_style(style, std::slice::from_ref(&drag.0.path))
            })
            .drag_over::<ExternalPaths>(|style, dropped, _, _| {
                instrument_file_style(style, dropped.paths())
            })
            .drag_over::<Transfer>(move |style, value, window, cx| {
                if direct_hover(value, window, cx) {
                    style.border_b_2().border_color(rgb(palette::PRIMARY))
                } else {
                    style
                }
            })
            .drag_over::<ProjectDrag>(move |style, drag, window, cx| {
                if library_transfer::drag_value(drag, cx)
                    .is_some_and(|value| project_hover(value, window, cx))
                {
                    style.border_b_2().border_color(rgb(palette::PRIMARY))
                } else {
                    style
                }
            })
            .on_drop(cx.listener(apply))
            .on_drop(cx.listener(move |panel, drag: &ProjectDrag, window, cx| {
                if let Some(value) = drag.transfer() {
                    dropped(panel, &value, window, cx);
                }
            }));

        if let Some(row) = source.filter(|row| library_instrument(row)) {
            let target = row.id.clone();
            let drag = ProjectDrag::new(LibraryType::Instrument, row.name.clone(), move |w, cx| {
                let owner = view.upgrade()?;
                let panel = owner.read(cx);
                let scope = validate(panel, w, cx)?;
                let editor = panel.project.downgrade();
                let document = scope.envelope.document;
                let revision = scope.envelope.revision;
                panel.copy_to_library(&target, cx).map(|value| {
                    value.guarded(move |cx| {
                        editor.upgrade().is_some_and(|editor| {
                            let editor = editor.read(cx);
                            editor
                                .transport()
                                .is_some_and(|transport| transport.patch.document == document)
                                && editor.history().is_some_and(|history| {
                                    history.document().revision() == revision
                                })
                        })
                    })
                })
            });
            element.on_drag(drag, ProjectDrag::start)
        } else {
            element
        }
    }
}

const INSTRUMENT_FILES: &[&str] = &["binstr"];

fn instrument_file_style(
    style: StyleRefinement,
    dragged: &[std::path::PathBuf],
) -> StyleRefinement {
    if file_drop::offers(dragged, INSTRUMENT_FILES) {
        style.border_b_2().border_color(rgb(palette::PRIMARY))
    } else {
        style
    }
}

fn library_instrument(row: &InstrumentTarget) -> bool {
    matches!(
        row.kind,
        "blue.orchestra.GenericInstrument"
            | "blue.orchestra.BlueSynthBuilder"
            | "blue.orchestra.BlueX7"
            | "blue.orchestra.PythonInstrument"
            | "blue.orchestra.JavaScriptInstrument"
    )
}

fn paste_library(value: &Transfer, after: Option<&str>) -> Option<ArrangementEdit> {
    if value.kind != LibraryType::Instrument {
        return None;
    }
    Some(ArrangementEdit::Paste {
        insert_after: after.map(str::to_owned),
        clipboard: InstrumentClipboard::from_library_xml(&value.xml).ok()?,
    })
}

fn add_instrument_choices(
    menu: PopupMenu,
    view: &WeakEntity<Orchestra>,
    scope: &Scope,
    window: &Window,
) -> PopupMenu {
    menu.min_w(window.rem_size() * (180. / 16.))
        .item(item(
            "orchestra-add-generic",
            "Generic Instrument",
            view,
            scope,
            Some(Choice::Edit(ArrangementEdit::Add {})),
        ))
        .item(item(
            "orchestra-add-python",
            "Python Instrument",
            view,
            scope,
            Some(Choice::Edit(ArrangementEdit::AddPython {})),
        ))
        .item(item(
            "orchestra-add-javascript",
            "JavaScript Instrument",
            view,
            scope,
            Some(Choice::Edit(ArrangementEdit::AddJavaScript {})),
        ))
        .item(item(
            "orchestra-add-blue-x7",
            "BlueX7",
            view,
            scope,
            Some(Choice::Edit(ArrangementEdit::AddBlueX7 {})),
        ))
        .item(item(
            "orchestra-add-bsb",
            "BlueSynthBuilder",
            view,
            scope,
            Some(Choice::Edit(ArrangementEdit::AddBsb {})),
        ))
}

fn item(
    selector: &'static str,
    label: &'static str,
    view: &WeakEntity<Orchestra>,
    scope: &Scope,
    choice: Option<Choice>,
) -> PopupMenuItem {
    let view = view.clone();
    let scope = scope.clone();
    PopupMenuItem::element(move |_, _| div().debug_selector(move || selector.into()).child(label))
        .accessibility_label(label)
        .disabled(choice.is_none())
        .on_click(move |_, window, cx| {
            if let Some(choice) = choice.as_ref() {
                let _ = view.update(cx, |orchestra, cx| {
                    orchestra.choose(&scope, choice, window, cx)
                });
            }
        })
}
