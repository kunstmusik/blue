use super::{EditError, Parameter, Settings, Widget, binding_name};
use std::borrow::Cow;
use std::collections::HashMap;

pub(in crate::project::bsb::widget) struct Bindings {
    keys: HashMap<String, usize>,
    parameters: HashMap<String, Option<usize>>,
}

impl Bindings {
    pub(in crate::project::bsb::widget) fn new(root: &Widget, parameters: &[Parameter]) -> Self {
        let mut bindings = Self {
            keys: HashMap::new(),
            parameters: HashMap::new(),
        };
        bindings.collect(root);
        for (index, parameter) in parameters.iter().enumerate() {
            bindings
                .parameters
                .entry(parameter.name.clone())
                .and_modify(|previous| *previous = None)
                .or_insert(Some(index));
        }
        bindings
    }

    fn collect(&mut self, widget: &Widget) {
        let name = &widget.meta.name;
        match &widget.settings {
            Settings::Group { children, .. } => {
                for child in children {
                    self.collect(child);
                }
            }
            Settings::SliderBank(bank) => {
                for index in 0..bank.sliders.len() {
                    self.add(name, &format!("_{index}"), true);
                }
            }
            Settings::XyController(_) => {
                self.add(name, "X", true);
                self.add(name, "Y", true);
            }
            Settings::Lines(lines) => {
                for line in &lines.lines {
                    self.add(name, &format!("_{}", line.name), false);
                }
            }
            Settings::File { .. } | Settings::Channel(_) | Settings::Text(..) => {
                self.add(name, "", false);
            }
            Settings::Number { .. }
            | Settings::Dial { .. }
            | Settings::Check { .. }
            | Settings::Dropdown(_) => self.add(name, "", true),
            Settings::Label(..) => {}
        }
    }

    fn add(&mut self, name: &str, suffix: &str, numeric: bool) {
        let (authored, synced) = key_names(name, suffix, numeric);
        for key in [authored, synced].into_iter().flatten() {
            *self.keys.entry(key.into_owned()).or_default() += 1;
        }
    }

    pub(in crate::project::bsb::widget) fn resolve(
        &self,
        name: &str,
        suffix: &str,
        numeric: bool,
    ) -> Result<Option<usize>, EditError> {
        let (authored, synced) = key_names(name, suffix, numeric);
        let mut parameter = None;
        for key in [authored, synced].into_iter().flatten() {
            if self.keys.get(key.as_ref()).is_some_and(|&count| count > 1) {
                return Err(EditError::AmbiguousBsbBinding);
            }
            if numeric && let Some(index) = self.parameters.get(key.as_ref()) {
                if parameter.is_some() || index.is_none() {
                    return Err(EditError::AmbiguousBsbBinding);
                }
                parameter = *index;
            }
        }
        Ok(parameter)
    }
}

fn key_names<'a>(
    name: &'a str,
    suffix: &str,
    numeric: bool,
) -> (Option<Cow<'a, str>>, Option<Cow<'a, str>>) {
    let key = |name| {
        if suffix.is_empty() {
            Cow::Borrowed(name)
        } else {
            Cow::Owned(format!("{name}{suffix}"))
        }
    };
    // Compilation uses the authored key. Parameter synchronization can also
    // create a binding using the trimmed name.
    let authored = (!name.is_empty() || !suffix.is_empty()).then(|| key(name));
    let name_for_sync = binding_name(name);
    let synced =
        (numeric && !name_for_sync.is_empty() && name_for_sync != name).then(|| key(name_for_sync));
    (authored, synced)
}
