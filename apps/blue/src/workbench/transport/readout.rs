//! Readout modes belong to the toolbar. Only the project-wide SMPTE pair is durable.
use super::*;
use crate::{settings::SmpteFormatChoice, workbench::EditOwner};
use blue_data::project::{ScoreTimingEdit, ScoreTimingPatch, TransportPatch};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

pub(in crate::workbench) const FORMATS: [(&str, &str, &str); 8] = [
    ("BEATS", "Beats", "Beats (0.0, 4.0, 8.0)"),
    ("BBT", "BBT", "BBT (1.1.0, 2.1.0)"),
    ("BBST", "BBST", "BBST (1.1.1.0, 2.1.1.0)"),
    ("BBF", "BBF", "BBF (1.1.00, 2.1.50)"),
    ("TIME", "Time", "Time (0:00.000)"),
    ("SMPTE", "SMPTE", "SMPTE"),
    ("SECONDS", "Seconds", "Seconds (0.0, 1.5)"),
    ("FRAME", "Samples", "Samples (0, 44100)"),
];

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::workbench) enum Readout {
    #[default]
    Sync,
    Off,
    Format(&'static str),
}

#[derive(Clone)]
pub(super) struct Menu {
    owner: WeakEntity<Workbench>,
    pub(super) modes: [Readout; 2],
    revision: TransportPatch,
    format: (f64, bool),
    prompt: Option<u64>,
}

impl Menu {
    pub(super) fn new(
        modes: [Readout; 2],
        project: Option<&ProjectEditor>,
        cx: &Context<Workbench>,
    ) -> Option<Self> {
        let project = project?;
        let t = project.transport()?;
        Some(Self {
            owner: cx.weak_entity(),
            modes,
            revision: t.patch.clone(),
            format: (t.smpte_frame_rate(), t.smpte_drop_frame()),
            prompt: project.prompt_epoch(),
        })
    }

    pub(super) fn build(
        &self,
        mut popup: PopupMenu,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(root) = crate::window_content_id(window, cx) else {
            return popup;
        };
        popup = crate::menus::bounded_popup(popup, window);
        for (index, name) in ["Primary", "Secondary"].into_iter().enumerate() {
            let state = self.clone();
            popup = popup.submenu(name, window, cx, move |menu, window, cx| {
                let mut menu = crate::menus::bounded_popup(menu, window);
                if index == 1 {
                    menu = menu
                        .item(state.item(root, index, "Off", Readout::Off, None))
                        .separator();
                }
                menu = menu
                    .item(state.item(
                        root,
                        index,
                        if index == 0 {
                            "Sync to Primary Ruler"
                        } else {
                            "Sync to Secondary Ruler"
                        },
                        Readout::Sync,
                        None,
                    ))
                    .separator();
                for (unit, _, label) in FORMATS {
                    let mode = Readout::Format(unit);
                    if unit == "SMPTE" {
                        let state = state.clone();
                        menu = menu.submenu(label, window, cx, move |menu, window, _| {
                            let mut menu = crate::menus::bounded_popup(menu, window);
                            for choice in SmpteFormatChoice::ALL {
                                menu = menu.item(state.item(
                                    root,
                                    index,
                                    choice.label(),
                                    mode,
                                    Some(choice),
                                ));
                            }
                            menu
                        });
                    } else {
                        menu = menu.item(state.item(root, index, label, mode, None));
                    }
                }
                menu
            });
            if index == 0 {
                popup = popup.separator();
            }
        }
        popup
    }

    fn item(
        &self,
        root: EntityId,
        index: usize,
        label: &'static str,
        mode: Readout,
        choice: Option<SmpteFormatChoice>,
    ) -> PopupMenuItem {
        let pair = choice.map(|value| (value.frame_rate(), value.drop_frame()));
        let checked = self.modes[index] == mode && pair.is_none_or(|value| value == self.format);
        let state = self.clone();
        crate::style::popup::item(label)
            .checked(checked)
            .on_click(move |_, window, cx| {
                if crate::window_content_id(window, cx) != Some(root) {
                    return;
                }
                let _ = state.owner.update(cx, |owner, cx| {
                    let Playback::Project(project) = &owner.playback else {
                        return;
                    };
                    let view = project.read(cx);
                    if !owner.owns_project_window(window, cx)
                        || view.prompt_active()
                        || view.prompt_epoch() != state.prompt
                        || owner.playhead_modes != state.modes
                        || !view.transport().is_some_and(|t| t.patch == state.revision)
                    {
                        return;
                    }
                    if let Some((frame_rate, drop_frame)) = pair.filter(|&p| p != state.format) {
                        if owner.pending_score_field(cx) || owner.competing_project_draft(cx) {
                            return;
                        }
                        let patch = ScoreTimingPatch {
                            document: state.revision.document.clone(),
                            revision: state.revision.revision,
                            edit: ScoreTimingEdit::SetSmpteFormat {
                                frame_rate,
                                drop_frame,
                            },
                        };
                        if !owner.run_prepared_project_command(
                            ProjectOperation::ScoreTiming(patch).into(),
                            EditOwner::Project,
                            window,
                            cx,
                        ) {
                            return;
                        }
                    }
                    owner.playhead_modes[index] = mode;
                    cx.notify();
                });
            })
    }
}
