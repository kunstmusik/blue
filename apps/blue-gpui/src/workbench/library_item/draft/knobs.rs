//! Park only accepted values and their inverses. A pointer preview and its
//! subscription belong to one visible Interface tab in one window.
use super::{Draft, Item, Resource};
use crate::workbench::bsb::{DetachedKnobs, KnobAction, KnobRequest};
use blue_data::project::{BsbInterface, BsbKind, BsbWidget, ResourceKnobEdit};
use gpui_kit::{component::WindowExt as _, *};
use std::collections::BTreeMap;

pub(in crate::workbench::library_item) struct Knobs {
    interface: BsbInterface,
    generation: u32,
    changes: BTreeMap<String, Pending>,
    undo: Vec<Swap>,
    redo: Vec<Swap>,
}

struct Pending {
    original: f64,
    edit: ResourceKnobEdit,
}

// None restores the original, including its exact stored representation.
struct Swap {
    widget: String,
    original: f64,
    other: Option<Pending>,
}

fn knob_value<'a>(widgets: &'a mut [BsbWidget], id: &str) -> Option<&'a mut f64> {
    widgets
        .iter_mut()
        .find_map(|widget| match &mut widget.kind {
            BsbKind::Group { children, .. } => knob_value(children, id),
            BsbKind::Knob { value, .. } if widget.id == id => Some(value),
            _ => None,
        })
}

impl Knobs {
    pub(super) fn new(interface: BsbInterface) -> Self {
        Self {
            interface,
            generation: 0,
            changes: BTreeMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub(in crate::workbench::library_item) fn interface(&self) -> &BsbInterface {
        &self.interface
    }

    pub(super) fn generation(&self) -> u32 {
        self.generation
    }

    pub(super) fn dirty(&self) -> bool {
        !self.changes.is_empty()
    }

    pub(in crate::workbench::library_item) fn edits(&self) -> Vec<ResourceKnobEdit> {
        self.changes
            .values()
            .map(|pending| pending.edit.clone())
            .collect()
    }

    fn apply(&mut self, resource: &Resource, action: &KnobAction) -> Result<bool, String> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or("Save this instrument before editing more knobs.")?;
        let next = match action {
            KnobAction::Set { widget, value } => {
                let edit = resource.bsb_knob_edit(widget, *value)?;
                let current = *knob_value(&mut self.interface.widgets, widget)
                    .ok_or("The knob is no longer available.")?;
                if current == edit.value() {
                    return Ok(false);
                }
                let original = self
                    .changes
                    .get(widget)
                    .map_or(current, |pending| pending.original);
                self.redo.clear();
                Some(Swap {
                    widget: widget.clone(),
                    original,
                    other: (edit.value() != original).then_some(Pending { original, edit }),
                })
            }
            KnobAction::Undo => self.undo.pop(),
            KnobAction::Redo => self.redo.pop(),
        };
        let Some(mut swap) = next else {
            return Ok(false);
        };
        // The widget tree is fixed for this draft. No operation can remove
        // a target or change its binding until the whole draft retires.
        let value = knob_value(&mut self.interface.widgets, &swap.widget)
            .expect("validated knob in a fixed instrument interface");
        swap.other = if let Some(pending) = swap.other {
            *value = pending.edit.value();
            self.changes.insert(swap.widget.clone(), pending)
        } else {
            *value = swap.original;
            self.changes.remove(&swap.widget)
        };
        if matches!(action, KnobAction::Undo) {
            self.redo.push(swap);
        } else {
            self.undo.push(swap);
        }
        self.generation = generation;
        Ok(true)
    }
}

pub(super) struct Mount {
    editor: Entity<DetachedKnobs>,
    _subscription: Subscription,
}

impl Draft {
    pub(super) fn retire_knobs(&mut self, cx: &mut Context<Item>) {
        if let Some(mount) = self.knob_mount.take() {
            mount.editor.update(cx, |surface, cx| surface.cancel(cx));
        }
    }
}

impl Item {
    pub(in crate::workbench::library_item) fn knob_editor(&self) -> Option<Entity<DetachedKnobs>> {
        Some(self.draft.as_ref()?.knob_mount.as_ref()?.editor.clone())
    }

    pub(in crate::workbench::library_item) fn knob_focus(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<FocusHandle> {
        if self.draft.as_ref()?.host != window.window_handle() {
            return None;
        }
        self.knob_editor()?.read(cx).preferred_focus(window)
    }

    pub(in crate::workbench::library_item) fn sync_knobs(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.remembered_focus(window, cx);
        let Some(draft) = &mut self.draft else { return };
        draft.retire_knobs(cx);
        let Some(knobs) = &draft.knobs else { return };
        // Organization can finish in a different frame. Mount now even while
        // busy. Rendering and event acceptance stay locked until completion.
        if draft.index != 0 || draft.host != window.window_handle() {
            return;
        }
        let request = self.request;
        let editor = cx.new(|cx| DetachedKnobs::new(knobs.interface(), knobs.generation(), cx));
        let subscription = cx.subscribe_in(
            &editor,
            window,
            move |item, source, event: &KnobRequest, window, cx| {
                if item.request != request
                    || item.busy
                    || window.has_active_dialog(cx)
                    || item.knob_editor().as_ref() != Some(source)
                    || !item.active_item_editor(cx)
                {
                    return;
                }
                let Some(draft) = &mut item.draft else { return };
                if draft.host != window.window_handle() || draft.index != 0 || draft.composing(cx) {
                    return;
                }
                let Some(knobs) = &mut draft.knobs else {
                    return;
                };
                let Some(model) = item.content.as_ref().and_then(|c| c.model.as_ref()) else {
                    return;
                };
                if event.generation != knobs.generation() {
                    return;
                }
                match knobs.apply(&model.resource, &event.action) {
                    Ok(false) => return,
                    Ok(true) => source.update(cx, |s, cx| {
                        s.refresh(knobs.interface(), knobs.generation(), cx)
                    }),
                    Err(error) => item.notice = Some(error),
                }
                cx.notify();
            },
        );
        draft.knob_mount = Some(Mount {
            editor,
            _subscription: subscription,
        });
        self.restore_focus(focused, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{KnobAction, Knobs};
    use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};

    #[test]
    fn knobs_restore_exact_baseline_and_branch_only_on_accepted_changes() {
        let xml = include_str!("../../../../../../rust/fixtures/bsb-controls.blue");
        let start = xml.find("<instrument type=").unwrap();
        let end = xml.find("</instrument>").unwrap() + "</instrument>".len();
        let resource = read_resource_xml(
            &xml[start..end],
            &ResourceSource {
                kind: ResourceKind::Instrument,
                origin: ResourceOrigin::Library,
                label: "Signal".into(),
                id_prefix: "library".into(),
            },
        )
        .value
        .unwrap();
        let interface = resource.bsb_interface().unwrap().unwrap();
        let mut knobs = Knobs::new(interface.clone());
        let set = |value| KnobAction::Set {
            widget: "gain-control".into(),
            value,
        };
        let apply = |knobs: &mut Knobs, action| knobs.apply(&resource, &action).unwrap();
        assert!(apply(&mut knobs, set(0.5)));
        assert!(apply(&mut knobs, set(0.75)));
        assert!(apply(&mut knobs, KnobAction::Undo));
        assert_eq!(knobs.edits()[0].value(), 0.5);
        assert!(!apply(&mut knobs, set(0.5)));
        assert!(knobs.apply(&resource, &set(f64::NAN)).is_err());
        assert_eq!(knobs.generation(), 3);
        assert!(apply(&mut knobs, KnobAction::Redo));
        assert_eq!(knobs.edits()[0].value(), 0.75);
        assert!(apply(&mut knobs, KnobAction::Undo));
        assert!(apply(&mut knobs, set(0.25)));
        assert!(!knobs.dirty());
        assert_eq!(knobs.interface(), &interface);
        assert!(!apply(&mut knobs, KnobAction::Redo));
        assert!(apply(&mut knobs, KnobAction::Undo));
        assert!(knobs.dirty());
        assert!(apply(&mut knobs, KnobAction::Undo));
        assert_eq!(knobs.interface(), &interface);
        assert!(knobs.edits().is_empty());
        assert_eq!(knobs.generation(), 8);
    }
}
