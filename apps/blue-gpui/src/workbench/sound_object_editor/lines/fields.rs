use super::*;
use gpui_kit::component::input::InputState;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Name,
    Min,
    Max,
    Resolution,
    Color,
    Channel,
    Space,
}

impl Field {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Name => "Line Name",
            Self::Min => "Min",
            Self::Max => "Max",
            Self::Resolution => "Resolution",
            Self::Color => "Line Color",
            Self::Channel => "Zak Channel",
            Self::Space => "Zak Space",
        }
    }

    pub(super) fn selector(self) -> &'static str {
        match self {
            Self::Name => "score-line-name",
            Self::Min => "score-line-min",
            Self::Max => "score-line-max",
            Self::Resolution => "score-line-resolution",
            Self::Color => "score-line-color",
            Self::Channel => "score-line-channel",
            Self::Space => "score-line-space",
        }
    }

    fn write(
        self,
        content: &mut SoundObjectContent,
        active: usize,
        value: &str,
    ) -> Result<(), String> {
        let integer = || {
            value
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|n| *n >= 0)
                .ok_or_else(|| format!("{} must be a nonnegative integer.", self.label()))
        };
        match (self, &mut *content) {
            (Self::Name, SoundObjectContent::LineObject { lines }) => {
                lines
                    .get_mut(active)
                    .ok_or("The line no longer exists.")?
                    .name = value.trim().into();
            }
            (Self::Channel, SoundObjectContent::ZakLineObject { lines, .. }) => {
                lines
                    .get_mut(active)
                    .ok_or("The Zak line no longer exists.")?
                    .channel = integer()?;
            }
            (Self::Space, SoundObjectContent::ZakLineObject { zak_space, .. }) => {
                *zak_space = integer()?;
            }
            (Self::Min | Self::Max | Self::Resolution | Self::Color, _) => {
                let curve = curve_mut(content, active).ok_or("The line no longer exists.")?;
                match self {
                    Self::Min | Self::Max => {
                        let number = value
                            .trim()
                            .parse::<f64>()
                            .ok()
                            .filter(|n| n.is_finite())
                            .ok_or_else(|| format!("{} must be a finite number.", self.label()))?;
                        if self == Self::Min {
                            curve.min = number;
                        } else {
                            curve.max = number;
                        }
                    }
                    Self::Resolution => curve.resolution = value.trim().into(),
                    Self::Color => {
                        let rgb = crate::color_picker::parse_hex(value)
                            .ok_or("Enter the line color as #RRGGBB.")?;
                        // Keep the authored high byte while replacing RGB.
                        curve.color = (curve.color & !0xffffff) | rgb as i32;
                    }
                    _ => unreachable!(),
                }
            }
            _ => return Err("The active line changed.".into()),
        }
        Ok(())
    }
}

pub(super) struct FieldInput {
    pub(super) kind: Field,
    pub(super) input: Entity<InputState>,
    clean: String,
    _events: Subscription,
    _changed: Subscription,
}

impl FieldInput {
    fn changed(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.value().as_ref() != self.clean
    }
}

impl LineState {
    pub(super) fn field(&self, kind: Field) -> Option<&FieldInput> {
        self.fields.iter().find(|field| field.kind == kind)
    }

    pub(super) fn make_fields(
        binding: &SoundObjectBinding,
        active: usize,
        window: &mut Window,
        cx: &mut Context<SoundObjectEditor>,
    ) -> Vec<FieldInput> {
        let mut initial = Vec::new();
        if let Some((curve, label)) = line(&binding.content, active) {
            if matches!(binding.content, SoundObjectContent::LineObject { .. }) {
                initial.push((Field::Name, label));
            }
            initial.extend([
                (Field::Min, curve.min.to_string()),
                (Field::Max, curve.max.to_string()),
                (Field::Resolution, curve.resolution.clone()),
                (Field::Color, format!("#{:06x}", curve.color & 0xffffff)),
            ]);
        }
        if let SoundObjectContent::ZakLineObject { zak_space, lines } = &binding.content {
            if let Some(line) = lines.get(active) {
                initial.push((Field::Channel, line.channel.to_string()));
            }
            initial.push((Field::Space, zak_space.to_string()));
        }
        initial
            .into_iter()
            .map(|(kind, clean)| {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(clean.clone()));
                let id = input.entity_id();
                let events = crate::workbench::listeners::listen(
                    cx,
                    &input,
                    window,
                    move |editor, input, event, window, cx| {
                        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                            && !input.read(cx).is_composing()
                            && editor
                                .lines
                                .as_ref()
                                .and_then(|lines| lines.field(kind))
                                .is_some_and(|field| {
                                    field.input.entity_id() == id && field.changed(cx)
                                })
                            && let Some(scope) = editor.scope(window, cx)
                            && editor.current(&scope, window, cx)
                        {
                            cx.emit(Request::Apply(scope));
                        }
                    },
                );
                let changed = cx.observe(&input, |_, _, cx| cx.notify());
                FieldInput {
                    kind,
                    input,
                    clean,
                    _events: events,
                    _changed: changed,
                }
            })
            .collect()
    }

    pub(super) fn content(&self, cx: &App) -> Result<SoundObjectContent, String> {
        let mut content = self.binding.content.clone();
        for field in &self.fields {
            if field.input.read(cx).is_composing() {
                return Err("Finish composing the line property first.".into());
            }
            if field.changed(cx) {
                field.kind.write(
                    &mut content,
                    self.active,
                    field.input.read(cx).value().as_ref(),
                )?;
            }
        }
        if curve_mut(&mut content, self.active).is_some_and(|curve| curve.min >= curve.max)
            && self
                .fields
                .iter()
                .any(|field| matches!(field.kind, Field::Min | Field::Max) && field.changed(cx))
        {
            return Err("The minimum must be smaller than the maximum.".into());
        }
        Ok(content)
    }
}

impl SoundObjectEditor {
    pub(in crate::workbench::sound_object_editor) fn line_fields_changed(&self, cx: &App) -> bool {
        self.lines
            .as_ref()
            .is_some_and(|view| view.fields.iter().any(|field| field.changed(cx)))
    }

    pub(in crate::workbench::sound_object_editor) fn prepare_line_fields(
        &self,
        cx: &App,
    ) -> Result<Option<SoundObjectPatch>, String> {
        let Some(view) = self.lines.as_ref().filter(|_| self.line_fields_changed(cx)) else {
            return Ok(None);
        };
        let project = self.project.read(cx);
        if self.inspector_pending
            || !project.can_set_range(cx)
            || !project
                .inspected_sound_object()
                .is_some_and(|b| Rc::ptr_eq(&b, &view.binding))
        {
            return Err(
                "The line property changed in another edit. Press Escape to reload it.".into(),
            );
        }
        Ok(Some(view.binding.patch(SoundObjectEdit::SetContent {
            content: view.content(cx)?,
        })))
    }
}
