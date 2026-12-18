//! cargo run --locked --features zoom-probe -- --measure-zoom [restart-count]
//! Run on an idle, unlocked desktop. A frame callback after a correctly sized
//! paint includes scheduling delay, but does not measure physical scanout.
use crate::{Workbench, configure, open_input, zoom};
use gpui_kit::{self as gpui, *};
use std::{
    cell::Cell,
    env, fs, io,
    path::PathBuf,
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

const CHILD: &str = "BLUE_ZOOM_PROBE_DIRECTORY";

pub(crate) fn run_if_requested() -> io::Result<bool> {
    let mut args = env::args_os().skip(1);
    let flag = args.next();
    let timed = match flag.as_ref().and_then(|s| s.to_str()) {
        Some("--measure-zoom") => true,
        Some("--check-zoom-restarts") => false,
        _ => return Ok(false),
    };
    let count = args.next().unwrap_or_else(|| "100".into());
    let count: usize = count
        .to_str()
        .and_then(|n| n.parse().ok())
        .filter(|_| args.next().is_none())
        .ok_or_else(|| io::Error::other("expected an optional restart count"))?;
    if let Some(dir) = env::var_os(CHILD) {
        let dir = PathBuf::from(dir).canonicalize()?;
        if dir.parent() != Some(env::temp_dir().canonicalize()?.as_path())
            || !dir
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("blue-zoom-")
        {
            return Err(io::Error::other("invalid zoom probe directory"));
        }
        launch(dir.join("zoom-percent"), count, timed);
        return Ok(true);
    }

    let dir = tempfile::Builder::new().prefix("blue-zoom-").tempdir()?;
    let mut worst = 0;
    if timed {
        println!("restart,from_percent,to_percent,first_us,second_us");
    }
    for i in 0..=count {
        let output = Command::new(env::current_exe()?)
            .arg(flag.as_ref().unwrap())
            .arg(i.to_string())
            .env(CHILD, dir.path())
            .stderr(std::process::Stdio::inherit())
            .output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!("zoom launch {i} failed")));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        let (from, to) = levels(i);
        if fs::read_to_string(dir.path().join("zoom-percent"))?.trim() != to.to_string() {
            return Err(io::Error::other("zoom save missing at exit"));
        }
        if !timed {
            if !stdout.lines().any(|s| s == "startup-ok") {
                return Err(io::Error::other(format!("startup check {i} failed")));
            }
            continue;
        }
        let line = stdout
            .lines()
            .find_map(|line| line.strip_prefix("zoom-us "))
            .ok_or_else(|| io::Error::other(format!("zoom launch {i} failed: {stdout}")))?;
        let times: Vec<u128> = line.split(',').filter_map(|s| s.parse().ok()).collect();
        let [a, b] = times[..] else {
            return Err(io::Error::other("missing window timings"));
        };
        println!("{i},{from},{to},{a},{b}");
        worst = worst.max(a).max(b);
    }
    if !timed {
        eprintln!(
            "{count} restarts plus seed launch verified first paint in both windows, without timing"
        );
        return Ok(true);
    }
    eprintln!("{count} restarts plus seed launch, slowest window {worst} µs");
    if worst > 250_000 {
        return Err(io::Error::other("exceeded 250 ms"));
    }
    Ok(true)
}

fn levels(i: usize) -> (u16, u16) {
    let from = 100 + (i % 4) as u16 * 10;
    (from, if from == 130 { 100 } else { from + 10 })
}

fn launch(path: PathBuf, i: usize, timed: bool) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(15));
        eprintln!(
            "zoom launch {i} timed out. Completed stages {:?}",
            rx.try_iter().collect::<Vec<_>>()
        );
        std::process::exit(1);
    });
    gpui::application()
        .with_assets(assets::AllAssets)
        .run(move |cx| {
            configure(cx);
            zoom::install(cx, Some(zoom::preferences::Preferences::at(path)));
            let probe = Rc::new(Probe {
                tx,
                timed,
                levels: levels(i),
                painted: Default::default(),
                ready: Default::default(),
                start: Default::default(),
                times: Default::default(),
            });
            for index in 0..2 {
                let probe = probe.clone();
                let mut bounds = Bounds::centered(None, size(px(840.), px(600.)), cx);
                bounds.origin.x += px(if index == 0 { -96. } else { 96. });
                let options = WindowOptions {
                    focus: false,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                };
                gpui::open_window(options, cx, move |window, cx| {
                    let _ = probe.tx.send((index, "window"));
                    let workbench =
                        cx.new(|cx| Workbench::new(open_input(None).unwrap(), window, cx));
                    cx.new(|_| Measured {
                        workbench,
                        probe,
                        index,
                    })
                })
                .detach_and_log_err(cx);
            }
        });
}

struct Probe {
    timed: bool,
    tx: std::sync::mpsc::Sender<(usize, &'static str)>,
    levels: (u16, u16),
    painted: [Cell<bool>; 2],
    ready: Cell<usize>,
    start: Cell<Option<Instant>>,
    times: [Cell<Option<u128>>; 2],
}

struct Measured {
    workbench: Entity<Workbench>,
    probe: Rc<Probe>,
    index: usize,
}

impl Render for Measured {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let probe = self.probe.clone();
        let index = self.index;
        div().size_full().child(self.workbench.clone()).child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let (from, to) = probe.levels;
                    let start = probe.start.get();
                    let expected = if start.is_some() { to } else { from };
                    let rem = px(16. * (f32::from(expected) / 100.));
                    if start.is_none() && probe.painted[index].get() {
                        return;
                    }
                    if start.is_some() && window.rem_size() != rem {
                        return; // Intermediate frames are included in the elapsed time.
                    }
                    if zoom::percent(cx) != expected
                        || window.rem_size() != rem
                        || (f32::from(bounds.size.width) - f32::from(rem)).abs() > 0.51
                    {
                        eprintln!(
                            "window {index} expected {expected}%, got {:?} rem, {bounds:?}",
                            window.rem_size()
                        );
                        std::process::exit(1);
                    }
                    if probe.painted[index].replace(true) {
                        return;
                    }
                    let _ = probe.tx.send((
                        index,
                        if start.is_some() {
                            "changed paint"
                        } else {
                            "startup paint"
                        },
                    ));
                    if let Some(start) = start {
                        window.on_next_frame(move |window, cx| {
                            if !window.is_visible() {
                                hidden();
                            }
                            probe.times[index].set(Some(start.elapsed().as_micros()));
                            if let [Some(a), Some(b)] = probe.times.each_ref().map(Cell::get) {
                                println!("zoom-us {a},{b}");
                                cx.quit();
                            }
                        });
                    } else {
                        probe.ready.set(probe.ready.get() + 1);
                        if probe.ready.get() == 2 {
                            let handle = window.window_handle();
                            cx.spawn(async move |cx| {
                                if probe.timed {
                                    cx.background_executor()
                                        .timer(Duration::from_millis(250))
                                        .await;
                                    cx.update(|cx| {
                                        for w in cx.windows() {
                                            if !w
                                                .update(cx, |_, window, _| window.is_visible())
                                                .unwrap()
                                            {
                                                hidden();
                                            }
                                        }
                                    });
                                }
                                handle
                                    .update(cx, |_, window, cx| {
                                        let action: Box<dyn Action> = if to == 100 {
                                            Box::new(zoom::ActualSize)
                                        } else {
                                            Box::new(zoom::ZoomIn)
                                        };
                                        if probe.timed {
                                            for painted in &probe.painted {
                                                painted.set(false);
                                            }
                                            probe.start.set(Some(Instant::now()));
                                        }
                                        window.dispatch_action(action, cx);
                                        if !probe.timed {
                                            cx.defer(move |cx| {
                                                if zoom::percent(cx) == to {
                                                    println!("startup-ok");
                                                }
                                                cx.quit();
                                            });
                                        }
                                    })
                                    .unwrap();
                            })
                            .detach();
                        }
                    }
                },
            )
            .absolute()
            .size(rems(1.)),
        )
    }
}

fn hidden() -> ! {
    eprintln!(
        "Cannot time hidden GPUI windows. Keep both windows exposed on an awake, unlocked desktop."
    );
    std::process::exit(1);
}
