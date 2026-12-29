//! Resolve the clicked row, original selection and its group independently.
//! Keep only keys and display values. Construct large patches only on choice.
use super::super::super::layer_controls::{DraftKind, HeightBatch, LayerScope, MIN_HEIGHT};
use super::*;

#[derive(Clone)]
pub(super) struct Heights {
    field: LayerScope,
    current: Option<u64>,
    track: bool,
    batch: Option<HeightBatch>,
    default: Option<(String, u64)>,
}

impl Heights {
    pub(super) fn single(field: &LayerScope, height: u64, track: bool) -> Self {
        Self {
            field: field.clone(),
            current: Some(height),
            track,
            batch: None,
            default: None,
        }
    }

    pub(super) fn selected(
        menu: &Menu,
        field: &LayerScope,
        sections: &[Section<'_>],
    ) -> Result<Self, &'static str> {
        let keys = menu.scope.headers.as_ref().ok_or("No selection")?;
        if keys.is_empty() {
            return Err("No selection");
        }
        let mut selected = Vec::new();
        let mut track = true;
        for section in sections {
            for row in section.layers.iter().filter(|row| keys.contains(&row.key)) {
                if row.default_height.is_none() {
                    return Err("Pattern layers are fixed");
                }
                track &= section.kind == SectionKind::Tracks;
                selected.push(row);
            }
        }
        if selected.len() != keys.len() {
            return Err("Selection changed");
        }
        Ok(Self::batch(menu, field, selected.into_iter(), track))
    }

    pub(super) fn group(
        menu: &Menu,
        field: &LayerScope,
        section: &Section<'_>,
        owner: String,
        default: u64,
    ) -> Self {
        let mut rows = Self::batch(
            menu,
            field,
            section.layers.iter(),
            section.kind == SectionKind::Tracks,
        );
        rows.default = Some((owner, default));
        rows
    }

    fn batch<'a>(
        menu: &Menu,
        field: &LayerScope,
        rows: impl Iterator<Item = &'a TimelineLayer>,
        track: bool,
    ) -> Self {
        let mut current = None;
        let mut targets = Vec::new();
        for row in rows {
            if targets.is_empty() {
                current = Some(row.height);
            } else if current != Some(row.height) {
                current = None;
            }
            targets.push(row.key.to_opaque_id());
        }
        Self {
            field: field.clone(),
            current,
            track,
            default: None,
            batch: Some(HeightBatch {
                rows: targets.into(),
                current,
                selection: menu.scope.headers.clone().unwrap_or_default(),
                host: menu.scope.host,
            }),
        }
    }

    pub(super) fn caption(&self) -> String {
        match self.batch.as_ref().map(|b| b.rows.len()) {
            Some(count) if count > 1 => format!("Selected Layers ({count})"),
            _ => "Selected Layers".into(),
        }
    }

    pub(super) fn submenu(
        &self,
        guard: &Menu,
        menu: PopupMenu,
        label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let targets = self.clone();
        let guard = guard.clone();
        menu.submenu(label, window, cx, move |menu, w, cx| {
            targets.items(&guard, menu, w, cx)
        })
    }

    fn command(&self, guard: &Menu, item: PopupMenuItem, height: Option<i64>) -> PopupMenuItem {
        let batch = self.batch.clone();
        let field = self.field.clone();
        guard.item(item, move |s, _, cx| {
            if let Some(batch) = &batch {
                if let Some(history) = s.project.read(cx).history()
                    && let Some(anchor) = batch.rows.first()
                {
                    let patch = history
                        .document()
                        .layer_patch(anchor.clone(), batch.edit(height));
                    cx.emit(ProjectOperation::Layer(patch));
                }
            } else {
                let edit = height.map_or(LayerEdit::ResetHeight, |height| LayerEdit::SetHeight {
                    height,
                });
                s.commit_layer(&field, edit, cx);
            }
        })
    }

    pub(super) fn items(
        &self,
        guard: &Menu,
        mut menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        menu = crate::menus::bounded_popup(menu, window);
        let count = if self.track { 10 } else { 9 };
        let mut preset = false;
        for step in 1..=count {
            let height = step * MIN_HEIGHT;
            let checked = self.current == Some(height as u64);
            preset |= checked;
            menu = menu.item(self.command(
                guard,
                crate::style::popup::item(format!("{height}px")).checked(checked),
                Some(height),
            ));
        }
        if !preset {
            let status = self.current.map_or_else(
                || "Mixed Heights".to_owned(),
                |height| format!("Custom ({height}px)"),
            );
            menu = menu.item(
                crate::style::popup::item(status)
                    .checked(self.current.is_some())
                    .disabled(true),
            );
        }
        let target = self.clone();
        menu = menu
            .separator()
            .item(guard.item(command("Set Custom Height…"), move |s, w, cx| {
                s.open_layer_field(
                    &target.field,
                    DraftKind::Height,
                    target.batch.clone(),
                    w,
                    cx,
                );
            }))
            .separator()
            .item(self.command(guard, command("Reset Height to Default"), None));
        if let Some((owner, default)) = self.default.clone() {
            let g = guard.clone();
            menu = menu
                .separator()
                .submenu(
                    "Change Default for New Layers",
                    window,
                    cx,
                    move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        (0..count).fold(menu, |menu, index| {
                            let height = (index + 1) * MIN_HEIGHT;
                            let owner = owner.clone();
                            menu.item(
                                g.item(
                                    crate::style::popup::item(format!("{height}px"))
                                        .checked(height as u64 == default),
                                    move |s, _, cx| {
                                        if let Some(history) = s.project.read(cx).history() {
                                            let patch = history.document().layer_patch(
                                                owner.clone(),
                                                LayerEdit::SetDefaultHeight { index },
                                            );
                                            cx.emit(ProjectOperation::Layer(patch));
                                        }
                                    },
                                ),
                            )
                        })
                    },
                )
                .item(self.command(guard, command("Apply Default to Group"), None));
        }
        menu
    }
}
