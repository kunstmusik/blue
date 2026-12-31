//! Score panning predates Mixer ownership. Validate each pair in source
//! precedence order, comparing canonical values rather than XML spelling.
use super::super::{mixer::PAN_LAWS_DB, xml::number};
use super::{Element, Issue, Result};

fn value(owner: &Element, name: &str) -> Result<Option<String>> {
    let Some(raw) = owner.attr(name) else {
        return Ok(None);
    };
    if name != "panLawDb" {
        return Ok(Some(owner.attr_bool(name)?.to_string()));
    }
    let law = owner.attr_number(name)?;
    if !PAN_LAWS_DB.contains(&law) {
        return Err(owner.issue(
            "value",
            Some("@panLawDb"),
            Some(raw),
            "Unsupported pan law.",
            "Use 0, -3, -4.5 or -6 dB.",
        ));
    }
    Ok(Some(number(law)))
}

fn legacy_mixer(score: &Element) -> Element {
    // A present Mixer defaults to enabled, unlike a missing one.
    let mut mixer = Element::container("mixer", score.path.clone());
    for field in ["enabled", "enableMeters"] {
        let mut flag = Element::container(field, score.path.clone());
        flag.content = "false".into();
        mixer.children.push(flag);
    }
    mixer
}

pub(super) fn migrate(
    root: &mut Element,
    score: &mut Element,
    warnings: &mut Vec<Issue>,
) -> Result<()> {
    let mut mixer = root.take("mixer");
    for name in ["panningEnabled", "panLawDb", "panOffCenterBoost"] {
        let historical = value(score, name)?;
        let current = match &mixer {
            Some(owner) => value(owner, name)?,
            None => None,
        };
        let Some(old) = historical else { continue };
        if let Some(current) = current {
            if current != old {
                warnings.push(score.issue(
                    "P-PANNING-PRECEDENCE",
                    Some(&format!("@{name}")),
                    score.attr(name),
                    "Mixer panning overrides a differing historical Score value.",
                    "Canonical save retains the Mixer value under the documented per-field precedence rule.",
                ).warning());
            }
        } else {
            mixer
                .get_or_insert_with(|| legacy_mixer(score))
                .attributes
                .push((name.into(), old));
        }
        score.attributes.retain(|(key, _)| key != name);
    }
    root.children.extend(mixer);
    Ok(())
}
