#[path = "files.rs"]
pub(crate) mod files;
#[path = "orchestra.rs"]
mod orchestra;
use orchestra::Orchestra;
#[path = "timeline.rs"]
mod timeline;
use timeline::{PickScore, Timeline};

use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::Player,
    panels::{Output, ScoreEditor, Syntax},
    project::{Command, Preview, Unavailable},
};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon,
        button::{Button, ButtonVariants},
        dock::*,
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

struct Pane {
    title: &'static str,
    focus: FocusHandle,
    content: AnyView,
}

impl EventEmitter<PanelEvent> for Pane {}
impl Focusable for Pane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl BasePanel for Pane {
    fn panel_name(&self) -> &'static str {
        self.title
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
}
impl Panel for Pane {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title
    }
    fn inner_padding(&self, _: &App) -> bool {
        false
    }
    fn zoom_control(&self, _: &App) -> Option<PanelControl> {
        Some(PanelControl::Toolbar)
    }
}
impl Render for Pane {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .text_size(rems(13. / 16.))
            .when(
                self.content.entity_type() == std::any::TypeId::of::<Unavailable>()
                    || self.content.entity_type() == std::any::TypeId::of::<Timeline>()
                    || self.content.entity_type() == std::any::TypeId::of::<ScoreEditor>()
                    || self.content.entity_type() == std::any::TypeId::of::<Orchestra>(),
                |el| el.track_focus(&self.focus),
            )
            .child(self.content.clone())
    }
}

fn pane(title: &'static str, view: impl Into<AnyView>, cx: &mut App) -> Entity<Pane> {
    cx.new(|cx| Pane {
        title,
        content: view.into(),
        focus: cx.focus_handle(),
    })
}

enum Playback {
    SourceOnly(Entity<Source>),
    Editor(Entity<Source>, Option<PathBuf>),
    Project(Entity<Preview>),
}

const TOOLBAR_HEIGHT_REM: f32 = 65. / 16.;
const DOCK_CONTROLS: [(&str, IconName, DockPlacement); 2] = [
    ("Bottom dock", IconName::PanelBottom, DockPlacement::Bottom),
    ("Right dock", IconName::PanelRight, DockPlacement::Right),
];

struct ProjectControls {
    status: &'static str,
    buttons: [(&'static str, Command<'static>, bool, &'static str); 5],
}

// The kit stores absolute dock sizes. Keep the desired extent separate from
// its constrained projection, so a round trip never scales a rounded result.
struct DockExtent {
    placement: DockPlacement,
    desired: Pixels,
    resized_at: Option<f32>,
    applied: Option<Pixels>,
}

impl DockExtent {
    fn new(placement: DockPlacement, desired: f32) -> Self {
        Self {
            placement,
            desired: px(desired),
            resized_at: None,
            applied: None,
        }
    }
}

pub struct Workbench {
    extents: [DockExtent; 2],
    geometry: Option<(Size<Pixels>, f32)>,
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    playback: Playback,
    player: Entity<Player>,
    output: PanelId,
    picking: bool,
    focus: FocusHandle,
}

impl Workbench {
    pub fn new(input: Input, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (area, skin) = DockSkin::dock_area("blue", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        let mut center = vec![];
        let mut bottom = vec![];
        let mut right = vec![];
        let playback = match input {
            Input::Project(preview) => {
                preview.identify(window);
                let preview = cx.new(|cx| {
                    let mut preview = *preview;
                    preview.reset_draft(window, cx);
                    preview
                });
                if let Some(history) = preview.read(cx).history.as_ref() {
                    // Only text edits are supported. The document's placements and IDs
                    // stay fixed for the lifetime of this workbench.
                    let groups = history.document().score_timeline();
                    let score = cx.new(|cx| Timeline::new(preview.clone(), groups, cx));
                    cx.subscribe_in(&score, window, |this, _, event: &PickScore, window, cx| {
                        let Playback::Project(preview) = &this.playback else {
                            return;
                        };
                        preview.update(cx, |p, cx| {
                            p.request_switch(
                                crate::project::Target::Score(event.0.clone()),
                                window,
                                cx,
                            )
                        });
                    })
                    .detach();
                    center.push(pane("Score", score, cx));
                    let orchestra = cx.new(|cx| Orchestra::new(preview.clone(), cx));
                    center.push(pane("Orchestra", orchestra, cx));
                    let score_panel = preview.read(cx).selected_score().is_some().then(|| {
                        let editor = cx.new(|cx| ScoreEditor::new(preview.clone(), cx));
                        let editor = pane("Score Object Editor", editor, cx);
                        let id = PanelId::from(editor.entity_id());
                        bottom.push(editor);
                        id
                    });
                    cx.subscribe_in(
                        &preview,
                        window,
                        move |this, preview, event: &crate::project::Selection, window, cx| {
                            if event.apply {
                                this.project_command(Command::Apply, window, cx);
                                if preview.read(cx).pending(cx) {
                                    return;
                                }
                            }
                            if matches!(event.target, crate::project::Target::Score(_))
                                && let Some(editor) = score_panel
                            {
                                this.show_panel(this.groups[1].1[0].entity_id().into(), window, cx);
                                this.show_panel(editor, window, cx);
                            }
                            preview.update(cx, |p, cx| p.accept_selection(event, window, cx));
                        },
                    )
                    .detach();
                    cx.observe_in(&preview, window, |_, project, window, cx| {
                        let p = project.read(cx);
                        window.set_window_edited(
                            p.pending(cx) || p.history.as_ref().is_some_and(|h| h.dirty()),
                        );
                        cx.notify();
                    })
                    .detach();
                }
                let tab = cx.new(|cx| Self::project_pane(&preview, window, cx));
                center.push(tab);
                window.focus(&Focusable::focus_handle(&center[0], cx), cx);
                right.push(pane("Project details", preview.clone(), cx));
                Playback::Project(preview)
            }
            Input::Editor {
                name,
                text,
                directory,
            } => {
                window.set_window_title(&format!("{name}  —  Blue"));
                let playable = std::path::Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("csd"));
                let source = cx.new(|cx| Source::new(name, text, window, cx));
                let focus = source.read(cx).editor.focus_handle(cx);
                window.focus(&focus, cx);
                center.push(cx.new(|_| Pane {
                    title: if playable { "CSD" } else { "Source" },
                    focus,
                    content: source.clone().into(),
                }));
                let syntax = cx.new(|cx| {
                    cx.observe(&source, |_, _, cx| cx.notify()).detach();
                    Syntax(source.clone())
                });
                bottom.push(pane("Syntax", syntax, cx));
                if playable {
                    Playback::Editor(source, directory)
                } else {
                    Playback::SourceOnly(source)
                }
            }
        };
        let player = cx.new(|cx| {
            cx.on_app_quit(|this: &mut Player, cx| {
                this.stop();
                let jobs = this.generation.clone();
                cx.background_executor().spawn(async move {
                    // Wait for cancellation cleanup within GPUI's quit budget.
                    // The helper also watches its parent in case of abrupt exit.
                    drop(jobs.lock());
                })
            })
            .detach();
            Player::default()
        });
        cx.observe(&player, |_, _, cx| cx.notify()).detach();
        let output = cx.new(|cx| {
            cx.observe(&player, |_, _, cx| cx.notify()).detach();
            Output(player.clone())
        });
        let output_pane = pane("Output", output, cx);
        let output = PanelId::from(output_pane.entity_id());
        bottom.push(output_pane);
        let groups = [
            (DockPlacement::Center, center),
            (DockPlacement::Right, right),
            (DockPlacement::Bottom, bottom),
        ];
        let mut this = Self {
            extents: Self::default_extents(&playback, cx),
            geometry: None,
            area,
            groups,
            playback,
            player,
            output,
            picking: false,
            focus: cx.focus_handle(),
        };
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |s, cx| s.should_close(window, cx))
                .unwrap_or(true)
        });
        cx.on_focus_lost(window, |s, window, cx| {
            // The previous focus handle may still be alive inside a hidden dock.
            window.focus(&s.focus, cx);
            window.defer(cx, |window, _| window.refresh());
        })
        .detach();
        this.layout(window, cx);
        this
    }

    // Keep each view alive across moves and resets, including its local undo stack.
    fn layout(&mut self, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for (placement, group) in &self.groups {
                if group.is_empty() {
                    area.remove_dock(*placement, window, cx);
                    continue;
                }
                let mut tabs = DockLayout::tabs();
                for pane in group {
                    tabs = tabs.panel_view(panel_handle(pane.clone()), cx);
                }
                area.set_dock(*placement, tabs, window, cx);
            }
            for (placement, _) in &self.groups[1..] {
                if area.has_dock(*placement) && !area.is_dock_open(*placement) {
                    area.toggle_dock(*placement, window, cx);
                }
            }
        });
        self.extents = Self::default_extents(&self.playback, cx);
        self.geometry = None;
        self.reflow(window, cx);
    }

    fn default_extents(playback: &Playback, cx: &App) -> [DockExtent; 2] {
        [
            DockExtent::new(DockPlacement::Right, 310.),
            DockExtent::new(
                DockPlacement::Bottom,
                match playback {
                    Playback::Project(p) if p.read(cx).selected_score().is_some() => 245.,
                    Playback::Project(_) => 175.,
                    _ => 275.,
                },
            ),
        ]
    }

    fn reflow(&mut self, window: &mut Window, cx: &mut App) {
        let viewport = window.viewport_size();
        let scale = window.rem_size() / px(16.);
        let previous = self.geometry.replace((viewport, scale));
        if previous == self.geometry {
            return;
        }
        let old_scale = previous.map_or(scale, |(_, factor)| factor);
        self.area.update(cx, |area, cx| {
            let height = (viewport.height - window.rem_size() * TOOLBAR_HEIGHT_REM).max(px(0.));
            // Kit's unscaled minimum is 100px. Reserve space for the editor
            // during edge drags too, without consuming a small viewport.
            let reserve = |available: Pixels| (px(100.) * scale).min(available * 0.5);
            area.set_center_min_size(size(reserve(viewport.width), reserve(height)), cx);
            for extent in &mut self.extents {
                let placement = extent.placement;
                let Some(actual) = area.dock_size(placement) else {
                    continue;
                };
                if extent.applied.is_some_and(|last| last != actual) {
                    // A user resize since the last projection becomes the new baseline.
                    extent.desired = actual;
                    extent.resized_at = Some(old_scale);
                }
                let available = if placement == DockPlacement::Right {
                    viewport.width
                } else {
                    height
                };
                // Default docks share the viewport evenly under pressure.
                // Preserve larger user drags and restore exact sizes at their original scale.
                let projected = match extent.resized_at {
                    Some(at) => (extent.desired * (scale / at)).min(available - reserve(available)),
                    None => (extent.desired * scale).min(available * 0.5),
                };
                area.set_dock_size(placement, projected, window, cx);
                extent.applied = area.dock_size(placement);
            }
        });
    }

    fn project_pane(preview: &Entity<Preview>, window: &mut Window, cx: &mut App) -> Pane {
        if let Some(csd) = preview.read(cx).csd.clone() {
            let source = cx.new(|cx| Source::generated(&csd, window, cx));
            Pane {
                title: "Generated CSD",
                focus: source.read(cx).editor.focus_handle(cx),
                content: source.into(),
            }
        } else {
            let error = cx.new(|_| Unavailable(preview.clone()));
            Pane {
                title: if preview.read(cx).java_enabled() {
                    "Generated CSD"
                } else {
                    "Project error"
                },
                focus: cx.focus_handle(),
                content: error.into(),
            }
        }
    }

    fn project_command(&mut self, cmd: Command<'_>, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(preview) = &self.playback else {
            return;
        };
        if matches!(cmd, Command::Save) {
            if self.picking {
                return;
            }
            if preview.read(cx).path.is_none() {
                self.save_as(window, cx);
                return;
            }
        }
        let changed = preview.update(cx, |p, cx| {
            p.command(
                cmd,
                |cx| {
                    self.player.update(cx, |player, cx| {
                        player.stop();
                        cx.notify();
                    });
                },
                window,
                cx,
            )
        });
        if matches!(cmd, Command::Apply | Command::Save | Command::SaveAs(_))
            && !preview.read(cx).message.is_empty()
        {
            let message = preview.read(cx).message.clone();
            files::alert(&message, window, cx);
        }
        if changed {
            self.update_project_pane(window, cx);
        }
        cx.notify();
    }

    fn update_project_pane(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Playback::Project(preview) = &self.playback {
            // The generated tab is always last in the default project layout,
            // even if the user has dragged it elsewhere.
            let tab = self.groups[0].1.last().unwrap();
            let focused = Focusable::focus_handle(tab, cx).is_focused(window);
            tab.update(cx, |pane, cx| {
                *pane = Self::project_pane(preview, window, cx);
                cx.notify();
            });
            if focused {
                window.focus(&Focusable::focus_handle(tab, cx), cx);
            }
        }
        cx.notify();
    }

    fn project_controls(&self, cx: &App) -> Option<ProjectControls> {
        let Playback::Project(preview) = &self.playback else {
            return None;
        };
        let p = preview.read(cx);
        let h = p.history.as_ref()?;
        let pending = p.pending(cx);
        let buttons = [
            ("Apply", Command::Apply, pending, "Apply project edits"),
            ("Discard", Command::Discard, pending, "Discard draft"),
            (
                "Undo",
                Command::Undo,
                !pending && h.undo_label().is_some(),
                h.undo_label().unwrap_or("Undo"),
            ),
            (
                "Redo",
                Command::Redo,
                !pending && h.redo_label().is_some(),
                h.redo_label().unwrap_or("Redo"),
            ),
            (
                "Save",
                Command::Save,
                pending || h.dirty() || p.path.is_none(),
                "Apply and save project",
            ),
        ];
        Some(ProjectControls {
            status: if pending {
                "Draft"
            } else if h.dirty() {
                "Unsaved"
            } else if p.path.is_none() {
                "Untitled"
            } else {
                "Saved"
            },
            buttons,
        })
    }

    fn overflow(&self, include_file_menu: bool, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shell = cx.weak_entity();
        control("More actions", IconName::Ellipsis).dropdown_menu(move |menu, window, cx| {
            let Some(entity) = shell.upgrade() else {
                return menu;
            };
            let this = entity.read(cx);
            let mut menu = menu
                .scrollable(true)
                .max_w(window.viewport_size().width * 0.95)
                .max_h(window.viewport_size().height * 0.6);
            if let Some(project) = this.project_controls(cx) {
                menu = menu.item(PopupMenuItem::label(project.status));
                for (label, cmd, enabled, _) in project.buttons {
                    let shell = shell.clone();
                    menu = menu.item(PopupMenuItem::new(label).disabled(!enabled).on_click(
                        move |_, window, cx| {
                            _ = shell.update(cx, |s, cx| s.project_command(cmd, window, cx));
                        },
                    ));
                }
            }
            if include_file_menu {
                menu = files::entries(menu, this.project_controls(cx).is_some()).separator();
            }
            let output = shell.clone();
            menu = menu.item(
                PopupMenuItem::new(format!("Output · {}", this.player.read(cx).status())).on_click(
                    move |_, window, cx| {
                        _ = output.update(cx, |s, cx| s.show_output(window, cx));
                    },
                ),
            );
            for (title, _, placement) in DOCK_CONTROLS {
                if this.area.read(cx).has_dock(placement) {
                    let area = this.area.downgrade();
                    menu = menu.item(PopupMenuItem::new(title).on_click(move |_, window, cx| {
                        _ = area.update(cx, |a, cx| a.toggle_dock(placement, window, cx));
                    }));
                }
            }
            let reset = shell.clone();
            menu.item(
                PopupMenuItem::new("Reset layout").on_click(move |_, window, cx| {
                    _ = reset.update(cx, |s, cx| s.layout(window, cx));
                }),
            )
        })
    }

    fn finish_java(
        &self,
        token: &std::sync::Arc<std::sync::atomic::AtomicBool>,
        result: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        start: impl FnOnce(&mut Player, &str, Option<&std::path::Path>, &mut Context<Player>),
    ) {
        let Playback::Project(preview) = &self.playback else {
            return;
        };
        let current = self.player.update(cx, |player, cx| {
            if !player.finish_preparation(token, &result) {
                return false;
            }
            if let Ok(csd) = &result {
                let dir = preview.read(cx).directory().map(PathBuf::from);
                start(player, csd, dir.as_deref(), cx);
            }
            cx.notify();
            true
        });
        if current {
            preview.update(cx, |p, cx| {
                p.generated(Some(&result));
                cx.notify();
            });
            self.update_project_pane(window, cx);
        }
    }

    fn toggle_csd(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.player.read(cx).active()
            && let Playback::Project(preview) = &self.playback
            && let Some((config, document)) = preview.read(cx).java_snapshot()
        {
            preview.update(cx, |preview, cx| {
                preview.generated(None);
                cx.notify();
            });
            self.update_project_pane(window, cx);
            let token = self.player.update(cx, |player, cx| {
                cx.notify();
                player.prepare()
            });
            let options = blue_host::Options {
                java: Some(config),
                cancelled: token.clone(),
                ..Default::default()
            };
            let jobs = self.player.read(cx).generation.clone();
            let worker = cx.background_executor().spawn(async move {
                let _guard = jobs
                    .lock()
                    .map_err(|_| "Java worker interrupted".to_string())?;
                blue_host::compile(&document, false, &options)
            });
            cx.spawn_in(window, async move |shell, cx| {
                let result = worker.await;
                _ = shell.update_in(cx, |shell, window, cx| {
                    shell.finish_java(&token, result, window, cx, Player::start);
                });
            })
            .detach();
            return;
        }
        self.player.update(cx, |player, cx| {
            if player.active() {
                player.stop();
                cx.notify();
            } else {
                match &self.playback {
                    Playback::SourceOnly(_) => {}
                    Playback::Editor(source, dir) => {
                        let text = source.read(cx).editor.read(cx).value();
                        player.start(&text, dir.as_deref(), cx);
                    }
                    Playback::Project(preview) => {
                        let preview = preview.read(cx);
                        if let Some(csd) = preview.csd.clone() {
                            let dir = preview.directory().map(PathBuf::from);
                            player.start(&csd, dir.as_deref(), cx);
                        }
                    }
                }
            }
        });
    }

    fn show_output(&self, window: &mut Window, cx: &mut App) {
        self.show_panel(self.output, window, cx);
    }

    fn show_panel(&self, panel: PanelId, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for place in [DockPlacement::Bottom, DockPlacement::Right] {
                if area
                    .layout(place)
                    .is_some_and(|tree| tree.contains_panel(panel))
                    && !area.is_dock_open(place)
                {
                    area.toggle_dock(place, window, cx);
                }
            }
            area.select_panel(panel, window, cx);
        });
    }
}

fn control(name: &'static str, icon: IconName) -> Button {
    Button::new(name)
        .icon(Icon::new(icon))
        .tooltip(name)
        .accessibility_label(name)
}

impl Render for Workbench {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.reflow(window, cx);
        let project = self.project_controls(cx);
        let available = window.viewport_size().width / window.rem_size();
        let compact = available < if project.is_some() { 69. } else { 41. };
        let narrow = available < 14.;
        // macOS already presents File in the system menu bar.
        let window_file_menu = !cfg!(target_os = "macos");
        let file_button = window_file_menu && available >= 18.;
        let editable = project.is_some();
        let player = self.player.read(cx);
        let (play_label, stop_label, blocked) = match &self.playback {
            Playback::SourceOnly(_) => ("Play CSD", "Stop CSD", true),
            Playback::Editor(..) => ("Play CSD", "Stop CSD", false),
            Playback::Project(preview) => (
                if preview.read(cx).java_enabled() {
                    "Run Java and play"
                } else {
                    "Play project"
                },
                "Stop project",
                preview.read(cx).csd.is_none() && !preview.read(cx).java_enabled(),
            ),
        };
        let play = if player.active() {
            stop_label
        } else {
            play_label
        };
        let audio = div()
            .flex()
            .gap_2()
            .items_center()
            .child(
                div().debug_selector(|| "blue-play".into()).child(
                    Button::new("play-csd")
                        .primary()
                        .disabled(blocked)
                        .icon(Icon::new(if player.active() {
                            IconName::Square
                        } else {
                            IconName::Play
                        }))
                        .accessibility_label(play)
                        .when(!compact, |b| b.label(play))
                        .tooltip(if matches!(self.playback, Playback::SourceOnly(_)) {
                            "Open a CSD or Blue project to play"
                        } else if matches!(&self.playback, Playback::Project(p) if p.read(cx).java_enabled()) {
                            "Play runs Java scripts with your permissions. Press again to stop."
                        } else if cfg!(target_os = "macos") {
                            "Run or stop CSD playback (⌘R)"
                        } else {
                            "Run or stop CSD playback (Ctrl+R)"
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.toggle_csd(window, cx))),
                ),
            )
            .when(!compact, |el| {
                el.child(
                    Button::new("engine-log")
                        .ghost()
                        .label(if blocked {
                            "Unavailable".into()
                        } else if player.failed {
                            "Failed · Output".into()
                        } else {
                            player.status()
                        })
                        .tooltip("Show blue-engine output")
                        .on_click(cx.listener(|this, _, window, cx| this.show_output(window, cx))),
                )
            });
        let toggles = div()
            .flex()
            .items_center()
            .gap_2()
            .children(
                DOCK_CONTROLS
                    .into_iter()
                    .filter(|(_, _, placement)| self.area.read(cx).has_dock(*placement))
                    .map(|(title, icon, placement)| {
                        control(title, icon).on_click(cx.listener(move |this, _, window, cx| {
                            this.area
                                .update(cx, |area, cx| area.toggle_dock(placement, window, cx));
                        }))
                    }),
            )
            .child(
                div().debug_selector(|| "blue-reset-layout".into()).child(
                    control("Reset layout", IconName::RotateCcw)
                        .on_click(cx.listener(|this, _, window, cx| this.layout(window, cx))),
                ),
            );
        div()
            .track_focus(&self.focus)
            .on_action(
                cx.listener(|this, _: &crate::OpenProject, window, cx| {
                    this.open_project(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &crate::CloseWindow, window, cx| {
                this.close(window, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::UndoProject, window, cx| {
                this.project_command(Command::Undo, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::RedoProject, window, cx| {
                this.project_command(Command::Redo, window, cx)
            }))
            .when(editable, |el| {
                el.on_action(cx.listener(|this, _: &crate::SaveProject, window, cx| {
                    this.project_command(Command::Save, window, cx)
                }))
                .on_action(cx.listener(
                    |this, _: &crate::SaveAsProject, window, cx| this.save_as(window, cx),
                ))
            })
            .on_action(cx.listener(|this, _: &crate::ApplyProject, window, cx| {
                this.project_command(Command::Apply, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleCsd, window, cx| this.toggle_csd(window, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_none()
                    .debug_selector(|| "blue-toolbar".into())
                    .h(rems(TOOLBAR_HEIGHT_REM))
                    .px(if narrow { rems(0.25) } else { rems(0.75) })
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .bg(rgb(0x16213e))
                    .when(file_button, |el| {
                        el.child(
                            div()
                                .debug_selector(|| "blue-file".into())
                                .child(files::button(editable)),
                        )
                    })
                    .child(audio)
                    .when_some(project.filter(|_| !compact), |el, project| {
                        el.child(
                            div()
                                .flex()
                                .gap_2()
                                .items_center()
                                .child(project.status)
                                .children(project.buttons.into_iter().map(
                                    |(label, cmd, enabled, tip)| {
                                        Button::new(label)
                                            .label(label)
                                            .tooltip(tip)
                                            .disabled(!enabled)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.project_command(cmd, window, cx)
                                            }))
                                    },
                                )),
                        )
                    })
                    .when_some(
                        match &self.playback {
                            Playback::Project(preview)
                                if !compact && preview.read(cx).history.is_none() =>
                            {
                                preview
                                    .read(cx)
                                    .path
                                    .as_deref()
                                    .and_then(std::path::Path::file_name)
                            }
                            _ => None,
                        },
                        |el, file| {
                            el.child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!("{}  ·  Read only", file.to_string_lossy())),
                            )
                        },
                    )
                    .child(
                        div()
                            .debug_selector(|| "blue-view".into())
                            .child(crate::zoom::view_menu(narrow, cx)),
                    )
                    .when(compact, |el| {
                        el.child(
                            div()
                                .debug_selector(|| "blue-more".into())
                                .child(self.overflow(window_file_menu && !file_button, cx)),
                        )
                    })
                    .when(!compact, |el| el.child(toggles)),
            )
            .child(div().min_h_0().flex_1().child(self.area.clone()))
    }
}

#[cfg(test)]
#[path = "docking_test.rs"]
mod docking_test;

#[cfg(test)]
#[path = "files_test.rs"]
mod files_test;

#[cfg(test)]
#[path = "orchestra_test.rs"]
mod orchestra_test;

#[cfg(test)]
#[path = "score_editor_test.rs"]
mod score_editor_test;

#[cfg(test)]
#[path = "zoom_test.rs"]
mod zoom_test;
