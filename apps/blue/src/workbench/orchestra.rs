//! The project owns selection and draft buffers. Orchestra presents those
//! buffers and owns the local split and the performance surface.
mod apply;
mod arrangement;
mod blue_x7;
mod field;
mod menu;
mod python_test;
mod split;

use crate::style::{BlueTypography, TextRole};
pub(super) use field::{FieldKind, FinishField};
pub(super) use menu::{CutInstrument, owns_panel};

use super::{code_repository, opcodes::OpcodePanel};
use crate::panels::CodeViewport;
use crate::project::{DraftReplaced, InstrumentTab, ProjectEditor};
use crate::style::{palette, unit};
use blue_data::project::{InstrumentClipboard, InstrumentTarget, ProjectOperation};
use gpui_kit::{
    base::{Tab, Tabs},
    component::{ActiveTheme, input::Editor},
    prelude::FluentBuilder,
    *,
};

pub(super) struct BeginField(pub FieldKind, pub String);

impl EventEmitter<BeginField> for Orchestra {}
impl EventEmitter<ProjectOperation> for Orchestra {}

const EDITOR_FILL: u32 = 0x0d1524;

type TabItem = (&'static str, &'static str, InstrumentTab);

const EDITOR_TABS: [TabItem; 4] = [
    ("orchestra-tab-body", "Instrument", InstrumentTab::Body),
    ("orchestra-tab-udo", "UDO", InstrumentTab::Udo),
    (
        "orchestra-tab-global-orc",
        "Global Orc",
        InstrumentTab::GlobalOrc,
    ),
    (
        "orchestra-tab-global-sco",
        "Global Sco",
        InstrumentTab::GlobalSco,
    ),
];

const BUILDER_CODE_TABS: [TabItem; 4] = [
    EDITOR_TABS[0],
    (
        "orchestra-tab-always-on",
        "Always On",
        InstrumentTab::AlwaysOn,
    ),
    EDITOR_TABS[2],
    EDITOR_TABS[3],
];

pub(super) struct Orchestra {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<super::Workbench>,
    /// The Track whose instrument this view edits, or `None` for the
    /// Orchestra, which follows its selection.
    pub(super) track: Option<String>,
    pub(super) track_apply: Option<super::track_instrument::Apply>,
    apply: Option<apply::Apply>,
    viewport: CodeViewport,
    pub(super) surface: Entity<super::bsb::BsbSurface>,
    pub(super) opcodes: Entity<OpcodePanel>,
    split: split::Split,
    blue_x7: blue_x7::Editor,
    python_test: python_test::State,
    field: Option<field::Field>,
    clipboard: Option<InstrumentClipboard>,
    table_focus: FocusHandle,
}

impl Orchestra {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<super::Workbench>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::editing(project, owner, None, cx)
    }

    pub(super) fn editing(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<super::Workbench>,
        track: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&project, |this, project, _: &DraftReplaced, cx| {
            let project = project.read(cx);
            this.blue_x7.sync(
                project,
                this.track.as_deref().or(project.selected_instrument()),
            );
            this.cancel_blue_x7_gesture(cx);
            this.sync_python_test(cx);
            cx.notify();
        })
        .detach();
        let mut can_edit = project.read(cx).can_set_range(cx);
        cx.observe(&project, move |this, project, cx| {
            this.sync_python_test(cx);
            let next = project.read(cx).can_set_range(cx);
            if this.blue_x7.visible() && next != can_edit {
                cx.notify();
            }
            can_edit = next;
        })
        .detach();
        let surface = cx.new(|cx| {
            super::bsb::BsbSurface::new(project.clone(), owner.clone(), track.clone(), cx)
        });
        let mut dirty = false;
        cx.observe(&surface, move |_, surface, cx| {
            let next = surface.read(cx).field_dirty(cx);
            if next != dirty {
                dirty = next;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&surface, |_, _, request: &FinishField, cx| {
            cx.emit(FinishField(request.0));
        })
        .detach();
        cx.subscribe(&surface, |_, _, op: &ProjectOperation, cx| {
            cx.emit(op.clone());
        })
        .detach();
        let opcodes = cx.new(|cx| OpcodePanel::new_instrument(project.clone(), track.clone(), cx));
        let mut recovering = false;
        cx.observe(&opcodes, move |_, view, cx| {
            let next = view.read(cx).retaining_draft(cx);
            if next != recovering {
                recovering = next;
                cx.notify();
            }
        })
        .detach();
        let mut blue_x7 = blue_x7::Editor::new(cx);
        let shown = project.read(cx);
        blue_x7.sync(shown, track.as_deref().or(shown.selected_instrument()));
        Self {
            track,
            project,
            owner,
            track_apply: None,
            apply: None,
            viewport: Default::default(),
            surface,
            opcodes,
            split: split::Split::new(cx),
            blue_x7,
            python_test: Default::default(),
            field: None,
            clipboard: None,
            table_focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// The instrument this view edits: its Track's, or the selected one.
    fn target<'a>(&'a self, project: &'a ProjectEditor) -> Option<&'a str> {
        self.track.as_deref().or(project.selected_instrument())
    }

    pub(super) fn reset_split(&mut self, cx: &mut Context<Self>) {
        self.split.reset();
        self.surface
            .update(cx, |surface, cx| surface.reset_sheet_width(cx));
        self.opcodes.update(cx, |o, cx| o.reset_split(cx));
        cx.notify();
    }

    fn activate_tab(
        &mut self,
        owner: &str,
        tab: InstrumentTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let project = self.project.read(cx);
        if self.target(project) != Some(owner) || self.finish_blue_x7_press(cx) {
            return;
        }
        if self.surface.read(cx).has_field()
            && self
                .surface
                .update(cx, |s, cx| s.settle_field_press(window, cx))
        {
            return;
        }
        self.cancel_blue_x7_gesture(cx);
        self.surface.update(cx, |s, cx| {
            s.cancel_field(cx);
        });
        let previous = self.project.read(cx).tab_of(owner);
        let current = self.project.update(cx, |project, cx| {
            project.set_tab_of(owner, tab, window, cx);
            project.tab_of(owner)
        });
        if previous != current {
            self.sync_python_test(cx);
            if current == InstrumentTab::Udo {
                self.opcodes
                    .update(cx, |panel, cx| panel.refresh(window, cx));
            } else if previous == InstrumentTab::Udo {
                self.opcodes.update(cx, |panel, cx| {
                    panel.deactivate(cx);
                    panel.dismiss_preview(window, cx);
                });
            }
        }
    }

    fn tabs(
        &self,
        strip: &'static str,
        owner: &str,
        tabs: &[TabItem],
        active: InstrumentTab,
        bottom: bool,
        cx: &Context<Self>,
    ) -> Tabs {
        Tabs::new(strip)
            .flex()
            .flex_wrap()
            .flex_none()
            .min_w_0()
            .min_h(unit(35.))
            .px(unit(8.))
            .gap_x(unit(4.))
            .bg(rgb(palette::SIDEBAR))
            .blue_text(TextRole::Body)
            .when_else(
                bottom,
                |strip| strip.border_t_1(),
                |strip| strip.border_b_1(),
            )
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(tabs.iter().map(|&(selector, label, tab)| {
                let owner = owner.to_owned();
                let selected = active == tab;
                Tab::new(selector)
                    .debug_selector(move || selector.into())
                    .accessibility_label(label)
                    .selected(selected)
                    .relative()
                    .flex_none()
                    .max_w_full()
                    .h(unit(34.))
                    .px(unit(12.))
                    .when_else(bottom, |tab| tab.pt(unit(2.)), |tab| tab.pb(unit(2.)))
                    .text_color(rgb(if selected {
                        palette::BRIGHT
                    } else {
                        palette::MUTED
                    }))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(palette::BRIGHT)))
                    .focus_visible(|style| style.bg(rgb(palette::BUTTON)))
                    .child(crate::style::tab_label(label).truncate())
                    .when(selected, |tab| {
                        tab.child(
                            div()
                                .absolute()
                                .left_0()
                                .right_0()
                                .when_else(bottom, |line| line.top_0(), |line| line.bottom_0())
                                .h(unit(2.))
                                .bg(rgb(palette::PRIMARY)),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate_tab(&owner, tab, window, cx);
                    }))
            }))
    }

    fn shows_apply(&self, item: &InstrumentTarget, active: InstrumentTab) -> bool {
        self.track.is_none()
            && active == InstrumentTab::Body
            && apply::supported(item)
            && self.apply.as_ref().is_some_and(apply::Apply::visible)
    }

    fn editor(
        &self,
        project: &ProjectEditor,
        item: Option<&InstrumentTarget>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let panel = div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .debug_selector(|| "orchestra-editor".into());

        // A selection reset can switch the instrument's active tab. Keep a
        // displaced draft visible until its text can be recovered or discarded.
        if self.opcodes.read(cx).retaining_draft(cx) {
            return panel
                .child(editor_header())
                .child(self.opcode_workspace(true));
        }
        let Some(item) = item else {
            let message = if self.track.is_some() {
                "The Track instrument is no longer available."
            } else {
                "This project has no assigned instruments."
            };
            return panel.child(editor_header()).child(guidance(message.into()));
        };
        let Some(_) = project.editor_of(&item.id, InstrumentTab::Body) else {
            let kind = item.kind.rsplit('.').next().unwrap_or(item.kind);
            return panel.child(editor_header()).child(guidance(format!(
                "{kind} editing is unavailable for this instrument."
            )));
        };

        let active = project.tab_of(&item.id);
        let in_comments = active == InstrumentTab::Comments;
        let builder = item.always_on.is_some();
        let builder_code = project.code_tab_of(&item.id);
        let outer = [
            (
                "orchestra-tab-editor",
                "Instrument Editor",
                project.content_tab_of(&item.id),
            ),
            (
                "orchestra-tab-comments",
                "Comments",
                InstrumentTab::Comments,
            ),
        ];
        let tabs = self.tabs("orchestra-editor-tabs", &item.id, &outer, active, false, cx);
        let panel = if self.track.is_some() && item.kind == "blue.orchestra.GenericInstrument" {
            self.track_apply_header(panel, tabs, project, active, cx)
        } else if self.shows_apply(item, active) {
            self.apply_header(panel, tabs, window, cx)
        } else {
            panel.child(tabs)
        };
        let input = project.editor_of(&item.id, active);
        if in_comments {
            return panel.children(input.map(|input| comments_view(input, cx)));
        }
        if item.kind == blue_x7::KIND {
            return panel.child(self.blue_x7_editor(item, window, cx));
        }
        let panel = if item.kind == python_test::KIND {
            let target = item.id.clone();
            panel
                .child(self.python_test_toolbar(item, window, cx))
                .on_key_down(cx.listener(move |this, event, window, cx| {
                    this.python_test_key(&target, event, window, cx)
                }))
        } else {
            panel
        };
        let panel = if builder {
            let builder_tabs = [
                (
                    "orchestra-tab-interface",
                    "Interface",
                    InstrumentTab::Interface,
                ),
                ("orchestra-tab-code", "Code", builder_code),
                EDITOR_TABS[1],
            ];
            panel.child(self.tabs(
                "orchestra-builder-tabs",
                &item.id,
                &builder_tabs,
                active,
                false,
                cx,
            ))
        } else {
            panel.child(self.tabs(
                "orchestra-code-tabs",
                &item.id,
                &EDITOR_TABS,
                active,
                false,
                cx,
            ))
        };

        match active {
            InstrumentTab::Interface => panel.child(self.surface.clone()),
            InstrumentTab::Udo => panel.child(self.opcode_workspace(!builder)),
            _ => panel
                .children(input.map(|input| self.code_view(input, active, item, builder, cx)))
                .when(builder, |panel| {
                    panel.child(self.tabs(
                        "orchestra-code-tabs",
                        &item.id,
                        &BUILDER_CODE_TABS,
                        active,
                        true,
                        cx,
                    ))
                }),
        }
    }

    fn opcode_workspace(&self, padded: bool) -> Div {
        div()
            .debug_selector(|| "instrument-udo".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(padded, |body| body.p(unit(12.)))
            .child(self.opcodes.clone())
    }

    fn code_view(
        &self,
        input: &Entity<gpui_kit::component::input::EditorState>,
        active: InstrumentTab,
        item: &InstrumentTarget,
        builder: bool,
        cx: &Context<Self>,
    ) -> Div {
        let kind = item.kind;
        let (selector, label) = match active {
            InstrumentTab::AlwaysOn => ("instrument-always-on", "Always-on instrument code"),
            InstrumentTab::GlobalOrc => ("instrument-global-orc", "Global orchestra code"),
            InstrumentTab::GlobalSco => ("instrument-global-sco", "Global score code"),
            _ if kind == python_test::KIND => (
                "python-instrument-source",
                "Python instrument source editor",
            ),
            _ if kind == "blue.orchestra.JavaScriptInstrument" => (
                "javascript-instrument-source",
                "JavaScript instrument source editor",
            ),
            _ if builder => ("instrument-body", "BlueSynthBuilder body"),
            _ => ("instrument-body", "GenericInstrument body"),
        };
        let plain = active == InstrumentTab::Body && kind == "blue.orchestra.JavaScriptInstrument";
        let fill = if plain {
            arrangement::INPUT
        } else {
            EDITOR_FILL
        };
        // Electron gives these tabs the Csound menu; other bodies are not Csound.
        let snippet_menu = match active {
            InstrumentTab::Body => builder || kind == "blue.orchestra.GenericInstrument",
            InstrumentTab::AlwaysOn | InstrumentTab::GlobalOrc | InstrumentTab::GlobalSco => true,
            _ => false,
        };
        let target = item.id.clone();
        let source = input.clone();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(unit(12.))
            .when(snippet_menu, |view| {
                view.on_action(cx.listener(
                    move |this, action: &code_repository::InsertSnippet, window, cx| {
                        if action.matches(&source, window, cx) {
                            this.choose_snippet(action, &source, active, &target, window, cx);
                        }
                    },
                ))
            })
            .child(
                code_frame()
                    .bg(rgb(fill))
                    .py(unit(if plain { 12. } else { 8. }))
                    .child(
                        self.viewport
                            .element_with(input, label, |editor| {
                                editor
                                    .appearance(false)
                                    .bg(rgb(fill))
                                    .when(plain, |editor| editor.px(unit(16.)))
                                    .when(snippet_menu, |editor| {
                                        code_repository::offer(editor, input)
                                    })
                            })
                            .debug_selector(move || selector.into()),
                    ),
            )
    }

    fn choose_snippet(
        &self,
        action: &code_repository::InsertSnippet,
        source: &Entity<gpui_kit::component::input::EditorState>,
        tab: InstrumentTab,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(history) = self.project.read(cx).history() else {
            return;
        };
        let revision = history.document().revision();
        // A BlueX7 post code editor shows the body without its tab.
        let shown = self.project.read(cx).tab_of(target);
        let track = self.track.clone();
        let project = self.project.downgrade();
        let owner = self.owner.clone();
        let id = source.entity_id();
        let target = target.to_owned();
        code_repository::choose(
            action,
            source,
            move |window, cx| {
                let (Some(project), Some(owner)) = (project.upgrade(), owner.upgrade()) else {
                    return false;
                };
                let project = project.read(cx);
                !project.prompt_active()
                    && project.tab_of(&target) == shown
                    && project
                        .editor_of(&target, tab)
                        .is_some_and(|editor| editor.entity_id() == id)
                    && project
                        .history()
                        .is_some_and(|history| history.document().revision() == revision)
                    && owner
                        .read(cx)
                        .owns_instrument_host(track.as_deref(), window, cx)
            },
            window,
            cx,
        );
    }
}

impl Render for Orchestra {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let project = self.project.read(cx);
        if let Some(track) = &self.track {
            return self
                .editor(project, project.row_of(track), window, cx)
                .size_full()
                .into_any_element();
        }
        let selected = project.selected_instrument();
        let current = project
            .instruments()
            .iter()
            .find(|item| selected == Some(item.id.as_str()));
        self.split
            .element(
                self.arrangement(project.instruments(), selected, cx),
                self.editor(project, current, window, cx),
                current.is_some_and(|item| self.shows_apply(item, project.instrument_tab())),
                window,
                cx,
            )
            .into_any_element()
    }
}

fn editor_header() -> Div {
    div()
        .h(unit(35.))
        .flex_none()
        .flex()
        .items_center()
        .px(unit(12.))
        .bg(rgb(palette::SIDEBAR))
        .text_color(rgb(palette::MUTED))
        .blue_text(TextRole::Body)
        .border_b_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .child(div().truncate().child("Instrument Editor"))
}

fn guidance(message: String) -> Div {
    div().flex().flex_col().flex_1().min_h_0().child(
        div()
            .id("instrument-info")
            .debug_selector(|| "instrument-info".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(unit(16.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::MUTED))
            .child(message),
    )
}

fn code_frame() -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .rounded(unit(8.))
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .bg(rgb(EDITOR_FILL))
}

fn comments_view(input: &Entity<gpui_kit::component::input::EditorState>, cx: &App) -> Div {
    div()
        .debug_selector(|| "instrument-comments".into())
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .p(unit(16.))
        .child(
            Editor::new(input)
                .aria_label("Instrument comments")
                .appearance(false)
                .bordered(false)
                .h(relative(1.))
                .font_family(cx.theme().font_family.clone())
                .blue_text(TextRole::Body)
                .px(unit(4.))
                .py(unit(4.))
                .rounded(unit(8.))
                .border_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .bg(rgb(arrangement::INPUT)),
        )
}
