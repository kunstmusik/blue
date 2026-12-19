//! Panel identity belongs to a workbench. Titles can change after generation,
//! and GPUI entity IDs are only meaningful for the current app process.
use super::{Pane, Playback, Workbench, locations::PanelLocations};
use gpui_kit::{component::dock::DockPlacement, *};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum PanelKey {
    Score,
    Orchestra,
    Generated,
    Source,
    Details,
    Properties,
    ScoreEditor,
    Output,
    Syntax,
}

impl PanelKey {
    pub(crate) const ALL: [Self; 9] = [
        Self::Score,
        Self::Orchestra,
        Self::Generated,
        Self::Source,
        Self::Details,
        Self::Properties,
        Self::ScoreEditor,
        Self::Output,
        Self::Syntax,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Score => "ScoreTopComponent",
            Self::Orchestra => "OrchestraTopComponent",
            Self::Generated => "GeneratedCsd",
            Self::Source => "Source",
            Self::Details => "ProjectDetails",
            Self::Properties => "SoundObjectPropertiesTopComponent",
            Self::ScoreEditor => "ScoreObjectEditorTopComponent",
            Self::Output => "OutputTopComponent",
            Self::Syntax => "Syntax",
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Score => "Score",
            Self::Orchestra => "Orchestra",
            Self::Generated => "Generated CSD",
            Self::Source => "Source",
            Self::Details => "Project details",
            Self::Properties => "Score Object Properties",
            Self::ScoreEditor => "Score Object Editor",
            Self::Output => "Output",
            Self::Syntax => "Syntax",
        }
    }

    pub(super) fn placement(self) -> DockPlacement {
        match self {
            Self::Score | Self::Orchestra | Self::Generated | Self::Source => DockPlacement::Center,
            Self::Details | Self::Properties => DockPlacement::Right,
            Self::ScoreEditor | Self::Output | Self::Syntax => DockPlacement::Bottom,
        }
    }

    pub(crate) fn menu_group(self) -> &'static str {
        match self.placement() {
            DockPlacement::Center => "Editors",
            DockPlacement::Left | DockPlacement::Right => "Properties",
            DockPlacement::Bottom => "Output",
        }
    }

    pub(super) fn initial(self) -> bool {
        !matches!(self, Self::Orchestra | Self::Properties)
    }

    // Standalone buffers are the window's document. Only the guarded window
    // command should dismiss them. Project panels can always be reattached.
    pub(super) fn closable(self) -> bool {
        self != Self::Source
    }

    pub(crate) fn shortcut(self) -> Option<&'static str> {
        let mac = cfg!(target_os = "macos");
        Some(match self {
            Self::Score => {
                if mac {
                    "cmd-1"
                } else {
                    "ctrl-1"
                }
            }
            Self::Orchestra => {
                if mac {
                    "cmd-2"
                } else {
                    "ctrl-2"
                }
            }
            Self::Details => {
                if mac {
                    "cmd-7"
                } else {
                    "ctrl-7"
                }
            }
            Self::Properties => "f3",
            Self::ScoreEditor => {
                if mac {
                    "cmd-shift-e"
                } else {
                    "ctrl-shift-e"
                }
            }
            Self::Output => {
                if mac {
                    "cmd-shift-o"
                } else {
                    "ctrl-shift-o"
                }
            }
            Self::Generated | Self::Source | Self::Syntax => return None,
        })
    }

    pub(crate) fn action(self) -> Box<dyn Action> {
        match self {
            Self::Score => Box::new(crate::ShowScore),
            Self::Orchestra => Box::new(crate::ShowOrchestra),
            Self::Generated => Box::new(crate::ShowGenerated),
            Self::Source => Box::new(crate::ShowSource),
            Self::Details => Box::new(crate::ShowDetails),
            Self::Properties => Box::new(crate::ShowProperties),
            Self::ScoreEditor => Box::new(crate::ShowScoreEditor),
            Self::Output => Box::new(crate::ShowOutput),
            Self::Syntax => Box::new(crate::ShowSyntax),
        }
    }
}

impl Workbench {
    pub(super) fn panes(&self) -> impl Iterator<Item = &Entity<Pane>> {
        self.groups.iter().flat_map(|(_, panes)| panes)
    }

    pub(super) fn pane_for(&self, key: PanelKey, cx: &App) -> Option<Entity<Pane>> {
        self.panes().find(|pane| pane.read(cx).key == key).cloned()
    }

    pub(super) fn dock_changed(&mut self, cx: &mut Context<Self>) {
        self.invalidate_edge_drag(cx);
        self.sync_drag_origins(cx);
        self.locations.remember(self.area.read(cx));
        self.score_panel_layout_changed(cx);
    }

    pub(super) fn reset_locations(&mut self, cx: &mut App) {
        self.sync_drag_origins(cx);
        self.locations = PanelLocations::default();
        self.locations.remember(self.area.read(cx));
    }

    pub(super) fn window_commands(&self, mut el: Div, cx: &Context<Self>) -> Div {
        for pane in self.panes() {
            let key = pane.read(cx).key;
            let owner = cx.weak_entity();
            el = el.on_boxed_action(&*key.action(), move |_, window, cx| {
                let _ = owner.update(cx, |this, cx| {
                    if Self::owns_window(window, cx) {
                        this.activate_panel(key, window, cx);
                    }
                });
            });
        }
        el
    }

    fn activate_panel(&mut self, key: PanelKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.pane_for(key, cx) else {
            return;
        };
        if self.slideout(cx).is_some_and(|(_, _, _, pane)| pane != tab) {
            self.dismiss_slideout(window, cx);
            if self.slideout(cx).is_some() {
                return;
            }
        }
        self.show_panel(tab.entity_id().into(), window, cx);
        // Programmatic reveals (including an engine diagnostic) retain their
        // caller's focus. A Window command explicitly transfers the keyboard.
        let focus = match (key, &self.playback) {
            (PanelKey::Score, _) => self.timeline.as_ref().map(|t| t.read(cx).surface_focus()),
            (PanelKey::ScoreEditor, Playback::Project(project)) => {
                let p = project.read(cx);
                if p.inspected_piano_roll().is_some() || p.inspected_pattern().is_some() {
                    None
                } else {
                    p.selected_phrase()
                        .and(p.draft.as_ref())
                        .map(|d| d.score.focus_handle(cx))
                }
            }
            (PanelKey::Orchestra, Playback::Project(project)) => project
                .read(cx)
                .draft
                .as_ref()
                .and_then(|d| d.body.as_ref())
                .map(|editor| editor.focus_handle(cx)),
            _ => None,
        }
        .unwrap_or_else(|| tab.focus_handle(cx));
        window.focus(&focus, cx);
    }
}
#[cfg(test)]
mod tests {
    use super::{PanelKey, Playback};
    use crate::{Input, project::ProjectEditor, test_support};
    use gpui_kit::{self as gpui, App, Focusable, TestAppContext, component::dock::PanelId};

    #[test]
    fn stable_panel_routes_and_shortcuts_are_unique() {
        let mut ids = std::collections::HashSet::new();
        let mut bindings = std::collections::HashSet::new();
        for key in PanelKey::ALL {
            assert!(ids.insert(key.name()));
            if let Some(binding) = key.shortcut() {
                assert!(bindings.insert(binding));
            }
        }
        assert!(!PanelKey::Source.closable());
    }

    #[gpui::test]
    fn panel_keys_follow_the_focused_window_without_publishing_the_draft(cx: &mut TestAppContext) {
        let (_dir, shell, mut view) = test_support::open_score(cx, test_support::TARGETS, true);
        let (other, mut other_view) =
            test_support::open(cx, Input::from(ProjectEditor::untitled()));
        let (editor, project, area, original) = view.update(|window, cx| {
            let workbench = shell.read(cx);
            let Playback::Project(p) = &workbench.playback else {
                unreachable!()
            };
            let editor = p.read(cx).draft.as_ref().unwrap().score.clone();
            let original = editor.read(cx).value();
            let p = p.clone();
            let area = workbench.area.clone();
            editor.update(cx, |e, cx| {
                e.set_value("i1 0 1 880", window, cx);
                e.focus(window, cx);
            });
            (editor, p, area, original)
        });
        view.run_until_parked();
        let tab_id =
            |key, cx: &App| PanelId::from(shell.read(cx).pane_for(key, cx).unwrap().entity_id());
        cx.read(|cx| {
            for key in [PanelKey::Orchestra, PanelKey::Properties] {
                assert!(area.read(cx).panel(tab_id(key, cx)).is_none());
            }
        });
        for key in [
            PanelKey::Output,
            PanelKey::Orchestra,
            PanelKey::Orchestra,
            PanelKey::Details,
            PanelKey::Properties,
            PanelKey::Score,
            PanelKey::ScoreEditor,
        ] {
            view.simulate_keystrokes(key.shortcut().unwrap());
            view.run_until_parked();
            view.update(|window, cx| {
                let id = tab_id(key, cx);
                let tree = area.read(cx).layout(key.placement()).unwrap();
                assert_eq!(tree.panels().filter(|p| *p == id).count(), 1, "{key:?}");
                let node = tree.find_panel_node(id).unwrap();
                let gpui::component::dock::PaneRef::Tabs { panels, active_ix } =
                    tree.find_node(node).unwrap().kind()
                else {
                    unreachable!()
                };
                assert_eq!(panels[active_ix], id, "{key:?}");
                assert!(window.is_action_available(&crate::CloseWindow, cx));
                assert!(project.read(cx).pending(cx));
                assert!(project.read(cx).history().unwrap().undo_label().is_none());
            });
        }
        view.update(|window, cx| {
            assert!(editor.focus_handle(cx).is_focused(window));
            assert_eq!(editor.read(cx).value().as_ref(), "i1 0 1 880");
            assert_ne!(original, editor.read(cx).value());
        });
        other_view.run_until_parked();
        other_view.update(|_, cx| {
            let other = other.read(cx);
            let tab = other.pane_for(PanelKey::Orchestra, cx).unwrap();
            assert!(other.area.read(cx).panel(tab.entity_id().into()).is_none());
        });
    }
}
