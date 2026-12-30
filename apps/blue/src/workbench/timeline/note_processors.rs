//! Shared chain editing. Score dialogs stage until Save. Properties commits accepted edits inline.
mod code;
mod fields;
mod inline;
pub(in crate::workbench) use inline::Inline;
mod view;

use super::*;
use crate::workbench::{Playback, Workbench};
use blue_data::project::{
    NoteProcessor, NoteProcessorEdit, NoteProcessorKind, NoteProcessorPreset, NoteProcessorTarget,
};
use gpui_kit::component::{
    Icon, IconName, WindowExt,
    dialog::{DialogEntrance, DialogId},
    input::InputState,
    menu::{DropdownMenu, PopupMenuItem},
};

#[derive(Clone, PartialEq)]
pub(super) struct Scope {
    target: NoteProcessorTarget,
    title: String,
    document: String,
    revision: u32,
    path: Vec<PlacementKey>,
    selected: Option<PlacementKey>,
    selection: Vec<String>,
    prompt: Option<u64>,
    host: AnyWindowHandle,
    root: EntityId,
    inline: bool,
}

impl Scope {
    fn in_frame(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
    }

    fn current(&self, timeline: &Timeline, window: &Window, cx: &App) -> bool {
        let project = timeline.project.read(cx);
        // Failed submissions also advance the editor revision. Observe selection
        // changes directly so validation errors leave this draft recoverable.
        self.in_frame(window, cx)
            && (self.inline || timeline.curve_host(window, cx))
            && self.path == timeline.path
            && self.selected.as_ref() == project.inspected_object()
            && self.selection == project.score_selection()
            && self.prompt == project.prompt_epoch()
            && !project.prompt_active()
            && project.transport().is_some_and(|transport| {
                transport.patch.document == self.document
                    && transport.patch.revision == self.revision
            })
    }
}

impl Timeline {
    fn note_processor_scope(
        &self,
        target: NoteProcessorTarget,
        title: &str,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        let project = self.project.read(cx);
        let transport = project.transport()?;
        let document = project.history()?.document();
        document.note_processor_count(&target).ok()?;
        Some(Scope {
            target,
            title: format!("{title} - Note Processors"),
            document: transport.patch.document.clone(),
            revision: transport.patch.revision,
            path: self.path.clone(),
            selected: project.inspected_object().cloned(),
            selection: project.score_selection().to_vec(),
            prompt: project.prompt_epoch(),
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            inline: false,
        })
    }

    pub(super) fn object_processor_scope(
        &self,
        target: &str,
        window: &Window,
        cx: &App,
    ) -> Option<Scope> {
        // GenericScore menu commands carry a text-edit target. Processor chains
        // belong to the placement, including on nested and Instance rows.
        let object = self
            .sections()
            .into_iter()
            .flat_map(|section| section.layers)
            .flat_map(|layer| &layer.objects)
            .find(|object| {
                object.target.as_deref() == Some(target) || object.key.to_opaque_id() == target
            })?;
        let title = if object.name.is_empty() {
            "Score Object"
        } else {
            &object.name
        };
        self.note_processor_scope(
            NoteProcessorTarget::Placement {
                target: object.key.to_opaque_id(),
            },
            title,
            window,
            cx,
        )
    }

    pub(super) fn processor_breadcrumb(
        &self,
        path: Vec<(String, String)>,
        editable: bool,
        cx: &Context<Self>,
    ) -> Div {
        let first_group = if path.is_empty()
            && self.groups.len() == 1
            && self.groups[0].kind == "poly"
            && matches!(
                self.groups[0].name.as_str(),
                "" | "Score" | "SoundObject Layer Group"
            ) {
            let group = &self.groups[0];
            let title = if group.name.is_empty() {
                "SoundObject Layer Group".to_owned()
            } else {
                group.name.clone()
            };
            Some((
                NoteProcessorTarget::Group {
                    target: group.key.to_opaque_id(),
                },
                title,
            ))
        } else {
            None
        };
        div()
            .ml_1()
            .flex_1()
            // Keep every disclosure reachable when the toolbar scrolls.
            .min_w(unit(76. + 84. * path.len() as f32))
            .flex()
            .items_center()
            .gap(unit(4.))
            .child(self.processor_menu(
                0,
                "Root".into(),
                (NoteProcessorTarget::Score, "Root Score".into()),
                first_group,
                editable,
                cx,
            ))
            .children(path.into_iter().enumerate().map(|(index, (key, label))| {
                let label = if label.is_empty() {
                    "PolyObject".into()
                } else {
                    label
                };
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(unit(4.))
                    .child("/")
                    .child(self.processor_menu(
                        index + 1,
                        label.clone(),
                        (NoteProcessorTarget::Group { target: key }, label),
                        None,
                        editable,
                        cx,
                    ))
            }))
    }

    fn processor_menu(
        &self,
        depth: usize,
        label: String,
        target: (NoteProcessorTarget, String),
        optional_group: Option<(NoteProcessorTarget, String)>,
        editable: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let timeline = cx.weak_entity();
        let ancestor = depth < self.path.len();
        let id = if depth == 0 {
            "score-root-processors".to_owned()
        } else if ancestor {
            format!("score-ancestor-processors-{depth}")
        } else {
            "score-nested-processors".to_owned()
        };
        let generation = self.structure_generation;
        Button::new(id.clone())
            .ghost()
            .compact()
            .min_w_0()
            .h(unit(22.))
            .px(unit(4.))
            .py_0()
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(unit(4.))
                    .child(
                        div()
                            .truncate()
                            .blue_text(TextRole::Callout)
                            .font_weight(FontWeight::NORMAL)
                            .child(label),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(12.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            )
            .debug_selector(move || id.clone())
            .accessibility_label(format!("Note Processors – {}", target.1))
            .tooltip(format!("Note Processors – {}", target.1))
            .disabled(!editable && !ancestor)
            .dropdown_menu(move |menu, window, cx| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                let Some(timeline) = timeline.upgrade() else {
                    return menu;
                };
                if ancestor {
                    let score = timeline.downgrade();
                    let label = format!("Go to {}", if depth == 0 { "Root" } else { &target.1 });
                    menu = menu.item(
                        PopupMenuItem::element({
                            let label = label.clone();
                            move |_, _| {
                                crate::style::popup::label(label.clone())
                                    .debug_selector(move || format!("score-navigate-{depth}"))
                            }
                        })
                        .accessibility_label(label)
                        .on_click(move |_, window, cx| {
                            let _ = score.update(cx, |score, cx| {
                                if score.structure_generation == generation
                                    && score.curve_host(window, cx)
                                    && depth < score.path.len()
                                {
                                    cx.emit(Navigate::Ancestor(depth));
                                }
                            });
                        }),
                    );
                }
                if !editable {
                    return menu;
                }
                std::iter::once((
                    &target,
                    "Edit Note Processors",
                    "score-edit-note-processors",
                ))
                .chain(optional_group.as_ref().map(|target| {
                    (
                        target,
                        "Layer Group Note Processors",
                        "score-edit-group-processors",
                    )
                }))
                .fold(menu, |menu, ((target, title), label, selector)| {
                    let Some(scope) =
                        timeline
                            .read(cx)
                            .note_processor_scope(target.clone(), title, window, cx)
                    else {
                        return menu;
                    };
                    let timeline = timeline.downgrade();
                    menu.item(
                        PopupMenuItem::element(move |_, _| {
                            crate::style::popup::label(label)
                                .debug_selector(move || selector.into())
                        })
                        .accessibility_label(label)
                        .on_click(move |_, window, cx| {
                            Timeline::press_processors(&timeline, scope.clone(), window, cx);
                        }),
                    )
                })
            })
    }

    pub(super) fn group_processor_control(
        &self,
        group: &TimelineGroup,
        editable: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let target = NoteProcessorTarget::Group {
            target: group.key.to_opaque_id(),
        };
        self.processor_control(
            format!("group-note-processors-{}", group.key.to_opaque_id()),
            target,
            group.name.clone(),
            editable,
            cx,
        )
    }

    pub(super) fn layer_processor_control(
        &self,
        layer: &TimelineLayer,
        editable: bool,
        compact: bool,
        cx: &Context<Self>,
    ) -> Div {
        let id = layer.key.to_opaque_id();
        div()
            .w(unit(if compact { 20. } else { 24. }))
            .flex_none()
            .children(self.processor_control(
                format!("layer-note-processors-{id}"),
                NoteProcessorTarget::Layer { target: id },
                layer.name.clone(),
                editable || self.project.read(cx).can_prepare_edit(),
                cx,
            ))
    }

    fn processor_control(
        &self,
        id: String,
        target: NoteProcessorTarget,
        name: String,
        editable: bool,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        let project = self.project.read(cx);
        let count = project
            .history()?
            .document()
            .note_processor_count(&target)
            .ok()?;
        let (mark, color) = if count == 0 {
            ("N", palette::LAYER_DETAIL)
        } else {
            ("N•", palette::CONTROL_FOCUS)
        };
        let document = project.transport()?.patch.clone();
        let path = self.path.clone();
        let source = cx.weak_entity();
        Some(
            layer_controls::header_action(SharedString::from(id.clone()), 20., mark, color, cx)
                .debug_selector(move || id.clone())
                .accessibility_label("Edit Note Processors")
                .tooltip("Edit Note Processors")
                .disabled(!editable)
                .on_click(move |_, window, cx| {
                    let Some(entity) = source.upgrade() else {
                        return;
                    };
                    let timeline = entity.read(cx);
                    if timeline.path == path
                        && timeline
                            .project
                            .read(cx)
                            .transport()
                            .is_some_and(|current| {
                                current.patch.document == document.document
                                    && current.patch.revision == document.revision
                            })
                        && let Some(scope) =
                            timeline.note_processor_scope(target.clone(), &name, window, cx)
                    {
                        Timeline::press_processors(&source, scope, window, cx);
                    }
                })
                .into_any_element(),
        )
    }

    fn press_processors(
        source: &WeakEntity<Self>,
        mut scope: Scope,
        window: &mut Window,
        cx: &mut App,
    ) {
        if !source
            .upgrade()
            .is_some_and(|entity| scope.current(entity.read(cx), window, cx))
        {
            return;
        }
        let Some(revision) = Self::prepare_press(
            source,
            PressTarget::SharedTextOnly,
            &scope.document,
            scope.revision,
            window,
            cx,
        ) else {
            return;
        };
        // Preserve target identity, selection, frame and prompt guards. Only
        // shared text can have moved this document's revision since the click.
        scope.revision = revision;
        _ = source.update(cx, |timeline, cx| {
            timeline.show_note_processors(scope, window, cx)
        });
    }

    pub(super) fn show_note_processors(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) || !scope.current(self, window, cx) {
            return;
        }
        let project = self.project.read(cx);
        let Some(owner) = self.owner.upgrade() else {
            return;
        };
        if !project.can_set_range(cx)
            || owner.read(cx).competing_project_draft(cx)
            || self.marker_renaming()
            || self.layer_renaming()
            || self.manager_rename_pending(cx)
        {
            crate::workbench::files::alert(
                "Finish the pending edit or press Escape in its field before opening Note Processors.",
                window,
                cx,
            );
            return;
        }
        let Some(doc) = project.history().map(|history| history.document()) else {
            return;
        };
        let Ok(processors) = doc.note_processor_chain(&scope.target) else {
            return;
        };
        let presets = doc.note_processor_presets();
        let source = cx.entity();
        let project = self.project.clone();
        self.gesture = None;
        self.marker_activity = None;
        self.cancel_placement(cx);
        self.cancel_curve_gesture(cx);
        self.cancel_multi_line(cx);
        self.advance_structure_generation();
        let form = cx.new(|cx: &mut Context<Draft>| {
            cx.observe_in(&project, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            cx.observe_in(&source, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            cx.observe_in(&owner, window, |form, _, window, cx| {
                form.check_scope(window, cx)
            })
            .detach();
            let next_id = processors.len();
            Draft {
                initial: processors.clone(),
                discard: Default::default(),
                inline: None,
                list_scroll: ScrollHandle::new(),
                title: scope.title.clone(),
                scope,
                source: source.downgrade(),
                owner: owner.downgrade(),
                selected: None,
                rows: processors
                    .into_iter()
                    .enumerate()
                    .map(|(id, value)| fields::Row::new(id, value, window, cx))
                    .collect(),
                presets,
                preset: None,
                code_dialog: None,
                dialog: None,
                error: None,
                save_focus: cx.focus_handle().tab_stop(true),
                cancel_focus: cx.focus_handle().tab_stop(true),
                next_id,
            }
        });
        let content = form.clone();
        let dialog = window.open_dialog(cx, move |dialog, window, _| {
            let accept = content.downgrade();
            let abort = content.downgrade();
            let closed = content.downgrade();
            crate::style::dialog(dialog)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(420.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.94))
                .p_0()
                .rounded(unit(8.))
                .bg(rgb(palette::BACKGROUND))
                .border_color(rgba(palette::MENU_BORDER))
                .close_button(false)
                .on_ok(move |_, window, cx| {
                    _ = accept.update(cx, |form, cx| {
                        if form.save_focus.is_focused(window) {
                            form.save(window, cx);
                        } else if form.cancel_focus.is_focused(window) {
                            form.cancel(window, cx);
                        }
                    });
                    false
                })
                .on_cancel(move |_, window, cx| {
                    abort
                        .update(cx, |form, cx| {
                            if form.busy(cx) {
                                return false;
                            }
                            if form.preset.is_some() {
                                form.cancel_preset(window, cx);
                                return false;
                            }
                            form.cancel(window, cx);
                            false
                        })
                        .unwrap_or(true)
                })
                .on_close(move |_, _, cx| {
                    _ = closed.update(cx, |form, _| form.dialog = None);
                })
                .child(content.clone())
        });
        form.update(cx, |form, _| form.dialog = Some(dialog));
        cx.notify();
    }
}

struct Clipboard(NoteProcessor);
impl Global for Clipboard {}

pub(in crate::workbench) struct Draft {
    initial: Vec<NoteProcessor>,
    discard: crate::workbench::drafts::discard::DiscardPrompt,
    inline: Option<Rc<std::cell::Cell<bool>>>,
    list_scroll: ScrollHandle,
    title: String,
    scope: Scope,
    source: WeakEntity<Timeline>,
    owner: WeakEntity<Workbench>,
    rows: Vec<fields::Row>,
    selected: Option<usize>,
    presets: Vec<NoteProcessorPreset>,
    preset: Option<Entity<InputState>>,
    code_dialog: Option<code::CodeDialog>,
    dialog: Option<DialogId>,
    error: Option<String>,
    save_focus: FocusHandle,
    cancel_focus: FocusHandle,
    next_id: usize,
}

impl Draft {
    fn current(&self, window: &Window, cx: &App) -> bool {
        (if self.inline.is_some() {
            self.owner.upgrade().is_some_and(|owner| {
                owner
                    .read(cx)
                    .processor_inspector_current(&self.scope.target, window, cx)
            })
        } else {
            self.dialog.is_some()
        }) && self
            .source
            .upgrade()
            .is_some_and(|timeline| self.scope.current(timeline.read(cx), window, cx))
    }

    fn check_scope(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) {
            self.close(window, cx);
        }
    }

    fn composing(&self, cx: &App) -> bool {
        self.preset
            .as_ref()
            .is_some_and(|input| input.read(cx).is_composing())
            || self.rows.iter().any(|row| row.composing(cx))
    }

    fn busy(&self, cx: &App) -> bool {
        self.code_dialog.is_some() || self.composing(cx)
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending(false);
        let code = self.code_dialog.take();
        let dialog = self.dialog.take();
        if self.scope.in_frame(window, cx) {
            self.discard.close(window, cx);
            if let Some(code) = code {
                window.close_dialog_by_id(code.dialog, cx);
            }
            if let Some(dialog) = dialog {
                window.close_dialog_by_id(dialog, cx);
            }
        }
    }

    fn cancel_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = self.preset.clone() else {
            return;
        };
        if let Some(dialog) = self.dialog
            && !input.read(cx).value().is_empty()
        {
            self.discard.ask(
                dialog,
                "Discard the unsaved processor preset name?",
                window,
                cx,
                move |form, window, cx| {
                    if form.dialog == Some(dialog)
                        && form.preset.as_ref() == Some(&input)
                        && !form.busy(cx)
                        && form.current(window, cx)
                    {
                        form.preset = None;
                        form.error = None;
                        cx.notify();
                    }
                },
            );
            return;
        }
        self.preset = None;
        self.error = None;
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog else { return };
        if self.busy(cx) || window.active_dialog(cx) != Some(dialog) {
            return;
        }
        if self
            .preset
            .as_ref()
            .is_none_or(|name| name.read(cx).value().is_empty())
            && self.rows.len() == self.initial.len()
            && self
                .rows
                .iter()
                .zip(&self.initial)
                .all(|(row, original)| !row.changed(original, cx))
        {
            self.close(window, cx);
            return;
        }
        self.discard.ask(
            dialog,
            "Discard changes to this note processor chain?",
            window,
            cx,
            move |form, window, cx| {
                if form.dialog == Some(dialog) && !form.busy(cx) {
                    form.close(window, cx);
                }
            },
        );
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) {
            self.close(window, cx);
            return;
        }
        if self.busy(cx) || self.preset.is_some() {
            return;
        }
        let result = self.values(cx).and_then(|processors| {
            self.publish(
                NoteProcessorEdit::Replace {
                    processors,
                    save_preset: None,
                },
                window,
                cx,
            )
        });
        if let Err(error) = result {
            self.error = Some(error);
            cx.notify();
        } else {
            self.close(window, cx);
        }
    }

    fn values(&self, cx: &App) -> Result<Vec<NoteProcessor>, String> {
        self.rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                row.value(cx).map_err(|error| {
                    format!("{} ({}) — {error}", row.original.kind().label(), index + 1)
                })
            })
            .collect()
    }

    fn publish(
        &self,
        edit: NoteProcessorEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(u32, Vec<NoteProcessorPreset>), String> {
        let owner = self.owner.upgrade().ok_or("The project closed.")?;
        owner.update(cx, |owner, cx| {
            owner.save_note_processors(&self.scope, edit, window, cx)
        })
    }

    fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.busy(cx) || self.rows.is_empty() {
            return;
        }
        let Some(input) = &self.preset else {
            return;
        };
        let name = input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            self.error = Some("Enter a name for the processor preset.".into());
            cx.notify();
            return;
        }
        let values = if self.inline.is_some() {
            // A saved inline preset represents only committed parameters.
            Ok(self.rows.iter().map(|r| r.original.clone()).collect())
        } else {
            self.values(cx)
        };
        let result = values.and_then(|processors| {
            self.publish(
                NoteProcessorEdit::SavePreset { name, processors },
                window,
                cx,
            )
        });
        match result {
            Ok((revision, presets)) => {
                // This publication belongs to this captured draft. Keep its rows and
                // accept subsequent operations only against the resulting revision.
                self.scope.revision = revision;
                self.presets = presets;
                self.preset = None;
                if self.inline.is_some() {
                    let originals = self.rows.iter().map(|row| row.original.clone()).collect();
                    self.rebind(originals, self.selected, window, cx);
                }
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    fn selected_row_mut(&mut self, id: usize) -> Option<&mut fields::Row> {
        self.rows.get_mut(self.selected?).filter(|row| row.id == id)
    }

    fn append(
        &mut self,
        values: impl IntoIterator<Item = NoteProcessor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.current(window, cx) || self.busy(cx) {
            return;
        }
        if self.inline.is_some() {
            self.append_inline(values, window, cx);
            return;
        }
        for value in values {
            let row = fields::Row::new(self.next_id, value, window, cx);
            self.next_id += 1;
            self.selected = Some(self.rows.len());
            self.rows.push(row);
        }
        self.error = None;
        cx.notify();
    }
}

impl Workbench {
    fn save_note_processors(
        &mut self,
        scope: &Scope,
        edit: NoteProcessorEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(u32, Vec<NoteProcessorPreset>), String> {
        let Playback::Project(project) = &self.playback else {
            return Err("The project closed.".into());
        };
        let document = project
            .read(cx)
            .history()
            .ok_or("The project closed.")?
            .document();
        if !self.owns_project_window(window, cx)
            || !scope.in_frame(window, cx)
            || if scope.inline {
                !self.processor_inspector_current(&scope.target, window, cx)
            } else {
                self.timeline_host(cx) != Some(scope.host)
            }
            || !project.read(cx).transport().is_some_and(|transport| {
                transport.patch.document == scope.document
                    && transport.patch.revision == scope.revision
            })
        {
            return Err("The Score changed. Reopen Note Processors.".into());
        }
        if !project.read(cx).can_set_range(cx)
            || if scope.inline {
                self.score_editor_draft(cx)
            } else {
                self.competing_project_draft(cx)
            }
            || self.timeline_renaming(cx)
        {
            return Err(
                "Finish the pending project edit before saving the processor chain.".into(),
            );
        }
        let command = ProjectOperation::NoteProcessors(
            document.note_processor_patch(scope.target.clone(), edit),
        );
        let project = project.clone();
        if self.run_project_command(command.into(), window, cx) {
            let project = project.read(cx);
            let transport = project.transport().ok_or("The project closed.")?;
            let document = project.history().ok_or("The project closed.")?.document();
            Ok((transport.patch.revision, document.note_processor_presets()))
        } else {
            let message = project.read(cx).message.as_str();
            Err(if message.is_empty() {
                "The processor chain could not be saved.".into()
            } else {
                message.into()
            })
        }
    }
}
