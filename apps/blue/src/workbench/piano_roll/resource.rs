//! The resource grid has no project inspector, placement or audition.
//! A stale grid cannot consume a command on behalf of a newer mount.
use super::*;
use crate::workbench::library_item::Item;
use blue_data::project::Transport;
use gpui_kit::component::dock::PanelId;

#[derive(Clone, Debug)]
pub(in crate::workbench) struct ResourceView {
    target: String,
    selected: Vec<blue_data::project::PianoNoteKey>,
    field_name: Option<String>,
    scroll: Scroll,
    center: bool,
}

pub(in crate::workbench) enum ResourceChange {
    Edit(PianoRollEdit),
    Replay { redo: bool },
}

pub(super) struct ResourceMount {
    item: WeakEntity<Item>,
    editor: EntityId,
    standalone: Option<Box<Transport>>,
}

impl PianoRollEditor {
    pub(in crate::workbench) fn ruler_transport<'a>(
        &'a self,
        cx: &'a App,
    ) -> Option<&'a Transport> {
        self.resource
            .as_ref()
            .and_then(|mount| mount.standalone.as_deref())
            .or_else(|| self.project.read(cx).transport())
    }

    pub(in crate::workbench) fn resource_view(&self) -> Option<ResourceView> {
        let binding = self.binding.as_ref()?;
        Some(ResourceView {
            target: binding.roll.id.clone(),
            selected: self
                .selected
                .order
                .iter()
                .map(|&index| binding.keys[index].clone())
                .collect(),
            field_name: self.field_lane.selected_name(&binding.roll),
            scroll: self.scroll.offset.get(),
            center: self.center_on_measurement.get(),
        })
    }

    pub(in crate::workbench) fn for_item(
        (source, panel): (&Entity<Self>, PanelId),
        item: WeakEntity<Item>,
        binding: Rc<PianoRollBinding>,
        previous: Option<ResourceView>,
        standalone: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let source = source.read(cx);
        let mut editor = Self::initialize(
            source.project.clone(),
            source.player.clone(),
            source.dock.for_panel(panel),
            window,
            cx,
        );
        editor.resource = Some(ResourceMount {
            item,
            editor: cx.entity_id(),
            standalone: standalone.then(|| Box::new(Transport::standalone())),
        });
        editor.refresh(Some(binding.clone()), window, cx);
        if let Some(old) = previous
            && old.target == binding.roll.id
            && let Some(domain) = editor.domain
        {
            let indices: HashMap<_, _> = binding
                .keys
                .iter()
                .enumerate()
                .map(|(i, key)| (key, i))
                .collect();
            let selected = old
                .selected
                .iter()
                .filter_map(|key| indices.get(key).copied())
                .collect();
            editor.selected = NoteSelection::new(selected, &binding, domain);
            if let Some(name) = old.field_name {
                editor.field_lane.restore_name(&binding.roll, &name);
            }
            editor.scroll.offset.set(old.scroll);
            editor.center_on_measurement.set(old.center);
        }
        editor
    }

    pub(super) fn item(
        &self,
        binding: &PianoRollBinding,
        needs_edit: bool,
        cx: &App,
    ) -> Option<Entity<Item>> {
        let mount = self.resource.as_ref()?;
        let item = mount.item.upgrade()?;
        item.read(cx)
            .current_roll(mount.editor, binding, self.host, needs_edit, cx)?;
        Some(item)
    }

    pub(super) fn submit(
        &mut self,
        request: NoteEditRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.resource.is_none() {
            cx.emit(request);
        } else {
            // Resolve clipboard, selection, focus and geometry while this
            // frame is current. Local edits do not enter ProjectHistory.
            let _ = self.take_request(&request, true, window, cx);
        }
    }

    pub(super) fn change_resource(
        &mut self,
        binding: &Rc<PianoRollBinding>,
        edit: ResourceChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(item) = self.item(binding, true, cx) else {
            return false;
        };
        let Some(next) = item.update(cx, |item, cx| item.submit_roll(binding, edit, cx)) else {
            return false;
        };
        self.refresh(Some(next), window, cx);
        true
    }

    pub(super) fn replay_resource(
        &mut self,
        redo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cancel(cx) {
            cx.stop_propagation();
            return;
        }
        if let Some(binding) = self.binding.clone()
            && self.valid_target(&binding, true, window, cx)
            && self.measured_geometry(window, cx).is_some()
        {
            if let Some(owner) = self.item(&binding, true, cx)
                && !owner.read(cx).holds_roll_history(cx)
            {
                cx.propagate();
                return;
            }
            self.change_resource(&binding, ResourceChange::Replay { redo }, window, cx);
        }
    }
}
