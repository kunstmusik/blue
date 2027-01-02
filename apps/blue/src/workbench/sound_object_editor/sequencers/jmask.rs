mod form;
mod graph;
pub(super) use graph::Drag;
#[cfg(test)]
mod tests;

use super::*;
use crate::style::BlueButton;
use blue_data::project::{JMaskContent, JMaskGenerationMode, JMaskGenerator, JMaskParameter};
pub(super) use form::Key;
use form::{Control, Edit, Kind, Pages};
use gpui_kit::component::{
    checkbox::Checkbox,
    menu::{DropdownMenu, PopupMenuItem},
};

use std::collections::HashMap;

pub(super) struct Draft {
    hover: Rc<std::cell::Cell<Option<graph::Hover>>>,
    pub settings: JMaskContent,
    controls: Vec<Vec<Control>>,
    indices: HashMap<Field, usize>,
    pages: Pages,
    pub changed: bool,
}

impl Draft {
    pub fn new(settings: JMaskContent, changed: bool) -> Self {
        Self::with_pages(settings, Pages::new(), changed)
    }

    fn with_pages(mut settings: JMaskContent, pages: Pages, changed: bool) -> Self {
        let controls = settings
            .parameters
            .iter_mut()
            .enumerate()
            .map(|(index, parameter)| {
                if parameter.visible {
                    form::controls(index, parameter, &pages)
                } else {
                    Vec::new()
                }
            })
            .collect();
        Self {
            hover: Default::default(),
            settings,
            controls,
            indices: HashMap::new(),
            pages,
            changed,
        }
    }

    pub fn fields(&mut self) -> Vec<(Field, String)> {
        let mut fields = vec![(Field::Seed, self.settings.seed.clone())];
        for (index, parameter) in self
            .settings
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, p)| p.visible)
        {
            fields.push((Field::ParameterName(index), parameter.name.clone()));
            collect_fields(&self.controls[index], &mut fields);
        }
        self.indices = fields
            .iter()
            .enumerate()
            .map(|(i, (key, _))| (*key, i))
            .collect();
        fields
    }

    pub fn field_index(&self, key: Field) -> Option<usize> {
        self.indices.get(&key).copied()
    }
}

fn collect_fields(controls: &[Control], fields: &mut Vec<(Field, String)>) {
    for control in controls {
        match &control.kind {
            Kind::Text(value) => fields.push((Field::JMask(control.key), value.clone())),
            Kind::Row(children) | Kind::Section(children) => collect_fields(children, fields),
            _ => {}
        }
    }
}

pub(super) fn write_field(
    settings: &mut JMaskContent,
    key: Field,
    text: &str,
) -> Result<(), String> {
    match key {
        Field::Seed => {
            settings.seed = text
                .trim()
                .parse::<i64>()
                .map_err(|_| "Enter an integer for the JMask seed.")?
                .to_string();
        }
        Field::ParameterName(index) => {
            settings
                .parameters
                .get_mut(index)
                .ok_or("The JMask parameter changed.")?
                .name = text.into();
        }
        Field::JMask(key) => form::apply(settings, key, Edit::Text(text))?,
        _ => return Err("The JMask field changed.".into()),
    }
    Ok(())
}

fn parameter_label(index: usize, parameter: &JMaskParameter) -> String {
    if parameter.name.is_empty() {
        format!("p{}", index + 1)
    } else {
        format!("p{} · {}", index + 1, parameter.name)
    }
}

fn apply_menu(
    owner: WeakEntity<SoundObjectEditor>,
    scope: Option<Scope>,
    label: impl Into<SharedString>,
    checked: Option<bool>,
    edit: impl Fn(&mut JMaskContent) + 'static,
) -> PopupMenuItem {
    let mut item = crate::style::popup::item(label);
    if let Some(checked) = checked {
        item = item.checked(checked);
    }
    item.on_click(move |_, window, cx| {
        if let Some(scope) = &scope {
            _ = owner.update(cx, |view, cx| {
                view.change_sequence(scope, window, cx, |content| {
                    let SoundObjectContent::JMask { settings } = content else {
                        return Ok(());
                    };
                    edit(settings);
                    Ok(())
                })
            });
        }
    })
}

impl SoundObjectEditor {
    pub(super) fn jmask_view(
        &self,
        state: &State,
        scope: Option<Scope>,
        editable: bool,
        dirty: bool,
        controls: Div,
        cx: &Context<Self>,
    ) -> Div {
        let buttons = editable && !dirty;
        let draft = state.jmask.as_ref().expect("JMask draft");
        let settings = &draft.settings;
        let parameter_count = settings.parameters.len();
        let menu_scope = scope.clone();
        let owner = cx.weak_entity();
        let binding = state.binding.clone();
        let visibility = compact_action("jmask-visibility")
            .child(action_icon(ActionIcon::ChevronDown))
            .accessibility_label("Parameter Visibility")
            .disabled(!buttons)
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                let SoundObjectContent::JMask { settings } = &binding.content else {
                    return menu;
                };
                settings
                    .parameters
                    .iter()
                    .enumerate()
                    .fold(menu, |menu, (index, parameter)| {
                        menu.item(apply_menu(
                            owner.clone(),
                            menu_scope.clone(),
                            parameter_label(index, parameter),
                            Some(parameter.visible),
                            move |settings| {
                                if let Some(parameter) = settings.parameters.get_mut(index) {
                                    parameter.visible = !parameter.visible;
                                }
                            },
                        ))
                    })
            });
        let seed_scope = scope.clone();
        let seed = Checkbox::new("jmask-use-seed")
            .debug_selector(|| "jmask-use-seed".into())
            .blue_label("Seed")
            .checked(settings.seed_used)
            .disabled(!editable)
            .on_click(cx.listener(move |view, enabled: &bool, window, cx| {
                if let Some(scope) = &seed_scope {
                    view.stage_jmask(scope, window, cx, |settings, _| {
                        settings.seed_used = *enabled;
                        Ok(())
                    });
                }
            }));
        let mode = settings.generation_mode;
        let mode_name = |mode| match mode {
            JMaskGenerationMode::Legacy => "Mode 1 (Legacy)",
            JMaskGenerationMode::Current => "Mode 2 (Corrected)",
        };
        let owner = cx.weak_entity();
        let mode_scope = scope.clone();
        let modes = button("jmask-mode", mode_name(mode))
            .accessibility_label("JMask generation mode")
            .disabled(!buttons)
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                [JMaskGenerationMode::Legacy, JMaskGenerationMode::Current]
                    .into_iter()
                    .fold(menu, |menu, value| {
                        menu.item(apply_menu(
                            owner.clone(),
                            mode_scope.clone(),
                            mode_name(value),
                            Some(value == mode),
                            move |settings| {
                                settings.generation_mode = value;
                            },
                        ))
                    })
            });
        let add_scope = scope.clone();
        let add = compact_action("jmask-add")
            .child(action_icon(ActionIcon::Plus))
            .blue_label("Parameter")
            .accessibility_label("Add parameter")
            .disabled(!buttons)
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(scope) = &add_scope {
                    view.change_sequence(scope, window, cx, |content| {
                        if let SoundObjectContent::JMask { settings } = content {
                            settings.parameters.push(JMaskParameter::default());
                        }
                        Ok(())
                    });
                }
            }));
        surface(self.notice.as_deref())
            .track_focus(&state.jmask_focus)
            .debug_selector(|| "jmask-editor".into())
            .child(
                toolbar()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(palette::EMPHASIS))
                            .child("JMask"),
                    )
                    .child(visibility)
                    .child(add)
                    .child(div().flex_1())
                    .child(seed)
                    .when(settings.seed_used, |header| {
                        header.children(state.field(Field::Seed).map(|field| {
                            div()
                                .w(unit(94.))
                                .debug_selector(|| "jmask-seed".into())
                                .child(input(field, "Random seed", editable))
                        }))
                    })
                    .child(modes)
                    .child(controls),
            )
            .child(
                div()
                    .id("jmask-parameters")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(unit(4.))
                    .p(unit(4.))
                    .children(
                        settings
                            .parameters
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| p.visible)
                            .map(|(index, parameter)| {
                                Row {
                                    index,
                                    state,
                                    scope: &scope,
                                    editable,
                                    parameter_count,
                                    cx,
                                }
                                .render(parameter, &draft.controls[index])
                            }),
                    ),
            )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Generator {
    Constant,
    Random,
    Oscillator,
    Segment,
    ItemList,
    Probability,
}

impl Generator {
    const ALL: [Self; 6] = [
        Self::Constant,
        Self::Random,
        Self::Oscillator,
        Self::Segment,
        Self::ItemList,
        Self::Probability,
    ];

    fn of(generator: &JMaskGenerator) -> Self {
        match generator {
            JMaskGenerator::Constant { .. } => Self::Constant,
            JMaskGenerator::Random { .. } => Self::Random,
            JMaskGenerator::Oscillator { .. } => Self::Oscillator,
            JMaskGenerator::Segment { .. } => Self::Segment,
            JMaskGenerator::ItemList { .. } => Self::ItemList,
            JMaskGenerator::Probability { .. } => Self::Probability,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Constant => "Constant",
            Self::Random => "Random",
            Self::Oscillator => "Oscillator",
            Self::Segment => "Segment",
            Self::ItemList => "Item List",
            Self::Probability => "Probability",
        }
    }

    fn create(self, index: usize) -> JMaskGenerator {
        match self {
            Self::Constant => JMaskGenerator::Constant { value: 1. },
            Self::Random => JMaskGenerator::Random {
                min: if index == 1 { 0.5 } else { 0. },
                max: 1.,
            },
            Self::Oscillator => JMaskGenerator::oscillator(),
            Self::Segment => JMaskGenerator::Segment {
                table: Default::default(),
            },
            Self::ItemList => JMaskGenerator::ItemList {
                list_type: 0,
                index: 0,
                direction: 0,
                list_items: vec![1.],
            },
            Self::Probability => JMaskGenerator::Probability {
                settings: Default::default(),
            },
        }
    }
}

impl SoundObjectEditor {
    fn stage_jmask(
        &mut self,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut JMaskContent, &mut Pages) -> Result<(), String>,
    ) {
        if !self.current(scope, window, cx) {
            return;
        }
        let Some(state) = &self.sequencer else { return };
        let mut settings = match state.content(cx) {
            Ok(SoundObjectContent::JMask { settings }) => settings,
            Ok(_) => return,
            Err(message) => {
                self.report(message, cx);
                return;
            }
        };
        let Some(draft) = &state.jmask else { return };
        let mut pages = draft.pages.clone();
        if let Err(message) = edit(&mut settings, &mut pages) {
            self.report(message, cx);
            return;
        }
        let SoundObjectContent::JMask { settings: original } = &scope.binding.content else {
            return;
        };
        let changed = settings != *original;
        let mut draft = Draft::with_pages(settings, pages, changed);
        let fields = draft
            .fields()
            .into_iter()
            .map(|(key, value)| Self::sequence_input(key, value, window, cx))
            .collect();
        let state = self.sequencer.as_mut().expect("JMask editor state");
        state.jmask = Some(draft);
        state.fields = fields;
        self.presentation += 1;
        self.notice = None;
        self.cancel_object_test(cx);
        self.schedule_edit(window, cx);
        cx.notify();
    }
}

fn draft_menu(
    owner: WeakEntity<SoundObjectEditor>,
    scope: Option<Scope>,
    id: String,
    label: &'static str,
    checked: bool,
    edit: impl Fn(&mut JMaskContent, &mut Pages) -> Result<(), String> + 'static,
) -> PopupMenuItem {
    let selector = format!("{id}-{label}");
    PopupMenuItem::element(move |_, _| {
        let selector = selector.clone();
        crate::style::popup::label(label).debug_selector(move || selector.clone())
    })
    .accessibility_label(label)
    .checked(checked)
    .on_click(move |_, window, cx| {
        if !checked && let Some(scope) = &scope {
            _ = owner.update(cx, |view, cx| view.stage_jmask(scope, window, cx, &edit));
        }
    })
}

#[derive(Clone, Copy)]
enum RowEdit {
    AddBefore,
    AddAfter,
    Remove,
    MoveUp,
    MoveDown,
}

impl RowEdit {
    fn apply(self, settings: &mut JMaskContent, index: usize) -> Result<(), String> {
        let parameters = &mut settings.parameters;
        if index >= parameters.len() {
            return Err("The JMask parameter changed.".into());
        }
        match self {
            Self::AddBefore if index >= 3 => parameters.insert(index, Default::default()),
            Self::AddAfter if index >= 2 => parameters.insert(index + 1, Default::default()),
            Self::Remove if index >= 3 => {
                parameters.remove(index);
            }
            Self::MoveUp if index > 3 => parameters.swap(index - 1, index),
            Self::MoveDown if index >= 3 && index + 1 < parameters.len() => {
                parameters.swap(index, index + 1)
            }
            _ => return Err("The JMask parameter cannot move into a reserved slot.".into()),
        }
        Ok(())
    }
}

struct Row<'a, 'cx> {
    index: usize,
    state: &'a State,
    scope: &'a Option<Scope>,
    editable: bool,
    parameter_count: usize,
    cx: &'a Context<'cx, SoundObjectEditor>,
}

impl Row<'_, '_> {
    fn render(&self, parameter: &JMaskParameter, controls: &[Control]) -> Div {
        let index = self.index;
        let selected = Generator::of(&parameter.generator);
        let menu_scope = self.scope.clone();
        let owner = self.cx.weak_entity();
        let count = self.parameter_count;
        let selector = button(("jmask-generator", index), selected.label())
            .debug_selector(move || format!("jmask-generator-{index}"))
            .accessibility_label(format!("p{} generator", index + 1))
            .disabled(!self.editable)
            .dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                let menu = Generator::ALL.into_iter().fold(menu, |menu, choice| {
                    menu.item(draft_menu(
                        owner.clone(),
                        menu_scope.clone(),
                        format!("jmask-generator-{index}"),
                        choice.label(),
                        choice == selected,
                        move |settings, pages| {
                            let parameter = settings
                                .parameters
                                .get_mut(index)
                                .ok_or("The JMask parameter changed.")?;
                            if Generator::of(&parameter.generator) != choice {
                                parameter.change_generator(choice.create(index));
                                pages.retain(|key, _| !key.belongs_to(index));
                            }
                            Ok(())
                        },
                    ))
                });
                let action = |label, edit: RowEdit| {
                    draft_menu(
                        owner.clone(),
                        menu_scope.clone(),
                        format!("jmask-generator-{index}"),
                        label,
                        false,
                        move |settings, pages| {
                            edit.apply(settings, index)?;
                            pages.clear();
                            Ok(())
                        },
                    )
                };
                let mut menu = menu;
                if index >= 2 {
                    menu = menu.item(action("Add After", RowEdit::AddAfter));
                }
                if index >= 3 {
                    menu = menu
                        .item(action("Add Before", RowEdit::AddBefore))
                        .item(action("Remove parameter", RowEdit::Remove));
                    if index > 3 {
                        menu = menu.item(action("Move Up", RowEdit::MoveUp));
                    }
                    if index + 1 < count {
                        menu = menu.item(action("Move Down", RowEdit::MoveDown));
                    }
                }
                menu
            });
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(unit(6.))
            .px(unit(6.))
            .py(unit(2.))
            .bg(rgb(palette::PANEL_HEADER))
            .border_b_1()
            .border_color(rgb(palette::BORDER))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .child(format!("p{}", index + 1)),
            )
            .children(self.state.field(Field::ParameterName(index)).map(|field| {
                div()
                    .w(unit(140.))
                    .child(input(field, "Parameter name", self.editable))
            }))
            .child(div().flex_1())
            .child(selector);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .border_1()
            .border_color(rgb(palette::BORDER))
            .bg(rgb(palette::FIELD_BACKGROUND))
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(unit(3.))
                    .p(unit(4.))
                    .children(controls.iter().map(|control| self.control(control))),
            )
    }

    fn control(&self, item: &Control) -> Div {
        let key = item.key;
        let label = item.label;
        match &item.kind {
            Kind::Graph(table) => self.graph(key, table),
            Kind::Text(_) => control(
                self.state,
                Field::JMask(key),
                key.selector(),
                label,
                80.,
                self.editable,
            ),
            Kind::Select(selected, choices) => {
                let selected = *selected;
                let choices = *choices;
                let scope = self.scope.clone();
                let owner = self.cx.weak_entity();
                let id = key.selector();
                form_row().child(label).child(
                    button(
                        id.clone(),
                        choices.get(selected).copied().unwrap_or("Select"),
                    )
                    .debug_selector(move || id.clone())
                    .accessibility_label(label)
                    .disabled(!self.editable)
                    .dropdown_menu(move |menu, popup_window, _| {
                        let menu = crate::menus::bounded_popup(menu, popup_window);
                        choices
                            .iter()
                            .copied()
                            .enumerate()
                            .fold(menu, |menu, (next, label)| {
                                menu.item(draft_menu(
                                    owner.clone(),
                                    scope.clone(),
                                    key.selector(),
                                    label,
                                    selected == next,
                                    move |settings, _| {
                                        form::apply(settings, key, Edit::Select(next))
                                    },
                                ))
                            })
                    }),
                )
            }
            Kind::Toggle(value) => {
                let scope = self.scope.clone();
                let id = key.selector();
                form_row().child(
                    Checkbox::new(id.clone())
                        .debug_selector(move || id.clone())
                        .blue_label(label)
                        .checked(*value)
                        .disabled(!self.editable)
                        .on_click(self.cx.listener(move |view, _, window, cx| {
                            if let Some(scope) = &scope {
                                view.stage_jmask(scope, window, cx, |settings, pages| {
                                    key.click(settings, pages)
                                });
                            }
                        })),
                )
            }
            Kind::Click => {
                let scope = self.scope.clone();
                let id = key.selector();
                div().child(
                    compact_action(id.clone())
                        .when(key.is_add(), |button| {
                            button.child(action_icon(ActionIcon::Plus))
                        })
                        .blue_label(label)
                        .when(key.is_add(), |button| {
                            button.accessibility_label(format!("Add {label}"))
                        })
                        .debug_selector(move || id.clone())
                        .disabled(!self.editable)
                        .on_click(self.cx.listener(move |view, _, window, cx| {
                            if let Some(scope) = &scope {
                                view.stage_jmask(scope, window, cx, |settings, pages| {
                                    key.click(settings, pages)
                                });
                            }
                        })),
                )
            }
            Kind::Label(text) => div().text_color(rgb(palette::MUTED)).child(text.clone()),
            Kind::Row(children) => {
                form_row().children(children.iter().map(|child| self.control(child)))
            }
            Kind::Section(children) => div()
                .flex()
                .flex_col()
                .gap(unit(3.))
                .px(unit(4.))
                .py(unit(2.))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .when(!label.is_empty(), |section| {
                    section.child(div().font_weight(FontWeight::BOLD).child(label))
                })
                .children(children.iter().map(|child| self.control(child))),
        }
    }
}

fn form_row() -> Div {
    div().flex().flex_wrap().items_center().gap(unit(6.))
}
