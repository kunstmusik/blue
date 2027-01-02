use super::{
    Grant, ProjectProperties, Scope, ScriptKind, Section, Snapshot,
    fields::{self, DependencyAction, Row, Text},
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    script_permission,
    style::{palette, textarea_inset, unit},
};
use gpui_kit::{
    base::{Disableable, ElementExt},
    component::{
        ActiveTheme as _, Sizable as _, Size,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::{Editor, EditorState, GutterStyle, Textarea},
    },
    prelude::FluentBuilder,
    *,
};

const FIELD_HEIGHT: f32 = 24.;
const FIELD_PADDING: f32 = (FIELD_HEIGHT - TextRole::Body.line_height()) / 2.;

impl Render for ProjectProperties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .debug_selector(|| "project-properties".into())
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body);
        let Some(values) = &self.values else {
            let diagnostics = self.project.read(cx).diagnostics();
            if !diagnostics.is_empty() {
                return panel.child(
                    div()
                        .id("project-error")
                        .debug_selector(|| "project-error".into())
                        .size_full()
                        .overflow_y_scroll()
                        .p_4()
                        .text_color(rgb(palette::DANGER))
                        .child("Project properties unavailable")
                        .children(
                            diagnostics
                                .iter()
                                .map(|message| div().pt_3().child(message.clone())),
                        ),
                );
            }
            return panel
                .items_center()
                .justify_center()
                .text_color(rgb(palette::MUTED))
                .child("Open a project to view its properties.");
        };
        let wide = crate::window_frame::content_size(window).width
            >= unit(768.).to_pixels(window.rem_size());
        let scope = self.scope(window, cx);
        let title = (self.section == Section::Information)
            .then(|| {
                self.project
                    .read(cx)
                    .draft
                    .as_ref()
                    .map(|draft| draft.title.clone())
            })
            .flatten();
        let scroll = self.scroll.clone();
        let title_caret = self.title_caret.clone();
        let content = match self.section {
            Section::Information => self.information(values, title.as_ref(), scope.as_ref(), wide, window, cx),
            Section::Realtime => self.rows(
                fields::REALTIME, values, scope.as_ref(), wide, window, cx,
            ).child(compatibility("Audio and MIDI options, diagnostics and command flags are saved for compatibility.")),
            Section::Disk => self.rows(
                fields::DISK, values, scope.as_ref(), wide, window, cx,
            ).child(compatibility("File defaults, diagnostics and command flags are saved for compatibility.")),
            Section::Media => self.rows(
                fields::MEDIA, values, scope.as_ref(), wide, window, cx,
            ).child(compatibility("Media folder and import preferences are saved with the project.")),
            Section::Clojure => self.dependencies(values, scope.as_ref(), wide, window, cx),
        };
        let content = if wide {
            content
        } else {
            // The outer scroll viewport must remain available even when the
            // zoomed section list and heading are taller than the dock.
            div()
                .child(self.navigation(false, cx))
                .child(self.heading())
                .child(div().px(unit(20.)).py(unit(20.)).child(content))
        };
        panel
            .when(wide, |panel| panel.child(self.navigation(true, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .when(wide, |form| form.child(self.heading().flex_none()))
                    .when_some(self.error.clone(), |form, error| {
                        form.child(
                            div()
                                .id("project-properties-error")
                                .debug_selector(|| "project-properties-error".into())
                                .flex_none()
                                .when_else(
                                    wide,
                                    |status| status.max_h(unit(88.)),
                                    |status| status.max_h(relative(0.45)),
                                )
                                .overflow_y_scroll()
                                .text_color(rgb(palette::DANGER))
                                .bg(rgba((palette::DANGER << 8) | 0x19))
                                .child(div().px(unit(20.)).py(unit(8.)).child(error)),
                        )
                    })
                    .child(
                        div()
                            .id("project-properties-fields")
                            .debug_selector(|| "project-properties-fields".into())
                            .track_scroll(&self.scroll)
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_y_scroll()
                            .when(wide, |fields| fields.px(unit(20.)).py(unit(20.)))
                            .when_some(
                                self.project.read(cx).preparation_notice(),
                                |fields, message| fields.child(div().p_2().child(message)),
                            )
                            .child(content)
                            // The textbox scrolls its own text. Move the outer form on
                            // caret movement or reflow so manual scrolling still works.
                            .on_prepaint(move |_, window, cx| {
                                let Some(title) = title
                                    .as_ref()
                                    .filter(|title| title.focus_handle(cx).is_focused(window))
                                else {
                                    title_caret.set(None);
                                    return;
                                };
                                let state = title.read(cx);
                                let Some(layout) = state.prepaint_caret_geometry() else {
                                    return;
                                };
                                let viewport = scroll.bounds();
                                let key = (
                                    title.entity_id(),
                                    state.cursor(),
                                    viewport,
                                    window.rem_size(),
                                );
                                if title_caret.replace(Some(key)) == Some(key) {
                                    return;
                                }
                                let caret = layout.cursor_bounds();
                                let margin = unit(4.).to_pixels(window.rem_size());
                                let delta = if caret.top() < viewport.top() {
                                    viewport.top() - caret.top() + margin
                                } else if caret.bottom() > viewport.bottom() {
                                    viewport.bottom() - caret.bottom() - margin
                                } else {
                                    return;
                                };
                                let mut offset = scroll.offset();
                                offset.y += delta;
                                scroll.set_offset(offset);
                                let view = window.current_view();
                                cx.defer(move |cx| cx.notify(view));
                            }),
                    ),
            )
    }
}

impl ProjectProperties {
    fn heading(&self) -> Div {
        div()
            .px(unit(20.))
            .py(unit(16.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .bg(rgb(palette::PANEL_HEADER))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .blue_text(TextRole::Title2)
                    .text_color(rgb(palette::EMPHASIS))
                    .child(self.section.heading()),
            )
            .child(
                div()
                    .pt(unit(4.))
                    .text_color(rgb(palette::MUTED))
                    .child(self.section.description()),
            )
    }

    fn navigation(&self, wide: bool, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("project-properties-sections")
            .debug_selector(|| "project-properties-sections".into())
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(palette::SURFACE))
            .border_color(rgb(palette::SURFACE_EDGE))
            .when_else(
                wide,
                |nav| nav.w(unit(192.)).py(unit(12.)).border_r_1(),
                |nav| nav.w_full().border_b_1(),
            )
            .children(Section::ALL.map(|section| {
                let label = section.label();
                let selected = self.section == section;
                Button::new(("project-property-section", section as usize))
                    .debug_selector(move || format!("project-property-section-{label}"))
                    .ghost()
                    .w_full()
                    .h(unit(32.))
                    .px(unit(16.))
                    .justify_start()
                    .rounded_none()
                    .border_l_2()
                    .border_color(rgb(if selected {
                        palette::PRIMARY
                    } else {
                        palette::SURFACE
                    }))
                    .text_color(rgb(if selected {
                        palette::EMPHASIS
                    } else {
                        palette::MUTED
                    }))
                    .when(selected, |button| {
                        button.bg(rgba(crate::style::palette::PROPERTY_SELECTED))
                    })
                    .accessibility_label(label)
                    .child(crate::style::control_text(label).w_full())
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.activate(section, window, cx);
                    }))
            }))
    }

    fn information(
        &self,
        values: &Snapshot,
        title: Option<&Entity<EditorState>>,
        scope: Option<&Scope>,
        wide: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let focused = title.is_some_and(|input| input.focus_handle(cx).is_focused(window));
        let title = match title {
            Some(input) => Editor::new(input)
                .aria_label("Project title")
                // Kit reserves the code gutter gap even when line numbers are hidden.
                .gutter_style(GutterStyle::default().with_gap(px(0.)))
                .font_family(cx.theme().font_family.clone())
                .with_size(Size::XSmall)
                .px(textarea_inset(window.rem_size()))
                .pt(unit(FIELD_PADDING))
                .readonly(self.dirty(cx))
                .appearance(false)
                .bordered(false)
                .w_full()
                .h(unit(if input.read(cx).value().contains(['\n', '\r']) {
                    84.
                } else {
                    FIELD_HEIGHT
                }))
                .blue_text(TextRole::Body)
                .into_any_element(),
            None => div()
                .w_full()
                .min_h(unit(FIELD_HEIGHT))
                .px(unit(8.))
                .py(unit(FIELD_PADDING))
                .child(
                    div()
                        .debug_selector(|| "project-properties-title-preview".into())
                        .when(!values.title.contains(['\n', '\r']), |label| {
                            label.truncate()
                        })
                        .child(values.title.clone()),
                )
                .into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .min_h_full()
            .gap(unit(16.))
            .child(field_row(
                wide,
                "Title",
                control(focused, window.rem_size())
                    .debug_selector(|| "project-properties-title".into())
                    .child(title),
            ))
            .child(field_row(
                wide,
                "Author",
                self.text_control(Text::Author, values, scope, window, cx),
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(unit(8.))
                    .child(label("Notes"))
                    .child(
                        self.text_control(Text::Notes, values, scope, window, cx)
                            .flex_1(),
                    ),
            )
            .child(field_row(
                wide,
                "Project File",
                information_value(self.information.file.clone()),
            ))
            .children(self.script_rows(wide, cx))
            .when_some(self.information.audio_root.clone(), |form, root| {
                form.child(field_row(wide, "Audio Root", information_value(root)))
            })
    }

    /// Whether this project's scripts and Clojure libraries are allowed, and withdrawing that.
    fn script_rows(&self, wide: bool, cx: &Context<Self>) -> Vec<Div> {
        let mut rows: Vec<_> = ScriptKind::ALL
            .into_iter()
            .zip(self.information.scripts)
            .filter_map(|(kind, grant)| Some((kind, grant?)))
            .map(|(kind, grant)| {
                let name = script_permission::label(kind);
                let status = match grant {
                    Grant::Launch => "Allowed by a launch option for this run.",
                    Grant::Once => "Allowed until the project is closed.",
                    Grant::Always => "Always allowed for this project.",
                };
                let effect = match kind {
                    ScriptKind::Java => " Scripts run with your permissions.",
                    ScriptKind::External => " Commands run with your permissions.",
                    ScriptKind::JavaScript => "",
                };
                let (id, heading): (&'static str, &'static str) = match kind {
                    ScriptKind::Java => ("scripts-withdraw-java", "Java Access"),
                    ScriptKind::External => ("scripts-withdraw-external", "External Commands"),
                    ScriptKind::JavaScript => ("scripts-withdraw-javascript", "JavaScript Access"),
                };
                field_row(
                    wide,
                    heading,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(unit(8.))
                        .child(information_value(format!("{status}{effect}").into()))
                        .child(
                            Button::new(id)
                                .debug_selector(move || id.into())
                                .outline()
                                .compact()
                                .blue_label("Withdraw")
                                .accessibility_label(format!("Withdraw {name} permission"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    script_permission::revoke(&this.project, kind, cx);
                                })),
                        ),
                )
            })
            .collect();
        if let Some(grant) = self.information.clojure_libraries {
            let status = match grant {
                Grant::Launch => "Allowed by a launch option for this run.",
                Grant::Once => "Allowed until the project is closed.",
                Grant::Always => "Always allowed for this project.",
            };
            rows.push(field_row(
                wide,
                "Clojure Libraries",
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(8.))
                    .child(information_value(
                        format!("{status} Downloaded libraries run with your permissions.").into(),
                    ))
                    .child(
                        Button::new("scripts-withdraw-clojure-libraries")
                            .debug_selector(|| "scripts-withdraw-clojure-libraries".into())
                            .outline()
                            .compact()
                            .blue_label("Withdraw")
                            .accessibility_label("Withdraw Clojure libraries permission")
                            .on_click(cx.listener(|this, _, _, cx| {
                                script_permission::revoke(
                                    &this.project,
                                    script_permission::store::PermissionKind::ClojureLibraries,
                                    cx,
                                );
                            })),
                    ),
            ));
        } else if self.information.has_clojure_dependencies {
            rows.push(field_row(
                wide,
                "Clojure Libraries",
                information_value(
                    "Not allowed. Blue asks before downloading from Maven Central and Clojars."
                        .into(),
                ),
            ));
        }
        if rows.is_empty() && self.information.has_scripts {
            return vec![field_row(
                wide,
                "Scripts",
                information_value("Not allowed. Blue asks when an action needs them.".into()),
            )];
        }
        rows
    }

    fn rows(
        &self,
        rows: &[Row],
        values: &Snapshot,
        scope: Option<&Scope>,
        wide: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(unit(16.))
            .children(rows.iter().map(|row| match *row {
                Row::Divider => div().h(px(1.)).bg(rgb(palette::SURFACE_EDGE)),
                Row::Text(field) => field_row(
                    wide,
                    field.label(),
                    self.text_control(field, values, scope, window, cx),
                ),
                Row::Check(field) => {
                    let scope = scope.cloned();
                    let view = cx.weak_entity();
                    let checkbox = Checkbox::new(field.id())
                        .debug_selector(move || field.id().into())
                        .accessibility_label(field.label())
                        .checked(field.checked(values))
                        .disabled(scope.is_none())
                        .on_click(move |checked, window, cx| {
                            if let Some((pane, scope)) =
                                Self::prepare_control(&view, scope.as_ref(), window, cx)
                            {
                                pane.update(cx, |this, cx| {
                                    this.submit(field.edit(*checked), &scope, window, cx)
                                });
                            }
                        });
                    field_row(wide, field.label(), checkbox)
                }
            }))
    }

    fn text_control(
        &self,
        field: Text,
        values: &Snapshot,
        scope: Option<&Scope>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let id = field.id();
        let height = unit(FIELD_HEIGHT + TextRole::Body.line_height() * (field.rows() - 1) as f32);
        let value = field.value(values).unwrap_or_default();
        let draft = self.draft.as_ref().filter(|draft| draft.field == field);
        let focused = draft.is_some_and(|draft| draft.input.focus_handle(cx).is_focused(window));
        let box_view = control(focused, window.rem_size())
            .flex()
            .flex_col()
            .min_h(height)
            .w_full()
            .debug_selector({
                let selector = id.clone();
                move || selector.clone()
            });
        if let Some(draft) = draft {
            if field.rows() == 1 {
                return box_view.child(
                    crate::style::inline_textarea(&draft.input, FIELD_HEIGHT)
                        .px(textarea_inset(window.rem_size()))
                        .aria_label(field.label())
                        .w_full(),
                );
            }
            return box_view.child(
                Textarea::new(&draft.input)
                    .with_size(Size::XSmall)
                    .px(textarea_inset(window.rem_size()))
                    .pt(unit(FIELD_PADDING))
                    .aria_label(field.label())
                    .appearance(false)
                    .w_full()
                    .h(height)
                    .when(field == Text::Notes, |input| input.flex_grow(1.))
                    .blue_text(TextRole::Body),
            );
        }
        let scope = scope.cloned();
        let view = cx.weak_entity();
        let empty = value.is_empty();
        let text = if empty { field.placeholder() } else { value };
        box_view.child(
            Button::new(SharedString::from(id))
                .ghost()
                .justify_start()
                .w_full()
                .h(height)
                .when(field == Text::Notes, |button| button.flex_grow(1.))
                .px(unit(8.))
                .py(unit(FIELD_PADDING))
                .accessibility_label(field.label())
                .text_color(rgb(if empty {
                    palette::MUTED
                } else {
                    palette::FOREGROUND
                }))
                .disabled(scope.is_none())
                // A title blur can advance the revision between press and
                // click. Keep it focused until prepare_control has settled it.
                .when(self.draft.is_none(), |button| {
                    button.on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                })
                .child(
                    // Kit centers its inner label and forces nowrap. Give that
                    // label a full-height viewport so text starts at the top.
                    div()
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .overflow_hidden()
                        .blue_text(TextRole::Body)
                        .child(
                            div()
                                .debug_selector(|| format!("{}-preview", field.id()))
                                .w_full()
                                .when_else(
                                    field.rows() == 1,
                                    |line| line.truncate(),
                                    |lines| lines.whitespace_normal(),
                                )
                                .child(text.to_owned()),
                        ),
                )
                .on_click(move |_, window, cx| {
                    if let Some((pane, scope)) =
                        Self::prepare_control(&view, scope.as_ref(), window, cx)
                    {
                        pane.update(cx, |this, cx| this.start_field(field, &scope, window, cx));
                    }
                }),
        )
    }

    fn dependencies(
        &self,
        values: &Snapshot,
        scope: Option<&Scope>,
        wide: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let entries = values.clojure_dependencies.as_deref().unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(unit(16.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(unit(10.))
                    .rounded(unit(8.))
                    .p(unit(16.))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .bg(rgb(palette::SURFACE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(unit(4.))
                            .child("Project Libraries")
                            .child(compatibility(
                                "Blue downloads configured libraries from Maven Central and Clojars via the Java helper after your permission.",
                            )),
                    )
                    .child(self.dependency_button(
                        "project-properties-library-add",
                        "Add Library",
                        Some(DependencyAction::Add),
                        scope,
                        cx,
                    )),
            )
            .child(
                div()
                    .rounded(unit(8.))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .when(entries.is_empty(), |list| {
                        list.child(
                            div()
                                .p(unit(16.))
                                .text_color(rgb(palette::MUTED))
                                .child("No Clojure libraries configured for this project."),
                        )
                    })
                    .children(entries.iter().enumerate().map(|(index, _)| {
                        let up = index
                            .checked_sub(1)
                            .map(|to| DependencyAction::Move { from: index, to });
                        let down = (index + 1 < entries.len()).then_some(DependencyAction::Move {
                            from: index,
                            to: index + 1,
                        });
                        div()
                            .debug_selector(move || format!("project-properties-library-{index}"))
                            .flex()
                            .flex_col()
                            .p(unit(12.))
                            .gap(unit(8.))
                            .when(index > 0, |row| {
                                row.border_t_1().border_color(rgb(palette::BORDER))
                            })
                            .child(field_row(
                                wide,
                                Text::Coordinates(index).label(),
                                self.text_control(Text::Coordinates(index), values, scope, window, cx),
                            ))
                            .child(field_row(
                                wide,
                                Text::Version(index).label(),
                                self.text_control(Text::Version(index), values, scope, window, cx),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(unit(8.))
                                    .child(self.dependency_button(
                                        &format!("project-properties-library-up-{index}"),
                                        "Move Up",
                                        up,
                                        scope,
                                        cx,
                                    ))
                                    .child(self.dependency_button(
                                        &format!("project-properties-library-down-{index}"),
                                        "Move Down",
                                        down,
                                        scope,
                                        cx,
                                    ))
                                    .child(self.dependency_button(
                                        &format!("project-properties-library-remove-{index}"),
                                        "Remove",
                                        Some(DependencyAction::Remove(index)),
                                        scope,
                                        cx,
                                    )),
                            )
                    })),
            )
    }

    fn dependency_button(
        &self,
        id: &str,
        label: &'static str,
        action: Option<DependencyAction>,
        scope: Option<&Scope>,
        cx: &Context<Self>,
    ) -> Button {
        let scope = scope.cloned();
        let view = cx.weak_entity();
        let selector = id.to_owned();
        Button::new(SharedString::from(id.to_owned()))
            .debug_selector(move || selector.clone())
            .outline()
            .h(unit(26.))
            .blue_label(label)
            .disabled(action.is_none() || scope.is_none())
            .on_click(move |_, window, cx| {
                if let Some((pane, scope)) =
                    Self::prepare_control(&view, scope.as_ref(), window, cx)
                {
                    pane.update(cx, |this, cx| {
                        if let Some(edit) = action
                            .zip(this.values.as_ref())
                            .and_then(|(action, values)| action.edit(values))
                        {
                            this.submit(edit, &scope, window, cx);
                        }
                    });
                }
            })
    }
}

fn control(focused: bool, rem: Pixels) -> Div {
    div()
        .min_w_0()
        .rounded(unit(8.))
        .border_1()
        .border_color(rgb(if focused {
            palette::FOCUS
        } else {
            palette::CONTROL_EDGE
        }))
        // Extend the existing hairline outwards without changing the caret or field bounds.
        .when(focused, |field| {
            let spread = (unit(2.).to_pixels(rem) - px(1.)).max(px(0.));
            field.shadow(vec![
                BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into()).spread_radius(spread),
            ])
        })
        .bg(rgb(palette::FIELD_BACKGROUND))
}

fn label(text: &'static str) -> Div {
    div()
        .flex_none()
        .text_color(rgb(palette::FOREGROUND))
        .child(text)
}

fn field_row(wide: bool, title: &'static str, input: impl IntoElement) -> Div {
    div()
        .flex()
        .gap(unit(8.))
        .when_else(
            wide,
            |row| row.flex_row().gap(unit(20.)),
            |row| row.flex_col(),
        )
        .child(label(title).when(wide, |label| label.w(unit(200.)).pt(unit(4.))))
        .child(div().flex_1().min_w_0().child(input))
}

fn information_value(text: SharedString) -> Div {
    div().text_color(rgb(palette::MUTED)).child(text)
}

fn compatibility(text: &'static str) -> Div {
    div()
        .text_color(rgb(palette::MUTED))
        .blue_text(TextRole::Callout)
        .child(text)
}
