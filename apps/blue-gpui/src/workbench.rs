use crate::{
    Input, ToggleCsd,
    editor::Source,
    engine::Player,
    panels::{Output, Syntax},
    project::{Command, Preview, Unavailable},
};
use gpui_kit::{
    assets::IconName,
    component::{
        ActiveTheme, Disableable, Icon,
        button::{Button, ButtonVariants},
        dock::*,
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
            .text_size(px(13.))
            .when(
                self.content.entity_type() == std::any::TypeId::of::<Unavailable>(),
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
    SourceOnly,
    Editor(Entity<Source>, Option<PathBuf>),
    Project(Entity<Preview>),
}

pub struct Workbench {
    area: Entity<DockArea>,
    groups: [(DockPlacement, Vec<Entity<Pane>>); 3],
    playback: Playback,
    player: Entity<Player>,
    output: PanelId,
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
                let preview = cx.new(|cx| {
                    let mut preview = preview;
                    preview.reset_draft(window, cx);
                    preview
                });
                if preview.read(cx).history.is_some() {
                    cx.subscribe_in(
                        &preview,
                        window,
                        |this, preview, event: &crate::project::ApplyAndSelect, window, cx| {
                            this.project_command(Command::Apply, window, cx);
                            if !preview.read(cx).pending(cx) {
                                preview.update(cx, |p, cx| p.select(Some(&event.0), window, cx));
                            }
                        },
                    )
                    .detach();
                    cx.observe(&preview, |_, _, cx| cx.notify()).detach();
                    let [apply, save, undo, redo, close] = if cfg!(target_os = "macos") {
                        [
                            "cmd-enter",
                            "cmd-s",
                            "cmd-alt-z",
                            "cmd-alt-shift-z",
                            "cmd-w",
                        ]
                    } else {
                        [
                            "ctrl-enter",
                            "ctrl-s",
                            "ctrl-alt-z",
                            "ctrl-alt-shift-z",
                            "ctrl-w",
                        ]
                    };
                    cx.bind_keys([
                        KeyBinding::new(apply, crate::ApplyProject, None),
                        KeyBinding::new(save, crate::SaveProject, None),
                        KeyBinding::new(undo, crate::UndoProject, None),
                        KeyBinding::new(redo, crate::RedoProject, None),
                        KeyBinding::new(close, crate::Quit, None),
                    ]);
                    let project = preview.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        project
                            .update(cx, |p, cx| p.should_close(window, cx))
                            .unwrap_or(true)
                    });
                }
                let tab = cx.new(|cx| Self::project_pane(&preview, window, cx));
                window.focus(&Focusable::focus_handle(&tab, cx), cx);
                center.push(tab);
                right.push(pane("Project details", preview.clone(), cx));
                Playback::Project(preview)
            }
            Input::Editor {
                name,
                text,
                directory,
            } => {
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
                    Playback::SourceOnly
                }
            }
        };
        let player = cx.new(|cx| {
            cx.on_app_quit(|this: &mut Player, _| {
                this.stop();
                async {}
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
        let this = Self {
            area,
            groups,
            playback,
            player,
            output,
        };
        this.layout(window, cx);
        this
    }

    // Keep each view alive across moves and resets, including its local undo stack.
    fn layout(&self, window: &mut Window, cx: &mut App) {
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
            let bottom = if matches!(self.playback, Playback::Project(_)) {
                175.
            } else {
                275.
            };
            for (placement, size) in [
                (DockPlacement::Right, 310.),
                (DockPlacement::Bottom, bottom),
            ] {
                if !area.has_dock(placement) {
                    continue;
                }
                area.set_dock_size(placement, px(size), window, cx);
                if !area.is_dock_open(placement) {
                    area.toggle_dock(placement, window, cx);
                }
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
                title: "Project error",
                focus: cx.focus_handle(),
                content: error.into(),
            }
        }
    }

    fn project_command(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(preview) = &self.playback else {
            return;
        };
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
        if changed {
            let tab = &self.groups[0].1[0];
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

    fn project_controls(&self, cx: &Context<Self>) -> Option<Div> {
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
                pending || h.dirty(),
                "Apply and save project",
            ),
        ];
        Some(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(if pending {
                    "Draft"
                } else if h.dirty() {
                    "Unsaved"
                } else {
                    "Saved"
                })
                .children(buttons.into_iter().map(|(label, cmd, enabled, tip)| {
                    Button::new(label)
                        .label(label)
                        .tooltip(tip)
                        .disabled(!enabled)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.project_command(cmd, window, cx)
                        }))
                })),
        )
    }

    fn toggle_csd(&mut self, cx: &mut Context<Self>) {
        self.player.update(cx, |player, cx| {
            if player.active() {
                player.stop();
                cx.notify();
            } else {
                match &self.playback {
                    Playback::SourceOnly => {}
                    Playback::Editor(source, dir) => {
                        let text = source.read(cx).editor.read(cx).value();
                        player.start(&text, dir.as_deref(), cx);
                    }
                    Playback::Project(preview) => {
                        let preview = preview.read(cx);
                        if let Some(csd) = preview.csd.clone() {
                            let dir = preview.path.parent().map(std::path::Path::to_path_buf);
                            player.start(&csd, dir.as_deref(), cx);
                        }
                    }
                }
            }
        });
    }

    fn show_output(&self, window: &mut Window, cx: &mut App) {
        self.area.update(cx, |area, cx| {
            area.set_zoomed_out(window, cx);
            for place in [DockPlacement::Bottom, DockPlacement::Right] {
                if area
                    .layout(place)
                    .is_some_and(|tree| tree.contains_panel(self.output))
                    && !area.is_dock_open(place)
                {
                    area.toggle_dock(place, window, cx);
                }
            }
            area.select_panel(self.output, window, cx);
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let (play_label, stop_label, blocked) = match &self.playback {
            Playback::SourceOnly => ("Play CSD", "Stop CSD", true),
            Playback::Editor(..) => ("Play CSD", "Stop CSD", false),
            Playback::Project(preview) => (
                "Play project",
                "Stop project",
                preview.read(cx).csd.is_none(),
            ),
        };
        let audio = div()
            .flex()
            .gap_2()
            .items_center()
            .child(
                Button::new("play-csd")
                    .primary()
                    .disabled(blocked)
                    .icon(Icon::new(if player.active() {
                        IconName::Square
                    } else {
                        IconName::Play
                    }))
                    .label(if player.active() {
                        stop_label
                    } else {
                        play_label
                    })
                    .tooltip(if matches!(self.playback, Playback::SourceOnly) {
                        "Open a CSD or Blue project to play"
                    } else if cfg!(target_os = "macos") {
                        "Run or stop CSD playback (⌘R)"
                    } else {
                        "Run or stop CSD playback (Ctrl+R)"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_csd(cx))),
            )
            .child(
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
            );
        let toggles = div()
            .flex()
            .items_center()
            .gap_2()
            .children(
                [
                    ("Bottom dock", IconName::PanelBottom, DockPlacement::Bottom),
                    ("Right dock", IconName::PanelRight, DockPlacement::Right),
                ]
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
                control("Reset layout", IconName::RotateCcw)
                    .on_click(cx.listener(|this, _, window, cx| this.layout(window, cx))),
            );
        div()
            .on_action(cx.listener(|this, _: &crate::Quit, window, cx| {
                if let Playback::Project(preview) = &this.playback
                    && !preview.update(cx, |p, cx| p.should_close(window, cx))
                {
                    return;
                }
                window.remove_window();
            }))
            .on_action(cx.listener(|this, _: &crate::UndoProject, window, cx| {
                this.project_command(Command::Undo, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::RedoProject, window, cx| {
                this.project_command(Command::Redo, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::SaveProject, window, cx| {
                this.project_command(Command::Save, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ApplyProject, window, cx| {
                this.project_command(Command::Apply, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleCsd, _, cx| this.toggle_csd(cx)))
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
                    .h(px(65.))
                    .px_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .bg(rgb(0x16213e))
                    .child(audio)
                    .children(self.project_controls(cx))
                    .when_some(
                        match &self.playback {
                            Playback::Project(preview) if preview.read(cx).history.is_none() => {
                                preview.read(cx).path.file_name()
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
                    .child(toggles),
            )
            .child(div().min_h_0().flex_1().child(self.area.clone()))
    }
}

#[cfg(test)]
#[path = "docking_test.rs"]
mod docking_test;
