//! Extra controlled rendering states for the opt-in typography matrix.
use super::*;
use crate::project::ProjectSession;
use gpui_kit::component::{
    WindowExt,
    menu::PopupMenu,
    notification::{Notification, NotificationType},
};

#[derive(Clone, Copy)]
pub(super) enum Sample {
    LineFocus,
    InvalidLayout,
    Study(dialogs::Case),
    Midi(midi::Case),
    Clips(bool),
    Completion(bool),
    Script(bool),
    Properties(bool),
    ProjectDefaults(bool),
    Permissions(permissions::Case),
    Welcome,
    Panel(PanelKey),
    Assignment(bool),
    OrchestraBody(bool),
    Dialog,
    Popup,
    ProjectMenu(bool),
    Notification,
    Detached,
    ReadOnly,
    Failed,
    Recovered,
}

pub(super) fn samples(extended: bool, percent: u16) -> impl Iterator<Item = Sample> {
    use Sample::*;
    std::iter::once(Welcome)
        .chain(
            PanelKey::ALL
                .into_iter()
                .filter(move |key| {
                    extended || !matches!(key, PanelKey::Source | PanelKey::LibraryItem)
                })
                .map(Panel),
        )
        .chain(
            [
                Dialog,
                Popup,
                Notification,
                Detached,
                ReadOnly,
                Failed,
                Recovered,
                ProjectMenu(percent >= 200),
            ]
            .into_iter()
            .filter(move |_| extended),
        )
}

impl Sample {
    pub(super) fn label(self) -> (&'static str, &'static str) {
        match self {
            Self::LineFocus => ("Line", "tab-pan"),
            Self::InvalidLayout => ("Restored", "invalid-panel-layout"),
            Self::Study(case) => case.label(),
            Self::Midi(case) => case.label(),
            Self::Clips(false) => ("Playing", "controlled-loop-440"),
            Self::Clips(true) => ("Edited", "controlled-loop-880"),
            Self::Script(false) => ("JavaScript", "source"),
            Self::Script(true) => ("Python", "source"),
            Self::Completion(false) => ("Completion", "osc"),
            Self::Completion(true) => ("Help", "oscili"),
            Self::Properties(false) => ("Properties", "project-information"),
            Self::Properties(true) => ("Realtime", "realtime-render"),
            Self::ProjectDefaults(false) => ("Defaults", "project-defaults"),
            Self::ProjectDefaults(true) => ("Enabled", "project-defaults"),
            Self::Permissions(case) => case.label(),
            Self::Welcome => ("Welcome", "startup"),
            Self::Panel(key) => (key.name(), key.shortcut().unwrap_or("action")),
            Self::OrchestraBody(false) => ("Original", "orchestra-apply"),
            Self::OrchestraBody(true) => ("Edited", "orchestra-apply"),
            Self::Assignment(false) => ("AssignmentBaseline", "orchestra-output"),
            Self::Assignment(true) => ("AssignmentNotice", "assignment-notice"),
            Self::Dialog => ("Dialog", "converter"),
            Self::ProjectMenu(true) => ("ProjectMenu", "compact-controlled-toggles"),
            Self::ProjectMenu(false) => ("ProjectMenu", "in-window-project-menu"),
            Self::Popup => ("Popup", "output-dock-menu"),
            Self::Notification => ("Notification", "long-fallback"),
            Self::Detached => ("Detached", "float-output"),
            Self::ReadOnly => ("ReadOnly", "project-properties"),
            Self::Failed => ("Failed", "invalid-xml"),
            Self::Recovered => ("Recovered", "recovered-session-120-bpm"),
        }
    }

    // Keep owning windows alive until the child has been captured.
    pub(super) fn open(
        self,
        app: &mut gpui::VisualTestAppContext,
        viewport: Size<Pixels>,
        fixture: &Path,
    ) -> io::Result<(AnyWindowHandle, Option<AnyWindowHandle>)> {
        let input = match self {
            Self::LineFocus => return Ok((line_focus::open(app, viewport, fixture)?, None)),
            Self::Study(case) => return Ok((case.open(app, viewport, fixture)?, None)),
            Self::Midi(case) => return Ok((case.open(app, viewport, fixture)?, None)),
            Self::Script(python) => return Ok((completion::script(app, viewport, python)?, None)),
            Self::Completion(help) => return Ok((completion::open(app, viewport, help)?, None)),
            Self::ProjectDefaults(enabled) => {
                let handle = app
                    .open_offscreen_window(viewport, |window, cx| {
                        let view = crate::settings::audit_project_defaults(enabled, window, cx);
                        let content = document_content(view, cx);
                        cx.new(|cx| gpui::component::Root::new(content, window, cx))
                    })
                    .map_err(io::Error::other)?;
                app.run_until_parked();
                return Ok((handle.into(), None));
            }
            Self::Permissions(case) => return case.open(app, viewport, fixture),
            Self::ProjectMenu(compact) => return Ok((project_menu(app, viewport, compact)?, None)),
            Self::Welcome => {
                let welcome = app
                    .open_offscreen_window(viewport, |window, cx| {
                        let view = cx.new(|cx| Welcome::new(window, cx));
                        let content = document_content(view, cx);
                        cx.new(|cx| gpui::component::Root::new(content, window, cx))
                    })
                    .map_err(io::Error::other)?;
                app.run_until_parked();
                return Ok((welcome.into(), None));
            }
            Self::Panel(PanelKey::Source) => crate::csd_demo(),
            Self::ReadOnly => ProjectEditor::open(fixture.to_owned(), false).into(),
            Self::Failed => {
                let path = fixture.with_file_name("invalid.blue");
                fs::write(&path, "<blueData>")?;
                let failed = ProjectEditor::open(path, true);
                assert!(failed.history().is_none() && !failed.diagnostics().is_empty());
                failed.into()
            }
            Self::Recovered => {
                // At 300% the Score can show just the timing rows. Make the
                // recovered project distinct even when the phrase is clipped.
                let xml = SINE.replace("Sine Phrase", "Recovered Phrase")
                    .replace("Layer 1", "Recovered")
                    .replacen("<score>", r#"<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120" curve="CONSTANT"/></tempoMap></timeContext>"#, 1);
                let session = ProjectSession::recovered(xml).map_err(io::Error::other)?;
                ProjectEditor::new(session).into()
            }
            _ => ProjectEditor::open(fixture.to_owned(), true).into(),
        };
        let (main, shell) = mount(app, viewport, input)?;
        if let Self::Panel(key) = self {
            activate(app, main, &shell, key)?;
        }
        match self {
            Self::Properties(realtime) => {
                // Use the entire viewport for the real panel, matching the isolated
                // Electron renderer. Keep the owning project alive in the main window.
                let project = app.read(|cx| {
                    let super::super::Playback::Project(project) = &shell.read(cx).playback else {
                        panic!("expected audit project")
                    };
                    assert!(project.read(cx).draft.is_some());
                    project.clone()
                });
                let handle = mount_properties(app, viewport, project, &shell, |page| {
                    page.audit_fields(realtime, viewport)
                })?;
                return Ok((handle, Some(main)));
            }
            Self::Clips(edited) => {
                activate(app, main, &shell, PanelKey::Clips)?;
                let panel = app.read(|cx| {
                    shell
                        .read(cx)
                        .pane_for(PanelKey::Clips, cx)
                        .unwrap()
                        .read(cx)
                        .content
                        .clone()
                        .downcast::<crate::workbench::clips::Clips>()
                        .ok()
                        .unwrap()
                });
                crate::workbench::clips::audit::capture(app, main, panel, edited)?;
            }
            Self::OrchestraBody(edited) => {
                activate(app, main, &shell, PanelKey::Orchestra)?;
                orchestra_body(app, main, &shell, edited)?;
            }
            Self::Assignment(notice) => {
                activate(app, main, &shell, PanelKey::Orchestra)?;
                activate(app, main, &shell, PanelKey::Output)?;
                if notice {
                    app.update_window(main, |_, _, cx| {
                        let player = shell.read(cx).player.clone();
                        player.update(cx, |player, cx| {
                            player.audit_assignment_notice();
                            cx.notify();
                        });
                    })
                    .map_err(io::Error::other)?;
                    app.run_until_parked();
                }
                app.read(|cx| {
                    let owner = shell.read(cx);
                    for key in [PanelKey::Orchestra, PanelKey::Output] {
                        let pane = owner.pane_for(key, cx).expect("registered panel");
                        assert!(
                            owner.active_panel(pane.entity_id().into(), cx),
                            "inactive {key:?}"
                        );
                    }
                });
            }
            Self::Popup | Self::Detached => {
                activate(app, main, &shell, PanelKey::Output)?;
                let pane = app.read(|cx| {
                    shell
                        .read(cx)
                        .pane_for(PanelKey::Output, cx)
                        .expect("Output")
                });
                let child = if matches!(self, Self::Popup) {
                    // Mount the application's real pane menu in an isolated root.
                    app.open_offscreen_window(viewport, |window, cx| {
                        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
                            pane.update(cx, |pane, cx| pane.dock_menu(menu, window, cx))
                        });
                        assert!(!menu.read(cx).is_empty());
                        let content = document_content(menu, cx);
                        cx.new(|cx| gpui::component::Root::new(content, window, cx))
                    })
                    .map_err(io::Error::other)?
                    .into()
                } else {
                    let id = pane.entity_id().into();
                    app.update_window(main, |_, window, cx| {
                        shell.update(cx, |owner, cx| owner.float_panels(id, false, window, cx));
                    })
                    .map_err(io::Error::other)?;
                    app.run_until_parked();
                    app.read(|cx| shell.read(cx).frames.host(id).expect("detached Output").0)
                };
                app.run_until_parked();
                return Ok((child, Some(main)));
            }
            Self::InvalidLayout => {
                app.update_window(main, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                    assert_eq!(window.notifications(cx).len(), 1);
                    assert!(!window.has_active_prompt());
                })
                .map_err(io::Error::other)?;
                app.advance_clock(std::time::Duration::from_millis(450));
                app.run_until_parked();
            }
            Self::Dialog | Self::Notification => {
                app.update_window(main, |_, window, cx| {
                    if matches!(self, Self::Dialog) {
                        assert!(super::super::csound_tools::converter(&mut None, window, cx).is_some());
                        assert!(window.has_active_dialog(cx));
                    } else {
                        // Match the Code Repository success notification, with
                        // additional text to exercise wrapping and fallback.
                        let note = Notification::new()
                            .with_type(NotificationType::Success)
                            .content(|_, _, _| {
                                use crate::style::{BlueTypography, TextRole};
                                div().blue_text(TextRole::Body)
                                    .child(crate::style::measured("Added to Code Repository · études — 楽譜 — long notification"))
                                    .into_any_element()
                            });
                        window.push_notification(note, cx);
                        window.refresh();
                        window.draw(cx).clear(cx);
                        assert_eq!(window.notifications(cx).len(), 1);
                    }
                }).map_err(io::Error::other)?;
                app.run_until_parked();
                if matches!(self, Self::Notification) {
                    // Start the Kit transition on the first draw, then
                    // advance beyond its 400 ms entrance before capture.
                    app.advance_clock(std::time::Duration::from_millis(450));
                    app.run_until_parked();
                }
            }
            _ => {}
        }
        Ok((main, None))
    }
}

// Match the stopped Electron comparison. Select through the arrangement
// command and edit the real buffer. Never start playback or submit Apply.
fn orchestra_body(
    app: &mut VisualTestAppContext,
    main: AnyWindowHandle,
    shell: &Entity<Workbench>,
    edited: bool,
) -> io::Result<()> {
    use crate::project::InstrumentTab;
    let (project, target, original) = app.read(|cx| {
        let super::super::Playback::Project(project) = &shell.read(cx).playback else {
            panic!("missing Orchestra project")
        };
        let rows = project.read(cx).document().unwrap().instrument_targets();
        let [row] = rows.as_slice() else {
            panic!("expected one instrument")
        };
        (project.clone(), row.id.clone(), row.text.clone().unwrap())
    });
    app.update_window(main, |_, window, cx| {
        project.update(cx, |p, cx| {
            p.request_switch(Target::Instrument(target.clone()), window, cx)
        });
    })
    .map_err(io::Error::other)?;
    app.run_until_parked();
    let changed = original.replace("aEnv * p5,", "aEnv * p5 * 0.5,");
    assert_ne!(original, changed);
    app.update_window(main, |_, window, cx| {
        project.update(cx, |p, cx| {
            assert_eq!(p.selected_instrument(), Some(target.as_str()));
            p.set_tab_of(&target, InstrumentTab::Body, window, cx);
            let editor = p.instrument_editor(InstrumentTab::Body).unwrap();
            assert_eq!(editor.read(cx).text(), original.as_str());
            if edited {
                editor.update(cx, |e, cx| {
                    e.set_value(changed.clone(), window, cx);
                    e.focus(window, cx);
                });
            }
        });
    })
    .map_err(io::Error::other)?;
    app.run_until_parked();
    app.read(|cx| {
        let p = project.read(cx);
        assert_eq!(p.instrument_tab(), InstrumentTab::Body);
        let body = p.instrument_editor(InstrumentTab::Body).unwrap().read(cx);
        let expected = if edited { &changed } else { &original };
        assert_eq!(body.text(), expected.as_str());
        assert_eq!(p.pending(cx), edited);
        assert_eq!(p.row_of(&target).unwrap().text.as_ref(), Some(&original));
        assert!(!shell.read(cx).player.read(cx).active());
    });
    Ok(())
}

// Exercise the in-window command row even on native-menu desktops.
struct MenuHost(FocusHandle);

impl Render for MenuHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_action(|_: &crate::ToggleFollow, _, _| {})
            .on_action(|_: &crate::ToggleFollowOnStart, _, _| {})
            .child(crate::menus::row(
                window,
                cx,
                crate::menus::PlaybackChecks {
                    follow: true,
                    ..Default::default()
                },
            ))
            .child(div().track_focus(&self.0))
    }
}

fn project_menu(
    app: &mut gpui::VisualTestAppContext,
    viewport: Size<Pixels>,
    compact: bool,
) -> io::Result<AnyWindowHandle> {
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let content = if compact {
                // Compact merges all menus and can hide Project below the fold.
                // Exercise the two Kit check states separately at these sizes.
                let menu = PopupMenu::build(window, cx, |menu, window, _| {
                    crate::menus::bounded_popup(menu, window)
                        .menu_with_check_and_disabled(
                            crate::menus::FOLLOW_PLAYBACK,
                            true,
                            Box::new(crate::ToggleFollow),
                            false,
                        )
                        .menu_with_check_and_disabled(
                            crate::menus::FOLLOW_ON_START,
                            false,
                            Box::new(crate::ToggleFollowOnStart),
                            false,
                        )
                });
                document_content(menu, cx)
            } else {
                let focus = cx.focus_handle();
                focus.focus(window, cx);
                let row = cx.new(|_| MenuHost(focus));
                document_content(row, cx)
            };
            cx.new(|cx| gpui::component::Root::new(content, window, cx))
        })
        .map_err(io::Error::other)?
        .into();
    app.run_until_parked();
    if !compact {
        let closed = app.capture_screenshot(handle).map_err(io::Error::other)?;
        app.update_window(handle, |_, window, cx| {
            window.activate_window();
            // File, Edit, View, Project.
            for _ in 0..4 {
                window.focus_next(cx);
            }
        })
        .map_err(io::Error::other)?;
        app.simulate_keystrokes(handle, "enter");
        app.run_until_parked();
        app.advance_clock(std::time::Duration::from_millis(250));
        app.update_window(handle, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        })
        .map_err(io::Error::other)?;
        let opened = app.capture_screenshot(handle).map_err(io::Error::other)?;
        assert!(
            opened.enumerate_pixels().any(|(x, y, pixel)| {
                y > opened.height() / 8 && pixel != closed.get_pixel(x, y)
            }),
            "project popup did not open below the menu bar"
        );
    }
    Ok(handle)
}
