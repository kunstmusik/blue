//! Content arriving in Clips, and scene or dragged-clip placement in the Score.
//! Placement captures the originating panel and project revision, and only
//! confirmation publishes through project history.
use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{
    ClipLibrarySource, ClipMode, ClipsPlacementPreview, ClipsPlacementRequest, ClipsTrack,
    KeyedTimelineGroup, PlacementKey, ProjectDocument,
};
use blue_host::libraries::LibraryType;
use gpui_kit::component::{
    Disableable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    dialog::{DialogEntrance, DialogId},
    input::{Input, InputState},
};
use gpui_kit::prelude::FluentBuilder;

use crate::workbench::library_transfer::{self, Transfer};
use std::collections::HashMap;

#[derive(Clone)]
pub(in crate::workbench) enum Source {
    Bin {
        slot: ClipsSlot,
        clip_id: String,
        moving: bool,
    },
    Clipboard {
        generation: u64,
        document: String,
        xml: Rc<str>,
        mode: ClipMode,
    },
    Library {
        value: Transfer,
        independent: bool,
        clipboard: bool,
    },
}

impl Source {
    pub(in crate::workbench) fn library(
        value: Transfer,
        independent: bool,
        clipboard: bool,
        document: &str,
        cx: &App,
    ) -> Option<Self> {
        (value.kind == LibraryType::SoundObject
            && value.can_paste_into(document)
            && value.valid(cx))
        .then_some(Self::Library {
            value,
            independent,
            clipboard,
        })
    }

    pub(super) fn edit(
        &self,
        slot: ClipsSlot,
        expected: ClipsExpected,
        project: &ProjectEditor,
        cx: &App,
    ) -> Result<ClipsEdit, String> {
        Ok(match self {
            Self::Bin {
                slot: source,
                clip_id,
                moving,
            } => {
                if *moving {
                    ClipsEdit::MoveClip {
                        source: source.clone(),
                        clip_id: clip_id.clone(),
                        destination: slot,
                        expected,
                    }
                } else {
                    ClipsEdit::CopyClip {
                        source: source.clone(),
                        clip_id: clip_id.clone(),
                        destination: slot,
                        expected,
                    }
                }
            }
            Self::Clipboard {
                generation,
                document,
                xml,
                mode,
            } => {
                if *generation != library_transfer::generation(cx)
                    || project
                        .transport()
                        .is_none_or(|t| t.patch.document != *document)
                {
                    return Err("The clipboard changed. Copy or cut the clip again.".into());
                }
                ClipsEdit::PasteClip {
                    slot,
                    expected,
                    xml: xml.to_string(),
                    mode: *mode,
                }
            }
            Self::Library {
                value,
                independent,
                clipboard,
            } => {
                if !value.valid(cx) || (*clipboard && !library_transfer::is_current(value, cx)) {
                    return Err("The source changed. Copy or drag the item again.".into());
                }
                let history = project.history().ok_or("The project closed.")?;
                let source = match &value.project {
                    Some((document, definition_id))
                        if document == history.document().document_id() =>
                    {
                        if history
                            .document()
                            .project_sound_object_xml(definition_id)
                            .as_deref()
                            != Some(
                                value
                                    .project_definition_xml
                                    .as_deref()
                                    .unwrap_or(&value.xml),
                            )
                        {
                            return Err(
                                "The shared SoundObject changed. Copy or drag it again.".into()
                            );
                        }
                        ClipLibrarySource::ProjectDefinition {
                            definition_id: definition_id.clone(),
                            linked: !independent,
                        }
                    }
                    _ => ClipLibrarySource::Xml {
                        xml: value.xml.clone(),
                    },
                };
                ClipsEdit::PasteLibraryClip {
                    slot,
                    expected,
                    source,
                }
            }
        })
    }
}

#[derive(Clone)]
pub(in crate::workbench) struct Origin {
    owner: WeakEntity<Workbench>,
    project: Entity<ProjectEditor>,
    panel: PanelKey,
    scope: Scope,
    score_focus: Option<ScoreFocus>,
}

#[derive(Clone)]
struct ScoreFocus {
    selection: Vec<String>,
    inspected: Option<PlacementKey>,
}

impl Origin {
    pub(super) fn drag(view: &Clips, scope: Scope) -> Self {
        Self {
            owner: view.owner.clone(),
            project: view.project.clone(),
            panel: PanelKey::Clips,
            scope,
            score_focus: None,
        }
    }

    pub(in crate::workbench) fn capture(
        owner: WeakEntity<Workbench>,
        project: Entity<ProjectEditor>,
        panel: PanelKey,
        window: &Window,
        cx: &App,
    ) -> Option<Self> {
        let p = project.read(cx);
        let patch = &p.transport()?.patch;
        let scope = Scope {
            document: patch.document.clone(),
            revision: patch.revision,
            prompt: p.prompt_epoch(),
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
        };
        let score_focus = (panel == PanelKey::Score).then(|| ScoreFocus {
            selection: p.score_selection().to_vec(),
            inspected: p.inspected_object().cloned(),
        });
        let origin = Self {
            owner,
            project,
            panel,
            scope,
            score_focus,
        };
        origin.current(window, cx).then_some(origin)
    }

    pub(in crate::workbench) fn attached(&self, cx: &App) -> bool {
        let project = self.project.read(cx);
        if self.score_focus.as_ref().is_some_and(|focus| {
            focus.selection != project.score_selection()
                || focus.inspected.as_ref() != project.inspected_object()
        }) {
            return false;
        }
        self.owner.upgrade().is_some_and(|owner| {
            let owner = owner.read(cx);
            owner.pane_for(self.panel, cx).is_some_and(|pane| {
                let id = pane.entity_id().into();
                owner.panel_window(id, cx) == self.scope.window && owner.active_panel(id, cx)
            })
        }) && self.project.read(cx).transport().is_some_and(|t| {
            t.patch.document == self.scope.document && t.patch.revision == self.scope.revision
        }) && !self.project.read(cx).prompt_active()
            && self.project.read(cx).prompt_epoch() == self.scope.prompt
    }

    pub(in crate::workbench) fn same_project(&self, other: &Self) -> bool {
        self.project == other.project
            && self.scope.document == other.scope.document
            && self.scope.revision == other.scope.revision
    }

    fn current(&self, window: &Window, cx: &App) -> bool {
        self.scope.window == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.scope.root)
            && self.attached(cx)
    }

    pub(super) fn submit(
        &self,
        operation: ProjectOperation,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        if !self.current(window, cx) {
            return Err("The project or source panel changed. Open the transfer again.".into());
        }
        let Some(owner) = self.owner.upgrade() else {
            return Err("The project closed.".into());
        };
        if !self.project.read(cx).can_set_range(cx)
            || owner.read(cx).competing_project_draft(cx)
            || owner.read(cx).timeline_renaming(cx)
        {
            return Err("Finish the pending project edit first.".into());
        }
        if owner.update(cx, |owner, cx| {
            owner.apply_project_command(Command::from(operation), window, cx)
        }) {
            Ok(())
        } else {
            let message = &self.project.read(cx).message;
            if message.is_empty() {
                Err("The transfer could not be applied.".into())
            } else {
                Err(message.clone())
            }
        }
    }
}

#[derive(Clone)]
pub(in crate::workbench) struct Placement {
    pub scene_id: String,
    pub clip_id: Option<String>,
    pub name: String,
}

struct ScoreFields {
    source: Placement,
    start: Entity<InputState>,
    duration: Entity<InputState>,
    preview: Option<ClipsPlacementPreview>,
    tracks: HashMap<(String, String), String>,
    rows: Vec<PreviewTrack>,
}

struct PreviewTrack {
    title: String,
    item_count: usize,
    rows: Vec<String>,
}

impl ScoreFields {
    fn update_preview(&mut self, preview: ClipsPlacementPreview) {
        const VISIBLE_INTERVALS: usize = 256;
        let mut tracks = Vec::<PreviewTrack>::new();
        let mut by_track = HashMap::new();
        for (index, row) in preview.placements.iter().enumerate() {
            let key = (row.group_id.clone(), row.track_id.clone());
            let track = *by_track.entry(key.clone()).or_insert_with(|| {
                let title = self
                    .tracks
                    .get(&key)
                    .cloned()
                    .unwrap_or_else(|| row.track_name.clone());
                tracks.push(PreviewTrack {
                    title,
                    item_count: 0,
                    rows: vec![],
                });
                tracks.len() - 1
            });
            tracks[track].item_count += 1;
            if index < VISIBLE_INTERVALS {
                let timing = format!(
                    "Beats {} to {}",
                    row.start_beat,
                    row.start_beat + row.duration_beats
                );
                let partial = if row.partial { " · Partial" } else { "" };
                tracks[track].rows.push(format!("{timing}{partial}"));
            }
        }
        self.preview = Some(preview);
        self.rows = tracks;
    }
}

struct Form {
    origin: Origin,
    drag: Option<Origin>,
    fields: ScoreFields,
    message: Option<String>,
    focus: FocusHandle,
    dialog: Option<DialogId>,
    lease: Option<ModalLease>,
    _fields_observers: Vec<Subscription>,
}

pub(in crate::workbench) type TrackAddresses = HashMap<String, (String, String)>;

pub(in crate::workbench) fn track_addresses(
    document: &ProjectDocument,
    groups: &[KeyedTimelineGroup],
) -> TrackAddresses {
    let Ok(view) = document.clips_snapshot() else {
        return HashMap::new();
    };
    let layers = groups
        .iter()
        .filter(|group| group.kind == "tracks")
        .flat_map(|group| &group.layers);
    if layers.clone().count() != view.tracks.len() {
        return HashMap::new();
    }
    layers
        .zip(view.tracks)
        .map(|(layer, track)| (layer.key.to_opaque_id(), (track.group_id, track.track_id)))
        .collect()
}

pub(in crate::workbench) fn place(
    origin: Origin,
    drag: Option<Origin>,
    source: Placement,
    pointer: Option<f64>,
    window: &mut Window,
    cx: &mut App,
) {
    if !origin.current(window, cx)
        || drag
            .as_ref()
            .is_some_and(|drag| !drag.attached(cx) || !origin.same_project(drag))
    {
        return;
    }
    let project = origin.project.read(cx);
    let Some(t) = project.transport() else { return };
    let sounding = origin
        .owner
        .upgrade()
        .and_then(|owner| owner.read(cx).player.read(cx).score_beat(t));
    let start = pointer.or(sounding).unwrap_or(t.patch.range.start);
    let tracks = project
        .history()
        .and_then(|h| h.document().clips_snapshot().ok())
        .map(|snapshot| {
            snapshot
                .tracks
                .iter()
                .enumerate()
                .map(|(index, track)| {
                    (
                        (track.group_id.clone(), track.track_id.clone()),
                        track_title(track, index),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let start = cx.new(|cx| InputState::new(window, cx).default_value(start.to_string()));
    let duration = cx.new(|cx| InputState::new(window, cx).placeholder("Auto"));
    show(
        origin,
        drag,
        ScoreFields {
            source,
            start,
            duration,
            preview: None,
            tracks,
            rows: vec![],
        },
        window,
        cx,
    );
}

fn show(
    origin: Origin,
    drag: Option<Origin>,
    fields: ScoreFields,
    window: &mut Window,
    cx: &mut App,
) {
    if window.has_active_dialog(cx) {
        return;
    }
    let Some(owner) = origin.owner.upgrade() else {
        return;
    };
    let modal = owner.read(cx).clips_modal.clone();
    if modal.active() {
        return;
    }
    let restore = window.focused(cx);
    let form = cx.new(|cx: &mut Context<Form>| {
        let observers = vec![
            cx.observe(&fields.start, |_, _, cx| cx.notify()),
            cx.observe(&fields.duration, |_, _, cx| cx.notify()),
        ];
        Form {
            origin,
            drag,
            fields,
            message: None,
            focus: cx.focus_handle(),
            dialog: None,
            lease: Some(modal.open(window.window_handle())),
            _fields_observers: observers,
        }
    });
    form.update(cx, |form, cx| form.refresh(window, cx));
    let child = form.clone();
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let restore = restore.clone();
        let closing = child.clone();
        let child = child.clone();
        crate::style::dialog(dialog)
            .centered()
            .entrance(DialogEntrance::None)
            .w(unit(448.)
                .to_pixels(window.rem_size())
                .min(window.viewport_size().width * 0.93))
            .rounded(unit(8.))
            .bg(rgb(palette::SIDEBAR))
            .border_color(rgba(palette::MENU_BORDER))
            .close_button(false)
            .on_ok(|_, _, _| false)
            .on_cancel(move |_, _, cx| {
                if child.read(cx).composing(cx) {
                    return false;
                }
                child.update(cx, |form, _| form.lease = None);
                true
            })
            .on_close({
                let closing = closing.clone();
                move |_, window, cx| {
                    let attached = closing.read(cx).origin.attached(cx);
                    let form = closing.clone();
                    cx.defer(move |cx| form.update(cx, |form, _| form.lease = None));
                    if attached && let Some(focus) = &restore {
                        window.focus(focus, cx);
                    }
                }
            })
            .child(closing)
    });
    form.update(cx, |form, cx| {
        form.dialog = Some(id);
        let focus = form.fields.start.focus_handle(cx);
        window.focus(&focus, cx);
    });
}

impl Form {
    fn request(fields: &ScoreFields, cx: &App) -> Result<ClipsPlacementRequest, String> {
        let start = fields.start.read(cx).value();
        let duration = fields.duration.read(cx).value();
        let start_beat = start
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.)
            .ok_or("Enter a nonnegative start beat.")?;
        let duration_beats = if duration.trim().is_empty() {
            None
        } else {
            Some(
                duration
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite() && *value > 0.)
                    .ok_or("Enter a positive duration in beats.")?,
            )
        };
        Ok(ClipsPlacementRequest {
            scene_id: fields.source.scene_id.clone(),
            clip_id: fields.source.clip_id.clone(),
            start_beat,
            duration_beats,
        })
    }

    fn composing(&self, cx: &App) -> bool {
        self.fields.start.read(cx).is_composing() || self.fields.duration.read(cx).is_composing()
    }

    fn valid(&self, window: &Window, cx: &App) -> bool {
        self.lease.is_some()
            && self.origin.current(window, cx)
            && self.drag.as_ref().is_none_or(|source| source.attached(cx))
    }

    fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.composing(cx) {
            return;
        }
        if !self.valid(window, cx) {
            self.message =
                Some("The project or source panel changed. Open the transfer again.".into());
        } else {
            let fields = &mut self.fields;
            fields.preview = None;
            let result = Self::request(fields, cx).and_then(|request| {
                self.origin
                    .project
                    .read(cx)
                    .history()
                    .ok_or("The project closed.")?
                    .document()
                    .preview_clips_placement(&request)
                    .map_err(|error| error.to_string())
            });
            self.message = match result {
                Ok(preview) => {
                    fields.update_preview(preview);
                    None
                }
                Err(message) => Some(message),
            };
        }
        cx.notify();
    }

    fn unchanged_preview(fields: &ScoreFields, cx: &App) -> bool {
        Self::request(fields, cx).is_ok_and(|request| {
            fields.preview.as_ref().is_some_and(|preview| {
                preview.request.start_beat == request.start_beat
                    && preview.request.duration_beats == request.duration_beats
            })
        })
    }

    fn operative(&self, cx: &App) -> bool {
        Self::unchanged_preview(&self.fields, cx)
            && self.fields.preview.as_ref().is_some_and(|preview| {
                preview.blockers.is_empty() && !preview.placements.is_empty()
            })
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(cx) || !self.operative(cx) {
            return;
        }
        let result = if !self.valid(window, cx) {
            Err("The project or source panel changed. Open the transfer again.".into())
        } else {
            self.fields
                .preview
                .as_ref()
                .map(|preview| ProjectOperation::ClipsPlacement(preview.patch()))
                .ok_or_else(|| "Refresh the preview first.".into())
                .and_then(|operation| self.origin.submit(operation, window, cx))
        };
        match result {
            Ok(()) => self.close(window, cx),
            Err(message) => {
                self.message = Some(message);
                cx.notify();
            }
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.lease = None;
        if let Some(dialog) = self.dialog.take() {
            window.close_dialog_by_id(dialog, cx);
        }
    }
}

fn track_title(track: &ClipsTrack, index: usize) -> String {
    format!(
        "{}. {} / {}",
        index + 1,
        track.group_name,
        super::view::track_name(track, index)
    )
}

fn field(label: &'static str, child: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(unit(4.))
        .child(label)
        .child(child)
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disabled = !self.operative(cx) || !self.valid(window, cx);
        let mut root = div()
            .id("clips-transfer-dialog")
            .debug_selector(|| "clips-transfer-dialog".into())
            .track_focus(&self.focus)
            .max_h(crate::window_frame::dialog_height(
                (window.viewport_size().height * 0.73).max(unit(150.).to_pixels(window.rem_size())),
                unit(34.),
                window,
            ))
            .overflow_y_scroll()
            .p(unit(16.))
            .flex()
            .flex_col()
            .gap(unit(10.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND));
        let fields = &self.fields;
        root = root
            .child(field(
                "Insertion beat",
                div().id("clips-placement-start").w(unit(152.)).child(
                    Input::new(&fields.start)
                        .aria_label("Insertion beat")
                        .w_full()
                        .blue_text(TextRole::Body),
                ),
            ))
            .child(field(
                "Duration in beats",
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .flex_wrap()
                    .child(
                        div()
                            .id("clips-placement-duration")
                            .min_w(unit(96.))
                            .flex_1()
                            .child(
                                Input::new(&fields.duration)
                                    .aria_label("Duration in beats")
                                    .w_full()
                                    .blue_text(TextRole::Body),
                            ),
                    )
                    .child(
                        Button::new("clips-placement-preview")
                            .debug_selector(|| "clips-placement-preview".into())
                            .compact()
                            .flex_shrink_0()
                            .blue_label("Refresh Preview")
                            .on_click(cx.listener(|form, _, window, cx| form.refresh(window, cx))),
                    ),
            ));
        if !self.valid(window, cx) {
            root = root.child("The project or source panel changed. Open the transfer again.");
        } else if !Self::unchanged_preview(fields, cx) && fields.preview.is_some() {
            root = root.child("Refresh the preview before placing in Score.");
        } else if let Some(preview) = &fields.preview {
            root = root
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                    "{} placements · Beat {} · {} beats",
                    preview.placements.len(),
                    preview.start_beat,
                    preview.duration_beats
                )))
                .children(preview.blockers.iter().map(|message| {
                    div()
                        .text_color(rgb(palette::DANGER))
                        .child(message.clone())
                }))
                .child(
                    div()
                        .id("clips-placement-rows")
                        .max_h(unit(143.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(unit(6.))
                        .children(fields.rows.iter().map(|track| {
                            let noun = if track.item_count == 1 {
                                "item"
                            } else {
                                "items"
                            };
                            div()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                                    "{} · {} {noun}",
                                    track.title, track.item_count
                                )))
                                .children(track.rows.iter().map(|interval| {
                                    div()
                                        .pl(unit(10.))
                                        .text_color(rgb(palette::MUTED))
                                        .child(interval.clone())
                                }))
                                .children((track.rows.len() < track.item_count).then(|| {
                                    div().pl(unit(10.)).text_color(rgb(palette::MUTED)).child(
                                        format!(
                                            "{} additional intervals",
                                            track.item_count - track.rows.len()
                                        ),
                                    )
                                }))
                        })),
                );
        }
        let title = if fields.source.clip_id.is_some() {
            "Place Clip in Score"
        } else {
            "Place Scene in Score"
        };
        let name = fields.source.name.clone();
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(unit(16.))
                    .pt(unit(16.))
                    .blue_text(TextRole::Title2)
                    .font_weight(FontWeight::BOLD)
                    .child(title),
            )
            .child(
                div()
                    .px(unit(16.))
                    .text_color(rgb(palette::MUTED))
                    .child(name),
            )
            .child(root.children(self.message.as_ref().map(|message| {
                div()
                    .text_color(rgb(palette::DANGER))
                    .child(message.clone())
            })))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(unit(6.))
                    .px(unit(16.))
                    .pb(unit(12.))
                    .child(
                        Button::new("clips-transfer-cancel")
                            .debug_selector(|| "clips-transfer-cancel".into())
                            .compact()
                            .ghost()
                            .blue_label("Cancel")
                            .on_click(cx.listener(|form, _, window, cx| {
                                if !form.composing(cx) {
                                    form.close(window, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new("clips-transfer-apply")
                            .debug_selector(|| "clips-transfer-apply".into())
                            .compact()
                            .custom(
                                ButtonCustomVariant::new(cx)
                                    .foreground(rgb(palette::ON_PRIMARY).into())
                                    .hover(rgb(palette::PRIMARY_HOVER).into())
                                    .active(rgb(palette::FOCUS).into()),
                            )
                            .when(!disabled, |button| {
                                button
                                    .bg(rgb(palette::PRIMARY))
                                    .text_color(rgb(palette::ON_PRIMARY))
                            })
                            .disabled(disabled)
                            .blue_label("Place in Score")
                            .on_click(cx.listener(Self::apply_click)),
                    ),
            )
    }
}

impl Form {
    fn apply_click(&mut self, _: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.apply(window, cx);
    }
}
