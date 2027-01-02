//! The shared UDO editor is mounted only on the selected Machine's UDO tab.
use super::*;
use crate::workbench::{
    opcode_drafts::{PreparedList, list_edit},
    opcodes::{OpcodeEvent, OpcodePanel, OpcodeRows},
};
use std::cell::Cell;

pub(super) struct Mount {
    pub(super) panel: Entity<OpcodePanel>,
    active: Rc<Cell<bool>>,
    _events: Subscription,
}

impl Drop for Mount {
    fn drop(&mut self) {
        self.active.set(false);
    }
}

impl SoundObjectEditor {
    pub(in crate::workbench::sound_object_editor) fn reset_machine_opcode_split(
        &self,
        cx: &mut Context<Self>,
    ) {
        if let Some(mount) = self
            .machine
            .as_ref()
            .and_then(|state| state.opcodes.as_ref())
        {
            mount.panel.update(cx, |panel, cx| panel.reset_split(cx));
        }
    }

    pub(in crate::workbench::sound_object_editor) fn suspend_machine_opcodes(
        &self,
        cx: &mut Context<Self>,
    ) {
        if let Some(mount) = self
            .machine
            .as_ref()
            .and_then(|state| state.opcodes.as_ref())
        {
            mount.active.set(false);
            mount.panel.update(cx, |panel, cx| panel.deactivate(cx));
        }
    }

    pub(in crate::workbench::sound_object_editor) fn resume_machine_opcodes(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.visible
            && self.host == window.window_handle()
            && !self.inspector_pending
            && let Some(mount) = self
                .machine
                .as_mut()
                .and_then(|state| state.opcodes.as_mut())
            && !mount.active.get()
        {
            // Commands belong to the new frame. Keep the existing text
            // buffers and their undo state while replacing the subscription.
            mount._events = crate::workbench::listeners::listen(
                cx,
                &mount.panel,
                window,
                Self::machine_opcode_event,
            );
            mount
                .panel
                .update(cx, |panel, cx| panel.resume_machine(window, cx));
        }
    }

    pub(super) fn sync_machine_opcodes(
        &mut self,
        selected: Option<&OpcodeRows>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &mut self.machine else {
            return;
        };
        if state.tab != Tab::Udo || !state.binding.sound.edit_enabled {
            state.opcodes = None;
            return;
        }
        if state.opcodes.is_some() {
            return;
        }
        let Some(root) = crate::window_content_id(window, cx) else {
            return;
        };
        let active = Rc::new(Cell::new(
            self.visible && self.host == window.window_handle() && !self.inspector_pending,
        ));
        let panel = cx.new(|cx| {
            OpcodePanel::new_machine(
                self.project.clone(),
                state.binding.target.clone(),
                window.window_handle(),
                root,
                active.clone(),
                cx,
            )
        });
        if let Some(rows) = selected {
            panel.update(cx, |panel, cx| panel.select_rows(rows, window, cx));
        } else if let Some(first) = state.binding.sound.opcodes.first() {
            panel.update(cx, |panel, cx| panel.select(&first.id, window, cx));
        }
        let events = crate::workbench::listeners::listen(
            cx,
            &panel,
            window,
            |editor, panel, event, window, cx| {
                editor.machine_opcode_event(panel, event, window, cx);
            },
        );
        state.opcodes = Some(Mount {
            panel,
            active,
            _events: events,
        });
    }

    fn machine_opcode_event(
        &mut self,
        panel: &Entity<OpcodePanel>,
        event: &OpcodeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .machine
            .as_ref()
            .and_then(|state| state.opcodes.as_ref())
            .is_some_and(|mount| mount.panel == *panel)
        {
            return;
        }
        if matches!(event, OpcodeEvent::Changed) {
            self.cancel_object_test(cx);
            cx.notify();
            return;
        }
        let Some(scope) = track_scope(self, window, cx) else {
            return;
        };
        let inspector = panel.read(cx);
        match event {
            OpcodeEvent::Select { rows, from }
                if inspector.accepts_selection(rows, from, window, cx) =>
            {
                if inspector.dirty(cx) {
                    cx.emit(Request::Machine(scope, Action::SelectOpcode(rows.clone())));
                } else {
                    panel.update(cx, |panel, cx| panel.select_rows(rows, window, cx));
                }
            }
            OpcodeEvent::Commit { from } if inspector.accepts_commit(from, window, cx) => {
                cx.emit(Request::Machine(scope, Action::Apply));
            }
            OpcodeEvent::Command { action, from }
                if inspector.accepts_command(action, from, window, cx) =>
            {
                if self.machine_dirty(cx) {
                    self.report("Finish the UDO edit or press Escape first.".into(), cx);
                    return;
                }
                let Some((state, document)) = inspector.state().zip(inspector.document(cx)) else {
                    return;
                };
                let default_udo_style = crate::settings::default_udo_style(cx);
                let result = list_edit(
                    state,
                    action,
                    from.add_anchor(state),
                    document,
                    Some(&scope.binding.target),
                    default_udo_style,
                );
                match result {
                    Ok(PreparedList { edit, select, cut }) => {
                        cx.emit(Request::Machine(
                            scope,
                            Action::OpcodeList {
                                edit,
                                select,
                                cut: cut.map(|item| item.0),
                            },
                        ));
                    }
                    Err(error) => self.report(error.to_string(), cx),
                }
            }
            _ => {}
        }
    }

    pub(in crate::workbench) fn select_machine_opcode_rows(
        &self,
        rows: &OpcodeRows,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(mount) = self
            .machine
            .as_ref()
            .and_then(|state| state.opcodes.as_ref())
        {
            mount
                .panel
                .update(cx, |panel, cx| panel.select_rows(rows, window, cx));
        }
    }

    pub(in crate::workbench) fn select_machine_opcode_after_edit(
        &mut self,
        target: &str,
        range: Option<(usize, usize)>,
        moved_group: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.machine_dirty(cx) {
            return;
        }
        let Some(scope) = self
            .machine_scope(window, cx)
            .filter(|scope| scope.binding.target == target)
        else {
            return;
        };
        if !self.machine_scope_current(&scope, window, cx) {
            self.reset(window, cx, None);
        }
        if let Some(mount) = self
            .machine
            .as_ref()
            .and_then(|state| state.opcodes.as_ref())
        {
            mount.panel.update(cx, |panel, cx| {
                if moved_group {
                    panel.reset_group_anchor(cx);
                }
                if let Some((first, count)) = range {
                    panel.select_edited_range(first, count, window, cx);
                }
            });
        }
    }

    pub(super) fn machine_udo_view(
        &self,
        state: &State,
        scope: &Option<Scope>,
        cx: &Context<Self>,
    ) -> Div {
        let body = div().flex_1().min_h_0().min_w_0().flex().flex_col();
        let body = if let Some(mount) = &state.opcodes {
            body.child(mount.panel.clone())
        } else {
            body.child(
                div()
                    .p(crate::style::unit(8.))
                    .child("Enable Edit Code to edit the Machine’s private UDOs.")
                    .children(
                        state
                            .binding
                            .sound
                            .opcodes
                            .iter()
                            .map(|opcode| div().child(opcode.name.clone())),
                    ),
            )
        };
        div()
            .debug_selector(|| "machine-udo-editor".into())
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(super::view::toolbar().child(self.edit_code_control(state, scope, cx)))
            .children(self.notice.as_ref().map(|notice| {
                div()
                    .px(crate::style::unit(8.))
                    .text_color(rgb(crate::style::palette::DANGER))
                    .child(notice.clone())
            }))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use crate::{test_support, workbench::Playback};
    use gpui_kit::{self as gpui, App, Modifiers, TestAppContext, VisualTestContext};

    #[gpui::test]
    fn machine_udo_tab_locks_then_applies_scoped_draft_with_one_undo(cx: &mut TestAppContext) {
        let machine = r#"<soundObject type="Machine"><startTime>2</startTime><subjectiveDuration>1</subjectiveDuration>
          <outputMode>AUDIO</outputMode><instrument type="blue.orchestra.BlueSynthBuilder" editEnabled="false">
            <name>Local</name><instrumentText>out 0</instrumentText>
            <opcodeList><udo><style>CLASSIC</style><opcodeName>LocalGain</opcodeName><outTypes>k</outTypes>
              <inTypes>k</inTypes><codeBody>kIn xin
xout kIn</codeBody><comments/></udo></opcodeList>
          </instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration>
          <comment/></soundObject>"#;
        let xml =
            test_support::SINE.replacen("</soundLayer>", &format!("{machine}</soundLayer>"), 1);
        let (_dir, shell, mut view) = test_support::open_score(cx, &xml, true);
        view.update(|window, _| window.activate_window());
        let click = |view: &mut VisualTestContext, id: &'static str| {
            let bounds = view
                .debug_bounds(id)
                .unwrap_or_else(|| panic!("missing {id}"));
            view.simulate_click(bounds.center(), Modifiers::default());
            view.run_until_parked();
        };
        let rows = |cx: &App| {
            let Playback::Project(project) = &shell.read(cx).playback else {
                panic!("project");
            };
            let binding = project.read(cx).inspected_machine().expect("Machine");
            binding.sound.opcodes.clone()
        };
        click(&mut view, "timeline-block-0-0-1");
        click(&mut view, "machine-tab-udo");
        assert!(view.debug_bounds("machine-udo-editor").is_some());
        assert!(view.debug_bounds("opcode-add").is_none());

        click(&mut view, "machine-edit-code");
        assert!(view.debug_bounds("opcode-add").is_some());
        let original = cx.read(rows)[0].clone();
        click(&mut view, "opcode-add");
        assert_eq!(cx.read(rows).len(), 2);
        let fresh_id = cx.read(rows)[1].id.clone();

        let editor = cx.read(|cx| {
            let pane = &shell.read(cx).score_panel().unwrap().sound_object;
            let mount = pane
                .read(cx)
                .machine
                .as_ref()
                .unwrap()
                .opcodes
                .as_ref()
                .unwrap();
            assert_eq!(mount.panel.read(cx).selected_key(), Some(fresh_id.as_str()));
            mount.panel.read(cx).editor().unwrap()
        });
        view.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.set_value("; private source", window, cx)
            });
        });
        view.run_until_parked();
        assert!(view.debug_bounds("machine-apply").is_none());
        let group = |view: &mut VisualTestContext| {
            let first = view.debug_bounds("opcode-row-0").unwrap().center();
            view.simulate_click(
                first,
                Modifiers {
                    shift: true,
                    ..Modifiers::default()
                },
            );
            view.run_until_parked();
        };
        assert!(cx.read(rows)[1].code.is_empty());
        let pane = cx.read(|cx| shell.read(cx).score_panel().unwrap().sound_object.clone());
        let panel = cx.read(|cx| {
            pane.read(cx)
                .machine
                .as_ref()
                .unwrap()
                .opcodes
                .as_ref()
                .unwrap()
                .panel
                .clone()
        });
        let epoch = view.update(|window, cx| {
            let epoch = panel.read(cx).projection_epoch();
            let host = window.window_handle();
            pane.update(cx, |editor, cx| editor.set_presentation(host, false, cx));
            assert!(panel.read(cx).command_scope(window, cx).is_none());
            pane.update(cx, |editor, cx| editor.set_presentation(host, true, cx));
            epoch
        });
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(panel.read(cx).projection_epoch() > epoch);
            assert!(panel.read(cx).command_scope(window, cx).is_some());
        });
        group(&mut view);
        assert_eq!(cx.read(rows)[1].code, "; private source");
        assert_eq!(cx.read(rows)[1].id, fresh_id);
        assert_eq!(cx.read(rows)[0], original);
        assert!(view.debug_bounds("machine-apply").is_none());
        assert!(view.debug_bounds("opcode-code-editor").is_none());
        assert_eq!(cx.read(rows)[1].code, "; private source");

        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert!(cx.read(rows)[1].code.is_empty());
        view.dispatch_action(crate::RedoProject);
        view.run_until_parked();
        assert_eq!(cx.read(rows)[1].code, "; private source");
        assert_eq!(cx.read(rows)[1].id, fresh_id);
    }
}
