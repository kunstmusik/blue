//! Shared measured controls for Orchestra and project effect editors.
//! Each binding uses a document-local key and a captured revision.
mod designer;
mod field;
mod gesture;
mod layout;
mod line;
mod menu;
mod numeric;
mod paint;
mod presets;

use super::{PanelKey, Workbench, effects::definition::Draft};
use crate::project::{BuilderAuthored, DraftReplaced, InstrumentTab, ProjectEditor};
use crate::style::{palette, scale, unit};
use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, EffectEdit, MixerEdit, ProjectDocument,
    ProjectOperation,
};
use gesture::{Drag, Frame};
use gpui_kit::{component::scroll::ScrollableElement, *};
use layout::Layout;
use std::{cell::Cell, collections::HashMap, rc::Rc};

const INTERFACE_FILL: u32 = 0x26334c;

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    target: String,
    revision: u32,
}

#[derive(Clone)]
enum Source {
    Instrument,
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
    fn binding(&self, project: &ProjectEditor, document: &ProjectDocument) -> Option<Binding> {
        let target = match self {
            Self::Instrument if project.instrument_tab() == InstrumentTab::Interface => {
                project.selected_instrument()?
            }
            Self::Instrument => return None,
            Self::Effect { target, .. } | Self::Definition { target, .. } => target.as_str(),
        };
        Some(Binding {
            target: target.into(),
            revision: document.revision(),
        })
    }

    fn is_effect(&self) -> bool {
        !matches!(self, Self::Instrument)
    }

    fn is_definition(&self) -> bool {
        matches!(self, Self::Definition { .. })
    }

    fn settle(&self, owner: &Entity<Workbench>, window: &mut Window, cx: &mut App) -> bool {
        match self {
            Self::Instrument => owner.update(cx, |w, cx| {
                w.owns_project_window(window, cx) && w.settle_arrangement(window, cx)
            }),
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
    binding: Option<Binding>,
    interface: Option<Rc<BsbInterface>>,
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
        match &self.1 {
            CutContent::Widgets(xml) => cx.set_global(Clipboard(xml.clone())),
            CutContent::Presets(xml) => cx.set_global(PresetClipboard(xml.clone())),
        }
    }
}

impl BsbSurface {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::with_source(project, owner, Source::Instrument, cx)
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
        if !source.is_definition() {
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
            binding: None,
            interface: None,
            layout: None,
            error: None,
            frame: Rc::default(),
            focus: cx.focus_handle(),
            stops: Vec::new(),
            drag: None,
            designer: designer::Designer::default(),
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
        let target = binding.as_ref().map(|b| &b.target);
        if self.binding.as_ref().map(|b| &b.target) != target {
            self.designer.reset();
            self.designer.active = target
                .and_then(|key| self.authored_instrument_modes.get(key))
                .copied()
                .unwrap_or(false);
            self.stops.clear();
            self.lines = Rc::default();
        }
        if self.source.is_effect() && self.pending_field(cx) {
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
            let interface = match self.source {
                Source::Instrument => document.bsb_interface(&binding.target),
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
            Source::Instrument => {
                let Some(pane) = owner.pane_for(PanelKey::Orchestra, cx) else {
                    return false;
                };
                let id = pane.entity_id().into();
                owner.panel_window(id, cx) == window.window_handle() && owner.active_panel(id, cx)
            }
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

    fn matches_binding(&self, binding: &Binding, cx: &App) -> bool {
        self.binding.as_ref() == Some(binding) && self.live_binding(cx).as_ref() == Some(binding)
    }

    fn live_binding(&self, cx: &App) -> Option<Binding> {
        self.source
            .binding(self.project.read(cx), self.document(cx)?)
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
            cx.emit(op);
        }
    }

    fn operation(
        &self,
        binding: &Binding,
        edit: BsbEdit,
        window: &Window,
        cx: &App,
    ) -> Option<ProjectOperation> {
        if !self.current(binding, window, cx) {
            return None;
        }
        Some(self.bound_operation(self.document(cx)?, binding, edit))
    }

    // The field settlement caller already holds the Workbench update borrow.
    // The caller checks the originating window and binding before building the patch.
    fn bound_operation(
        &self,
        document: &ProjectDocument,
        binding: &Binding,
        edit: BsbEdit,
    ) -> ProjectOperation {
        let target = binding.target.clone();
        match self.source {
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
            Source::Instrument => panel.child(self.preset_bar(cx)),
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
        let controls = layout.clone();
        let preview = self.drag.as_ref().map(|d| (d.index, d.preview.clone()));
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
                            preview,
                            Some(&lines),
                            window,
                            cx,
                        );
                        Self::capture(view, window);
                    },
                )
                .size_full(),
            )
            .children(self.stops.iter().enumerate().map(|(slot, stop)| {
                let r = stop.rect;
                let name = controls.items[stop.index].widget.name.clone();
                div()
                    .id(("bsb-stop", slot))
                    .absolute()
                    .left(unit(r.x))
                    .top(unit(r.y))
                    .w(unit(r.w))
                    .h(unit(r.h))
                    .track_focus(&stop.handle)
                    .tab_index(0)
                    .aria_label(name)
                    .cursor_pointer()
                    .focus_visible(|s| s.border_1().border_color(rgb(palette::FOCUS)))
            }))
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
