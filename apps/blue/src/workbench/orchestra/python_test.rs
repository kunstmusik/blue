//! One Python Test owns the selected body draft and its host frame. The
//! cancellable worker can return generated text without publishing a project edit.
use super::{EDITOR_FILL, Orchestra};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    csound,
    project::{InstrumentTab, ProjectEditor},
    style::{palette, unit},
};
use blue_data::project::{InstrumentTarget, ScriptKind};
use gpui_kit::{
    base::Disableable,
    component::{
        WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogEntrance, DialogId},
        input::{Editor, EditorState, InputEvent},
    },
    prelude::FluentBuilder,
    *,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) const KIND: &str = "blue.orchestra.PythonInstrument";

#[derive(Default)]
pub(super) struct State {
    run: Option<Run>,
}

struct Scope {
    host: AnyWindowHandle,
    root: EntityId,
    document: String,
    revision: u32,
    target: String,
    input: EntityId,
    prompt: Option<u64>,
    code: String,
}

impl Scope {
    fn owns_frame(&self, window: &Window, cx: &App) -> bool {
        self.host == window.window_handle()
            && crate::window_content_id(window, cx) == Some(self.root)
    }

    fn matches_project(&self, project: &ProjectEditor, cx: &App) -> bool {
        !project.prompt_active()
            && project.prompt_epoch() == self.prompt
            && project.tab_of(&self.target) != InstrumentTab::Comments
            && project.transport().is_some_and(|transport| {
                transport.patch.document == self.document
                    && transport.patch.revision == self.revision
            })
            && project
                .editor_of(&self.target, InstrumentTab::Body)
                .is_some_and(|input| {
                    let state = input.read(cx);
                    input.entity_id() == self.input
                        && !state.is_composing()
                        && state.text() == self.code.as_str()
                })
    }
}

struct Run {
    scope: Scope,
    ticket: Arc<AtomicBool>,
    phase: Phase,
    _input: Subscription,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.ticket.store(true, Ordering::Release);
    }
}

enum Phase {
    Running,
    Error(String),
    Output(DialogId),
}

struct Job {
    host: AnyWindowHandle,
    code: String,
    config: blue_host::JavaConfig,
    ticket: Arc<AtomicBool>,
}

impl Orchestra {
    fn owns_python_test_frame(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.owner.upgrade().is_some_and(|owner| {
            let owner = owner.read(cx);
            let registered = match &self.track {
                Some(track) => owner.track_instrument_view(track),
                None => owner.orchestra.as_ref(),
            };
            registered.is_some_and(|view| view.entity_id() == cx.entity_id())
                && owner.owns_instrument_host(self.track.as_deref(), window, cx)
        })
    }

    fn python_editor_composing(&self, cx: &App) -> bool {
        let project = self.project.read(cx);
        let Some(target) = self.target(project) else {
            return false;
        };
        let tab = project.tab_of(target);
        if tab == InstrumentTab::Udo {
            return self.opcodes.read(cx).composing(cx);
        }
        project
            .editor_of(target, tab)
            .is_some_and(|input| input.read(cx).is_composing())
    }

    fn begin_python_test(
        &mut self,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Job> {
        if !self.owns_python_test_frame(window, cx) || window.has_active_dialog(cx) {
            return None;
        }
        let project = self.project.read(cx);
        if project.prompt_active()
            || project.tab_of(target) == InstrumentTab::Comments
            || self.target(project) != Some(target)
            || project.row_of(target).is_none_or(|row| row.kind != KIND)
            || self
                .python_test
                .run
                .as_ref()
                .is_some_and(|run| matches!(run.phase, Phase::Running))
        {
            return None;
        }
        let input = project.editor_of(target, InstrumentTab::Body)?.clone();
        if self.python_editor_composing(cx) || input.read(cx).is_composing() {
            return None;
        }
        let transport = &project.transport()?.patch;
        let scope = Scope {
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            document: transport.document.clone(),
            revision: transport.revision,
            target: target.to_owned(),
            input: input.entity_id(),
            prompt: project.prompt_epoch(),
            code: input.read(cx).text().to_string(),
        };
        let config = project.java_config().cloned()?;
        self.cancel_python_test(cx);
        let ticket = Arc::new(AtomicBool::new(false));
        let pending = ticket.clone();
        let changed = cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) && this.python_test_has_ticket(&pending) {
                this.cancel_python_test(cx);
            }
        });
        let job = Job {
            host: scope.host,
            code: scope.code.clone(),
            config,
            ticket: ticket.clone(),
        };
        self.python_test.run = Some(Run {
            scope,
            ticket,
            phase: Phase::Running,
            _input: changed,
        });
        cx.notify();
        Some(job)
    }

    fn start_python_test(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let again = target.to_owned();
        if !crate::script_permission::permit(
            &self.project,
            |_| crate::script_permission::only(ScriptKind::Java, "this Python instrument"),
            window,
            cx,
            move |window, cx| {
                let _ = view.update(cx, |view, cx| view.start_python_test(&again, window, cx));
            },
        ) {
            return;
        }
        let Some(Job {
            host,
            code,
            config,
            ticket,
        }) = self.begin_python_test(target, window, cx)
        else {
            return;
        };
        let cancellation = ticket.clone();
        let worker = cx.background_executor().clone();
        cx.spawn(async move |view, cx| {
            let result = worker
                .spawn(
                    async move { blue_host::test_python_instrument(code, &config, cancellation) },
                )
                .await;
            if host
                .update(cx, |_, window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.complete_python_test(&ticket, result, window, cx);
                    });
                })
                .is_err()
            {
                let _ = view.update(cx, |this, cx| {
                    if this.python_test_has_ticket(&ticket) {
                        this.cancel_python_test(cx);
                    }
                });
            }
        })
        .detach();
    }

    fn python_test_has_ticket(&self, ticket: &Arc<AtomicBool>) -> bool {
        self.python_test
            .run
            .as_ref()
            .is_some_and(|run| Arc::ptr_eq(&run.ticket, ticket))
    }

    fn complete_python_test(
        &mut self,
        ticket: &Arc<AtomicBool>,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(run) =
            self.python_test.run.as_ref().filter(|run| {
                matches!(run.phase, Phase::Running) && Arc::ptr_eq(&run.ticket, ticket)
            })
        else {
            return;
        };
        if ticket.load(Ordering::Acquire)
            || !run.scope.owns_frame(window, cx)
            || !self.owns_python_test_frame(window, cx)
            || self.python_editor_composing(cx)
            || !run.scope.matches_project(self.project.read(cx), cx)
            || !self.project.read(cx).java_enabled()
            || window.has_active_dialog(cx)
        {
            self.cancel_python_test(cx);
            return;
        }
        let phase = match result {
            Ok(text) => Phase::Output(self.show_python_test(text, ticket.clone(), window, cx)),
            Err(message) => Phase::Error(message),
        };
        if let Some(run) = &mut self.python_test.run {
            run.phase = phase;
        }
        cx.notify();
    }

    pub(super) fn sync_python_test(&mut self, cx: &mut Context<Self>) {
        if self
            .python_test
            .run
            .as_ref()
            .is_some_and(|run| !run.scope.matches_project(self.project.read(cx), cx))
        {
            self.cancel_python_test(cx);
        }
    }

    pub(in crate::workbench) fn python_test_host_changed(
        &mut self,
        host: Option<AnyWindowHandle>,
        cx: &mut Context<Self>,
    ) {
        if self
            .python_test
            .run
            .as_ref()
            .is_some_and(|run| Some(run.scope.host) != host)
        {
            self.cancel_python_test(cx);
        }
    }

    fn cancel_python_test(&mut self, cx: &mut Context<Self>) {
        let Some(run) = self.python_test.run.take() else {
            return;
        };
        if let Phase::Output(dialog) = run.phase {
            let host = run.scope.host;
            let root = run.scope.root;
            // An input or layout observer can run inside an existing host update.
            cx.defer(move |cx| {
                let _ = host.update(cx, |_, window, cx| {
                    if crate::window_content_id(window, cx) == Some(root) {
                        window.close_dialog_by_id(dialog, cx);
                    }
                });
            });
        }
        cx.notify();
    }

    pub(super) fn python_test_key(
        &mut self,
        target: &str,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = event.keystroke.modifiers;
        let primary = if cfg!(target_os = "macos") {
            modifiers.platform && !modifiers.control
        } else {
            modifiers.control && !modifiers.platform
        };
        if event.keystroke.key != "t" || !primary || modifiers.alt || modifiers.shift {
            return;
        }
        self.start_python_test(target, window, cx);
        cx.stop_propagation();
    }

    pub(super) fn python_test_toolbar(
        &self,
        row: &InstrumentTarget,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let project = self.project.read(cx);
        let phase = self
            .python_test
            .run
            .as_ref()
            .filter(|run| run.scope.owns_frame(window, cx) && run.scope.target == row.id)
            .map(|run| &run.phase);
        let busy = matches!(phase, Some(Phase::Running));
        let target = row.id.clone();
        div()
            .flex_none()
            .child(
                div()
                    .debug_selector(|| "python-test-toolbar".into())
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .min_h(unit(34.))
                    .px(unit(12.))
                    .py(unit(4.))
                    .gap(unit(8.))
                    .bg(rgb(palette::SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .blue_text(TextRole::Body)
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(row.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(unit(6.))
                            .child(div().text_color(rgb(palette::MUTED)).child(
                                if project.java_enabled() {
                                    "Java enabled"
                                } else {
                                    "Java disabled"
                                },
                            ))
                            .child(
                                Button::new("python-test")
                                    .debug_selector(|| "python-test".into())
                                    .outline()
                                    .h(unit(26.))
                                    .blue_label(if busy { "Testing…" } else { "Test" })
                                    .accessibility_label("Test Python instrument (Cmd/Ctrl+T)")
                                    .disabled(busy)
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.prevent_default()
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.start_python_test(&target, window, cx);
                                    })),
                            )
                            .when(busy, |actions| {
                                actions.child(
                                    Button::new("python-test-cancel")
                                        .debug_selector(|| "python-test-cancel".into())
                                        .ghost()
                                        .h(unit(26.))
                                        .blue_label("Cancel")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.cancel_python_test(cx)
                                        })),
                                )
                            }),
                    ),
            )
            .when_some(
                phase.and_then(|phase| match phase {
                    Phase::Error(message) => Some(message),
                    _ => None,
                }),
                |panel, message| {
                    panel.child(
                        div()
                            .debug_selector(|| "python-test-error".into())
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap(unit(8.))
                            .px(unit(12.))
                            .py(unit(4.))
                            .blue_text(TextRole::Body)
                            .text_color(rgb(palette::DANGER))
                            .bg(rgba((palette::DANGER << 8) | 0x19))
                            .child(
                                div()
                                    .id("python-test-error-text")
                                    .min_w_0()
                                    .flex_1()
                                    .max_h(unit(100.))
                                    .overflow_y_scroll()
                                    .child(format!("Error: {message}")),
                            )
                            .child(
                                Button::new("python-test-dismiss")
                                    .ghost()
                                    .h(unit(24.))
                                    .blue_label("Dismiss")
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.cancel_python_test(cx)),
                                    ),
                            ),
                    )
                },
            )
    }

    fn show_python_test(
        &self,
        text: String,
        ticket: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DialogId {
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .soft_wrap(false)
                .default_value(if text.is_empty() {
                    "; empty instrument".into()
                } else {
                    text
                })
        });
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let editor = editor.clone();
            let view = view.clone();
            let ticket = ticket.clone();
            let viewport = window.viewport_size();
            dialog
                .title("Generated Instrument")
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(760.)
                    .to_pixels(window.rem_size())
                    .min(viewport.width * 0.94))
                .h(unit(400.)
                    .to_pixels(window.rem_size())
                    .min(viewport.height * 0.88))
                .min_h_0()
                .rounded(unit(8.).to_pixels(window.rem_size()))
                .bg(rgb(EDITOR_FILL))
                .border_color(rgb(palette::SURFACE_EDGE))
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let view = view.clone();
                    let ticket = ticket.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |this, cx| {
                            if this.python_test_has_ticket(&ticket) {
                                // Kit already closed it, so do not request another close.
                                this.python_test.run.take();
                                cx.notify();
                            }
                        });
                    });
                })
                .content(move |content, _, _| {
                    content.min_h_0().child(
                        div()
                            .debug_selector(|| "python-test-output".into())
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_hidden()
                            .child(
                                Editor::new(&editor)
                                    .aria_label("Generated instrument")
                                    .readonly(true)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(relative(1.))
                                    .blue_text(TextRole::Body)
                                    .bg(rgb(EDITOR_FILL)),
                            ),
                    )
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{KIND, Orchestra};
    use crate::{
        Input,
        project::{InstrumentTab, ProjectEditor, Target},
        test_support::{SINE, init, open},
        workbench::PanelKey,
    };
    use gpui_kit as gpui;
    use gpui_kit::{
        Entity, EntityInputHandler, Modifiers, TestAppContext, VisualTestContext,
        component::{WindowExt, input::InputEvent},
        px, size,
    };
    use std::{fs, sync::atomic::Ordering};

    const CANONICAL: &str = "instrument = 'out 1'";
    const DRAFT: &str = "instrument = 'out 2'";

    fn setup(
        cx: &mut TestAppContext,
        grant: bool,
    ) -> (
        tempfile::TempDir,
        Entity<Orchestra>,
        Entity<ProjectEditor>,
        VisualTestContext,
        String,
    ) {
        init(cx);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("python.blue");
        let mut xml = SINE.replace("blue.orchestra.GenericInstrument", KIND);
        let start = xml.find("<instrumentText>").unwrap() + "<instrumentText>".len();
        let end = xml.find("</instrumentText>").unwrap();
        xml.replace_range(start..end, CANONICAL);
        fs::write(&path, xml).unwrap();
        // Tests drive the launch/completion seam and never start this helper.
        let jar = grant.then(|| dir.path().join("unused.jar"));
        let (shell, mut view) = open(
            cx,
            Input::from(ProjectEditor::with_runtime(path, true, jar, None)),
        );
        view.simulate_resize(size(px(1200.), px(768.)));
        let (orchestra, project, target) = view.update(|window, cx| {
            let owner = shell.read(cx);
            let pane = owner
                .pane_for(PanelKey::Orchestra, cx)
                .unwrap()
                .entity_id()
                .into();
            let orchestra = owner.orchestra.as_ref().unwrap().clone();
            let project = orchestra.read(cx).project.clone();
            let target = project.read(cx).instruments()[0].id.clone();
            shell.update(cx, |owner, cx| owner.show_panel(pane, window, cx));
            project.update(cx, |project, cx| {
                project.request_switch(Target::Instrument(target.clone()), window, cx);
            });
            (orchestra, project, target)
        });
        view.run_until_parked();
        assert!(view.debug_bounds("python-test-toolbar").is_some());
        (dir, orchestra, project, view, target)
    }

    #[gpui::test]
    fn a_test_without_permission_asks_and_keeps_source_editable(cx: &mut TestAppContext) {
        let (_, orchestra, project, mut view, _) = setup(cx, false);
        let test = view.debug_bounds("python-test").unwrap().center();
        view.simulate_click(test, Modifiers::default());
        view.run_until_parked();
        assert!(view.debug_bounds("scripts-once").is_some());
        view.update(|_, cx| {
            assert!(orchestra.read(cx).python_test.run.is_none());
            let project = project.read(cx);
            assert_eq!(project.transport().unwrap().patch.revision, 0);
            assert!(!project.history().unwrap().dirty());
            assert!(project.instrument_editor(InstrumentTab::Body).is_some());
        });
    }

    #[gpui::test]
    fn draft_changes_cancel_python_test_and_only_current_reply_opens_output(
        cx: &mut TestAppContext,
    ) {
        let (_, orchestra, project, mut view, target) = setup(cx, true);
        let (old, input) = view.update(|window, cx| {
            let input = project
                .read(cx)
                .instrument_editor(InstrumentTab::Body)
                .unwrap()
                .clone();
            let job = orchestra.update(cx, |this, cx| {
                this.begin_python_test(&target, window, cx).unwrap()
            });
            assert_eq!(job.code, CANONICAL);
            input.update(cx, |input, cx| {
                input.set_value(DRAFT, window, cx);
                cx.emit(InputEvent::Change);
            });
            (job.ticket, input)
        });
        view.run_until_parked();
        assert!(old.load(Ordering::Acquire));
        let current = view.update(|window, cx| {
            orchestra.update(cx, |this, cx| {
                let job = this.begin_python_test(&target, window, cx).unwrap();
                assert_eq!(job.code, DRAFT);
                this.complete_python_test(&old, Err("stale".into()), window, cx);
                assert!(this.python_test_has_ticket(&job.ticket));
                assert!(!window.has_active_dialog(cx));
                this.complete_python_test(&job.ticket, Ok("out 2".into()), window, cx);
                job.ticket
            })
        });
        view.run_until_parked();
        assert!(view.debug_bounds("python-test-output").is_some());
        assert!(view.debug_bounds("python-test-error").is_none());
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert_eq!(input.read(cx).text(), DRAFT);
            let project = project.read(cx);
            assert_eq!(project.instruments()[0].text.as_deref(), Some(CANONICAL));
            assert_eq!(project.transport().unwrap().patch.revision, 0);
            assert!(!project.history().unwrap().dirty());
            assert!(project.pending(cx));
        });
        assert!(current.load(Ordering::Acquire));
    }

    #[gpui::test]
    fn python_test_cannot_interrupt_global_code_composition(cx: &mut TestAppContext) {
        let (_dir, orchestra, project, mut view, target) = setup(cx, true);
        view.update(|window, cx| {
            let ticket = orchestra.update(cx, |this, cx| {
                this.begin_python_test(&target, window, cx).unwrap().ticket
            });
            let input = project.update(cx, |project, cx| {
                project.set_instrument_tab(InstrumentTab::GlobalOrc, window, cx);
                project
                    .instrument_editor(InstrumentTab::GlobalOrc)
                    .unwrap()
                    .clone()
            });
            input.update(cx, |input, cx| {
                input.replace_and_mark_text_in_range(None, "五", None, window, cx)
            });
            orchestra.update(cx, |this, cx| {
                this.complete_python_test(&ticket, Ok("stale".into()), window, cx);
                assert!(!window.has_active_dialog(cx));
                assert!(this.begin_python_test(&target, window, cx).is_none());
            });
        });
    }

    #[gpui::test]
    fn leaving_python_test_host_retires_the_running_request(cx: &mut TestAppContext) {
        let (_, orchestra, _, mut view, target) = setup(cx, true);
        view.update(|window, cx| {
            orchestra.update(cx, |this, cx| {
                let job = this.begin_python_test(&target, window, cx).unwrap();
                this.python_test_host_changed(Some(window.window_handle()), cx);
                assert!(!job.ticket.load(Ordering::Acquire));
                this.python_test_host_changed(None, cx);
                assert!(job.ticket.load(Ordering::Acquire));
                this.complete_python_test(&job.ticket, Ok("unowned".into()), window, cx);
                assert!(this.python_test.run.is_none());
                assert!(!window.has_active_dialog(cx));
            });
        });
    }

    #[gpui::test]
    fn a_track_python_instrument_can_be_tested(cx: &mut TestAppContext) {
        init(cx);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("track.blue");
        let start = SINE.find("<score").unwrap();
        let end = SINE.rfind("</score>").unwrap() + "</score>".len();
        let track = format!(
            r#"<score><trackLayerGroup uniqueId="tracks"><tracks><track name="One" uniqueId="one">
            <instrument type="{KIND}"><name>Tracked</name><instrumentText>{CANONICAL}</instrumentText></instrument>
            </track></tracks></trackLayerGroup></score>"#
        );
        fs::write(&path, format!("{}{track}{}", &SINE[..start], &SINE[end..])).unwrap();
        let jar = dir.path().join("unused.jar");
        let (shell, mut view) = open(
            cx,
            Input::from(ProjectEditor::with_runtime(path, true, Some(jar), None)),
        );
        view.simulate_resize(size(px(1200.), px(768.)));
        let target = view.update(|window, cx| {
            let crate::workbench::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("expected a project");
            };
            let document = project.read(cx).document().unwrap();
            let target = document.score_layer_targets()[0].id.clone();
            shell.update(cx, |shell, cx| {
                shell.open_track_instrument(&target, window, cx)
            });
            target
        });
        view.run_until_parked();
        let handle = cx.read(|cx| shell.read(cx).track_instrument_handle(&target));
        let mut child = VisualTestContext::from_window(handle.unwrap(), cx);
        child.run_until_parked();
        let orchestra = cx.read(|cx| {
            shell
                .read(cx)
                .track_instrument_view(&target)
                .unwrap()
                .clone()
        });
        let job = child.update(|window, cx| {
            let source = orchestra
                .read(cx)
                .project
                .read(cx)
                .editor_of(&target, InstrumentTab::Body)
                .unwrap();
            assert_eq!(source.read(cx).language_name().as_ref(), "python");
            orchestra.update(cx, |this, cx| this.begin_python_test(&target, window, cx))
        });
        let job = job.expect("Test runs for a Track instrument");
        assert_eq!(job.code, CANONICAL);
        child.run_until_parked();
        assert!(child.debug_bounds("python-test-cancel").is_some());
        click(&mut child, "python-test-cancel");
        assert!(job.ticket.load(Ordering::Acquire));
    }

    fn click(view: &mut VisualTestContext, selector: &'static str) {
        let at = view.debug_bounds(selector).unwrap().center();
        view.simulate_click(at, Modifiers::default());
        view.run_until_parked();
    }
}
