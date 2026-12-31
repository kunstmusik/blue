//! Translate a private scalar to an ordinary BSB performance edit.
use crate::project::{
    BsbAxis, BsbBinding, BsbDropdownItem, BsbEdit, BsbKind, BsbWidget, EditError,
};

pub(super) enum Target<'a> {
    Scalar(&'a str),
    Toggle(&'a str),
    Menu(&'a str, &'a [BsbDropdownItem]),
    Bank(&'a str, usize),
    X(&'a str, f64),
    Y(&'a str, f64),
}

impl Target<'_> {
    pub(super) fn edit(self, value: f64) -> Result<BsbEdit, EditError> {
        let edit = match self {
            Self::Scalar(widget) => BsbEdit::SetValue {
                widget: widget.into(),
                value,
            },
            Self::Toggle(widget) if matches!(value, 0. | 1.) => BsbEdit::SetChecked {
                widget: widget.into(),
                checked: value == 1.,
            },
            Self::Menu(widget, items) if value >= 0. && value.fract() == 0. => {
                let item = items
                    .get(value as usize)
                    .ok_or(EditError::InvalidBsbValue)?;
                BsbEdit::SelectItem {
                    widget: widget.into(),
                    item: item.id.clone(),
                }
            }
            Self::Bank(widget, index) => BsbEdit::SetSlider {
                widget: widget.into(),
                index,
                value,
            },
            Self::X(widget, y) => BsbEdit::SetXy {
                widget: widget.into(),
                x: value,
                y,
            },
            Self::Y(widget, x) => BsbEdit::SetXy {
                widget: widget.into(),
                x,
                y: value,
            },
            _ => return Err(EditError::InvalidBsbValue),
        };
        Ok(edit)
    }
}

pub(super) fn find<'a>(widgets: &'a [BsbWidget], parameter: &str) -> Option<Target<'a>> {
    let matches = |binding: &BsbBinding| {
        binding.parameter_id.as_deref() == Some(parameter) && binding.lock.is_none()
    };
    widgets.iter().find_map(|widget| {
        let id = widget.id.as_str();
        match &widget.kind {
            BsbKind::Group { children, .. } => find(children, parameter),
            BsbKind::Knob { binding, .. }
            | BsbKind::Slider { binding, .. }
            | BsbKind::Value { binding, .. }
                if matches(binding) =>
            {
                Some(Target::Scalar(id))
            }
            BsbKind::CheckBox { binding, .. } if matches(binding) => Some(Target::Toggle(id)),
            BsbKind::Dropdown { binding, items, .. } if matches(binding) && !items.is_empty() => {
                Some(Target::Menu(id, items))
            }
            BsbKind::SliderBank { sliders, .. } => sliders
                .iter()
                .position(|slider| matches(&slider.binding))
                .map(|index| Target::Bank(id, index)),
            BsbKind::XyController { x_axis, y_axis, .. }
                if matches(&x_axis.binding) && preserves_axis(y_axis) =>
            {
                Some(Target::X(id, y_axis.value))
            }
            BsbKind::XyController { x_axis, y_axis, .. }
                if matches(&y_axis.binding) && preserves_axis(x_axis) =>
            {
                Some(Target::Y(id, x_axis.value))
            }
            _ => None,
        }
    })
}

// A BSB XY edit applies both coordinates. Passing an unchanged widget value
// would still write the other axis's manual parameter if the two differ.
fn preserves_axis(axis: &BsbAxis) -> bool {
    axis.binding.automation_enabled
        || axis
            .binding
            .fixed_value
            .is_none_or(|fixed| fixed == axis.value)
}
