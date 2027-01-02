//! A screen inspection owns a disposable, cancellable compile. It never
//! writes the playback cache or the disk export destination.
use super::{Playback, Workbench, files};
use crate::style::{BlueTypography, TextRole};
use crate::{csound, style::palette};
use gpui_kit::{
    component::{
        WindowExt,
        input::{Editor, EditorState},
    },
    prelude::*,
    *,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

struct Inspection {
    errors: ScrollHandle,
    cancel: Arc<AtomicBool>,
    result: Option<Result<Entity<EditorState>, String>>,
}

impl Drop for Inspection {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Workbench {
    pub(super) fn inspect_csd(&mut self, disk: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_export_project(cx)
            || !self.owns_project_window(window, cx)
            || window.has_active_dialog(cx)
            || !self.settle_project_text(window, cx)
            || !self.settle_timeline_edits(window, cx)
        {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let editor = project.read(cx);
        if editor.pending(cx)
            || self.auxiliary_draft(cx)
            || self.midi_dirty(cx)
            || self.opcode_draft(cx)
        {
            files::alert(
                "Finish editing the current field before generating the project.",
                window,
                cx,
            );
            return;
        }
        if !self.permit_scripts(
            move |document| document.render_script_needs(disk),
            window,
            cx,
            move |shell, window, cx| shell.inspect_csd(disk, window, cx),
        ) {
            return;
        }
        let editor = project.read(cx);
        let Some((mut options, document)) = editor.disk_snapshot() else {
            return;
        };
        let scope = editor.playback_scope();
        let before_rev = editor.revocations();
        let needs = document.render_script_needs(disk);
        let runs = crate::script_permission::runs_flags(&needs, &options);
        let cancel = Arc::new(AtomicBool::new(false));
        options.cancelled = cancel.clone();
        self.active_inspection = Some((cancel.clone(), runs));
        let owner = cx.weak_entity();
        let panel = cx.new(|cx: &mut Context<Inspection>| {
            let task = cx.background_executor().spawn(async move {
                blue_host::compile_observed(&document, disk, &options)
                    .0
                    .map_err(crate::script_permission::app_wording)
            });
            let project = project.downgrade();
            cx.spawn_in(window, async move |view, cx| {
                let result = task.await;
                let _ = cx.update(|window, cx| {
                    let _ = view.update(cx, |this, cx| {
                        let _ = owner.update(cx, |workbench, _| {
                            if workbench
                                .active_inspection
                                .as_ref()
                                .is_some_and(|(active, _)| Arc::ptr_eq(active, &this.cancel))
                            {
                                workbench.active_inspection = None;
                            }
                        });
                        let revoked = project.upgrade().is_some_and(|p| {
                            let now = p.read(cx).revocations();
                            crate::script_permission::overlaps_revoked(
                                runs,
                                crate::script_permission::revoked_diff(before_rev, now),
                            )
                        });
                        if revoked {
                            this.result = Some(Err(crate::script_permission::REVOKED.into()));
                            cx.notify();
                            return;
                        }
                        if this.cancel.load(Ordering::Acquire) {
                            return;
                        }
                        let current = project
                            .upgrade()
                            .is_some_and(|p| p.read(cx).playback_scope() == scope);
                        this.result = Some(if current {
                            result.map(|text| {
                                cx.new(|cx| {
                                    EditorState::new(window, cx)
                                        .language(csound::LANGUAGE)
                                        .line_number(true)
                                        .soft_wrap(false)
                                        .default_value(text)
                                })
                            })
                        } else {
                            Err("The project changed. Generate the CSD again.".into())
                        });
                        cx.notify();
                    });
                });
            })
            .detach();
            Inspection {
                errors: ScrollHandle::new(),
                cancel: cancel.clone(),
                result: None,
            }
        });
        self.show_inspection(panel, window, cx);
    }

    fn show_inspection(
        &self,
        panel: Entity<Inspection>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cancel = panel.read(cx).cancel.clone();
        let close_owner = cx.weak_entity();
        window.open_dialog(cx, move |dialog, window, _| {
            let size = window.viewport_size();
            let cancel = cancel.clone();
            let panel = panel.clone();
            let close_owner = close_owner.clone();
            crate::style::dialog(dialog)
                .title("Generated CSD")
                .centered()
                .w(size.width * 0.8)
                .h(crate::window_frame::dialog_height(
                    size.height * 0.8,
                    px(0.),
                    window,
                ))
                .min_h_0()
                .pb_0()
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    cancel.store(true, Ordering::Release);
                    let _ = close_owner.update(cx, |workbench, _| {
                        if workbench
                            .active_inspection
                            .as_ref()
                            .is_some_and(|(active, _)| Arc::ptr_eq(active, &cancel))
                        {
                            workbench.active_inspection = None;
                        }
                    });
                })
                .content(move |content, _, _| content.p_0().min_h_0().child(panel.clone()))
        });
    }
}

impl Render for Inspection {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .text_color(rgb(palette::FOREGROUND));
        match &self.result {
            None => body.child(crate::style::measured("Generating CSD…")),
            Some(Err(message)) => body.child(
                div()
                    .id("csd-inspection-error")
                    .track_scroll(&self.errors)
                    .size_full()
                    .overflow_y_scroll()
                    .child(crate::style::observed(
                        "csd-error",
                        format!("Cannot generate CSD: {message}"),
                    )),
            ),
            Some(Ok(editor)) => body.debug_selector(|| "csd-inspection".into()).child(
                Editor::new(editor)
                    .aria_label("Generated CSD preview")
                    .readonly(true)
                    .appearance(false)
                    .bordered(false)
                    .h(relative(1.))
                    .blue_text(TextRole::Body)
                    .bg(rgb(palette::CODE_BACKGROUND)),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::test_support::{SINE, open_score};
    use gpui_kit::{self as gpui, TestAppContext, component::WindowExt};

    #[gpui::test]
    fn generated_csd_states_keep_the_dialog_name_and_body_metrics(cx: &mut TestAppContext) {
        use crate::style::{TextRole, palette, probe::Probe};
        use gpui::{AppContext as _, ScrollHandle, point, px, rgb};

        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        let probe = Probe::start();
        let errors = ScrollHandle::new();
        let panel = view.update(|window, cx| {
            let panel = cx.new(|_| super::Inspection {
                errors: errors.clone(),
                cancel: Default::default(),
                result: None,
            });
            shell.update(cx, |shell, cx| {
                shell.show_inspection(panel.clone(), window, cx)
            });
            panel
        });
        view.run_until_parked();
        let color = rgb(palette::FOREGROUND).into();
        view.update(|window, cx| {
            probe.assert_dialog(window, "Generated CSD", "Generating CSD…");
            panel.update(cx, |panel, cx| {
                panel.result = Some(Err("synthetic diagnostic\n".repeat(160)));
                cx.notify();
            });
        });
        view.run_until_parked();
        probe.assert_label("csd-error", TextRole::Body, color);
        assert!(errors.max_offset().y > px(0.));
        errors.set_offset(point(px(0.), -errors.max_offset().y));
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(errors.offset().y < px(0.));
        let editor = view.update(|window, cx| {
            let editor =
                cx.new(|cx| super::EditorState::new(window, cx).default_value("instr 1\nendin"));
            panel.update(cx, |panel, cx| {
                panel.result = Some(Ok(editor.clone()));
                cx.notify();
            });
            editor
        });
        view.run_until_parked();
        view.update(|_, cx| assert_eq!(editor.read(cx).line_height(), Some(px(16.))));
        assert!(view.debug_bounds("csd-inspection").is_some());
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    }

    #[gpui::test]
    fn dismiss_in_dispatch_before_worker_delivery_cannot_reopen(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = open_score(cx, SINE, true);
        let observed = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = observed.clone();
        let _subscription = cx.update(|cx| {
            cx.observe_new::<super::Inspection>(move |panel, _, _| {
                *capture.borrow_mut() = Some(panel.cancel.clone());
            })
        });
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.inspect_csd(true, window, cx));
            window.close_dialog(cx);
        });
        view.run_until_parked();
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
        assert!(
            observed
                .borrow()
                .as_ref()
                .unwrap()
                .load(std::sync::atomic::Ordering::Acquire)
        );
    }

    #[gpui::test]
    fn inspect_both_profiles_and_dismiss_without_publishing(cx: &mut TestAppContext) {
        inspect_profiles(cx, true);
    }

    #[gpui::test]
    fn read_only_projects_use_the_same_inspection_dialogs(cx: &mut TestAppContext) {
        inspect_profiles(cx, false);
    }

    fn inspect_profiles(cx: &mut TestAppContext, editable: bool) {
        let xml = SINE.replace("<diskSampleRate>44100", "<diskSampleRate>32000");
        let (_dir, shell, mut view) = open_score(cx, &xml, editable);
        let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
        let before = cx.read(|cx| project.read(cx).csd().unwrap());
        let current = std::rc::Rc::new(std::cell::RefCell::new(None));
        let capture = current.clone();
        let _observer = cx.update(|cx| {
            cx.observe_new::<super::Inspection>(move |inspection, _, cx| {
                *capture.borrow_mut() = Some((cx.weak_entity(), inspection.cancel.clone()));
            })
        });
        for disk in [true, false] {
            if disk {
                view.dispatch_action(crate::ShowDiskCsd);
            } else {
                view.dispatch_action(crate::ShowRealtimeCsd);
            }
            view.run_until_parked();
            view.update(|window, cx| assert!(window.has_active_dialog(cx)));
            assert!(view.debug_bounds("csd-inspection").is_some());
            let (panel, cancel) = current.borrow_mut().take().unwrap();
            view.update(|_, cx| {
                let panel = panel.upgrade().unwrap();
                let text = panel
                    .read(cx)
                    .result
                    .as_ref()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .read(cx)
                    .value();
                assert!(
                    text.contains(if disk { "sr=32000" } else { "sr=44100" }),
                    "{text}"
                );
            });
            view.simulate_keystrokes("escape");
            view.run_until_parked();
            view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
            assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
            cx.read(|cx| {
                assert_eq!(project.read(cx).csd().unwrap(), before);
                assert_eq!(project.read(cx).history().is_some(), editable);
                assert!(!shell.read(cx).player.read(cx).active());
            });
            assert!(view.debug_bounds("source-editor").is_none());
            if !editable {
                assert!(
                    view.debug_bounds("project-properties-title-preview")
                        .is_some()
                );
            }
        }
    }

    #[gpui::test]
    fn revoking_external_cancels_active_inspection(cx: &mut TestAppContext) {
        let xml = SINE.replace("GenericScore", "External").replace(
            "<score>i1 0 2 440 0.2</score>",
            "<commandLine>cat $infile</commandLine><text>i1 0 1 440</text>",
        );
        let (_dir, shell, mut view) = open_score(cx, &xml, true);
        let project = view.read(|cx| shell.read(cx).script_project().unwrap());
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let apply_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let unrelated_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let player = view.read(|cx| shell.read(cx).script_player());
        view.update(|_, cx| {
            shell.update(cx, |workbench, _| {
                workbench.active_inspection = Some((cancel.clone(), [false, false, true, false]));
            });
            player.update(cx, |player, _| {
                player.register_machine_apply_cancel(
                    1,
                    apply_cancel.clone(),
                    [false, false, true, false],
                );
                player.register_machine_apply_cancel(
                    2,
                    unrelated_cancel.clone(),
                    [true, false, false, false],
                );
            });
            project.update(cx, |editor, _| {
                editor.allow(
                    blue_data::project::ScriptKind::External,
                    crate::project::Grant::Once,
                );
            });
            crate::script_permission::revoke(
                &project,
                blue_data::project::ScriptKind::External,
                cx,
            );
        });
        view.run_until_parked();
        assert!(cancel.load(std::sync::atomic::Ordering::Acquire));
        assert!(apply_cancel.load(std::sync::atomic::Ordering::Acquire));
        assert!(!unrelated_cancel.load(std::sync::atomic::Ordering::Acquire));
        view.update(|_, cx| {
            player.update(cx, |player, _| player.stop());
        });
        assert!(unrelated_cancel.load(std::sync::atomic::Ordering::Acquire));
    }
}
