//! The Property form owns one revision-bound text draft. Workbench preflights
//! and publishes it with other editors' drafts and ProjectHistory.
mod fields;
#[cfg(test)]
mod tests;
mod view;

use self::fields::Text;
use super::{PanelKey, Workbench};
use crate::project::{Grant, ProjectEditor};
use blue_data::project::{
    ProjectOperation, ProjectProperties as Snapshot, ProjectPropertiesEdit, ProjectPropertiesPatch,
    ScriptKind,
};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    *,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Section {
    #[default]
    Information,
    Realtime,
    Disk,
    Media,
    Clojure,
}

impl Section {
    const ALL: [Self; 5] = [
        Self::Information,
        Self::Realtime,
        Self::Disk,
        Self::Media,
        Self::Clojure,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Information => "Project Information",
            Self::Realtime => "Realtime",
            Self::Disk => "Disk Render",
            Self::Media => "Media",
            Self::Clojure => "Clojure",
        }
    }

    const fn heading(self) -> &'static str {
        match self {
            Self::Realtime => "Realtime Render",
            _ => self.label(),
        }
    }

    const fn description(self) -> &'static str {
        match self {
            Self::Information => "Basic metadata for the current project.",
            Self::Realtime => {
                "Settings used for realtime playback, audio I/O, and live render flags."
            }
            Self::Disk => "Defaults used when rendering to disk instead of the realtime engine.",
            Self::Media => "Media folder behavior for imported files and project-managed assets.",
            Self::Clojure => "Project-level Clojure dependency declarations.",
        }
    }
}

#[derive(Clone)]
struct Stamp {
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

impl Stamp {
    fn new(project: &ProjectEditor) -> Option<Self> {
        let transport = &project.transport()?.patch;
        Some(Self {
            document: transport.document.clone(),
            revision: transport.revision,
            prompt: project.prompt_epoch(),
        })
    }

    fn matches(&self, project: &ProjectEditor) -> bool {
        !project.prompt_active()
            && project.prompt_epoch() == self.prompt
            && project.transport().is_some_and(|transport| {
                transport.patch.document == self.document
                    && transport.patch.revision == self.revision
            })
    }
}

#[derive(Clone)]
pub(super) struct Scope {
    stamp: Stamp,
    window: AnyWindowHandle,
    root: EntityId,
}

impl Scope {
    pub(super) fn current(&self, pane: &ProjectProperties, window: &Window, cx: &App) -> bool {
        self.matches_source(pane, window, cx) && pane.owns_window(window, cx)
    }

    fn matches_source(&self, pane: &ProjectProperties, window: &Window, cx: &App) -> bool {
        self.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
            && self.stamp.matches(pane.project.read(cx))
    }
}

struct Draft {
    scope: Scope,
    field: Text,
    original: String,
    input: Entity<TextareaState>,
    _events: Subscription,
    _keys: Subscription,
}

impl Draft {
    fn dirty(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.text() != self.original.as_str()
    }
}

pub(super) enum Event {
    Finish {
        input: EntityId,
        scope: Scope,
    },
    Submit {
        patch: ProjectPropertiesPatch,
        scope: Scope,
    },
}

type TitleCaret = (EntityId, usize, Bounds<Pixels>, Pixels);

struct Information {
    file: SharedString,
    scripts: [Option<Grant>; 3],
    clojure_libraries: Option<Grant>,
    has_scripts: bool,
    has_clojure_dependencies: bool,
    audio_root: Option<SharedString>,
}

impl Information {
    fn new(project: &ProjectEditor) -> Self {
        Self {
            file: project
                .path()
                .map(|path| path.display().to_string().into())
                .unwrap_or_else(|| "Unsaved".into()),
            scripts: ScriptKind::ALL.map(|kind| project.grant(kind)),
            clojure_libraries: project.clojure_libraries_grant(),
            has_scripts: project
                .document()
                .is_some_and(|document| document.stored_scripts() != Default::default()),
            has_clojure_dependencies: project
                .document()
                .is_some_and(|document| !document.clojure_dependencies().is_empty()),
            audio_root: project
                .track_audio_root()
                .map(|path| path.display().to_string().into()),
        }
    }
}

pub(super) struct ProjectProperties {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    values: Option<Snapshot>,
    stamp: Option<Stamp>,
    section: Section,
    scroll: ScrollHandle,
    title_caret: Rc<Cell<Option<TitleCaret>>>,
    information: Information,
    draft: Option<Draft>,
    error: Option<String>,
}

impl EventEmitter<Event> for ProjectProperties {}

impl ProjectProperties {
    #[cfg(all(feature = "visual-audit", target_os = "macos"))]
    pub(super) fn audit_fields(&mut self, realtime: bool, viewport: Size<Pixels>) {
        let values = self.values.as_ref().expect("loaded properties fixture");
        assert!(!values.title.is_empty() && !values.author.is_empty());
        assert!(values.notes.lines().count() > 1 && values.advanced.lines().count() > 1);
        // Keep the random scratch directory out of the displayed file name.
        self.information.file = "properties-audit.blue".into();
        if realtime {
            self.section = Section::Realtime;
            // At 100% zoom only the stacked layout needs scrolling to show Advanced Settings.
            if viewport.width < px(768.) {
                self.scroll.scroll_to_bottom();
            }
        }
    }

    /// Display-only comparison. The underlying project receives no grants.
    #[cfg(all(feature = "visual-audit", target_os = "macos"))]
    pub(super) fn audit_permission_rows(&mut self) {
        self.information.scripts = [Some(Grant::Always); 3];
        self.information.clojure_libraries = Some(Grant::Always);
    }

    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        let p = project.read(cx);
        let values = p.project_properties();
        let stamp = Stamp::new(p);
        let information = Information::new(p);
        cx.observe(&project, |view, project, cx| {
            let p = project.read(cx);
            let stamp = Stamp::new(p);
            if !view
                .stamp
                .as_ref()
                .zip(stamp.as_ref())
                .is_some_and(|(a, b)| a.document == b.document && a.revision == b.revision)
            {
                if !view.dirty(cx) {
                    view.draft = None;
                }
                view.values = p.project_properties();
                if view.draft.is_none() {
                    view.error = None;
                }
            }
            view.stamp = stamp;
            view.information = Information::new(p);
            cx.notify();
        })
        .detach();
        Self {
            project,
            owner,
            values,
            stamp,
            section: Section::default(),
            scroll: ScrollHandle::new(),
            title_caret: Default::default(),
            information,
            draft: None,
            error: None,
        }
    }

    fn owns_window(&self, window: &Window, cx: &App) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            let owner = owner.read(cx);
            let Some(pane) = owner.pane_for(PanelKey::ProjectProperties, cx) else {
                return false;
            };
            let id = pane.entity_id().into();
            owner.active_panel(id, cx) && owner.panel_window(id, cx) == window.window_handle()
        })
    }

    fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        self.project.read(cx).history()?;
        Some(Scope {
            stamp: self.stamp.clone()?,
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.draft.as_ref().is_some_and(|draft| draft.dirty(cx))
    }

    pub(super) fn draft_id(&self) -> Option<EntityId> {
        self.draft.as_ref().map(|draft| draft.input.entity_id())
    }

    pub(super) fn prepare(&self, cx: &App) -> Result<Option<ProjectPropertiesPatch>, String> {
        let Some(draft) = self.draft.as_ref() else {
            return Ok(None);
        };
        let input = draft.input.read(cx);
        if input.is_composing() {
            return Err("Finish entering text before applying Project Properties.".into());
        }
        if !draft.dirty(cx) {
            return Ok(None);
        }
        let project = self.project.read(cx);
        if !draft.scope.stamp.matches(project) {
            return Err(
                "The project changed. Copy the retained text or press Escape to discard it.".into(),
            );
        }
        let values = self
            .values
            .as_ref()
            .ok_or("Project properties are unavailable.")?;
        let edit = draft
            .field
            .edit(values, input.text().to_string())
            .ok_or("This property is no longer available.")?;
        let document = project
            .history()
            .ok_or("This project is read only.")?
            .document();
        let patch = document.project_properties_patch(edit);
        document
            .validate_project_properties(&patch)
            .map_err(|e| e.to_string())?;
        Ok(Some(patch))
    }

    pub(super) fn finish(&mut self, input: EntityId, cx: &mut Context<Self>) {
        if self.draft_id() == Some(input) {
            self.draft = None;
            self.error = None;
            cx.notify();
        }
    }

    pub(super) fn report(&mut self, error: String, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }

    pub(super) fn clear_error(&mut self, cx: &mut Context<Self>) {
        if self.error.take().is_some() {
            cx.notify();
        }
    }

    fn activate(&mut self, section: Section, window: &Window, cx: &mut Context<Self>) {
        if !self.owns_window(window, cx) || section == self.section {
            return;
        }
        if self.dirty(cx) {
            self.report(
                "Finish the current field or press Escape to discard its draft.".into(),
                cx,
            );
            return;
        }
        self.draft = None;
        self.error = None;
        self.section = section;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    // Run outside the form borrow. Publishing project text checks this
    // pane for competing edits and can synchronously change the document.
    // Only the control that initiated settlement may use the new scope.
    fn prepare_control(
        view: &WeakEntity<Self>,
        scope: Option<&Scope>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<(Entity<Self>, Scope)> {
        let view = view.upgrade()?;
        let scope = scope?;
        let pane = view.read(cx);
        if !scope.current(pane, window, cx) || pane.dirty(cx) {
            return None;
        }
        let project = pane.project.read(cx);
        if !project.pending(cx) && !project.project_code_composing(cx) {
            return Some((view, scope.clone()));
        }
        let owner = pane.owner.upgrade()?;
        if !owner.update(cx, |owner, cx| {
            owner.project_properties.as_ref() == Some(&view)
                && owner.settle_project_text(window, cx)
        }) {
            return None;
        }
        let scope = view.update(cx, |pane, cx| {
            // The project observer runs later. Advance its baseline now so
            // it cannot drop a newly focused, still-pristine input.
            let project = pane.project.read(cx);
            pane.stamp = Stamp::new(project);
            pane.values = project.project_properties();
            pane.scope(window, cx)
        })?;
        Some((view, scope))
    }

    fn start_field(
        &mut self,
        field: Text,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !scope.current(self, window, cx) || self.dirty(cx) {
            return;
        }
        let Some(original) = self
            .values
            .as_ref()
            .and_then(|values| field.value(values))
            .map(str::to_owned)
        else {
            return;
        };
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(field.rows())
                .soft_wrap(field.rows() > 1)
                .placeholder(field.placeholder())
                .submit_on_enter(field.rows() == 1)
                .default_value(original.clone())
        });
        let id = input.entity_id();
        let source = scope.clone();
        let events = super::listeners::listen(
            cx,
            &input,
            window,
            move |view, editor, event, window, cx| {
                if view.draft_id() != Some(id) || !source.current(view, window, cx) {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        view.error = None;
                        cx.notify();
                    }
                    InputEvent::PressEnter {
                        secondary: false, ..
                    } if field.rows() > 1 => {}
                    InputEvent::PressEnter { shift: true, .. } => {}
                    InputEvent::PressEnter { .. } | InputEvent::Blur
                        if !editor.read(cx).is_composing() =>
                    {
                        cx.emit(Event::Finish {
                            input: id,
                            scope: source.clone(),
                        });
                    }
                    _ => {}
                }
            },
        );
        let view = cx.weak_entity();
        let host = scope.window;
        let root = scope.root;
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape"
                || event.keystroke.modifiers != Modifiers::default()
                || window.window_handle() != host
                || crate::window_content_id(window, cx) != Some(root)
            {
                return;
            }
            let _ = view.update(cx, |view, cx| {
                if view.draft.as_ref().is_some_and(|draft| {
                    draft.input.entity_id() == id
                        && draft.input.focus_handle(cx).is_focused(window)
                        && !draft.input.read(cx).is_composing()
                }) {
                    cx.stop_propagation();
                    view.finish(id, cx);
                    window.blur(cx);
                }
            });
        });
        self.draft = Some(Draft {
            scope: scope.clone(),
            field,
            original,
            input: input.clone(),
            _events: events,
            _keys: keys,
        });
        self.error = None;
        input.update(cx, |editor, cx| editor.focus(window, cx));
        cx.notify();
    }

    fn submit(
        &mut self,
        edit: ProjectPropertiesEdit,
        scope: &Scope,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.dirty(cx) || !scope.current(self, window, cx) {
            return;
        }
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let patch = history.document().project_properties_patch(edit);
        self.draft = None;
        cx.emit(Event::Submit {
            patch,
            scope: scope.clone(),
        });
    }
}

impl Workbench {
    pub(super) fn bind_project_properties(
        view: &Entity<ProjectProperties>,
        pane: &Entity<super::Pane>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        let panel = pane.entity_id().into();
        let mut dirty = false;
        [
            Self::subscribe_panel(
                view,
                panel,
                cx,
                move |owner, view, event: &Event, window, cx| {
                    if owner.project_properties.as_ref() != Some(view)
                        || !owner.active_panel(panel, cx)
                    {
                        return;
                    }
                    match event {
                        Event::Finish { input, scope }
                            if scope.matches_source(view.read(cx), window, cx)
                                && view.read(cx).draft_id() == Some(*input) =>
                        {
                            owner.settle_project_properties(window, cx);
                        }
                        Event::Submit { patch, scope }
                            if scope.matches_source(view.read(cx), window, cx)
                                && view.read(cx).draft_id().is_none() =>
                        {
                            owner.submit_project_properties(view, patch.clone(), window, cx);
                        }
                        _ => {}
                    }
                },
            ),
            Self::observe_main(cx, view, window, move |owner, view, window, cx| {
                let next = view.read(cx).dirty(cx);
                if next != dirty {
                    dirty = next;
                    owner.update_edited(window, cx);
                    owner.sync_native_menu(window, cx);
                    cx.notify();
                }
            }),
        ]
    }

    pub(super) fn project_properties_dirty(&self, cx: &App) -> bool {
        self.project_properties
            .as_ref()
            .is_some_and(|view| view.read(cx).dirty(cx))
    }

    pub(super) fn discard_project_properties(&self, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.project_properties.as_ref() else {
            return false;
        };
        let Some(draft) = view.read(cx).draft.as_ref() else {
            return false;
        };
        if !draft.dirty(cx) || draft.input.read(cx).is_composing() {
            return false;
        }
        let input = draft.input.entity_id();
        view.update(cx, |view, cx| view.finish(input, cx));
        true
    }

    pub(super) fn settle_project_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = self.project_properties.clone() else {
            return true;
        };
        let Some(input) = view.read(cx).draft_id() else {
            return true;
        };
        let operation = view.read(cx).prepare(cx);
        match operation {
            Ok(Some(patch)) => {
                if !self.submit_project_properties(&view, patch, window, cx) {
                    return false;
                }
            }
            Ok(None) => {}
            Err(error) => {
                view.update(cx, |view, cx| view.report(error, cx));
                if self
                    .pane_for(PanelKey::ProjectProperties, cx)
                    .is_some_and(|pane| {
                        let id = pane.entity_id().into();
                        !self.active_panel(id, cx)
                            || self.panel_window(id, cx) != window.window_handle()
                    })
                {
                    self.activate_panel(PanelKey::ProjectProperties, window, cx);
                }
                return false;
            }
        }
        view.update(cx, |view, cx| view.finish(input, cx));
        true
    }

    fn submit_project_properties(
        &mut self,
        view: &Entity<ProjectProperties>,
        patch: ProjectPropertiesPatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let project = view.read(cx).project.clone();
        let project = project.read(cx);
        if project.pending(cx) {
            view.update(cx, |view, cx| {
                view.report(
                    "Project text changed while this field was being edited. Copy the field value or press Escape to cancel the field edit.".into(),
                    cx,
                );
            });
            return false;
        }
        let Some(history) = project.history() else {
            return false;
        };
        if let Err(error) = history.document().validate_project_properties(&patch) {
            view.update(cx, |view, cx| view.report(error.to_string(), cx));
            return false;
        }
        let applied = self.run_prepared_project_command(
            ProjectOperation::ProjectProperties(patch).into(),
            super::EditOwner::ProjectProperties,
            window,
            cx,
        );
        if applied {
            view.update(cx, |view, cx| view.clear_error(cx));
        }
        applied
    }
}
