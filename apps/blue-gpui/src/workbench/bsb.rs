//! Shared measured controls for Orchestra, Machine, effect and Library Item editors.
//! Project bindings use a document-local key and captured revision. Detached
//! resources are scoped to a single editor mount.
mod designer;
mod detached;
mod field;
mod gesture;
mod layout;
mod line;
mod machine;
mod menu;
mod numeric;
mod paint;
mod presets;

use super::{
    PanelKey, Workbench,
    effects::definition::Draft,
    sound_object_editor::{SoundObjectEditor, machine::Scope as MachineScope},
};
use crate::project::{
    BuilderAuthored, DraftReplaced, InstrumentTab, MachineBinding, ProjectEditor,
};
use crate::style::{palette, scale, unit};
use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, EditError, EffectEdit, MachineEdit, MixerEdit,
    ProjectDocument, ProjectOperation, SoundObjectPatch,
};
pub(super) use detached::{DetachedKnobs, KnobAction, KnobRequest};
use gesture::{Drag, Frame};
use gpui_kit::{component::scroll::ScrollableElement, *};
use layout::Layout;
use std::{cell::Cell, collections::HashMap, rc::Rc};

const INTERFACE_FILL: u32 = 0x26334c;

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    target: String,
    revision: u32,
    machine: Option<MachineFence>,
}

#[derive(Clone, PartialEq, Eq)]
struct MachineFence {
    document: String,
    epoch: u64,
}

pub(super) struct MachineMount {
    pub binding: Rc<MachineBinding>,
    pub epoch: u64,
    pub active: bool,
}

#[derive(Clone)]
enum Source {
    Instrument,
    Machine {
        editor: WeakEntity<SoundObjectEditor>,
        mount: Option<Rc<MachineMount>>,
    },
    Effect {
        target: String,
        host: AnyWindowHandle,
    },
    Definition {
        target: String,
        host: AnyWindowHandle,
        draft: WeakEntity<Draft>,
    },
}

impl Source {
    fn binding(
        &self,
        project: &ProjectEditor,
        document: &ProjectDocument,
        track: Option<&str>,
    ) -> Option<Binding> {
        let target = match self {
            Self::Instrument => {
                let target = track.or(project.selected_instrument())?;
                if project.tab_of(target) != InstrumentTab::Interface {
                    return None;
                }
                target
            }
            Self::Machine { mount, .. } => {
                let mount = mount.as_ref()?;
                let binding = &mount.binding;
                let live = project.inspected_machine()?;
                if !Rc::ptr_eq(binding, &live) || binding.revision != document.revision() {
                    return None;
                }
                return Some(Binding {
                    target: binding.target.clone(),
                    revision: binding.revision,
                    machine: Some(MachineFence {
                        document: binding.document.clone(),
                        epoch: mount.epoch,
                    }),
                });
            }
            Self::Effect { target, .. } | Self::Definition { target, .. } => target.as_str(),
        };
        Some(Binding {
            target: target.into(),
            revision: document.revision(),
            machine: None,
        })
    }

    fn is_effect(&self) -> bool {
        matches!(self, Self::Effect { .. } | Self::Definition { .. })
    }

    fn fixed_target(&self) -> bool {
        !matches!(self, Self::Instrument)
    }

    fn is_machine(&self) -> bool {
        matches!(self, Self::Machine { .. })
    }

    fn dock_panel(&self) -> PanelKey {
        if self.is_machine() {
            PanelKey::ScoreEditor
        } else {
            PanelKey::Orchestra
        }
    }

    fn is_definition(&self) -> bool {
        matches!(self, Self::Definition { .. })
    }

    fn settle(&self, owner: &Entity<Workbench>, window: &mut Window, cx: &mut App) -> bool {
        match self {
            Self::Instrument => owner.update(cx, |w, cx| {
                w.owns_project_window(window, cx) && w.settle_arrangement(window, cx)
            }),
            Self::Machine { .. } => !owner.read(cx).timeline_renaming(cx),
            Self::Effect { target, .. } => {
                owner.update(cx, |w, cx| w.settle_effect(target, window, cx))
            }
            Self::Definition { draft, .. } => draft
                .update(cx, |draft, cx| draft.settle(window, cx))
                .unwrap_or(false),
        }
    }
}

pub(super) struct BsbSurface {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    source: Source,
    /// The Track instrument shown, in place of the Orchestra's selection.
    track: Option<String>,
    binding: Option<Binding>,
    interface: Option<Rc<BsbInterface>>,
    machine_curves: Rc<machine::MachineCurves>,
    machine_painted_phase: Option<f64>,
    layout: Option<Rc<Layout>>,
    error: Option<String>,
    frame: Rc<Cell<Option<Frame>>>,
    focus: FocusHandle,
    stops: Vec<ControlFocus>,
    drag: Option<Drag>,
    designer: designer::Designer,
    // Only authoring in this project window opts a builder into a remembered mode.
    authored_instrument_modes: HashMap<String, bool>,
    lines: Rc<Vec<usize>>,
    field: Option<field::Field>,
    file_pick: Option<Rc<field::FilePick>>,
    preset_manager: Option<WeakEntity<presets::manager::Manager>>,
    preset_file: Option<Rc<presets::files::Request>>,
}

struct ControlFocus {
    index: usize,
    part: usize,
    rect: layout::Rect,
    handle: FocusHandle,
}

impl EventEmitter<ProjectOperation> for BsbSurface {}

pub(super) struct MachineOperation {
    pub scope: MachineScope,
    pub patch: SoundObjectPatch,
    cut: Option<CutContent>,
}
impl EventEmitter<MachineOperation> for BsbSurface {}

impl MachineOperation {
    pub(super) fn publish_cut(&self, cx: &mut App) {
        if let Some(cut) = &self.cut {
            cut.publish(cx);
        }
    }
}

/// Workbench publishes a cut clipboard only after history accepts removal.
pub(super) struct CutSelection(pub ProjectOperation, CutContent);
impl EventEmitter<CutSelection> for BsbSurface {}
enum CutContent {
    Widgets(String),
    Presets(String),
}
struct Clipboard(String);
impl Global for Clipboard {}
struct PresetClipboard(String);
impl Global for PresetClipboard {}
impl CutSelection {
    pub(super) fn publish(&self, cx: &mut App) {
        self.1.publish(cx);
    }
}

impl CutContent {
    fn publish(&self, cx: &mut App) {
        match self {
            Self::Widgets(xml) => cx.set_global(Clipboard(xml.clone())),
            Self::Presets(xml) => cx.set_global(PresetClipboard(xml.clone())),
        }
    }
}

impl BsbSurface {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        track: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut surface = Self::with_source(project, owner, Source::Instrument, cx);
        surface.track = track;
        if let Some(track) = surface.track.clone()
            && let Some(mode) = surface.track_builder_mode(&track, cx)
        {
            surface.authored_instrument_modes.insert(track, mode);
        }
        surface.refresh(cx);
        surface
    }

    #[cfg(test)]
    pub(super) fn designing(&self) -> bool {
        self.designer.active
    }

    fn track_builder_mode(&self, track: &str, cx: &App) -> Option<bool> {
        let project = self.project.read(cx);
        let revision = project.document()?.track_instrument_revision(track);
        project
            .track_builder_modes
            .get(&(track.to_owned(), revision))
            .copied()
    }

    pub(super) fn machine(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        editor: WeakEntity<SoundObjectEditor>,
        player: &Entity<crate::engine::Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(player, |surface, _, cx| {
            let phase = surface
                .machine_display_preview(cx)
                .map(|preview| preview.phase);
            if phase != surface.machine_painted_phase {
                surface.machine_painted_phase = phase;
                cx.notify();
            }
        })
        .detach();
        Self::with_source(
            project,
            owner,
            Source::Machine {
                editor,
                mount: None,
            },
            cx,
        )
    }

    pub(super) fn set_machine_mount(&mut self, next: Option<MachineMount>, cx: &mut Context<Self>) {
        let Source::Machine { mount, .. } = &mut self.source else {
            return;
        };
        *mount = next.map(Rc::new);
        self.refresh(cx);
    }

    pub(in crate::workbench) fn reset_sheet_width(&mut self, cx: &mut Context<Self>) {
        self.designer.reset_sheet_width();
        cx.notify();
    }

    pub(super) fn effect(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        target: String,
        host: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_source(project, owner, Source::Effect { target, host }, cx)
    }

    pub(super) fn measure_effect(interface: &BsbInterface, cx: &App) -> Size<Pixels> {
        let layout = Layout::effect(interface, cx);
        size(px(layout.width), px(layout.height))
    }

    pub(super) fn effect_size(&self) -> Size<Pixels> {
        self.layout.as_ref().map_or_else(
            || size(px(10.), px(8.)),
            |l| size(px(l.width), px(l.height)),
        )
    }

    pub(super) fn definition(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        target: String,
        host: AnyWindowHandle,
        draft: Entity<Draft>,
        edit_mode: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        // Draft can own the view and its subscriptions.
        cx.observe(&draft, |this, _, cx| this.refresh(cx)).detach();
        let mut surface = Self::with_source(
            project,
            owner,
            Source::Definition {
                target,
                host,
                draft: draft.downgrade(),
            },
            cx,
        );
        if edit_mode && let Some(interface) = &surface.interface {
            surface.designer.active = true;
            surface.designer.refresh(interface, cx);
        }
        surface
    }

    fn with_source(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        source: Source,
        cx: &mut Context<Self>,
    ) -> Self {
        if !source.is_definition() && !source.is_machine() {
            cx.subscribe(&project, |this, _, _: &DraftReplaced, cx| {
                this.refresh(cx);
            })
            .detach();
        }
        if matches!(source, Source::Instrument) {
            cx.subscribe(&project, |this, _, authored: &BuilderAuthored, _| {
                this.authored_instrument_modes
                    .insert(authored.0.clone(), true);
            })
            .detach();
        }
        let mut surface = Self {
            project,
            owner,
            source,
            track: None,
            binding: None,
            interface: None,
            machine_curves: Rc::default(),
            machine_painted_phase: None,
            layout: None,
            error: None,
            frame: Rc::default(),
            focus: cx.focus_handle(),
            stops: Vec::new(),
            drag: None,
            designer: designer::Designer::new(cx),
            authored_instrument_modes: HashMap::new(),
            lines: Rc::default(),
            field: None,
            file_pick: None,
            preset_manager: None,
            preset_file: None,
        };
        surface.refresh(cx);
        surface
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let binding = self.live_binding(cx);
        if self.binding == binding {
            return;
        }
        fn source_key(binding: &Binding) -> (Option<&str>, &str) {
            (
                binding
                    .machine
                    .as_ref()
                    .map(|machine| machine.document.as_str()),
                binding.target.as_str(),
            )
        }
        let target = binding.as_ref().map(|b| &b.target);
        if self.binding.as_ref().map(source_key) != binding.as_ref().map(source_key) {
            self.designer.reset();
            self.designer.active = target
                .and_then(|key| self.authored_instrument_modes.get(key))
                .copied()
                .unwrap_or(false);
            self.stops.clear();
            self.lines = Rc::default();
        }
        if let Source::Machine { mount, .. } = &self.source {
            self.machine_curves = Rc::new(
                mount
                    .as_ref()
                    .map_or_else(machine::MachineCurves::default, |mount| {
                        machine::MachineCurves::new(&mount.binding.sound.parameters)
                    }),
            );
            self.machine_painted_phase = None;
            let authored_mode = mount
                .as_ref()
                .is_some_and(|mount| mount.binding.sound.interface_edit_enabled);
            if self.designer.active != authored_mode {
                self.designer.reset();
                self.designer.active = authored_mode;
            }
        }
        if self.source.fixed_target() && self.pending_field(cx) {
            // Keep the user's text and report the conflict at settlement.
            self.file_pick = None;
        } else {
            self.cancel_field(cx);
        }
        self.binding = binding;
        self.drag = None;
        self.designer.discard();
        self.frame.set(None);
        self.error = None;
        self.interface = None;
        let previous = self.layout.take();
        if let Some(binding) = &self.binding
            && let Some(document) = self.document(cx)
        {
            let interface = match &self.source {
                Source::Instrument => document.bsb_interface(&binding.target),
                Source::Machine { mount, .. } => mount
                    .as_ref()
                    .map(|mount| machine::performance_interface(&mount.binding.sound.interface))
                    .ok_or(EditError::MissingSoundObjectTarget),
                Source::Effect { .. } | Source::Definition { .. } => document
                    .effect_snapshot(&binding.target)
                    .map(|effect| effect.interface),
            };
            match interface {
                Ok(interface) => {
                    let layout = if matches!(self.source, Source::Effect { .. }) {
                        Layout::effect(&interface, cx)
                    } else {
                        Layout::new(&interface, cx)
                    };
                    // Indices are stable only for value edits. Do not transfer
                    // line selection or focus to a new occupant of an old slot.
                    if let Some(old) = &previous
                        && !old
                            .items
                            .iter()
                            .map(|i| &i.widget.id)
                            .eq(layout.items.iter().map(|i| &i.widget.id))
                    {
                        self.stops.clear();
                        self.lines = Rc::default();
                    }
                    let mut old = std::mem::take(&mut self.stops).into_iter();
                    Rc::make_mut(&mut self.lines).resize(layout.items.len(), 0);
                    for (index, item) in layout.items.iter().enumerate() {
                        let regions = match &item.widget.kind {
                            blue_data::project::BsbKind::CheckBox { binding, .. }
                                if binding.lock.is_none() =>
                            {
                                vec![(0, item.outer)]
                            }
                            _ => numeric::regions(item),
                        };
                        for (part, rect) in regions {
                            let handle = old
                                .next()
                                .filter(|s| s.index == index && s.part == part)
                                .map_or_else(|| cx.focus_handle().tab_stop(true), |s| s.handle);
                            self.stops.push(ControlFocus {
                                index,
                                part,
                                rect,
                                handle,
                            });
                        }
                    }
                    self.designer.refresh(&interface, cx);
                    self.layout = Some(Rc::new(layout));
                    self.interface = Some(Rc::new(interface));
                }
                Err(err) => self.error = Some(err.to_string()),
            }
        }
        cx.notify();
    }

    fn current(&self, binding: &Binding, window: &Window, cx: &App) -> bool {
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        let owns_host = match &self.source {
            Source::Instrument => owner.owns_instrument_host(self.track.as_deref(), window, cx),
            Source::Machine { .. } => self.machine_scope(binding, window, cx).is_some(),
            Source::Effect { target, host } => {
                *host == window.window_handle() && owner.owns_effect(target, window, cx)
            }
            Source::Definition { draft, host, .. } => {
                *host == window.window_handle()
                    && draft
                        .upgrade()
                        .is_some_and(|draft| draft.read(cx).current(window, cx))
            }
        };
        owns_host && self.matches_binding(binding, cx)
    }

    fn machine_scope(&self, binding: &Binding, window: &Window, cx: &App) -> Option<MachineScope> {
        let Source::Machine { editor, mount } = &self.source else {
            return None;
        };
        let mount = mount.as_ref().filter(|mount| mount.active)?;
        if !self.matches_binding(binding, cx) {
            return None;
        }
        let editor = editor.upgrade()?;
        editor
            .read(cx)
            .machine_bsb_scope(&mount.binding, mount.epoch, window, cx)
    }

    fn copy_widgets(
        &self,
        binding: &Binding,
        widgets: &[String],
        cx: &App,
    ) -> Result<String, EditError> {
        let document = self.document(cx).ok_or(EditError::NoProject)?;
        match self.source {
            Source::Instrument => document.copy_bsb_widgets(&binding.target, widgets),
            Source::Machine { .. } => document.copy_machine_widgets(&binding.target, widgets),
            Source::Effect { .. } | Source::Definition { .. } => {
                document.copy_effect_widgets(&binding.target, widgets)
            }
        }
    }

    fn export_preset_at(
        &self,
        binding: &Binding,
        path: &[usize],
        cx: &App,
    ) -> Result<String, EditError> {
        let document = self.document(cx).ok_or(EditError::NoProject)?;
        if self.source.is_machine() {
            document.export_machine_preset(&binding.target, path)
        } else {
            document.export_bsb_preset(&binding.target, path)
        }
    }

    fn emit_edit(
        &self,
        binding: &Binding,
        op: ProjectOperation,
        cut: Option<CutContent>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.source.is_machine() {
            if let (Some(scope), ProjectOperation::SoundObject(patch)) =
                (self.machine_scope(binding, window, cx), op)
            {
                cx.emit(MachineOperation { scope, patch, cut });
            }
        } else if let Some(cut) = cut {
            cx.emit(CutSelection(op, cut));
        } else {
            cx.emit(op);
        }
    }

    fn machine_readonly(&self, cx: &App) -> bool {
        if let Source::Machine { mount, .. } = &self.source {
            !mount.as_ref().is_some_and(|mount| mount.active)
                || !self.project.read(cx).can_set_range(cx)
        } else {
            false
        }
    }

    fn matches_binding(&self, binding: &Binding, cx: &App) -> bool {
        self.binding.as_ref() == Some(binding) && self.live_binding(cx).as_ref() == Some(binding)
    }

    fn live_binding(&self, cx: &App) -> Option<Binding> {
        self.source.binding(
            self.project.read(cx),
            self.document(cx)?,
            self.track.as_deref(),
        )
    }

    fn document<'a>(&self, cx: &'a App) -> Option<&'a ProjectDocument> {
        match &self.source {
            Source::Definition { draft, .. } => Some(draft.upgrade()?.read(cx).document()),
            _ => Some(self.project.read(cx).history()?.document()),
        }
    }

    fn submit(
        &mut self,
        binding: &Binding,
        edit: BsbEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(op) = self.operation(binding, edit, window, cx) {
            self.emit_edit(binding, op, None, window, cx);
        }
    }

    fn operation(
        &self,
        binding: &Binding,
        edit: BsbEdit,
        window: &Window,
        cx: &App,
    ) -> Option<ProjectOperation> {
        let phase = machine::supports_phase(&edit)
            .then(|| self.machine_phase(binding, cx))
            .flatten();
        self.operation_at_phase(binding, edit, phase, window, cx)
    }

    fn operation_at_phase(
        &self,
        binding: &Binding,
        edit: BsbEdit,
        phase: Option<f64>,
        window: &Window,
        cx: &App,
    ) -> Option<ProjectOperation> {
        if !self.current(binding, window, cx) {
            return None;
        }
        Some(self.bound_operation_with_phase(self.document(cx)?, binding, edit, phase))
    }

    // The field settlement caller already holds the Workbench update borrow.
    // The caller checks the originating window and binding before building the patch.
    fn bound_operation(
        &self,
        document: &ProjectDocument,
        binding: &Binding,
        edit: BsbEdit,
    ) -> ProjectOperation {
        self.bound_operation_with_phase(document, binding, edit, None)
    }

    fn bound_operation_with_phase(
        &self,
        document: &ProjectDocument,
        binding: &Binding,
        edit: BsbEdit,
        phase: Option<f64>,
    ) -> ProjectOperation {
        let target = binding.target.clone();
        match self.source {
            Source::Machine { .. } => {
                let phase = machine::supports_phase(&edit).then_some(phase).flatten();
                let machine = binding.machine.as_ref().expect("Machine interface binding");
                ProjectOperation::SoundObject(SoundObjectPatch {
                    document: machine.document.clone(),
                    revision: binding.revision,
                    target,
                    op: blue_data::project::SoundObjectEdit::Machine {
                        edit: MachineEdit::Bsb {
                            edit: Box::new(edit),
                            phase,
                        },
                    },
                })
            }
            Source::Instrument => ProjectOperation::Arrangement(
                document.arrangement_patch(ArrangementEdit::Bsb { target, edit }),
            ),
            Source::Effect { .. } | Source::Definition { .. } => {
                ProjectOperation::Mixer(document.mixer_patch(MixerEdit::EditEffect {
                    target,
                    edits: vec![EffectEdit::Widget { edit }],
                }))
            }
        }
    }
}

impl Render for BsbSurface {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(INTERFACE_FILL));
        let Some(layout) = self.layout.clone() else {
            return panel
                .text_color(rgb(palette::MUTED))
                .p(unit(12.))
                .child(self.error.clone().unwrap_or_default());
        };
        let panel = match self.source {
            Source::Instrument | Source::Machine { .. } => panel.child(self.preset_bar(cx)),
            Source::Effect { .. } => panel,
            Source::Definition { .. } => panel.child(self.definition_bar(cx)),
        };
        if self.designer.active {
            return panel.child(self.design_canvas(cx));
        }
        let frame = self.frame.clone();
        let view = cx.weak_entity();
        let lines = self.lines.clone();
        let menus = self.choice_buttons(layout.clone(), cx);
        let readonly = self.machine_readonly(cx);
        let preview = self.drag.as_ref().map(|d| (d.index, d.preview.clone()));
        let automation = self.machine_display_preview(cx);
        self.machine_painted_phase = automation.as_ref().map(|preview| preview.phase);
        let stops = self
            .stops
            .iter()
            .enumerate()
            .filter(|_| !readonly)
            .map(|(slot, stop)| {
                let item = &layout.items[stop.index];
                let xy = matches!(
                    item.widget.kind,
                    blue_data::project::BsbKind::XyController { .. }
                );
                let r = if xy {
                    if let Some((_, preview)) =
                        preview.as_ref().filter(|(index, _)| *index == stop.index)
                    {
                        paint::xy_focus_rect(preview, stop.part)
                    } else if let Some(automation) = &automation {
                        paint::xy_focus_rect(&automation.item(item), stop.part)
                    } else {
                        paint::xy_focus_rect(item, stop.part)
                    }
                } else {
                    stop.rect
                };
                div()
                    .id(("bsb-stop", slot))
                    .debug_selector(move || format!("bsb-stop-{slot}"))
                    .absolute()
                    .left(unit(r.x))
                    .top(unit(r.y))
                    .w(unit(r.w))
                    .h(unit(r.h))
                    .track_focus(&stop.handle)
                    .tab_index(0)
                    .aria_label(numeric::focus_label(item, stop.part))
                    .cursor_pointer()
                    .focus_visible(move |s| {
                        if xy {
                            s.bg(rgb(palette::FOCUS))
                        } else {
                            s.border_1().border_color(rgb(palette::FOCUS))
                        }
                    })
            })
            .collect::<Vec<_>>();
        let content = div()
            .id("bsb-performance")
            .debug_selector(|| "bsb-performance".into())
            .relative()
            .flex_none()
            .w(unit(layout.width))
            .h(unit(layout.height))
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, self.press_handler(cx))
            .on_mouse_down(MouseButton::Right, self.press_handler(cx))
            .on_key_down(cx.listener(Self::key))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, cx| {
                        let space = Frame::new(bounds, window, cx);
                        if frame.replace(Some(space)) != Some(space) && preview.is_some() {
                            let pending = view.clone();
                            cx.defer(move |cx| {
                                let _ = pending.update(cx, |this, cx| {
                                    if this
                                        .drag
                                        .as_ref()
                                        .is_some_and(|d| Some(d.frame) != this.frame.get())
                                    {
                                        this.cancel(cx);
                                    }
                                });
                            });
                        }
                        paint::paint(
                            &layout,
                            bounds.origin,
                            scale(window.rem_size()),
                            paint::Overlay {
                                drag: preview
                                    .as_ref()
                                    .map(|(index, item)| (*index, item.as_ref())),
                                lines: Some(&lines),
                                automation: automation.as_ref(),
                            },
                            window,
                            cx,
                        );
                        Self::capture(view, window);
                    },
                )
                .size_full(),
            )
            .children(stops)
            .children(menus)
            .children(self.render_field(cx));
        panel.child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(content)
                .overflow_scrollbar(),
        )
    }
}
