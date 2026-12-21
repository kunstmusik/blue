use super::*;
use blue_data::project::{JMaskContent, JMaskGenerationMode, JMaskGenerator, JMaskParameter};
use gpui_kit::component::{
    checkbox::Checkbox,
    menu::{DropdownMenu, PopupMenuItem},
};

pub(super) fn fields(settings: &JMaskContent) -> Vec<(Field, String)> {
    let mut fields = vec![(Field::Seed, settings.seed.clone())];
    for (index, parameter) in settings
        .parameters
        .iter()
        .enumerate()
        .filter(|(_, p)| p.visible)
    {
        fields.push((Field::ParameterName(index), parameter.name.clone()));
        match parameter.generator {
            JMaskGenerator::Constant { value } => {
                fields.push((Field::Constant(index), value.to_string()))
            }
            JMaskGenerator::Random { min, max } => {
                fields.push((Field::RandomMin(index), min.to_string()));
                fields.push((Field::RandomMax(index), max.to_string()));
            }
        }
    }
    fields
}

pub(super) fn write_field(
    settings: &mut JMaskContent,
    key: Field,
    text: &str,
) -> Result<(), String> {
    let generator_number = || {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .ok_or_else(|| "Enter a finite number for the generator.".to_owned())
    };
    match key {
        Field::Seed => {
            settings.seed = text
                .trim()
                .parse::<i64>()
                .map_err(|_| "Enter an integer for the JMask seed.")?
                .to_string();
        }
        Field::ParameterName(index) => settings.parameters[index].name = text.into(),
        Field::Constant(index) => {
            settings.parameters[index].generator = JMaskGenerator::Constant {
                value: generator_number()?,
            };
        }
        Field::RandomMin(index) | Field::RandomMax(index) => {
            let JMaskGenerator::Random { min, max } = &mut settings.parameters[index].generator
            else {
                return Err("The JMask generator changed.".into());
            };
            if matches!(key, Field::RandomMin(_)) {
                *min = generator_number()?;
            } else {
                *max = generator_number()?;
            }
        }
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
    let mut item = PopupMenuItem::new(label);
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
        settings: &JMaskContent,
        state: &State,
        scope: Option<Scope>,
        editable: bool,
        controls: Div,
        cx: &Context<Self>,
    ) -> Div {
        let buttons = editable && !state.changed(cx);
        let menu_scope = scope.clone();
        let owner = cx.weak_entity();
        let binding = state.binding.clone();
        let visibility = button("jmask-visibility", "⌄")
            .accessibility_label("Parameter Visibility")
            .disabled(!buttons)
            .dropdown_menu(move |menu, _, _| {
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
            .label("Seed")
            .checked(settings.seed_used)
            .disabled(!buttons)
            .on_click(cx.listener(move |view, enabled: &bool, window, cx| {
                if let Some(scope) = &seed_scope {
                    view.change_sequence(scope, window, cx, |content| {
                        if let SoundObjectContent::JMask { settings } = content {
                            settings.seed_used = *enabled;
                        }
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
            .dropdown_menu(move |menu, _, _| {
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
        let add = button("jmask-add", "+ Parameter")
            .disabled(!buttons)
            .on_click(cx.listener(move |view, _, window, cx| {
                if let Some(scope) = &add_scope {
                    view.change_sequence(scope, window, cx, |content| {
                        if let SoundObjectContent::JMask { settings } = content {
                            settings.parameters.push(JMaskParameter {
                                name: String::new(),
                                visible: true,
                                generator: JMaskGenerator::Constant { value: 1. },
                            });
                        }
                        Ok(())
                    });
                }
            }));
        surface(self.notice.as_deref())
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
                                parameter_row(
                                    index, parameter, state, &scope, editable, buttons, cx,
                                )
                            }),
                    ),
            )
    }
}

fn parameter_row(
    index: usize,
    parameter: &JMaskParameter,
    state: &State,
    scope: &Option<Scope>,
    editable: bool,
    buttons: bool,
    cx: &Context<SoundObjectEditor>,
) -> Div {
    let random = matches!(parameter.generator, JMaskGenerator::Random { .. });
    let owner = cx.weak_entity();
    let menu_scope = scope.clone();
    let selector = button(
        ("jmask-generator", index),
        if random { "Random" } else { "Constant" },
    )
    .accessibility_label(format!("p{} generator", index + 1))
    .disabled(!buttons)
    .dropdown_menu(move |menu, _, _| {
        let constant = apply_menu(
            owner.clone(),
            menu_scope.clone(),
            "Constant",
            Some(!random),
            move |settings| {
                if random {
                    settings.parameters[index].generator = JMaskGenerator::Constant { value: 1. };
                }
            },
        );
        let random_item = apply_menu(
            owner.clone(),
            menu_scope.clone(),
            "Random",
            Some(random),
            move |settings| {
                if !random {
                    // A positive floor prevents zero or negative time steps in p2.
                    let min = if index == 1 { 0.5 } else { 0. };
                    settings.parameters[index].generator = JMaskGenerator::Random { min, max: 1. };
                }
            },
        );
        let menu = menu.item(constant).item(random_item);
        if index >= 3 {
            menu.item(apply_menu(
                owner.clone(),
                menu_scope.clone(),
                "Remove parameter",
                None,
                move |settings| {
                    settings.parameters.remove(index);
                },
            ))
        } else {
            menu
        }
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
        .children(state.field(Field::ParameterName(index)).map(|field| {
            div()
                .w(unit(140.))
                .child(input(field, "Parameter name", editable))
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
                .flex_wrap()
                .gap(unit(8.))
                .px(unit(6.))
                .py(unit(3.))
                .when(random, |body| {
                    body.child(control(
                        state,
                        Field::RandomMin(index),
                        format!("jmask-min-{index}"),
                        "Min",
                        80.,
                        editable,
                    ))
                    .child(control(
                        state,
                        Field::RandomMax(index),
                        format!("jmask-max-{index}"),
                        "Max",
                        80.,
                        editable,
                    ))
                })
                .when(!random, |body| {
                    body.child(control(
                        state,
                        Field::Constant(index),
                        format!("jmask-value-{index}"),
                        "Value",
                        80.,
                        editable,
                    ))
                }),
        )
}
