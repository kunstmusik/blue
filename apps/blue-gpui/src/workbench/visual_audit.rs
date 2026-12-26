//! Opt-in macOS capture using GPUI's native offscreen windows on the main thread.
//! Only install in-memory application defaults and a temporary zoom profile.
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
    pub(super) routes: Vec<PanelKey>,
}
impl Global for Audit {}

pub(crate) fn run_if_requested() -> io::Result<bool> {
    let mut args = env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--visual-audit")) {
        return Ok(false);
    }
    let output = args
        .next()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute() && args.next().is_none())
        .ok_or_else(|| io::Error::other("expected --visual-audit /absolute/empty/directory"))?;
    if !fs::symlink_metadata(&output)?.is_dir() || fs::read_dir(&output)?.next().is_some() {
        return Err(io::Error::other("visual audit requires an empty directory"));
    }
    let scratch = tempfile::tempdir()?;
    let fixture = scratch.path().join("sine.blue");
    fs::write(&fixture, SINE)?;
    let mut manifest = tempfile::NamedTempFile::new_in(&output)?;
    writeln!(
        manifest,
        "scenario\tpanel\troute\twidth\theight\tzoom_percent\tscale\tpng_width\tpng_height"
    )?;
    for (scenario, width, height, percent) in [("wide", 1200, 768, 100), ("small", 900, 650, 120)] {
        let folder = output.join(format!("gpui-{scenario}"));
        fs::create_dir(&folder)?;
        let profile = scratch.path().join(scenario);
        fs::write(&profile, format!("{percent}\n"))?;
        let saved = zoom::preferences::Preferences::at(profile);
        assert_eq!(saved.1.percent(), percent);
        let mut app = gpui::VisualTestAppContext::with_asset_source(
            gpui::platform::current_platform(true),
            Arc::new(assets::AllAssets),
        );
        app.update(|cx| {
            cx.set_global(Audit {
                home: scratch.path().to_owned(),
                routes: Vec::new(),
            });
            configure(cx);
            zoom::install(cx, Some(saved));
        });
        let viewport = size(px(width as f32), px(height as f32));
        let mut count = 0;
        let panels = PanelKey::ALL.into_iter().filter(|key| {
            !matches!(
                key,
                PanelKey::Source | PanelKey::Generated | PanelKey::LibraryItem
            )
        });
        for key in std::iter::once(None).chain(panels.map(Some)) {
            let (window, name, route) = if let Some(key) = key {
                let window = activate(&mut app, viewport, &fixture, key)?;
                (window, key.name(), key.shortcut().unwrap_or("action"))
            } else {
                let welcome = app
                    .open_offscreen_window(viewport, |window, cx| {
                        let view = cx.new(|cx| Welcome::new(window, cx));
                        let content = document_content(view, cx);
                        cx.new(|cx| gpui::component::Root::new(content, window, cx))
                    })
                    .map_err(io::Error::other)?;
                app.run_until_parked();
                (welcome.into(), "Welcome", "startup")
            };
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
            let png = tempfile::Builder::new()
                .suffix(".png")
                .tempfile_in(&folder)?;
            image.save(png.path()).map_err(io::Error::other)?;
            png.persist_noclobber(folder.join(format!("{name}.png")))?;
            writeln!(
                manifest,
                "{scenario}\t{name}\t{route}\t{width}\t{height}\t{percent}\t{scale}\t{w}\t{h}"
            )?;
            app.update_window(window, |_, window, _| window.remove_window())
                .map_err(io::Error::other)?;
            app.run_until_parked();
            count += 1;
        }
        assert_eq!(count, 27, "{scenario} route count");
        app.update(zoom::finish_writes);
    }
    manifest.persist_noclobber(output.join("capture.tsv"))?;
    Ok(true)
}

fn activate(
    app: &mut gpui::VisualTestAppContext,
    viewport: Size<Pixels>,
    fixture: &Path,
    key: PanelKey,
) -> io::Result<AnyWindowHandle> {
    let project = ProjectEditor::open(fixture.to_owned(), true);
    let targets = project
        .history()
        .expect("editable sine project")
        .document()
        .score_targets();
    let [phrase] = targets.as_slice() else {
        panic!("expected a single sine phrase")
    };
    let mut shell = None;
    let handle = app
        .open_offscreen_window(viewport, |window, cx| {
            let view = cx.new(|cx| Workbench::new(Input::from(project), window, cx));
            shell = Some(view.clone());
            let content = document_content(view, cx);
            cx.new(|cx| gpui::component::Root::new(content, window, cx))
        })
        .map_err(io::Error::other)?;
    let window = handle.into();
    let shell = shell.expect("mounted workbench");
    app.run_until_parked();
    app.update_window(window, |_, window, cx| {
        window.activate_window();
        if matches!(key, PanelKey::Properties | PanelKey::ScoreEditor) {
            let super::Playback::Project(project) = &shell.read(cx).playback else {
                panic!("missing sine project");
            };
            let project = project.clone();
            project.update(cx, |project, cx| {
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
    Ok(window)
}
