//! Header menus share the canvas popup's owner, revision and dismissal checks.
//! The selected range belongs to the press. An outside press never selects it.
mod heights;
mod step_length;
use super::*;
use blue_data::project::LayerEdit;
use heights::Heights;

#[derive(Clone)]
pub(super) struct Menu {
    timeline: WeakEntity<Timeline>,
    scope: StructureScope,
    generation: u64,
}

impl Menu {
    pub(super) fn new(
        timeline: WeakEntity<Timeline>,
        scope: StructureScope,
        generation: u64,
    ) -> Self {
        Self {
            timeline,
            scope,
            generation,
        }
    }

    fn item(
        &self,
        item: PopupMenuItem,
        run: impl Fn(&mut Timeline, &mut Window, &mut Context<Timeline>) + 'static,
    ) -> PopupMenuItem {
        let guard = self.clone();
        item.on_click(move |_, w, cx| {
            let _ = guard.timeline.update(cx, |s, cx| {
                if s.structure_generation == guard.generation
                    && s.structure_current(&guard.scope, w, cx)
                    && !w.has_active_dialog(cx)
                    && w.is_window_active()
                    && s.audio_gesture.is_none()
                    && s.timing_rows.drag_axis().is_none()
                {
                    s.advance_structure_generation();
                    run(s, w, cx);
                }
            });
        })
    }

    fn edit(&self, label: &'static str, edit: Option<StructureEdit>) -> PopupMenuItem {
        self.item(command(label).disabled(edit.is_none()), move |s, _, cx| {
            if let Some(op) = &edit
                && let Some(history) = s.project.read(cx).history()
            {
                if matches!(op, StructureEdit::MoveLayer { .. }) {
                    s.layer_selection.reveal = true;
                }
                cx.emit(ProjectOperation::Structure(
                    history.document().structure_patch(op.clone()),
                ));
            }
        })
    }

    fn removal(
        &self,
        cx: &App,
        label: String,
        edit: StructureEdit,
        summary: String,
        empty: bool,
    ) -> PopupMenuItem {
        // Ask the same validator used at commit. Never publish or retain this
        // candidate. In particular, a Track may have hidden mixer dependencies.
        let Some(timeline) = self.timeline.upgrade() else {
            return crate::style::popup::item(label).disabled(true);
        };
        let Some(history) = timeline.read(cx).project.read(cx).history() else {
            return crate::style::popup::item(label).disabled(true);
        };
        let document = history.document();
        let request = document.structure_patch(edit.clone());
        if document
            .clone()
            .submit(ProjectOperation::Structure(request))
            .is_err()
        {
            return crate::style::popup::item(format!("{label} (linked content)")).disabled(true);
        }
        let scope = self.scope.clone();
        self.item(
            PopupMenuItem::element(move |_, _| {
                div()
                    .debug_selector(|| "score-header-remove".into())
                    .blue_text(TextRole::Body)
                    .child(label.clone())
            })
            .accessibility_label("Remove"),
            move |s, w, cx| {
                s.confirm_header_removal(scope.clone(), edit.clone(), summary.clone(), empty, w, cx)
            },
        )
    }

    pub(super) fn spacer(
        &self,
        menu: PopupMenu,
        owner: String,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(timeline) = self.timeline.upgrade() else {
            return menu;
        };
        let s = timeline.read(cx);
        if let Some(key) = s.path.last() {
            let Some(section) = s.sections().into_iter().next().filter(|section| {
                key.to_opaque_id() == owner
                    && section.kind == SectionKind::Nested
                    && section.placement_enabled
            }) else {
                return menu;
            };
            return menu.item(self.edit(
                "Add Layer",
                Some(StructureEdit::AddLayer {
                    group: owner,
                    index: section.layers.len(),
                }),
            ));
        }
        let Some(index) = s.groups.iter().position(|g| g.key.to_opaque_id() == owner) else {
            return menu;
        };
        let group = &s.groups[index];
        let key = group.key.clone();
        let add = self.edit(
            "Add Layer",
            Some(StructureEdit::AddLayer {
                group: owner.clone(),
                index: group.layers.len(),
            }),
        );
        let remove = self.removal(
            cx,
            "Delete Layer Group".into(),
            StructureEdit::RemoveGroup {
                group: owner.clone(),
            },
            summary(
                index,
                &group.name,
                &group.layers.iter().collect::<Vec<_>>(),
                false,
                SectionKind::root(group),
            ),
            false,
        );
        let shift = |index| StructureEdit::MoveGroup {
            group: owner.clone(),
            index,
        };
        let up = self.edit("Move Group Up", index.checked_sub(1).map(shift));
        let down = self.edit(
            "Move Group Down",
            (index + 1 < s.groups.len()).then(|| shift(index + 1)),
        );
        let guard = self.clone();
        let mut menu = menu.item(add);
        if let Some(length) = group.pattern_beats_length {
            menu = menu.item(self.step_length(owner, length));
        }
        menu.separator()
            .submenu(
                "Add Layer Group",
                window,
                cx,
                move |menu, popup_window, _| {
                    let menu = crate::menus::bounded_popup(menu, popup_window);
                    manager::GROUP_TYPES
                        .into_iter()
                        .fold(menu, |menu, (group_type, label, _)| {
                            menu.item(guard.edit(
                                label,
                                Some(StructureEdit::AddGroup {
                                    group_type,
                                    index: index + 1,
                                }),
                            ))
                        })
                },
            )
            .item(self.item(command("Rename Layer Group"), move |s, w, cx| {
                s.rename_group(key.clone(), w, cx)
            }))
            .item(up)
            .item(down)
            .separator()
            .item(remove)
    }

    fn source_item(&self, layer: &TimelineLayer, label: &'static str) -> PopupMenuItem {
        let row = layer.key.to_opaque_id();
        let source = layer
            .objects
            .first()
            .map(|o| (o.key.clone(), o.target.clone(), o.kind));

        self.item(
            command(label).disabled(source.is_none()),
            move |s, w, cx| {
                if s.pattern_draft_blocked(cx) {
                    file_drop::refuse(file_drop::PENDING, w, cx);
                    return;
                }
                if let Some((key, target, kind)) = &source {
                    if let Some(target) = target {
                        cx.emit(PickScore(target.clone()));
                        return;
                    }
                    match SourceKind::from_class(kind) {
                        SourceKind::Pattern | SourceKind::PianoRoll => {
                            // A reveal of the same source can leave focus on the
                            // outer lane. Delete must no longer target its trigger.
                            s.cells.forget_target();
                            cx.notify();
                            cx.emit(InspectPatternSource(row.clone(), key.clone()));
                        }
                        SourceKind::Poly => cx.emit(Navigate::Enter(key.clone())),
                        SourceKind::Other => {
                            file_drop::refuse(
                                &format!(
                                    "The {} editor does not support embedded Pattern sources yet.",
                                    kind.rsplit('.').next().unwrap_or(kind)
                                ),
                                w,
                                cx,
                            );
                        }
                    }
                }
            },
        )
    }
    pub(super) fn pattern(
        &self,
        mut menu: PopupMenu,
        target: pattern_transfer::Target,
        cx: &App,
    ) -> PopupMenu {
        let Some(timeline) = self.timeline.upgrade() else {
            return menu;
        };
        let s = timeline.read(cx);
        let Some(layer) = target.layer(s) else {
            return menu;
        };
        for action in pattern_transfer::Action::ALL {
            let item = command(action.label()).disabled(!target.enabled(s, action));
            let target = target.clone();
            menu = menu.item(self.item(item, move |s, w, cx| {
                s.transfer_cell(&target, action, w, cx)
            }));
        }
        menu.separator().item(self.source_item(layer, "Properties"))
    }
    pub(super) fn row(
        &self,
        mut menu: PopupMenu,
        key: LayerKey,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(timeline) = self.timeline.upgrade() else {
            return menu;
        };
        let s = timeline.read(cx);
        let sections = s.sections();
        let Some((g, section, index)) = sections.iter().enumerate().find_map(|(g, section)| {
            section
                .layers
                .iter()
                .position(|l| l.key == key)
                .map(|i| (g, section, i))
        }) else {
            return menu;
        };
        let layer = &section.layers[index];
        let Some(scope) = s.scope_for_layer(layer, cx) else {
            return menu;
        };
        if !s.placement_mode() || section.kind == SectionKind::Nested && !section.placement_enabled
        {
            return if layer.default_height.is_some() {
                Heights::single(&scope, layer.height, section.kind == SectionKind::Tracks)
                    .items(self, menu, window, cx)
            } else {
                menu
            };
        }
        let selection = s.layer_selection.context(&key);
        let n = selection.keys.len();
        let group = s
            .path
            .last()
            .map(PlacementKey::to_opaque_id)
            .unwrap_or_else(|| s.groups[g].key.to_opaque_id());
        let pattern = section.kind == SectionKind::Patterns;
        if pattern {
            menu = menu
                .item(self.source_item(layer, "Edit Sound Object"))
                .separator();
        }
        let add = |index| {
            (n == 1).then(|| StructureEdit::AddLayer {
                group: group.clone(),
                index,
            })
        };
        let mut layers = Vec::new();
        let mut summaries = Vec::new();
        let mut empty = false;
        for (group, section) in sections.iter().enumerate() {
            let rows: Vec<_> = section
                .layers
                .iter()
                .filter(|row| selection.contains(&row.key))
                .collect();
            if rows.is_empty() {
                continue;
            }
            let empties = rows.len() == section.layers.len();
            empty |= empties && s.path.is_empty();
            summaries.push(summary(group, section.name, &rows, empties, section.kind));
            layers.extend(rows.iter().map(|row| row.key.to_opaque_id()));
        }
        let remove = StructureEdit::RemoveLayers {
            layers,
            remove_empty_groups: false,
        };
        menu = menu
            .item(self.edit("Add Layer Above", add(index)))
            .item(self.edit("Add Layer Below", add(index + 1)))
            .item(self.removal(
                cx,
                if n == 1 {
                    "Remove Layer".into()
                } else {
                    format!("Remove {n} Layers")
                },
                remove,
                summaries.join("\n"),
                empty,
            ))
            .item(self.edit("Push Up", selection.push(&sections, false)))
            .item(self.edit("Push Down", selection.push(&sections, true)))
            .separator();
        if pattern {
            menu = menu.item(self.source_item(layer, "Properties")).separator();
        } else if let Some(default) = layer.default_height {
            let guard = self.clone();
            let single = Heights::single(&scope, layer.height, section.kind == SectionKind::Tracks);
            let selected = Heights::selected(self, &scope, &sections);
            let group = Heights::group(self, &scope, section, group, default);
            menu = menu.submenu("Layer Height", window, cx, move |menu, w, cx| {
                let menu = single.submenu(&guard, menu, "This Layer", w, cx);
                let menu = match &selected {
                    Ok(rows) => rows.submenu(&guard, menu, rows.caption(), w, cx),
                    Err(reason) => menu.item(
                        crate::style::popup::item(format!("Selected Layers · {reason}"))
                            .disabled(true),
                    ),
                };
                group.submenu(&guard, menu, "This Layer Group", w, cx)
            });
        }
        menu.item(self.item(
            command("Apply Layer Color to All Clips"),
            move |s, _, cx| s.commit_layer(&scope, LayerEdit::ApplyColorToAllClips, cx),
        ))
    }
}

fn command(label: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        div()
            .debug_selector(move || format!("score-header-{label}"))
            .blue_text(TextRole::Body)
            .child(label)
    })
    .accessibility_label(label)
}

fn summary(
    index: usize,
    name: &str,
    rows: &[&TimelineLayer],
    empty: bool,
    kind: SectionKind,
) -> String {
    let objects: usize = rows.iter().map(|row| row.objects.len()).sum();
    let clips: usize = rows.iter().map(|row| row.clips.len()).sum();
    let status = if empty { " (will be empty)" } else { "" };
    let linked = if kind == SectionKind::Tracks {
        ". This may remove linked Clips cells, Mixer strips and automation assignments, including assignments on surviving rows."
    } else {
        ""
    };
    format!(
        "{}. {name}{status} — {}, {}, {}{linked}",
        index + 1,
        crate::style::count(rows.len(), "layer"),
        crate::style::count(objects, "object"),
        crate::style::count(clips, "audio clip")
    )
}
