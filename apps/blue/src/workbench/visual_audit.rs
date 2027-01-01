//! Opt-in macOS capture using GPUI's native offscreen windows on the main thread.
//! Only install in-memory application defaults and a temporary zoom profile.
mod completion;
mod dialogs;
mod line_focus;
mod midi;
mod mixer_moves;
mod permissions;
mod samples;
use super::{PanelKey, Workbench};
use crate::{
    Input, configure, document_content,
    project::{ProjectEditor, Target},
    welcome::Welcome,
    zoom,
};
use gpui_kit::{self as gpui, *};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

const SINE: &str = include_str!("../../../../rust/fixtures/sine.blue");

/// Present only in the isolated audit application. File Manager and Libraries
/// check this marker before opening personal folders or starting a helper.
pub(super) struct Audit {
    pub(super) home: PathBuf,
    viewport: Option<Size<Pixels>>,
    pub(super) routes: Vec<PanelKey>,
}
impl Global for Audit {}

pub(super) fn offscreen_options(mut options: WindowOptions, cx: &App) -> WindowOptions {
    if let Some(size) = cx.try_global::<Audit>().and_then(|audit| audit.viewport) {
        options.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: point(px(-10000.), px(-10000.)),
            size,
        }));
        options.titlebar = None;
    }
    options
}

pub(crate) fn run_if_requested() -> io::Result<bool> {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let command = command.as_deref().and_then(|value| value.to_str());
    let line = command == Some("--line-focus-audit");
    let restore = command == Some("--restore-audit");
    let dialogs = command == Some("--dialogs-audit");
    let clips = command == Some("--clips-repeat-audit");
    let midi = command == Some("--midi-import-audit");
    let scripts = command == Some("--script-audit");
    let completion = command == Some("--completion-audit");
    let properties = command == Some("--properties-audit");
    let defaults = command == Some("--project-defaults-audit");
    let permissions = command == Some("--permissions-audit");
    let orchestra = command == Some("--orchestra-apply-audit");
    let assignment = command == Some("--assignment-audit");
    let (extended, moves) = match command {
        Some(
            "--line-focus-audit"
            | "--restore-audit"
            | "--dialogs-audit"
            | "--permissions-audit"
            | "--properties-audit"
            | "--project-defaults-audit"
            | "--clips-repeat-audit"
            | "--script-audit"
            | "--completion-audit"
            | "--midi-import-audit"
            | "--visual-audit"
            | "--assignment-audit"
            | "--orchestra-apply-audit",
        ) => (false, false),
        Some("--mixer-moves-audit") => (false, true),
        Some("--typography-audit") => (true, false),
        _ => return Ok(false),
    };
    let output = args
        .next()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && args.next().is_none())
        .ok_or_else(|| io::Error::other("expected an absolute empty output directory"))?;
    if !fs::symlink_metadata(&output)?.is_dir() || fs::read_dir(&output)?.next().is_some() {
        return Err(io::Error::other("visual audit requires an empty directory"));
    }
    let scratch = tempfile::tempdir()?;
    let (name, source) = if line {
        (
            "line-focus.blue",
            include_str!("../../audit/line-focus.blue"),
        )
    } else if properties {
        (
            "properties-audit.blue",
            include_str!("../../../../rust/fixtures/properties-audit.blue"),
        )
    } else if clips {
        (
            "clips-repeat-audit.blue",
            include_str!("../../../../rust/fixtures/clips-repeat-audit.blue"),
        )
    } else if orchestra {
        (
            "scheduled-piano-roll.blue",
            include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue"),
        )
    } else {
        ("sine.blue", if moves { mixer_moves::STUDY } else { SINE })
    };
    let panels = command == Some("--visual-audit");
    let fixture_sha256 = if properties || dialogs || restore || line || panels || permissions {
        blue_host::sha256_hex(source.as_bytes())
    } else {
        "-".to_owned()
    };
    let fixture = scratch.path().join(name);
    fs::write(&fixture, source)?;
    let mut manifest = tempfile::NamedTempFile::new_in(&output)?;
    writeln!(
        manifest,
        "scenario\tpanel\troute\twidth\theight\tzoom_percent\tscale\tpng_width\tpng_height\tsha256\tfixture_sha256"
    )?;
    let mut scenarios = vec![
        ("wide".to_owned(), 1200, 768, 100),
        ("small".to_owned(), 900, 650, 120),
    ];
    if properties {
        scenarios = vec![
            ("wide".into(), 1200, 900, 100),
            ("small".into(), 690, 780, 100),
        ];
    } else if permissions || defaults || completion || scripts || clips || midi {
        scenarios = vec![
            ("wide".into(), 1200, 900, 100),
            ("small".into(), 900, 768, 100),
        ];
    }
    if dialogs {
        scenarios.push(("small-100".into(), 900, 650, 100));
    }
    if moves {
        scenarios.extend([
            ("wide-focus".into(), 1440, 900, 100),
            ("small-focus".into(), 900, 650, 120),
            ("wide-send".into(), 1200, 768, 100),
            ("small-send".into(), 900, 650, 120),
        ]);
    }
    if extended {
        scenarios.clear();
        for (name, width, height) in [("wide", 1200, 768), ("small", 900, 650)] {
            for zoom in [50, 100, 200, 300] {
                scenarios.push((format!("{name}-{zoom}"), width, height, zoom));
            }
        }
    }
    for (scenario, width, height, percent) in scenarios {
        let folder = output.join(format!("gpui-{scenario}"));
        fs::create_dir(&folder)?;
        let mut record = |name: &str, route: &str, scale: f32, w: u32, h: u32| {
            let fixture_sha256 = if name == "Welcome" || (permissions && name != "Properties") {
                "-"
            } else {
                fixture_sha256.as_str()
            };
            let sha256 = blue_host::sha256_file_hex(&folder.join(format!("{name}.png")))?;
            writeln!(
                manifest,
                "{scenario}\t{name}\t{route}\t{width}\t{height}\t{percent}\t{scale}\t{w}\t{h}\t{sha256}\t{fixture_sha256}"
            )
        };
        let profile = scratch.path().join(&scenario);
        fs::write(&profile, format!("{percent}\n"))?;
        let saved = zoom::preferences::Preferences::at(profile);
        assert_eq!(saved.1.percent(), percent);
        if extended {
            println!("BLUE-SCENARIO\t{scenario}");
        }
        let mut app = gpui::VisualTestAppContext::with_asset_source(
            gpui::platform::current_platform(true),
            Arc::new(assets::AllAssets),
        );
        let viewport = size(px(width as f32), px(height as f32));
        app.update(|cx| {
            cx.set_global(Audit {
                home: scratch.path().to_owned(),
                routes: Vec::new(),
                viewport: extended.then_some(viewport),
            });
            configure(cx);
            if permissions {
                permissions::install(scratch.path(), cx);
            }
            zoom::install(cx, Some(saved));
        });
        if moves {
            use mixer_moves::Study;
            let study = if scenario.ends_with("-focus") {
                Study::Focus
            } else if scenario.ends_with("-send") {
                Study::Send
            } else {
                Study::Move
            };
            let fixture = if study == Study::Focus {
                let file = scratch.path().join("chains.blue");
                fs::write(
                    &file,
                    include_str!("../../../../rust/fixtures/mixer-insert-study.blue"),
                )?;
                file
            } else if study == Study::Send {
                let file = scratch.path().join("send.blue");
                fs::write(
                    &file,
                    mixer_moves::SEND_STUDY.replacen(
                        "<mixer>",
                        "<mixer><enableMeters>true</enableMeters>",
                        1,
                    ),
                )?;
                file
            } else {
                fixture.clone()
            };
            let (window, shell) = mount(
                &mut app,
                viewport,
                ProjectEditor::open(fixture.clone(), true).into(),
            )?;
            activate(&mut app, window, &shell, PanelKey::Mixer)?;
            mixer_moves::capture(
                &mut app,
                window,
                &shell,
                &folder,
                study,
                |name, scale, w, h| record(name, "mixer-move", scale, w, h),
            )?;
            app.update_window(window, |_, window, _| window.remove_window())
                .map_err(io::Error::other)?;
            app.run_until_parked();
            app.update(zoom::finish_writes);
            continue;
        }
        let mut baseline_pixels = None;
        let mut visits = std::collections::BTreeSet::new();
        let preferences = scratch.path().join(format!("layout-{scenario}"));
        let layout = preferences.join("workbench-project.json");
        let captures = if line {
            vec![samples::Sample::LineFocus]
        } else if restore {
            // Each viewport gets a new profile. Never install the normal preferences directory.
            fs::create_dir(&preferences)?;
            fs::write(&layout, b"{")?;
            app.update(|cx| super::preferences::storage::install(cx, Some(preferences)));
            vec![samples::Sample::InvalidLayout]
        } else if dialogs {
            dialogs::Case::ALL.map(samples::Sample::Study).to_vec()
        } else if properties {
            [false, true].map(samples::Sample::Properties).to_vec()
        } else if clips {
            [false, true].map(samples::Sample::Clips).to_vec()
        } else if midi {
            midi::Case::ALL.map(samples::Sample::Midi).to_vec()
        } else if scripts {
            [false, true].map(samples::Sample::Script).to_vec()
        } else if completion {
            [false, true].map(samples::Sample::Completion).to_vec()
        } else if defaults {
            [false, true].map(samples::Sample::ProjectDefaults).to_vec()
        } else if permissions {
            permissions::Case::ALL
                .map(samples::Sample::Permissions)
                .to_vec()
        } else if orchestra {
            vec![
                samples::Sample::OrchestraBody(false),
                samples::Sample::OrchestraBody(true),
            ]
        } else if assignment {
            vec![
                samples::Sample::Assignment(false),
                samples::Sample::Assignment(true),
            ]
        } else {
            samples::samples(extended, percent).collect()
        };
        for sample in captures {
            let (name, route) = sample.label();
            let (window, owner) = sample.open(&mut app, viewport, &fixture)?;
            if extended {
                // The optional paint probe consumes only this synchronous draw.
                // Neither the markers nor the probe include any document text.
                app.update_window(window, |_, window, cx| {
                    window.refresh();
                    println!("BLUE-BEGIN\t{scenario}\t{name}");
                    window.draw(cx).clear(cx);
                    println!("BLUE-END");
                })
                .map_err(io::Error::other)?;
            }
            let (actual, scale) = app
                .update_window(window, |_, window, _| {
                    let actual_zoom = crate::style::scale(window.rem_size()) * 100.;
                    assert!(
                        (actual_zoom - f32::from(percent)).abs() < 0.01,
                        "{scenario}/{name} applied zoom {actual_zoom}"
                    );
                    (window.viewport_size(), window.scale_factor())
                })
                .map_err(io::Error::other)?;
            assert_eq!(actual, viewport, "{scenario}/{name} viewport");
            let image = app.capture_screenshot(window).map_err(io::Error::other)?;
            let (w, h) = image.dimensions();
            assert_eq!(
                (w, h),
                (
                    (width as f32 * scale).round() as u32,
                    (height as f32 * scale).round() as u32
                ),
                "{scenario}/{name} pixels"
            );
            assert!(
                image.pixels().any(|pixel| pixel != image.get_pixel(0, 0)),
                "{scenario}/{name} blank"
            );
            if matches!(sample, samples::Sample::Study(dialogs::Case::Color)) {
                dialogs::assert_orange_focus(image.as_raw(), w, scale);
            }
            if extended
                || properties
                || assignment
                || orchestra
                || permissions
                || defaults
                || scripts
                || completion
                || clips
                || midi
            {
                match sample {
                    samples::Sample::Permissions(permissions::Case::JavaScript)
                    | samples::Sample::Panel(PanelKey::Score)
                    | samples::Sample::Midi(
                        midi::Case::Settings(false) | midi::Case::Preview(false),
                    )
                    | samples::Sample::Clips(false)
                    | samples::Sample::Script(false)
                    | samples::Sample::Completion(false)
                    | samples::Sample::Properties(false)
                    | samples::Sample::ProjectDefaults(false)
                    | samples::Sample::OrchestraBody(false)
                    | samples::Sample::Assignment(false) => {
                        baseline_pixels = Some(image.as_raw().clone())
                    }
                    samples::Sample::Permissions(_)
                    | samples::Sample::Notification
                    | samples::Sample::Recovered
                    | samples::Sample::Midi(
                        midi::Case::Settings(true) | midi::Case::Preview(true),
                    )
                    | samples::Sample::Clips(true)
                    | samples::Sample::Script(true)
                    | samples::Sample::Completion(true)
                    | samples::Sample::Properties(true)
                    | samples::Sample::ProjectDefaults(true)
                    | samples::Sample::OrchestraBody(true)
                    | samples::Sample::Assignment(true) => {
                        let baseline = baseline_pixels.as_ref().expect("baseline captured first");
                        let changed = image
                            .as_raw()
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(baseline.as_chunks::<4>().0.iter())
                            .filter(|(a, b)| a != b)
                            .take(32)
                            .count();
                        assert_eq!(
                            changed, 32,
                            "{scenario}/{name} indistinguishable from baseline"
                        );
                    }
                    _ => {}
                }
            }
            let png = tempfile::Builder::new()
                .suffix(".png")
                .tempfile_in(&folder)?;
            image.save(png.path()).map_err(io::Error::other)?;
            png.persist_noclobber(folder.join(format!("{name}.png")))?;
            record(name, route, scale, w, h)?;
            for handle in std::iter::once(window).chain(owner) {
                app.update_window(handle, |_, window, _| window.remove_window())
                    .map_err(io::Error::other)?;
            }
            app.run_until_parked();
            assert!(visits.insert(name), "duplicate visit {scenario}/{name}");
        }
        if extended {
            for name in PanelKey::ALL.map(PanelKey::name).into_iter().chain([
                "Welcome",
                "Popup",
                "ProjectMenu",
                "Dialog",
                "Notification",
                "ReadOnly",
                "Failed",
                "Recovered",
                "Detached",
            ]) {
                assert!(visits.contains(name), "missing visit {scenario}/{name}");
            }
        } else if line {
            assert_eq!(visits.len(), 1);
        } else if restore {
            app.update(|cx| super::preferences::storage::install(cx, None));
            assert_eq!(fs::read(&layout)?, b"{");
        } else if dialogs {
            assert_eq!(visits.len(), dialogs::Case::ALL.len());
        } else if midi {
            assert_eq!(visits.len(), midi::Case::ALL.len());
        } else if permissions {
            assert_eq!(visits.len(), permissions::Case::ALL.len());
            app.read(|cx| assert!(crate::script_permission::store::entries(cx).is_empty()));
        } else if properties
            || assignment
            || orchestra
            || defaults
            || completion
            || scripts
            || clips
        {
            assert_eq!(visits.len(), 2, "{scenario} paired comparison");
        } else {
            assert_eq!(visits.len(), 27, "{scenario} route count");
        }
        app.update(zoom::finish_writes);
    }
    if properties || orchestra || clips || dialogs || restore || line || panels {
        assert_eq!(fs::read_to_string(&fixture)?, source);
    }
    manifest.persist_noclobber(output.join("capture.tsv"))?;
    Ok(true)
}

fn mount(
    app: &mut gpui::VisualTestAppContext,
    viewport: Size<Pixels>,
    input: Input,
) -> io::Result<(AnyWindowHandle, Entity<Workbench>)> {
    let mut shell = None;
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let view = cx.new(|cx| Workbench::new(input, window, cx));
            shell = Some(view.clone());
            let content = document_content(view, cx);
            cx.new(|cx| gpui::component::Root::new(content, window, cx))
        })
        .map_err(io::Error::other)?;
    let window = handle.into();
    let shell = shell.expect("mounted workbench");
    app.run_until_parked();
    Ok((window, shell))
}

fn mount_properties(
    app: &mut VisualTestAppContext,
    viewport: Size<Pixels>,
    project: Entity<ProjectEditor>,
    shell: &Entity<Workbench>,
    prepare: impl FnOnce(&mut super::project_properties::ProjectProperties),
) -> io::Result<AnyWindowHandle> {
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let view = cx.new(|cx| {
                let mut page = super::project_properties::ProjectProperties::new(
                    project,
                    shell.downgrade(),
                    cx,
                );
                prepare(&mut page);
                page
            });
            let content = document_content(view, cx);
            cx.new(|cx| gpui::component::Root::new(content, window, cx))
        })
        .map_err(io::Error::other)?;
    app.run_until_parked();
    Ok(handle.into())
}

fn activate(
    app: &mut gpui::VisualTestAppContext,
    window: AnyWindowHandle,
    shell: &Entity<Workbench>,
    key: PanelKey,
) -> io::Result<()> {
    app.update_window(window, |_, window, cx| {
        window.activate_window();
        if matches!(key, PanelKey::Properties | PanelKey::ScoreEditor) {
            let super::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("missing sine project");
            };
            let project = project.clone();
            project.update(cx, |project, cx| {
                let targets = project
                    .history()
                    .expect("editable sine project")
                    .document()
                    .score_targets();
                let [phrase] = targets.as_slice() else {
                    panic!("expected a single sine phrase")
                };
                project.accept_selection(&Target::Scores(vec![phrase.id.clone()]), window, cx);
                assert_eq!(project.score_selection(), std::slice::from_ref(&phrase.id));
            });
        }
    })
    .map_err(io::Error::other)?;
    app.run_until_parked();
    app.update(|cx| cx.global_mut::<Audit>().routes.clear());
    if let Some(shortcut) = key.shortcut() {
        app.simulate_keystrokes(window, shortcut);
    } else {
        app.update_window(window, |_, window, cx| {
            window.dispatch_action(key.action(), cx)
        })
        .map_err(io::Error::other)?;
    }
    app.run_until_parked();
    app.read(|cx| {
        // A pane can already be visible before the command, so active alone
        // does not prove the binding reached the correct Window action.
        assert_eq!(cx.global::<Audit>().routes, [key], "route for {key:?}");
        let owner = shell.read(cx);
        let pane = owner.pane_for(key, cx).expect("registered project pane");
        assert!(
            owner.active_panel(pane.entity_id().into(), cx),
            "inactive {key:?}"
        );
    });
    Ok(())
}
