use crate::history::ProjectHistory;
use blue_data::project::{
    InstrumentTarget, ProjectDocument, ScoreTarget, Transport, TransportPatch,
};
mod draft;
use draft::Draft;
pub(crate) use draft::{Selection, Target};
use gpui_kit::base::ElementExt;
use gpui_kit::component::input::Editor;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{component::ActiveTheme, *};
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Clone, Copy)]
pub enum Command<'a> {
    Apply,
    Transport(&'a TransportPatch, &'static str),
    Undo,
    Redo,
    Save,
    SaveAs(&'a Path),
    Discard,
}

type CaretLocation = (EntityId, usize, Size<Pixels>, Pixels);

// Only the CSD generated from committed content can reach the player.
pub struct Preview {
    pub path: Option<PathBuf>,
    pub(crate) transport: Option<Transport>,
    pub(crate) follow: bool,
    pub history: Option<Box<ProjectHistory>>,
    // Only one owner of the loaded document. Read-only Java playback also
    // needs a snapshot but has no edit history.
    playback_document: Option<Box<ProjectDocument>>,
    java: Option<blue_host::JavaConfig>,
    pub(crate) draft: Option<Box<Draft>>,
    scroll: ScrollHandle,
    score_scroll: ScrollHandle,
    revealed: Rc<Cell<Option<CaretLocation>>>,
    warnings: usize,
    pub(crate) message: String,
    prompting: bool,
    targets: Vec<ScoreTarget>,
    pub(crate) instruments: Vec<InstrumentTarget>,
    revision: u64,
    fields: Vec<(&'static str, String)>,
    pub diagnostics: Vec<String>,
    pub csd: Option<SharedString>,
}

impl Preview {
    pub fn load(path: PathBuf) -> Self {
        Self::open(path, false)
    }
    pub fn open(path: PathBuf, edit: bool) -> Self {
        Self::with_runtime(path, edit, None)
    }
    pub fn with_runtime(path: PathBuf, edit: bool, jar: Option<PathBuf>) -> Self {
        let xml = std::fs::metadata(&path).and_then(|metadata| {
            if !metadata.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Expected a regular project file",
                ));
            }
            std::fs::read_to_string(&path)
        });
        Self::from_xml(Some(path), xml, edit, jar)
    }

    pub fn untitled() -> Self {
        Self::from_xml(
            None,
            Ok(include_str!("../samples/Untitled.blue").into()),
            true,
            None,
        )
    }

    pub fn directory(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }

    pub fn identify(&self, window: &mut Window) {
        let name = self
            .path
            .as_deref()
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy())
            .unwrap_or("Untitled".into());
        let mode = if self.history.is_some() {
            ""
        } else {
            "  ·  Read only"
        };
        window.set_window_title(&format!("{name}{mode}  —  Blue"));
        window.set_document_path(self.path.as_deref());
    }

    fn from_xml(
        path: Option<PathBuf>,
        xml: std::io::Result<String>,
        edit: bool,
        jar: Option<PathBuf>,
    ) -> Self {
        let source = path
            .as_deref()
            .map_or_else(|| "Untitled".to_string(), |p| p.display().to_string());
        let mut preview = Self {
            java: None,
            playback_document: None,
            history: None,
            transport: None,
            follow: true,
            draft: None,
            scroll: Default::default(),
            score_scroll: Default::default(),
            revealed: Default::default(),
            warnings: 0,
            message: String::new(),
            prompting: false,
            targets: vec![],
            instruments: vec![],
            revision: 0,
            fields: vec![("FILE", source.clone())],
            path,
            diagnostics: vec![],
            csd: None,
        };
        let xml = match xml {
            Err(error) => {
                preview
                    .diagnostics
                    .push(format!("Cannot read project: {error}"));
                return preview;
            }
            Ok(xml) => xml,
        };
        // A later save persists newly allocated parameter IDs. Give each
        // load a fresh namespace across processes and repeated opens.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let prefix = format!(
            "gpui-{timestamp}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let mut document = ProjectDocument::default();
        let report = document.load_xml(&xml, &source, &prefix);
        for diagnostic in report.diagnostics {
            let issue = diagnostic.issue;
            let mut location = issue.path;
            if let Some(line) = issue.line {
                location.push_str(&format!(" at line {line}"));
                if let Some(column) = issue.column {
                    location.push_str(&format!(", column {column}"));
                }
            }
            if let Some(value) = issue.value {
                location.push_str(&format!(" = {value:?}"));
            }
            preview.diagnostics.push(format!(
                "{} · {} · {}\n{} {}",
                issue.severity, issue.code, location, issue.message, issue.recovery
            ));
        }
        if !report.ok {
            return preview;
        }
        if let (Some(jar), Some(directory)) = (jar, preview.directory()) {
            preview.java = Some(blue_host::JavaConfig::new(jar, directory));
        }
        preview.warnings = preview.diagnostics.len();
        preview.refresh(&document);
        if edit {
            preview.history = Some(Box::new(ProjectHistory::new(document, xml)));
        } else if preview.java.is_some() {
            preview.playback_document = Some(Box::new(document));
        }
        preview
    }

    pub fn java_enabled(&self) -> bool {
        self.java.is_some()
    }

    pub fn java_snapshot(&self) -> Option<(blue_host::JavaConfig, ProjectDocument)> {
        let config = self.java.as_ref()?;
        let document = self
            .history
            .as_ref()
            .map(|h| h.document())
            .or(self.playback_document.as_deref())?;
        Some((config.clone(), document.clone()))
    }

    pub fn generated(&mut self, result: Option<&Result<String, String>>) {
        self.csd = None;
        self.diagnostics.truncate(self.warnings);
        match result {
            Some(Ok(csd)) => self.csd = Some(csd.clone().into()),
            Some(Err(error)) => self
                .diagnostics
                .push(format!("Cannot generate CSD: {error}")),
            None => {}
        }
    }
    fn refresh(&mut self, document: &ProjectDocument) {
        self.transport = document.transport();
        self.targets = document.score_targets();
        self.instruments = document.instrument_targets();
        self.fields.truncate(1);
        self.diagnostics.truncate(self.warnings);
        self.csd = None;
        let view = document.project().unwrap().view();
        self.fields.extend([
            ("TITLE", view.title.to_owned()),
            (
                "FIRST INSTRUMENT ASSIGNMENT",
                view.arrangement_id.unwrap_or("None").to_owned(),
            ),
            ("SCORE", view.score_text.to_owned()),
        ]);
        if self.java.is_some() {
            self.fields.push((
                "JAVA",
                "Play runs project scripts with your permissions.".into(),
            ));
            return;
        }
        match document.to_csd() {
            Ok(csd) => self.csd = Some(csd.into()),
            Err(error) => self
                .diagnostics
                .push(format!("Cannot generate CSD: {error}")),
        }
    }
    pub(crate) fn can_set_range(&self, cx: &App) -> bool {
        self.history.is_some() && self.draft.is_some() && !self.prompting && !self.pending(cx)
    }

    pub fn command(
        &mut self,
        cmd: Command<'_>,
        mut stop: impl FnMut(&mut App),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if matches!(cmd, Command::Transport(..)) && !self.can_set_range(cx) {
            return false;
        }
        let Some(d) = &self.draft else { return false };
        cx.notify();
        self.message.clear();
        self.revision += 1;
        if matches!(cmd, Command::Discard) {
            self.reset_draft(window, cx);
            return false;
        }
        if matches!(cmd, Command::Undo | Command::Redo) && self.pending(cx) {
            self.message = "Apply or discard the draft first.".into();
            return false;
        }
        let mut h = self.history.take().unwrap();
        let result = match cmd {
            Command::Transport(patch, label) => h.set_transport(patch, label),
            Command::Undo | Command::Redo => h.travel(matches!(cmd, Command::Redo)),
            _ => h.commit(
                &d.base,
                d.title.read(cx).value().to_string(),
                d.score.read(cx).value().to_string(),
                d.body
                    .as_ref()
                    .map(|body| body.read(cx).value().to_string()),
            ),
        };
        let changed = match result {
            Ok(changed) => {
                // Cancel old audio and generation before the first blocking write.
                if changed {
                    stop(cx);
                }
                let publishes = match cmd {
                    Command::Save => h.dirty(),
                    Command::SaveAs(_) => true,
                    _ => false,
                };
                let save = match cmd {
                    Command::Save => self
                        .path
                        .as_deref()
                        .ok_or_else(|| std::io::Error::other("Choose a filename first."))
                        .and_then(|path| h.save(path)),
                    Command::SaveAs(path) => h.save_new(path),
                    _ => Ok(()),
                };
                let mut moved = false;
                match save {
                    Ok(()) => {
                        if let Command::SaveAs(path) = cmd {
                            self.path = Some(path.to_owned());
                            self.fields[0].1 = path.display().to_string();
                            self.java = None;
                            moved = true;
                        }
                        if publishes && let Some(path) = self.path.as_deref() {
                            crate::recents::record(path, cx);
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        self.message =
                            "File already exists. Choose an unused name with Save As.".into();
                    }
                    Err(e) => self.message = format!("Save failed: {e}"),
                }
                if moved && !changed {
                    stop(cx);
                }
                if changed || moved {
                    self.refresh(h.document());
                }
                changed || moved
            }
            Err(e) => {
                self.message = e.into();
                false
            }
        };
        self.history = Some(h);
        if changed {
            self.identify(window);
            self.reset_draft(window, cx);
        }
        changed
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The painted div owns its hitbox. Resolve row height just once per layout.
        let row_height = rems(2.).to_pixels(window.rem_size());
        let scroll = self.scroll.clone();
        let revealed = self.revealed.clone();
        let title = self.draft.as_ref().map(|d| d.title.clone());
        div()
            .id("project-details")
            .debug_selector(|| "project-details".into())
            .track_scroll(&self.scroll)
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .children(self.draft.as_ref().map(|draft| {
                div()
                    .child("TITLE")
                    .child(
                        div().debug_selector(|| "project-title".into()).child(
                            Editor::new(&draft.title)
                                .aria_label("Project title")
                                .h(rems(3.5)),
                        ),
                    )
                    .child("GENERIC SCORES")
                    .child(
                        div()
                            .id("score-list")
                            .debug_selector(|| "score-list".into())
                            .track_scroll(&self.score_scroll)
                            .max_h(rems(8.))
                            .overflow_y_scroll()
                            .children(self.targets.iter().enumerate().map(|(i, t)| {
                                let id = t.id.clone();
                                let selected = draft.base.target.as_ref() == Some(&id);
                                div()
                                    .id(("score", i))
                                    .debug_selector(|| format!("score-{i}"))
                                    .h(row_height)
                                    .line_height(row_height)
                                    .text_size(rems(0.875))
                                    .px(rems(0.5))
                                    .truncate()
                                    .cursor_pointer()
                                    .when(selected, |row| {
                                        row.bg(cx.theme().accent)
                                            .text_color(cx.theme().accent_foreground)
                                    })
                                    .hover(|row| row.bg(cx.theme().muted))
                                    .child(format!("{} · {}", i + 1, t.name))
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.prevent_default()
                                    })
                                    .on_click(cx.listener(move |p, _, window, cx| {
                                        p.request_switch(Target::Score(id.clone()), window, cx)
                                    }))
                            })),
                    )
                    .when(self.targets.is_empty(), |el| {
                        el.child("No GenericScore to edit.")
                    })
                    .child(div().text_color(rgb(0xfac875)).child(self.message.clone()))
                    .child(if self.java_enabled() {
                        "Apply changes before Play. Save writes to disk."
                    } else {
                        "Apply to refresh playback. Save writes to disk."
                    })
            }))
            .children(
                self.fields
                    .iter()
                    .filter(|(label, _)| self.draft.is_none() || matches!(*label, "FILE" | "JAVA"))
                    .map(|(label, value)| {
                        div()
                            .pb_3()
                            .child(
                                div()
                                    .text_size(rems(11. / 16.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(*label),
                            )
                            .child(div().pt_1().child(value.clone()))
                    }),
            )
            .children(self.diagnostics.iter().map(|message| {
                div()
                    .pb_2()
                    .text_color(if self.csd.is_none() {
                        rgb(0xf87171)
                    } else {
                        rgb(0xfac875)
                    })
                    .child(message.clone())
            }))
            // The editor scrolls its own text. Reveal the caret in the outer
            // form only on navigation or reflow so manual scrolling still works.
            .on_prepaint(move |_, window, cx| {
                let Some(field) = title.filter(|e| e.focus_handle(cx).is_focused(window)) else {
                    revealed.set(None);
                    return;
                };
                let state = field.read(cx);
                let Some(layout) = state.prepaint_caret_geometry() else {
                    return;
                };
                let viewport = scroll.bounds();
                let key = (
                    field.entity_id(),
                    state.cursor(),
                    viewport.size,
                    window.rem_size(),
                );
                if revealed.replace(Some(key)) == Some(key) {
                    return;
                }
                let caret = layout.cursor_bounds();
                let margin = rems(0.25).to_pixels(window.rem_size());
                let delta = if caret.top() < viewport.top() {
                    viewport.top() - caret.top() + margin
                } else if caret.bottom() > viewport.bottom() {
                    viewport.bottom() - caret.bottom() - margin
                } else {
                    return;
                };
                let mut offset = scroll.offset();
                offset.y += delta;
                scroll.set_offset(offset);
                let view = window.current_view();
                cx.defer(move |cx| cx.notify(view));
            })
    }
}

pub struct Unavailable(pub Entity<Preview>);

impl Render for Unavailable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = self.0.read(cx);
        let waiting = preview.java_enabled() && preview.diagnostics.len() == preview.warnings;
        div()
            .id("project-error")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .bg(rgb(0x0d0d1a))
            .child(
                div()
                    .text_size(rems(1.))
                    .text_color(if waiting { cx.theme().foreground } else { rgb(0xf87171).into() })
                    .child(if waiting {
                        "Java enabled for this project. Play runs scripts with your permissions and generates the CSD."
                    } else { "Project playback unavailable" }),
            )
            .children(
                self.0
                    .read(cx)
                    .diagnostics
                    .iter()
                    .map(|message| div().pt_3().child(message.clone())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{PathBuf, Preview};
    use gpui_kit::{
        self as gpui, AppContext, Focusable, TestAppContext,
        component::{Root, Theme},
        px, size,
    };

    #[gpui::test]
    fn constrained_project_reveals_the_title_caret_after_reflow(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut editor = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let project = cx.new(|cx| {
                let mut preview = Preview::open(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../rust/crates/blue-data/tests/targets.blue"),
                    true,
                );
                preview.reset_draft(window, cx);
                let draft = preview.draft.as_ref().unwrap();
                editor = Some(draft.title.clone());
                preview
            });
            Root::new(project, window, cx)
        });
        let field = editor.unwrap();
        cx.simulate_resize(size(px(450.), px(230.)));
        for factor in [1., 3., 0.5] {
            cx.update(|window, cx| {
                Theme::update(cx, |theme| {
                    theme.font_size = px(16. * factor);
                    theme.mono_font_size = px(13. * factor);
                });
                field.update(cx, |editor, cx| editor.focus(window, cx));
            });
            cx.run_until_parked();
            let viewport = cx.debug_bounds("project-details").unwrap();
            cx.update(|window, cx| {
                assert!(field.focus_handle(cx).is_focused(window));
                let caret = field
                    .read(cx)
                    .prepaint_caret_geometry()
                    .unwrap()
                    .cursor_bounds();
                assert!(
                    caret.top() >= viewport.top() && caret.bottom() <= viewport.bottom(),
                    "caret {caret:?} outside {viewport:?} at {factor}"
                );
            });
        }
    }
}
