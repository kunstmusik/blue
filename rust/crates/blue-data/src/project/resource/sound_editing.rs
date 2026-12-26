//! Editable values in the standalone or project-library definition draft.
use super::{ResourceField, ResourceFieldKey as Key, Writer};
use crate::project::{
    EditError, ObjectProperties, ObjectPropertiesKind, ObjectPropertyEdit, SoundObjectContent,
    TimeBehavior, score::Object,
};
use std::collections::BTreeMap;

pub(super) fn fields(sound: &Object) -> Vec<ResourceField> {
    let Some(properties) = sound.library_properties() else {
        return Vec::new();
    };
    let field = |key, value| ResourceField { key, value };
    let mut fields = vec![
        field(Key::Name, properties.name.clone()),
        field(Key::SoundStart, properties.start.beats.to_string()),
        field(Key::SoundDuration, properties.duration.beats.to_string()),
        field(
            Key::SoundColor,
            format!("#{:06X}", properties.background_color as u32 & 0x00ff_ffff),
        ),
    ];
    if !matches!(
        properties.kind,
        ObjectPropertiesKind::Comment | ObjectPropertiesKind::AudioFile
    ) {
        fields.extend([
            field(
                Key::SoundBehavior,
                behavior_label(properties.time_behavior).into(),
            ),
            field(
                Key::SoundRepeat,
                properties
                    .repeat_point
                    .map(|repeat| repeat.beats.to_string())
                    .unwrap_or_default(),
            ),
        ]);
    }
    use SoundObjectContent::*;
    match sound.library_text_content() {
        Some(Comment { text }) => fields.push(field(Key::Comments, text)),
        Some(AudioFile {
            file_path,
            csound_post_code,
        }) => {
            fields.extend([
                field(Key::AudioFilePath, file_path),
                field(Key::Code, csound_post_code),
            ]);
        }
        Some(External {
            command_line,
            score_text,
            syntax_type,
        }) => {
            fields.extend([
                field(Key::ExternalCommand, command_line),
                field(Key::ExternalSyntax, syntax_type),
                field(Key::Code, score_text),
            ]);
        }
        Some(Script {
            text,
            on_load_processable,
            ..
        }) => {
            fields.extend([
                field(Key::ProcessOnLoad, on_load_processable.to_string()),
                field(Key::Code, text),
            ]);
        }
        _ => {
            if let Some(text) = sound.library_score_text() {
                fields.push(field(Key::Code, text.into()));
            }
        }
    }
    fields
}

pub(super) fn edited_xml(
    sound: &Object,
    edits: &[(Key, String)],
    context: Option<&crate::time::TimeContext>,
) -> Result<String, String> {
    let fields = fields(sound);
    let mut changes = BTreeMap::new();
    for (key, value) in edits {
        let field = fields
            .iter()
            .find(|field| field.key == *key)
            .ok_or_else(|| format!("{} is unavailable for this library item.", key.label()))?;
        if changes.insert(*key, (field, value)).is_some() {
            return Err(format!("{} was supplied more than once.", key.label()));
        }
    }
    let originals = sound.library_properties();
    let mut candidate = sound.clone();
    let value = |key| {
        changes
            .get(&key)
            .filter(|(field, value)| field.value != **value)
            .map(|(_, value)| value.as_str())
    };
    if let Some(originals) = originals {
        let properties = property_edits(&originals, value)?;
        candidate
            .edit_library_properties(&properties, context)
            .map_err(|error| error.to_string())?;
        edit_text(&mut candidate, value).map_err(|error| error.to_string())?;
    }
    let mut writer = Writer::for_effect_transfer();
    candidate.write_live(&mut writer);
    Ok(writer.finish())
}

fn property_edits<'a>(
    original: &ObjectProperties,
    value: impl Fn(Key) -> Option<&'a str>,
) -> Result<Vec<ObjectPropertyEdit>, String> {
    use ObjectPropertyEdit::*;
    let mut edits = Vec::new();
    if let Some(name) = value(Key::Name) {
        edits.push(Rename { name: name.into() });
    }
    if let Some(color) = value(Key::SoundColor) {
        let color = color
            .trim()
            .strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .and_then(|hex| i64::from_str_radix(hex, 16).ok())
            .ok_or("Color must contain six hexadecimal digits, such as #336699.")?;
        edits.push(SetColor { color });
    }
    let start = value(Key::SoundStart)
        .map(|start| beats(Key::SoundStart, start))
        .transpose()?;
    let duration = value(Key::SoundDuration)
        .map(|duration| beats(Key::SoundDuration, duration))
        .transpose()?;
    let start_first = !start.is_some_and(|next| next > original.start.beats);
    let start_edit = start.map(|beats| SetStart {
        beats,
        time_base: original.start.time_base,
    });
    let duration_edit = duration.map(|beats| SetDuration {
        beats,
        time_base: original.duration.time_base,
    });
    // Validate a shrinking side of the interval first so a valid batch
    // cannot overflow temporarily because of the other field's old value.
    if start_first {
        edits.extend(start_edit);
        edits.extend(duration_edit);
    } else {
        edits.extend(duration_edit);
        edits.extend(start_edit);
    }
    if let Some(behavior) = value(Key::SoundBehavior) {
        edits.push(SetTimeBehavior {
            behavior: match behavior.trim() {
                "Scale" => TimeBehavior::Scale,
                "Repeat" => TimeBehavior::Repeat,
                "Repeat (Classic)" => TimeBehavior::RepeatClassic,
                "None" => TimeBehavior::None,
                _ => return Err("Choose a supported time behavior for this SoundObject.".into()),
            },
        });
    }
    if let Some(repeat) = value(Key::SoundRepeat) {
        edits.push(if repeat.trim().is_empty() {
            DisableRepeatPoint
        } else {
            SetRepeatPoint {
                beats: beats(Key::SoundRepeat, repeat)?,
                time_base: original
                    .repeat_point
                    .map_or(original.duration.time_base, |point| point.time_base),
            }
        });
    }
    Ok(edits)
}

fn beats(key: Key, value: &str) -> Result<f64, String> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|beats| beats.is_finite())
        .ok_or_else(|| format!("{} must be a finite number.", key.label()))
}

fn behavior_label(behavior: TimeBehavior) -> &'static str {
    match behavior {
        TimeBehavior::NotSupported => "Not supported",
        TimeBehavior::Scale => "Scale",
        TimeBehavior::Repeat => "Repeat",
        TimeBehavior::RepeatClassic => "Repeat (Classic)",
        TimeBehavior::None => "None",
    }
}

fn edit_text<'a>(
    candidate: &mut Object,
    value: impl Fn(Key) -> Option<&'a str>,
) -> Result<(), EditError> {
    if ![
        Key::Code,
        Key::Comments,
        Key::AudioFilePath,
        Key::ExternalCommand,
        Key::ExternalSyntax,
        Key::ProcessOnLoad,
    ]
    .into_iter()
    .any(|key| value(key).is_some())
    {
        return Ok(());
    }
    use SoundObjectContent::*;
    let Some(mut content) = candidate.library_text_content() else {
        if let Some(text) = value(Key::Code) {
            candidate.edit_library_score_text(text)?;
        }
        return Ok(());
    };
    let replace = |field: &mut String, key| {
        if let Some(text) = value(key) {
            *field = text.into();
        }
    };
    match &mut content {
        Comment { text } => replace(text, Key::Comments),
        AudioFile {
            file_path,
            csound_post_code,
        } => {
            replace(file_path, Key::AudioFilePath);
            replace(csound_post_code, Key::Code);
        }
        External {
            command_line,
            score_text,
            syntax_type,
        } => {
            replace(command_line, Key::ExternalCommand);
            replace(syntax_type, Key::ExternalSyntax);
            replace(score_text, Key::Code);
        }
        Script {
            text,
            on_load_processable,
            ..
        } => {
            if let Some(checked) = value(Key::ProcessOnLoad) {
                *on_load_processable =
                    checked.parse().map_err(|_| EditError::InvalidProjectText)?;
            }
            replace(text, Key::Code);
        }
        _ => return Err(EditError::UnsupportedSoundObjectContent),
    }
    candidate.edit_library_text_content(content)
}
