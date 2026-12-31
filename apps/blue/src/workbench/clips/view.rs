use super::launch::{BinState, LaunchFence, TransportAction, timing_label, track_key};
use super::*;
use crate::style::popup;
use crate::style::{BlueButton, action_icon};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{
    ClipLaunchMode, ClipLaunchQuantization, ClipMode, ClipsScene, ClipsTrack,
};
use blue_host::engine::ClipSource;
use gpui_kit::assets::IconName;
use gpui_kit::{
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
};

type Entry = (String, Action);

const TYPES: [(&str, ClipSoundType); 3] = [
    ("PianoRoll", ClipSoundType::PianoRoll),
    ("PatternObject", ClipSoundType::PatternObject),
    ("GenericScore", ClipSoundType::GenericScore),
];
const QUANTIZATIONS: [ClipLaunchQuantization; 6] = [
    ClipLaunchQuantization::Bar,
    ClipLaunchQuantization::Half,
    ClipLaunchQuantization::Quarter,
    ClipLaunchQuantization::Eighth,
    ClipLaunchQuantization::Sixteenth,
    ClipLaunchQuantization::None,
];
const MODES: [ClipLaunchMode; 3] = [
    ClipLaunchMode::TriggerFromStart,
    ClipLaunchMode::LegatoFromClip,
    ClipLaunchMode::LegatoFromProject,
];

fn copy_drag(modifiers: Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt
    } else {
        modifiers.control
    }
}

fn mode_label(mode: ClipLaunchMode) -> &'static str {
    match mode {
        ClipLaunchMode::TriggerFromStart => "Trigger from Start",
        ClipLaunchMode::LegatoFromClip => "Legato from Clip",
        ClipLaunchMode::LegatoFromProject => "Legato from Project",
    }
}
fn quantization_label(value: ClipLaunchQuantization) -> &'static str {
    match value {
        ClipLaunchQuantization::Bar => "1 Bar",
        ClipLaunchQuantization::Half => "1/2",
        ClipLaunchQuantization::Quarter => "1/4",
        ClipLaunchQuantization::Eighth => "1/8",
        ClipLaunchQuantization::Sixteenth => "1/16",
        ClipLaunchQuantization::None => "None",
    }
}

pub(super) fn track_name(track: &ClipsTrack, column: usize) -> String {
    let name = track.track_name.trim();
    if name.is_empty() {
        format!("Track {}", column + 1)
    } else {
        name.to_owned()
    }
}

fn label_button(id: &'static str, label: impl Into<SharedString>) -> Button {
    toolbar_button(id).blue_label(label)
}

fn toolbar_button(id: &'static str) -> Button {
    Button::new(id).compact().h(unit(30.)).px(unit(10.))
}

fn menu_entries(
    mut menu: PopupMenu,
    entries: Vec<Entry>,
    scope: Scope,
    view: WeakEntity<Clips>,
) -> PopupMenu {
    for (label, action) in entries {
        let scope = scope.clone();
        let view = view.clone();
        let selector = format!("clips-menu-{label}");
        menu = menu.item(
            popup::identified(label, selector).on_click(move |_, window, cx| {
                // Close the menu before opening a modal on the same host.
                let action = action.clone();
                let scope = scope.clone();
                let view = view.clone();
                let host = window.window_handle();
                cx.defer(move |cx| {
                    let _ = host.update(cx, |_, window, cx| {
                        let _ = view.update(cx, |clips, cx| {
                            clips.act(&scope, action, window, cx);
                        });
                    });
                });
            }),
        );
    }
    menu
}

fn playback_item(
    selector: String,
    label: &'static str,
    fence: LaunchFence,
    view: WeakEntity<Clips>,
    action: Option<TransportAction>,
) -> PopupMenuItem {
    popup::identified(label, selector)
        .disabled(action.is_none())
        .on_click(move |_, window, cx| {
            let Some(action) = action.clone() else { return };
            let host = window.window_handle();
            let view = view.clone();
            let fence = fence.clone();
            cx.defer(move |cx| {
                let _ = host.update(cx, |_, window, cx| {
                    let _ = view.update(cx, |clips, cx| {
                        clips.transport_action(&fence, action.clone(), window, cx);
                    });
                });
            });
        })
}

pub(super) fn authored_color(text: &str) -> Rgba {
    rgb(text
        .strip_prefix('#')
        .and_then(|s| u32::from_str_radix(s, 16).ok())
        .unwrap_or(crate::style::palette::CLIP_FALLBACK))
}

fn tile(selected: bool) -> Div {
    div()
        .flex()
        .items_center()
        .h(unit(48.))
        .flex_none()
        .overflow_hidden()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(if selected {
            palette::FOCUS
        } else {
            palette::SURFACE_EDGE
        }))
        .bg(rgb(if selected {
            palette::SELECTED_TAB
        } else {
            palette::SURFACE
        }))
}

#[derive(Clone)]
enum DragItem {
    Scene(String),
    Clip(ClipsSlot, String),
}

pub(in crate::workbench) struct Drag {
    item: DragItem,
    scope: Scope,
    origin: transfer::Origin,
    label: String,
}

impl Drag {
    pub(in crate::workbench) fn score_placement(
        &self,
        origin: &transfer::Origin,
        track: &(String, String),
        cx: &App,
    ) -> Option<(transfer::Origin, transfer::Placement)> {
        if !self.origin.attached(cx) || !origin.same_project(&self.origin) {
            return None;
        }
        let (scene_id, clip_id) = match &self.item {
            DragItem::Scene(id) => (id.clone(), None),
            DragItem::Clip(slot, id) if slot.group_id == track.0 && slot.track_id == track.1 => {
                (slot.scene_id.clone(), Some(id.clone()))
            }
            DragItem::Clip(..) => return None,
        };
        Some((
            self.origin.clone(),
            transfer::Placement {
                scene_id,
                clip_id,
                name: self.label.clone(),
            },
        ))
    }
}

struct DragLabel(String);

impl Render for DragLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::style::drag_root(cx)
            .rounded(unit(4.))
            .px(unit(8.))
            .py(unit(5.))
            .child(crate::style::observed("drag-preview", self.0.clone()))
    }
}

fn drag_label(drag: &Drag, _: Point<Pixels>, _: &mut Window, cx: &mut App) -> Entity<DragLabel> {
    cx.new(|_| DragLabel(drag.label.clone()))
}

impl Clips {
    fn score_menu(&self, scope: &Scope, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let fence = self.launch_fence(scope);
        let entity = cx.weak_entity();
        let (play_label, can_play) = self.play_score_action(cx);
        let tracks = self.return_tracks();
        label_button("clips-score-actions", "Score")
            .child(action_icon(IconName::ChevronDown))
            .debug_selector(|| "clips-score-actions".into())
            .accessibility_label("Score actions")
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                menu.item(playback_item(
                    if play_label == "Join Score" {
                        "clips-score-join"
                    } else {
                        "clips-score-play"
                    }
                    .into(),
                    play_label,
                    fence.clone(),
                    entity.clone(),
                    can_play.then_some(TransportAction::PlayScore),
                ))
                .item(playback_item(
                    "clips-score-return-all".into(),
                    "Return All to Score",
                    fence.clone(),
                    entity.clone(),
                    (!tracks.is_empty()).then_some(TransportAction::ReturnAll),
                ))
            })
    }

    fn track_header(
        &self,
        column: usize,
        label: String,
        scope: &Scope,
        cx: &mut Context<Self>,
    ) -> Div {
        let tracks = self.snapshot.as_deref().map(|view| &view.tracks[..]);
        let track = track_key(
            self.playback.status.as_deref(),
            tracks.unwrap_or_default(),
            column,
        );
        let feedback = self.track_feedback(track);
        let pending = feedback.and_then(|track| track.pending);
        let state = feedback.map(|track| {
            pending
                .map(timing_label)
                .unwrap_or_else(|| match track.source {
                    ClipSource::Score => "Follow Score".into(),
                    ClipSource::Clip(_) => "Playing Clip".into(),
                    ClipSource::Stopped => "Silent".into(),
                })
        });
        let fence = self.launch_fence(scope);
        let menu_fence = fence.clone();
        let entity = cx.weak_entity();
        let return_ready = self.return_track_available(track);
        let cancel = pending.and_then(|pending| self.cancel_request(pending));
        let action_label = format!("{label} actions");
        let cancel_stop = pending.is_some_and(|pending| pending.source == ClipSource::Stopped);
        let transport_label = if cancel_stop {
            format!("Cancel queued stop for {label}")
        } else {
            format!("Stop {label}")
        };
        div()
            .flex()
            .items_center()
            .flex_none()
            .w(unit(192.))
            .px(unit(4.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label),
                    )
                    .when_some(state, |title, status| {
                        title.child(
                            div()
                                .truncate()
                                .blue_text(TextRole::Subheadline)
                                .text_color(rgb(if pending.is_some() {
                                    palette::WARNING
                                } else {
                                    palette::MUTED
                                }))
                                .child(status),
                        )
                    }),
            )
            .child(
                Button::new(("clips-track-actions", column))
                    .debug_selector(move || format!("clips-track-actions-{column}"))
                    .compact()
                    .ghost()
                    .w(unit(24.))
                    .p_0()
                    .child(action_icon(IconName::Ellipsis))
                    .accessibility_label(action_label)
                    .disabled(!return_ready && cancel.is_none())
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        menu.item(playback_item(
                            format!("clips-track-return-{column}"),
                            "Return to Score",
                            menu_fence.clone(),
                            entity.clone(),
                            return_ready.then_some(TransportAction::Return(track, false)),
                        ))
                        .item(playback_item(
                            format!("clips-track-return-now-{column}"),
                            "Return to Score Now",
                            menu_fence.clone(),
                            entity.clone(),
                            return_ready.then_some(TransportAction::Return(track, true)),
                        ))
                        .item(playback_item(
                            format!("clips-track-cancel-{column}"),
                            "Cancel queued change",
                            menu_fence.clone(),
                            entity.clone(),
                            cancel.map(|request| TransportAction::CancelTrack(request, track)),
                        ))
                    }),
            )
            .child(
                Button::new(("clips-track-stop", column))
                    .debug_selector(move || format!("clips-track-stop-{column}"))
                    .compact()
                    .ghost()
                    .w(unit(24.))
                    .p_0()
                    .disabled(!self.track_stop_available(track))
                    .child(action_icon(if cancel_stop {
                        IconName::X
                    } else {
                        IconName::Square
                    }))
                    .accessibility_label(transport_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.transport_action(
                            &fence,
                            TransportAction::TrackStop(track),
                            window,
                            cx,
                        );
                    })),
            )
    }

    fn toolbar(&self, view: &ClipsSnapshot, scope: &Scope, cx: &mut Context<Self>) -> Div {
        let add = scope.clone();
        let track = scope.clone();
        let release = self.launch_fence(scope);
        let quantization = view.launch_quantization;
        let mode = view.launch_mode;
        let select_quantization = {
            let scope = scope.clone();
            let weak = cx.weak_entity();
            move |menu: PopupMenu, window: &mut Window, _: &mut Context<PopupMenu>| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                for value in QUANTIZATIONS {
                    let scope = scope.clone();
                    let weak = weak.clone();
                    menu = menu.item(
                        popup::item(quantization_label(value))
                            .checked(value == quantization)
                            .on_click(move |_, window, cx| {
                                let _ = weak.update(cx, |clips, cx| {
                                    clips.act(
                                        &scope,
                                        Action::Edit(ClipsEdit::SetLaunchQuantization { value }),
                                        window,
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu
            }
        };
        let select_mode = {
            let scope = scope.clone();
            let weak = cx.weak_entity();
            move |menu: PopupMenu, window: &mut Window, _: &mut Context<PopupMenu>| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                for value in MODES {
                    let scope = scope.clone();
                    let weak = weak.clone();
                    menu = menu.item(
                        popup::item(mode_label(value))
                            .checked(value == mode)
                            .on_click(move |_, window, cx| {
                                let _ = weak.update(cx, |clips, cx| {
                                    clips.act(
                                        &scope,
                                        Action::Edit(ClipsEdit::SetLaunchMode { value }),
                                        window,
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu
            }
        };
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(unit(8.))
            .px(unit(12.))
            .py(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .child(
                toolbar_button("clips-create-scene")
                    .child(action_icon(IconName::Plus))
                    .blue_label("Create Scene")
                    .debug_selector(|| "clips-create-scene".into())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.act(&add, Action::Edit(ClipsEdit::CreateScene {}), window, cx);
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(
                        div()
                            .text_color(rgb(palette::MUTED))
                            .child("Launch Quantization"),
                    )
                    .child(
                        div().child(
                            label_button(
                                "clips-launch-quantization",
                                quantization_label(quantization),
                            )
                            .child(action_icon(IconName::ChevronDown))
                            .accessibility_label("Launch Quantization")
                            .dropdown_menu(select_quantization),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(unit(8.))
                    .child(div().text_color(rgb(palette::MUTED)).child("Launch Mode"))
                    .child(
                        div().child(
                            label_button("clips-launch-mode", mode_label(mode))
                                .child(action_icon(IconName::ChevronDown))
                                .accessibility_label("Launch Mode")
                                .dropdown_menu(select_mode),
                        ),
                    ),
            )
            .child(
                toolbar_button("clips-stop-all")
                    .child(action_icon(if self.preparing_clips() {
                        IconName::X
                    } else {
                        IconName::Square
                    }))
                    .blue_label(if self.preparing_clips() {
                        "Cancel Clip preparation"
                    } else {
                        "Stop All Clips"
                    })
                    .debug_selector(|| "clips-stop-all".into())
                    .disabled(!self.stop_all_available())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.transport_action(&release, TransportAction::StopAll, window, cx);
                    })),
            )
            .child(self.score_menu(scope, cx))
            .when(view.tracks.is_empty(), |bar| {
                bar.child(
                    label_button("clips-add-track", "Add Track Layer")
                        .debug_selector(|| "clips-add-track".into())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.act(&track, Action::AddTrack, window, cx);
                        })),
                )
            })
    }

    fn scene_actions(
        &self,
        scene_id: &str,
        row: usize,
        view: &ClipsSnapshot,
        cx: &App,
    ) -> Vec<Entry> {
        let mut entries = vec![
            (
                "Edit scene…".into(),
                Action::Open(form::Seed::Scene(scene_id.into())),
            ),
            (
                "Duplicate scene".into(),
                Action::Edit(ClipsEdit::DuplicateScene {
                    scene_id: scene_id.into(),
                }),
            ),
        ];
        if !self.player.read(cx).active() && !self.check_busy {
            entries.push((
                "Check Playback".into(),
                Action::CheckPlayback(scene_id.into(), None),
            ));
        }
        let move_before = |scene: Option<&ClipsScene>| {
            Action::Edit(ClipsEdit::MoveScene {
                scene_id: scene_id.into(),
                before_scene_id: scene.map(|s| s.id.clone()),
            })
        };
        if row > 0 {
            entries.push((
                "Move scene up".into(),
                move_before(view.scenes.get(row - 1)),
            ));
        }
        if row + 1 < view.scenes.len() {
            entries.push((
                "Move scene down".into(),
                move_before(view.scenes.get(row + 2)),
            ));
        }
        entries.push((
            "Place in Score…".into(),
            Action::Place(transfer::Placement {
                scene_id: scene_id.into(),
                clip_id: None,
                name: view.scenes[row].name.clone(),
            }),
        ));
        entries.push((
            "Delete scene".into(),
            Action::Edit(ClipsEdit::RemoveScene {
                scene_id: scene_id.into(),
            }),
        ));
        entries
    }

    fn scene_row(
        &self,
        row: usize,
        scene: &ClipsScene,
        view: &ClipsSnapshot,
        scope: &Scope,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let target = Target::Scene(scene.id.clone());
        let marker = Drag {
            item: DragItem::Scene(scene.id.clone()),
            scope: scope.clone(),
            origin: transfer::Origin::drag(self, scope.clone()),
            label: scene.name.clone(),
        };
        let weak = cx.weak_entity();
        let entries = self.scene_actions(&scene.id, row, view, cx);
        let context_entries = entries.clone();
        let context_scope = scope.clone();
        let context_view = weak.clone();
        let selected = self.selected.as_ref() == Some(&target);
        let mouse_target = target.clone();
        let menu_scope = scope.clone();
        let drop_scene = scene.id.clone();
        let launch_scene = scene.id.clone();
        let launch_scope = self.launch_fence(scope);
        let feedback = self.scene_feedback(scene);
        let launch_label = if feedback == Some("Queued") {
            format!("Cancel queued change for scene {}", scene.name)
        } else {
            format!("Launch scene {}", scene.name)
        };
        tile(self.selected.as_ref() == Some(&target))
            .id(("clips-scene", row))
            .debug_selector(move || format!("clips-scene-{row}"))
            .aria_label(scene.name.clone())
            .w(unit(176.))
            .border_l(unit(3.))
            .border_color(authored_color(&scene.color))
            .child(
                Button::new(("clips-scene-launch", row))
                    .debug_selector(move || format!("clips-launch-scene-{row}"))
                    .compact()
                    .ghost()
                    .w(unit(28.))
                    .h_full()
                    .p_0()
                    .disabled(!self.scene_available(scene))
                    .child(action_icon(if feedback == Some("Queued") {
                        IconName::X
                    } else {
                        IconName::Play
                    }))
                    .accessibility_label(launch_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(Target::Scene(launch_scene.clone()), window, cx);
                        this.transport_action(
                            &launch_scope,
                            TransportAction::Scene(launch_scene.clone()),
                            window,
                            cx,
                        );
                    })),
            )
            .child(
                div()
                    .id(("clips-scene-body", row))
                    .debug_selector(move || format!("clips-scene-body-{row}"))
                    .when(selected, |body| {
                        body.track_focus(&self.target_focus).tab_index(0)
                    })
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(scene.name.clone()),
                    )
                    .when_some(feedback, |body, text| {
                        body.child(
                            div()
                                .blue_text(TextRole::Subheadline)
                                .text_color(rgb(if text == "Queued" {
                                    palette::WARNING
                                } else {
                                    palette::FOREGROUND
                                }))
                                .child(text),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            this.select(mouse_target.clone(), window, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select(target.clone(), window, cx);
                    }))
                    .context_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        menu_entries(
                            menu,
                            context_entries.clone(),
                            context_scope.clone(),
                            context_view.clone(),
                        )
                    }),
            )
            .child(
                div()
                    .id(("clips-scene-grip", row))
                    .w(unit(20.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_grab()
                    .text_color(rgb(palette::MUTED))
                    .child(action_icon(IconName::GripVertical))
                    .on_drag(marker, drag_label),
            )
            .child(
                Button::new(("clips-scene-actions", row))
                    .debug_selector(move || format!("clips-scene-actions-{row}"))
                    .compact()
                    .ghost()
                    .w(unit(26.))
                    .p_0()
                    .child(action_icon(IconName::Ellipsis))
                    .accessibility_label(format!("{}, scene actions", scene.name))
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        menu_entries(menu, entries.clone(), menu_scope.clone(), weak.clone())
                    }),
            )
            .on_drop(cx.listener(move |this, drag: &Drag, window, cx| {
                let DragItem::Scene(id) = &drag.item else {
                    return;
                };
                if id == &drop_scene {
                    return;
                }
                let Some(snapshot) = &this.snapshot else {
                    return;
                };
                let Some(from) = snapshot.scenes.iter().position(|s| &s.id == id) else {
                    return;
                };
                let Some(to) = snapshot.scenes.iter().position(|s| s.id == drop_scene) else {
                    return;
                };
                let before = snapshot
                    .scenes
                    .get(to + usize::from(from < to))
                    .map(|s| s.id.clone());
                this.act(
                    &drag.scope,
                    Action::Edit(ClipsEdit::MoveScene {
                        scene_id: id.clone(),
                        before_scene_id: before,
                    }),
                    window,
                    cx,
                );
            }))
    }

    fn cell_actions(&self, slot: &ClipsSlot, cx: &App) -> Vec<Entry> {
        let expected = self.expected(slot);
        let mut entries = vec![];
        if let Some(source) = self.paste_source(false, cx) {
            entries.push(("Paste".into(), Action::Transfer(slot.clone(), source)));
        }
        if let Some(source) = self.paste_source(true, cx) {
            entries.push((
                "Paste Independent Copy".into(),
                Action::Transfer(slot.clone(), source),
            ));
        }
        if let Some(ClipsCellContent::Clip {
            id,
            mode,
            object_type,
            ..
        }) = self.cell(slot)
        {
            let clip_id = id.clone();
            let target = slot.clone();
            if !self.player.read(cx).active() && !self.check_busy {
                entries.push((
                    "Check Playback".into(),
                    Action::CheckPlayback(target.scene_id.clone(), Some(clip_id.clone())),
                ));
            }
            entries.push((
                "Edit clip…".into(),
                Action::Open(form::Seed::Clip(target.clone(), clip_id.clone())),
            ));
            if *object_type == "PianoRoll" {
                entries.push((
                    "Edit Piano Roll".into(),
                    Action::EditRoll(target.clone(), clip_id.clone()),
                ));
            }
            if *object_type == "GenericScore" {
                entries.push((
                    "Edit score text…".into(),
                    Action::Open(form::Seed::Text(target.clone(), clip_id.clone())),
                ));
            }
            let (label, mode) = match mode {
                ClipMode::OneShot => ("Set Loop", ClipMode::Loop),
                ClipMode::Loop => ("Set One-shot", ClipMode::OneShot),
            };
            entries.push((
                label.into(),
                Action::Edit(ClipsEdit::UpdateClip {
                    slot: target.clone(),
                    clip_id: clip_id.clone(),
                    name: None,
                    color: None,
                    mode: Some(mode),
                }),
            ));
            entries.extend([
                (
                    "Copy".into(),
                    Action::Copy(target.clone(), clip_id.clone(), false),
                ),
                (
                    "Cut".into(),
                    Action::Copy(target.clone(), clip_id.clone(), true),
                ),
            ]);
            entries.push((
                "Clear slot".into(),
                Action::Edit(ClipsEdit::ClearCell {
                    slot: slot.clone(),
                    expected,
                }),
            ));
        } else {
            for (label, object_type) in TYPES {
                entries.push((
                    label.into(),
                    Action::Edit(ClipsEdit::CreateClip {
                        slot: slot.clone(),
                        expected: expected.clone(),
                        object_type,
                    }),
                ));
            }
            let label = if matches!(expected, ClipsExpected::Stop) {
                "Clear Stop marker"
            } else {
                "Set Stop marker"
            };
            entries.push((label.into(), self.stop_action(slot.clone())));
        }
        entries
    }

    fn bin(
        &self,
        row: usize,
        col: usize,
        scene: &ClipsScene,
        track: &ClipsTrack,
        scope: &Scope,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let slot = ClipsSlot {
            scene_id: scene.id.clone(),
            group_id: track.group_id.clone(),
            track_id: track.track_id.clone(),
        };
        let target = Target::Cell(slot.clone());
        let cell = self.cell(&slot);
        let stopped = matches!(cell, Some(ClipsCellContent::Stop));
        let (occupied, feedback) = match cell {
            Some(ClipsCellContent::Clip { id, .. }) => (true, self.bin_feedback(id)),
            _ => (false, BinState::default()),
        };
        let leading = if feedback.pending.is_some() {
            IconName::X
        } else if feedback.playing || stopped {
            IconName::Square
        } else if occupied {
            IconName::Play
        } else {
            IconName::SquareDashed
        };
        let state = match cell {
            Some(ClipsCellContent::Clip { name, .. }) => name.as_str(),
            Some(ClipsCellContent::Stop) => "Stop",
            None => "Keep Playing",
        };
        let label = format!(
            "{}, {} / {}, {state}",
            scene.name,
            track.group_name,
            track_name(track, col)
        );
        let leading_action = self.stop_action(slot.clone());
        let leading_scope = scope.clone();
        let launch_scope = self.launch_fence(scope);
        let launch_slot = slot.clone();
        let leading_label = if occupied {
            format!("{} {state} in {}", feedback.verb(), scene.name)
        } else if stopped {
            "Clear Stop marker".into()
        } else {
            "Set Stop marker".into()
        };
        let weak = cx.weak_entity();
        let menu_slot = slot.clone();
        let dropped = slot.clone();
        let library_slot = slot.clone();
        let project_slot = slot.clone();
        let library_scope = scope.clone();
        let project_scope = scope.clone();
        let drag_scope = scope.clone();
        let menu_scope = scope.clone();
        let click_scope = scope.clone();
        let (file_scope, file_slot) = (scope.clone(), slot.clone());
        let selected = self.selected.as_ref() == Some(&target);
        let mut body = div()
            .id(("clips-slot-body", col))
            .when(selected, |body| {
                body.track_focus(&self.target_focus).tab_index(0)
            })
            .debug_selector(move || format!("clips-slot-{row}-{col}"))
            .flex_1()
            .h_full()
            .min_w_0()
            .px(unit(8.))
            .aria_label(label)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener({
                    let target = target.clone();
                    move |this, _, window, cx| this.select(target.clone(), window, cx)
                }),
            )
            .on_click(cx.listener({
                let target = target.clone();
                move |this, e: &ClickEvent, window, cx| {
                    if !this.current(&click_scope, window, cx) {
                        return;
                    }
                    this.select(target.clone(), window, cx);
                    if e.click_count() == 2 {
                        this.activate(&target, window, cx);
                    }
                }
            }));
        if let Some(ClipsCellContent::Clip {
            id,
            name,
            color,
            mode,
            duration_beats,
            object_type,
            ..
        }) = cell
        {
            let drag = Drag {
                item: DragItem::Clip(slot, id.clone()),
                scope: drag_scope.clone(),
                origin: transfer::Origin::drag(self, drag_scope),
                label: name.clone(),
            };
            let length = format!("{duration_beats:.2}");
            let length = length.trim_end_matches('0').trim_end_matches('.');
            let unit_name = if length == "1" { "beat" } else { "beats" };
            // Clip playback cannot launch a recording yet; Score playback can.
            let detail = if object_type == "AudioClip" {
                "Audio · Score playback only".to_owned()
            } else {
                format!(
                    "{} · {length} {unit_name}",
                    match mode {
                        ClipMode::OneShot => "One-shot",
                        ClipMode::Loop => "Loop",
                    },
                )
            };
            body = body
                .flex()
                .flex_col()
                .justify_center()
                .gap(unit(2.))
                .border_t(unit(2.))
                .border_color(authored_color(color))
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .blue_text(TextRole::Subheadline)
                        .text_color(rgb(if feedback.pending.is_some() {
                            palette::WARNING
                        } else {
                            palette::MUTED
                        }))
                        .child(
                            feedback
                                .pending
                                .or(feedback.stopping)
                                .map(timing_label)
                                .unwrap_or(detail),
                        ),
                )
                .when_some(feedback.phase, |body, ratio| {
                    body.child(
                        div()
                            .debug_selector(move || format!("clips-phase-{row}-{col}"))
                            .h(unit(2.))
                            .w(relative(ratio))
                            .bg(rgb(palette::FOCUS)),
                    )
                })
                .on_drag(drag, drag_label);
        }
        let bin = tile(self.selected.as_ref() == Some(&target)).id(("clips-cell", col));
        self.file_bin(bin, file_scope, file_slot, cx)
            .w(unit(192.))
            .when(feedback.pending.is_some() || feedback.playing, |tile| {
                tile.border_color(rgb(if feedback.pending.is_some() {
                    palette::WARNING
                } else {
                    palette::FOCUS
                }))
            })
            .child(
                Button::new(("clips-slot-leading", col))
                    .debug_selector(move || {
                        if occupied {
                            format!("clips-play-bin-{row}-{col}")
                        } else {
                            format!("clips-stop-{row}-{col}")
                        }
                    })
                    .compact()
                    .ghost()
                    .w(unit(32.))
                    .h_full()
                    .p_0()
                    .disabled(
                        occupied
                            && self.paused()
                            && !feedback.playing
                            && feedback.pending.is_none(),
                    )
                    .child(action_icon(leading))
                    .accessibility_label(leading_label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if occupied {
                            this.select(Target::Cell(launch_slot.clone()), window, cx);
                            this.transport_action(
                                &launch_scope,
                                TransportAction::Bin(launch_slot.clone()),
                                window,
                                cx,
                            );
                        } else {
                            this.act(&leading_scope, leading_action.clone(), window, cx);
                        }
                    })),
            )
            .child(div().w(px(1.)).h_full().bg(rgb(palette::SURFACE_EDGE)))
            .child(body.context_menu(move |menu, popup_window, cx| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                let Some(entity) = weak.upgrade() else {
                    return menu;
                };
                menu_entries(
                    menu,
                    entity.read(cx).cell_actions(&menu_slot, cx),
                    menu_scope.clone(),
                    weak.clone(),
                )
            }))
            .on_drop(cx.listener(move |this, drag: &Drag, window, cx| {
                let DragItem::Clip(source, clip_id) = &drag.item else {
                    return;
                };
                if source == &dropped {
                    return;
                }
                if !drag.origin.attached(cx) {
                    return;
                }
                this.act(
                    &drag.scope,
                    Action::Transfer(
                        dropped.clone(),
                        transfer::Source::Bin {
                            slot: source.clone(),
                            clip_id: clip_id.clone(),
                            moving: !copy_drag(window.modifiers()),
                        },
                    ),
                    window,
                    cx,
                );
            }))
            .on_drop(cx.listener(
                move |this, value: &library_transfer::Transfer, window, cx| {
                    if let Some(source) = transfer::Source::library(
                        value.clone(),
                        false,
                        false,
                        &library_scope.document,
                        cx,
                    ) {
                        this.act(
                            &library_scope,
                            Action::Transfer(library_slot.clone(), source),
                            window,
                            cx,
                        );
                    }
                },
            ))
            .on_drop(cx.listener(
                move |this, value: &library_transfer::ProjectDrag, window, cx| {
                    if let Some(value) = value.transfer()
                        && let Some(source) = transfer::Source::library(
                            value,
                            false,
                            false,
                            &project_scope.document,
                            cx,
                        )
                    {
                        this.act(
                            &project_scope,
                            Action::Transfer(project_slot.clone(), source),
                            window,
                            cx,
                        );
                    }
                },
            ))
    }
}

impl Render for Clips {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("clips-panel")
            .debug_selector(|| "clips-panel".into())
            .role(Role::Group)
            .aria_label("Clips")
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::key));
        let Some((view, scope)) = self.snapshot.as_ref().zip(self.scope(window, cx)) else {
            return root.child(
                div().p(unit(12.)).child(
                    self.projection_error
                        .clone()
                        .unwrap_or_else(|| "No project loaded".into()),
                ),
            );
        };
        let multiple_groups = view.tracks.first().is_some_and(|first| {
            view.tracks
                .iter()
                .any(|other| first.group_id != other.group_id)
        });
        // The scroll handle measures its direct children. Include all Track
        // columns even when they extend beyond the available viewport.
        let row_width = unit(176. + 196. * view.tracks.len() as f32);
        let header = div()
            .flex()
            .flex_none()
            .min_w(row_width)
            .gap(unit(4.))
            .h(unit(36.))
            .child(
                div()
                    .w(unit(176.))
                    .flex_none()
                    .px(unit(8.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Scene"),
            )
            .children(view.tracks.iter().enumerate().map(|(column, track)| {
                let name = track_name(track, column);
                let label = if multiple_groups
                    && !track.group_name.is_empty()
                    && track.group_name != name
                {
                    format!("{} / {name}", track.group_name)
                } else {
                    name
                };
                self.track_header(column, label, &scope, cx)
            }));
        // On small docks or at high zoom the toolbar can wrap taller than
        // the whole panel. Keep both the controls and the bin grid reachable.
        let controls = div()
            .id("clips-controls")
            .debug_selector(|| "clips-controls".into())
            .flex_none()
            .max_h(relative(0.5))
            .overflow_scroll()
            .child(self.toolbar(view, &scope, cx))
            .when_some(self.playback_message(), |root, message| {
                root.child(
                    div()
                        .debug_selector(|| "clips-playback-feedback".into())
                        .px(unit(12.))
                        .pt(unit(6.))
                        .text_color(rgb(if self.playback.error.is_some() {
                            palette::WARNING
                        } else {
                            palette::MUTED
                        }))
                        .child(message),
                )
            })
            .when(view.tracks.is_empty(), |root| {
                root.child(
                    div()
                        .px(unit(12.))
                        .pt(unit(8.))
                        .text_color(rgb(palette::MUTED))
                        .child("Add a Track Layer to give scenes a clip destination."),
                )
            })
            .when(view.scenes.is_empty(), |root| {
                root.child(
                    div()
                        .px(unit(12.))
                        .py(unit(8.))
                        .text_color(rgb(palette::MUTED))
                        .child("Create a scene to organize clips across Tracks."),
                )
            });
        root.child(controls).child(
            div()
                .id("clips-grid")
                .debug_selector(|| "clips-grid".into())
                .min_h_0()
                .flex_1()
                .overflow_scroll()
                .track_scroll(&self.scroll)
                .p(unit(12.))
                .flex()
                .flex_col()
                .gap(unit(4.))
                .child(header)
                .children(view.scenes.iter().enumerate().map(|(row, scene)| {
                    div()
                        .id(("clips-grid-row", row))
                        .min_w(row_width)
                        .flex()
                        .gap(unit(4.))
                        .flex_none()
                        .h(unit(48.))
                        .child(self.scene_row(row, scene, view, &scope, cx))
                        .children(
                            view.tracks
                                .iter()
                                .enumerate()
                                .map(|(col, track)| self.bin(row, col, scene, track, &scope, cx)),
                        )
                })),
        )
    }
}
