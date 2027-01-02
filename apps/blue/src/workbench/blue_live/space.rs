use super::*;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable,
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
};
use std::{cell::Cell, ops::Range};

pub(super) struct Grid {
    pub(super) offset: Point<Pixels>,
    pub(super) width: Pixels,
    pub(super) height: Pixels,
    pub(super) columns: Range<usize>,
    pub(super) rows: Range<usize>,
    column: Pixels,
    row: Pixels,
    label: Pixels,
    gutter: Pixels,
    header: Pixels,
    gap: Pixels,
}

impl Grid {
    pub(super) fn new(
        view: &BlueLiveSnapshot,
        viewport: Size<Pixels>,
        offset: Point<Pixels>,
        rem: Pixels,
    ) -> Self {
        let px = |design| unit(design).to_pixels(rem);
        let label = px(32.);
        let gutter = px(4.);
        let header = px(21.);
        let gap = px(1.);
        let row = px(24.) + gap;
        let first_x = label + gutter + gap;
        let column = ((viewport.width - first_x - gutter + gap) / view.columns.max(1) as f32)
            .max(px(74.) + gap);
        let width = first_x + column * view.columns as f32 - gap + gutter;
        let height = header + row * view.rows as f32;
        Self {
            offset,
            width,
            height,
            columns: visible(-offset.x, viewport.width, first_x, column, view.columns),
            rows: visible(-offset.y, viewport.height, header, row, view.rows),
            column,
            row,
            label,
            gutter,
            header,
            gap,
        }
    }

    fn x(&self, column: usize) -> Pixels {
        self.gutter + self.label + self.gap + self.column * column as f32
    }

    fn y(&self, row: usize) -> Pixels {
        self.header + self.row * row as f32
    }
}

fn visible(
    offset: Pixels,
    viewport: Pixels,
    start: Pixels,
    extent: Pixels,
    count: usize,
) -> Range<usize> {
    let first = ((offset - start) / extent).floor().max(0.) as usize;
    let end = ((offset + viewport - start) / extent).ceil().max(0.) as usize;
    first.saturating_sub(1).min(count)..end.saturating_add(1).min(count)
}

impl BlueLive {
    pub(super) fn space(
        &self,
        view: &Projection,
        scope: &Scope,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        // Let the whole Live Space scroll when wrapped controls or the
        // inline text editor would otherwise squeeze the cell grid to zero.
        div()
            .id("blue-live-space")
            .debug_selector(|| "blue-live-space".into())
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_scroll()
            .child(self.toolbar(view, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(unit(104.))
                    // Saved Sets and one complete grid column, including
                    // its row labels. More columns scroll inside the grid.
                    .min_w(unit(140. + 116.))
                    .child(self.sets(view, scope, cx))
                    .child(self.grid(view, scope, window, cx)),
            )
            .children(self.score_view(window, cx))
    }

    // Only a source edit may advance the revision between a saved-set
    // press and publication. It cannot change set order or membership.
    fn set_action(
        cx: &Context<Self>,
        scope: &Scope,
        action: impl Fn(&mut Self, &Scope, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let panel = cx.weak_entity();
        let scope = scope.clone();
        move |_, window, cx| {
            let Some(panel) = panel.upgrade() else { return };
            if !panel.read(cx).current(&scope, window, cx)
                || !Self::settle_from_host(&panel, Settlement::Explicit, window, cx)
            {
                return;
            }
            panel.update(cx, |live, cx| {
                let Some(doc) = document(&live.project, cx) else {
                    return;
                };
                let mut settled = scope.clone();
                settled.revision = doc.revision();
                if live.current(&settled, window, cx) {
                    action(live, &settled, window, cx);
                }
            });
        }
    }

    fn sets(
        &self,
        view: &Projection,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let total = view.data.sets.len();
        let selected = self.selected_set;
        let move_up = selected.filter(|&index| index > 0);
        let move_down = selected.filter(|&index| index + 1 < total);

        let set_controls = |icon, id| {
            controls::button_frame(id)
                .child(crate::style::action_icon(icon))
                .flex_1()
                .min_w_0()
                .h(unit(22.))
                .px_0()
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(unit(140.))
            .min_h_0()
            .border_r_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SURFACE))
            .child(
                div()
                    .flex_none()
                    .h(unit(25.))
                    .flex()
                    .items_center()
                    .px(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .font_weight(FontWeight::BOLD)
                    .child("Saved Sets"),
            )
            .child(
                div()
                    .id("blue-live-saved-sets")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(rgb(palette::CANVAS))
                    .when(total == 0, |list| {
                        list.child(
                            div()
                                .p(unit(8.))
                                .blue_text(TextRole::Callout)
                                .child("No saved sets"),
                        )
                    })
                    .children(view.data.sets.iter().enumerate().map(|(index, set)| {
                        div()
                            .id(("blue-live-set", index))
                            .debug_selector(move || format!("blue-live-set-{index}"))
                            .role(Role::Button)
                            .aria_label(set.name.clone())
                            .tab_index(0)
                            .cursor_pointer()
                            .py(unit(4.))
                            .px(unit(8.))
                            .truncate()
                            .when(selected == Some(index), |row| {
                                row.bg(rgba(palette::ACCENT))
                                    .text_color(rgb(palette::EMPHASIS))
                            })
                            .child(set.name.clone())
                            .on_click(Self::set_action(
                                cx,
                                scope,
                                move |this, scope, window, cx| {
                                    if this.apply(
                                        scope,
                                        BlueLiveEdit::ApplySet { index },
                                        window,
                                        cx,
                                    ) {
                                        this.selected_set = Some(index);
                                        cx.notify();
                                    }
                                },
                            ))
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(2.))
                    .p(unit(4.))
                    .border_t_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        set_controls(IconName::ArrowUp, "blue-live-set-up")
                            .accessibility_label("Move set up")
                            .disabled(move_up.is_none())
                            .on_click(Self::set_action(
                                cx,
                                scope,
                                move |this, scope, window, cx| {
                                    if let Some(from) = move_up
                                        && this.apply(
                                            scope,
                                            BlueLiveEdit::MoveSet { from, to: from - 1 },
                                            window,
                                            cx,
                                        )
                                    {
                                        this.selected_set = Some(from - 1);
                                    }
                                },
                            )),
                    )
                    .child(
                        set_controls(IconName::ArrowDown, "blue-live-set-down")
                            .accessibility_label("Move set down")
                            .disabled(move_down.is_none())
                            .on_click(Self::set_action(
                                cx,
                                scope,
                                move |this, scope, window, cx| {
                                    if let Some(from) = move_down
                                        && this.apply(
                                            scope,
                                            BlueLiveEdit::MoveSet { from, to: from + 1 },
                                            window,
                                            cx,
                                        )
                                    {
                                        this.selected_set = Some(from + 1);
                                    }
                                },
                            )),
                    )
                    .child(
                        set_controls(IconName::Plus, "blue-live-set-add")
                            .accessibility_label("Capture current enabled state")
                            .on_click(Self::set_action(
                                cx,
                                scope,
                                move |this, scope, window, cx| {
                                    let name = format!("Set {}", total + 1);
                                    if this.apply(scope, BlueLiveEdit::SaveSet { name }, window, cx)
                                    {
                                        this.selected_set = Some(total);
                                    }
                                },
                            )),
                    )
                    .child(
                        set_controls(IconName::Minus, "blue-live-set-remove")
                            .accessibility_label("Remove selected set")
                            .disabled(selected.is_none())
                            .on_click(Self::set_action(
                                cx,
                                scope,
                                move |this, scope, window, cx| {
                                    if let Some(index) = selected
                                        && this.apply(
                                            scope,
                                            BlueLiveEdit::RemoveSet { index },
                                            window,
                                            cx,
                                        )
                                    {
                                        this.selected_set = None;
                                    }
                                },
                            )),
                    ),
            )
    }

    fn grid(
        &self,
        view: &Projection,
        scope: &Scope,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let measured = self.scroll.bounds().size;
        let viewport = if measured.width > px(0.) && measured.height > px(0.) {
            measured
        } else {
            crate::window_frame::content_size(window)
        };
        let grid = Grid::new(
            &view.data,
            viewport,
            self.scroll.offset(),
            window.rem_size(),
        );
        let weak = cx.weak_entity();
        let clip = div()
            .id("blue-live-grid-scroll")
            .debug_selector(|| "blue-live-grid".into())
            .absolute()
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.scroll)
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(
                div()
                    .flex_none()
                    .relative()
                    .w(grid.width)
                    .h(grid.height)
                    .children(grid.rows.clone().map(|row| {
                        div()
                            .absolute()
                            .left(grid.gutter)
                            .top(grid.y(row))
                            .w(grid.label)
                            .h(grid.row - grid.gap)
                            .flex()
                            .items_center()
                            .justify_center()
                            .blue_text(TextRole::Subheadline)
                            .child((row + 1).to_string())
                    }))
                    .children(
                        grid.rows
                            .clone()
                            .flat_map(|row| grid.columns.clone().map(move |column| (row, column)))
                            .map(|(row, column)| {
                                self.cell(view, scope, BlueLiveSlot { column, row }, cx)
                                    .absolute()
                                    .left(grid.x(column))
                                    .top(grid.y(row))
                                    .w(grid.column - grid.gap)
                                    .h(grid.row - grid.gap)
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(0.))
                            .top((-grid.offset.y).max(px(0.)))
                            .w(grid.width)
                            .h(grid.header)
                            .border_b_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .bg(rgb(palette::SURFACE))
                            .children(grid.columns.clone().map(|column| {
                                div()
                                    .absolute()
                                    .left(grid.x(column))
                                    .top(px(0.))
                                    .w(grid.column)
                                    .h(grid.header)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .font_weight(FontWeight::BOLD)
                                    .child((column + 1).to_string())
                            })),
                    ),
            );
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(palette::CANVAS))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        if measured != bounds.size
                            && bounds.size.width > px(0.)
                            && bounds.size.height > px(0.)
                        {
                            cx.defer(move |cx| {
                                let _ = weak.update(cx, |_, cx| cx.notify());
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(clip)
    }

    fn cell(
        &self,
        view: &Projection,
        scope: &Scope,
        slot: BlueLiveSlot,
        cx: &Context<Self>,
    ) -> impl IntoElement + Styled + use<> {
        let (column, row) = (slot.column, slot.row);
        let cell = view.cell(&slot);
        let selected = match &self.target {
            Some(Target::Cell(id)) => cell.is_some_and(|cell| &cell.id == id),
            Some(Target::Empty(target)) => target.column == column && target.row == row,
            None => false,
        };
        let title = cell.map_or_else(String::new, |cell| cell.name.clone());
        let label = if title.is_empty() {
            format!("Live cell {}, {}", column + 1, row + 1)
        } else {
            title.clone()
        };
        let enabled = cell.is_some_and(|cell| cell.enabled);
        let scope = scope.clone();
        let mouse_scope = scope.clone();
        let context_scope = Rc::new(Cell::new(None));
        let selected_scope = context_scope.clone();
        let left = cx.weak_entity();
        let right = cx.weak_entity();
        let toggle = cell.map(|cell| BlueLiveEdit::SetEnabled {
            id: cell.id.clone(),
            enabled: !enabled,
        });
        let target = cell.map_or(Target::Empty(slot), |cell| Target::Cell(cell.id.clone()));
        let right_target = target.clone();
        let menu_target = target.clone();
        let weak = cx.weak_entity();
        div()
            .id(SharedString::from(format!("blue-live-cell-{column}-{row}")))
            .debug_selector(move || format!("blue-live-cell-{column}-{row}"))
            .role(Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .min_w_0()
            .rounded(unit(2.))
            .border_1()
            .border_color(rgb(if selected {
                palette::EMPHASIS
            } else {
                palette::SURFACE_EDGE
            }))
            .bg(rgb(if enabled {
                palette::WARNING
            } else {
                palette::CANVAS
            }))
            .text_color(rgb(if enabled {
                crate::style::palette::LIVE_ENABLED_TEXT
            } else {
                palette::MUTED
            }))
            .flex()
            .items_center()
            .justify_center()
            .px(unit(4.))
            .child(div().truncate().child(title))
            // Kit commits a marked range on blur. Let select settle the
            // inspected editor before it explicitly moves focus to this grid.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                window.prevent_default();
                selected_scope.set(None);
                if let Some(panel) = right.upgrade()
                    && Self::select(&panel, &mouse_scope, &right_target, window, cx)
                    && let Some(doc) = document(&panel.read(cx).project, cx)
                {
                    // Kit defers the builder. Accept only the revision reached
                    // by this press, keeping the original frame and document.
                    let mut settled = mouse_scope.clone();
                    settled.revision = doc.revision();
                    if panel.read(cx).current(&settled, window, cx) {
                        if settled.revision != mouse_scope.revision {
                            panel.update(cx, |live, cx| live.refresh_project(cx));
                        }
                        selected_scope.set(Some(settled));
                    }
                }
            })
            .on_click(move |event: &ClickEvent, window, cx| {
                let Some(panel) = left.upgrade() else { return };
                if Self::select(&panel, &scope, &target, window, cx) && event.click_count() == 2 {
                    let edit = match (&target, &toggle) {
                        (Target::Empty(slot), _) => Some(BlueLiveEdit::Create { slot: *slot }),
                        (_, edit) => edit.clone(),
                    };
                    if let Some(edit) = edit {
                        panel.update(cx, |this, cx| this.apply(&scope, edit, window, cx));
                    }
                }
            })
            .context_menu(move |menu, window, cx| {
                let (Some(panel), Some(context_scope)) = (weak.upgrade(), context_scope.take())
                else {
                    return menu;
                };
                let cells = {
                    let panel = panel.read(cx);
                    if panel.target.as_ref() != Some(&menu_target)
                        || !panel.current(&context_scope, window, cx)
                    {
                        return menu;
                    }
                    let Some(view) = &panel.projection else {
                        return menu;
                    };
                    let expected = match &menu_target {
                        Target::Cell(id) => Some(id),
                        Target::Empty(_) => None,
                    };
                    if view.cell(&slot).map(|cell| &cell.id) != expected {
                        return menu;
                    }
                    panel.cell_menu(view, slot, cx)
                };
                cells.render(
                    menu,
                    context_scope,
                    menu_target.clone(),
                    weak.clone(),
                    window,
                    cx,
                )
            })
    }

    // Selection belongs to Live Space. Opening the editor is explicit so
    // choosing a trigger never hides the grid, cancels Repeat or steals keys.
    // Settle outside the panel update: publication checks Live drafts too.
    fn select(
        panel: &Entity<Self>,
        scope: &Scope,
        target: &Target,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let live = panel.read(cx);
        if !live.current(scope, window, cx) || live.project.read(cx).prompt_active() {
            return false;
        }
        let switching = live.target.as_ref() != Some(target);
        if !Self::settle_from_host(panel, Settlement::Explicit, window, cx) {
            return false;
        }
        let live = panel.read(cx);
        let project = live.project.clone();
        if let Some((_, id)) = project.read(cx).inspected_live_cell() {
            // Even a press on the current cell moves focus. Settle before
            // capturing a menu revision so deferred blur cannot stale it.
            let same_cell = matches!(target, Target::Cell(next) if next == id);
            let Some(owner) = live.owner.upgrade() else {
                return false;
            };
            if !owner.update(cx, |shell, cx| shell.settle_score_editor(window, cx)) {
                return false;
            }
            if !same_cell {
                project.update(cx, |editor, cx| {
                    editor.accept_selection(&crate::project::Target::Scores(Vec::new()), window, cx)
                });
                if project.read(cx).inspected_live_cell().is_some() {
                    return false;
                }
            }
        }
        panel.update(cx, |live, cx| {
            if switching {
                live.score = None;
            }
            live.target = Some(target.clone());
            live.focus.focus(window, cx);
            cx.notify();
        });
        true
    }

    fn cell_menu(&self, view: &Projection, slot: BlueLiveSlot, cx: &App) -> CellMenu {
        let cell = view.cell(&slot);
        let expected_id = cell.map(|cell| cell.id.clone());
        let add = BlueLiveSoundType::ALL
            .into_iter()
            .map(|object_type| {
                (
                    object_type.label(),
                    Action::Edit(BlueLiveEdit::CreateSoundObject {
                        slot,
                        object_type,
                        expected_id: expected_id.clone(),
                    }),
                )
            })
            .collect();
        let copyable = cell.filter(|cell| BlueLiveSoundType::from_kind(&cell.kind).is_some());
        let mut groups = vec![
            vec![(
                "Remove",
                cell.map(|cell| {
                    Action::Edit(BlueLiveEdit::Clear {
                        id: cell.id.clone(),
                    })
                }),
            )],
            vec![
                ("Cut", copyable.map(|cell| Action::Cut(cell.id.clone()))),
                ("Copy", copyable.map(|cell| Action::Copy(cell.id.clone()))),
                ("Paste", self.paste_action(slot, cell, cx)),
            ],
            vec![
                (
                    "Insert Row Before",
                    enabled(BlueLiveEdit::InsertRow { index: slot.row }),
                ),
                (
                    "Insert Row After",
                    enabled(BlueLiveEdit::InsertRow {
                        index: slot.row + 1,
                    }),
                ),
                (
                    "Remove Row",
                    (view.data.rows > 1)
                        .then_some(Action::Edit(BlueLiveEdit::RemoveRow { index: slot.row })),
                ),
            ],
            vec![
                (
                    "Insert Column Before",
                    enabled(BlueLiveEdit::InsertColumn { index: slot.column }),
                ),
                (
                    "Insert Column After",
                    enabled(BlueLiveEdit::InsertColumn {
                        index: slot.column + 1,
                    }),
                ),
                (
                    "Remove Column",
                    (view.data.columns > 1).then_some(Action::Edit(BlueLiveEdit::RemoveColumn {
                        index: slot.column,
                    })),
                ),
            ],
        ];
        if let Some(cell) = cell {
            let label = if cell.enabled { "Disable" } else { "Enable" };
            let mut editor = Vec::new();
            if let Some(edit_label) = shared_editor(cell) {
                // Keep the editor next to Add, before the structural commands
                // that extend below the initial menu viewport at high zoom.
                groups[0].insert(0, (edit_label, Some(Action::EditScore(cell.id.clone()))));
            }
            if cell.score_text.is_some() {
                editor.push((
                    "Edit GenericScore",
                    Some(Action::EditScore(cell.id.clone())),
                ));
            }
            if cell.script_text.is_some() {
                editor.push(("Edit Script", Some(Action::EditScore(cell.id.clone()))));
            }
            if !cell.kind.is_empty() {
                editor.push(("Rename…", Some(Action::Rename(cell.id.clone()))));
            }
            editor.push((
                label,
                enabled(BlueLiveEdit::SetEnabled {
                    id: cell.id.clone(),
                    enabled: !cell.enabled,
                }),
            ));
            groups.push(editor);
        }
        CellMenu { add, groups }
    }
}

fn enabled(edit: BlueLiveEdit) -> Option<Action> {
    Some(Action::Edit(edit))
}

struct CellMenu {
    add: Vec<(&'static str, Action)>,
    groups: Vec<Vec<(&'static str, Option<Action>)>>,
}

impl CellMenu {
    fn render(
        self,
        menu: PopupMenu,
        scope: Scope,
        target: Target,
        view: WeakEntity<BlueLive>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let add = self.add;
        let mut menu = menu.submenu("Add SoundObject", window, cx, {
            let scope = scope.clone();
            let target = target.clone();
            let view = view.clone();
            move |mut menu, _, _| {
                for (label, action) in &add {
                    menu = menu.item(menu_item(
                        label,
                        Some(action.clone()),
                        &scope,
                        &target,
                        &view,
                    ));
                }
                menu
            }
        });
        for (index, group) in self.groups.into_iter().enumerate() {
            if index != 0 {
                menu = menu.separator();
            }
            for (label, action) in group {
                menu = menu.item(menu_item(label, action, &scope, &target, &view));
            }
        }
        menu
    }
}

fn menu_item(
    label: &'static str,
    action: Option<Action>,
    scope: &Scope,
    target: &Target,
    view: &WeakEntity<BlueLive>,
) -> PopupMenuItem {
    let scope = scope.clone();
    let target = target.clone();
    let view = view.clone();
    PopupMenuItem::element(move |_, _| {
        crate::style::popup::label(label).debug_selector(move || format!("blue-live-menu-{label}"))
    })
    .accessibility_label(label)
    .disabled(action.is_none())
    .on_click(move |_, window, cx| {
        let Some(action) = action.clone() else {
            return;
        };
        let scope = scope.clone();
        let target = target.clone();
        let view = view.clone();
        let host = window.window_handle();
        cx.defer(move |cx| {
            let _ = host.update(cx, |_, window, cx| {
                let _ = view.update(cx, |panel, cx| {
                    if panel.target.as_ref() == Some(&target) {
                        panel.act(&scope, action, window, cx);
                    }
                });
            });
        });
    })
}
