//! Project Defaults settings: layer group, height, UDO style, rulers, snap, and SMPTE format.
use super::{
    Settings,
    view::{checkbox, text_field},
};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{
    DefaultLayerGroup as ModelLayerGroup, NewProjectDefaults, ProjectOpcodeStyle,
};
use gpui_kit::{
    base::Disableable as _,
    component::{Sizable as _, Size, button::Button, menu::DropdownMenu as _},
    *,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DefaultLayerGroup {
    #[default]
    #[serde(rename = "TRACK")]
    Track,
    #[serde(rename = "SOUND_OBJECT")]
    SoundObject,
}

impl DefaultLayerGroup {
    pub(crate) const ALL: [Self; 2] = [Self::Track, Self::SoundObject];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Track => "Track Layer",
            Self::SoundObject => "SoundObject Layer",
        }
    }

    pub(crate) fn to_model(self) -> ModelLayerGroup {
        match self {
            Self::Track => ModelLayerGroup::Track,
            Self::SoundObject => ModelLayerGroup::SoundObject,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DefaultUdoStyle {
    #[serde(rename = "CLASSIC")]
    Classic,
    #[default]
    #[serde(rename = "MODERN")]
    Modern,
}

impl DefaultUdoStyle {
    pub(crate) const ALL: [Self; 2] = [Self::Classic, Self::Modern];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Modern => "Modern",
        }
    }

    pub(crate) fn to_project_style(self) -> ProjectOpcodeStyle {
        match self {
            Self::Classic => ProjectOpcodeStyle::Classic,
            Self::Modern => ProjectOpcodeStyle::Modern,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum TimeBaseChoice {
    #[default]
    Beats,
    Bbt,
    Bbst,
    Bbf,
    Time,
    Seconds,
    Smpte,
    Frame,
}

impl TimeBaseChoice {
    pub(crate) const ALL: [Self; 8] = [
        Self::Beats,
        Self::Bbt,
        Self::Bbst,
        Self::Bbf,
        Self::Time,
        Self::Seconds,
        Self::Smpte,
        Self::Frame,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Beats => "Beats",
            Self::Time => "Time",
            Self::Seconds => "Seconds",
            Self::Frame => "Samples",
            _ => self.token(),
        }
    }

    fn token(self) -> &'static str {
        match self {
            Self::Beats => "BEATS",
            Self::Bbt => "BBT",
            Self::Bbst => "BBST",
            Self::Bbf => "BBF",
            Self::Time => "TIME",
            Self::Seconds => "SECONDS",
            Self::Smpte => "SMPTE",
            Self::Frame => "FRAME",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum SnapValueChoice {
    Bar,
    Half,
    #[default]
    Beat,
    Eighth,
    Sixteenth,
    ThirtySecond,
    SixtyFourth,
    QuarterTriplet,
    EighthTriplet,
    SixteenthTriplet,
    OneSecond,
    HundredMs,
    TenMs,
    OneMs,
    Frame,
    Sample,
    Auto,
}

impl SnapValueChoice {
    pub(crate) const ALL: [Self; 17] = [
        Self::Bar,
        Self::Half,
        Self::Beat,
        Self::Eighth,
        Self::Sixteenth,
        Self::ThirtySecond,
        Self::SixtyFourth,
        Self::QuarterTriplet,
        Self::EighthTriplet,
        Self::SixteenthTriplet,
        Self::OneSecond,
        Self::HundredMs,
        Self::TenMs,
        Self::OneMs,
        Self::Frame,
        Self::Sample,
        Self::Auto,
    ];

    pub(crate) fn label(self) -> &'static str {
        crate::workbench::snap::snap_label(self.token()).1
    }

    fn token(self) -> &'static str {
        match self {
            Self::Bar => "BAR",
            Self::Half => "HALF",
            Self::Beat => "BEAT",
            Self::Eighth => "EIGHTH",
            Self::Sixteenth => "SIXTEENTH",
            Self::ThirtySecond => "THIRTY_SECOND",
            Self::SixtyFourth => "SIXTY_FOURTH",
            Self::QuarterTriplet => "QUARTER_TRIPLET",
            Self::EighthTriplet => "EIGHTH_TRIPLET",
            Self::SixteenthTriplet => "SIXTEENTH_TRIPLET",
            Self::OneSecond => "ONE_SECOND",
            Self::HundredMs => "HUNDRED_MS",
            Self::TenMs => "TEN_MS",
            Self::OneMs => "ONE_MS",
            Self::Frame => "FRAME",
            Self::Sample => "SAMPLE",
            Self::Auto => "AUTO",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SmpteFormatChoice {
    #[serde(rename = "23.976:NDF")]
    Fps23_976,
    #[default]
    #[serde(rename = "24:NDF")]
    Fps24,
    #[serde(rename = "25:NDF")]
    Fps25,
    #[serde(rename = "29.97:NDF")]
    Fps29_97Ndf,
    #[serde(rename = "29.97:DF")]
    Fps29_97Df,
    #[serde(rename = "30:NDF")]
    Fps30,
    #[serde(rename = "50:NDF")]
    Fps50,
    #[serde(rename = "59.94:NDF")]
    Fps59_94Ndf,
    #[serde(rename = "59.94:DF")]
    Fps59_94Df,
    #[serde(rename = "60:NDF")]
    Fps60,
}

impl SmpteFormatChoice {
    pub(crate) const ALL: [Self; 10] = [
        Self::Fps23_976,
        Self::Fps24,
        Self::Fps25,
        Self::Fps29_97Ndf,
        Self::Fps29_97Df,
        Self::Fps30,
        Self::Fps50,
        Self::Fps59_94Ndf,
        Self::Fps59_94Df,
        Self::Fps60,
    ];

    pub(crate) fn frame_rate(self) -> f64 {
        match self {
            Self::Fps23_976 => 23.976,
            Self::Fps24 => 24.0,
            Self::Fps25 => 25.0,
            Self::Fps29_97Ndf | Self::Fps29_97Df => 29.97,
            Self::Fps30 => 30.0,
            Self::Fps50 => 50.0,
            Self::Fps59_94Ndf | Self::Fps59_94Df => 59.94,
            Self::Fps60 => 60.0,
        }
    }

    pub(crate) fn drop_frame(self) -> bool {
        matches!(self, Self::Fps29_97Df | Self::Fps59_94Df)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Fps23_976 => "23.976 fps",
            Self::Fps24 => "24 fps",
            Self::Fps25 => "25 fps",
            Self::Fps29_97Ndf => "29.97 fps (NDF)",
            Self::Fps29_97Df => "29.97 fps (DF)",
            Self::Fps30 => "30 fps",
            Self::Fps50 => "50 fps",
            Self::Fps59_94Ndf => "59.94 fps (NDF)",
            Self::Fps59_94Df => "59.94 fps (DF)",
            Self::Fps60 => "60 fps",
        }
    }
}

const LAYER_HEIGHT_INDICES: [u8; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 8];

fn layer_height_label(index: u8) -> &'static str {
    match index {
        0 => "1",
        1 => "2",
        2 => "3",
        3 => "4",
        4 => "5",
        5 => "6",
        6 => "7",
        7 => "8",
        8 => "9",
        _ => "1",
    }
}

fn default_secondary_time_base() -> TimeBaseChoice {
    TimeBaseChoice::Time
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ProjectDefaults {
    pub layer_group: DefaultLayerGroup,
    pub layer_height_default: u8,
    pub udo_style: DefaultUdoStyle,
    pub primary_time_base: TimeBaseChoice,
    pub secondary_ruler_enabled: bool,
    #[serde(default = "default_secondary_time_base")]
    pub secondary_time_base: TimeBaseChoice,
    pub snap_enabled: bool,
    pub snap_value: SnapValueChoice,
    pub smpte_format: SmpteFormatChoice,
}

impl Default for ProjectDefaults {
    fn default() -> Self {
        Self {
            layer_group: DefaultLayerGroup::Track,
            layer_height_default: 0,
            udo_style: DefaultUdoStyle::Modern,
            primary_time_base: TimeBaseChoice::Beats,
            secondary_ruler_enabled: false,
            secondary_time_base: default_secondary_time_base(),
            snap_enabled: false,
            snap_value: SnapValueChoice::Beat,
            smpte_format: SmpteFormatChoice::Fps24,
        }
    }
}

impl ProjectDefaults {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.layer_height_default > 8 {
            return Err("Default Layer Height must be between 1 and 9.".into());
        }
        Ok(())
    }

    pub(crate) fn to_new_project_defaults(&self) -> NewProjectDefaults {
        NewProjectDefaults {
            layer_group: self.layer_group.to_model(),
            layer_height_index: self.layer_height_default,
            primary_time_base: self.primary_time_base.token().into(),
            secondary_ruler_enabled: self.secondary_ruler_enabled,
            secondary_time_base: self.secondary_time_base.token().into(),
            snap_enabled: self.snap_enabled,
            snap_value: self.snap_value.token().into(),
            smpte_frame_rate: self.smpte_format.frame_rate(),
            smpte_drop_frame: self.smpte_format.drop_frame(),
        }
    }
}

impl Settings {
    fn project_toggle(
        &self,
        id: &'static str,
        label: &'static str,
        field: fn(&mut ProjectDefaults) -> &mut bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let checked = *field(&mut self.project.clone());
        checkbox(id, label, checked).on_click(cx.listener(move |this, value, _, cx| {
            *field(&mut this.project) = *value;
            this.changed(cx);
        }))
    }

    #[allow(clippy::too_many_arguments)]
    fn project_select<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        title: &'static str,
        choices: &'static [T],
        label: fn(T) -> &'static str,
        field: fn(&mut ProjectDefaults) -> &mut T,
        enabled: fn(&ProjectDefaults) -> bool,
        indented: bool,
        cx: &Context<Self>,
    ) -> Div {
        let owner = cx.weak_entity();
        let value = self.project.clone();
        let selected = label(*field(&mut value.clone()));
        let is_enabled = enabled(&value);
        let button = Button::new(id)
            .with_size(Size::Small)
            .outline()
            .blue_label(selected)
            .accessibility_label(format!("{title}, {selected}"))
            .dropdown_caret(true)
            .disabled(!is_enabled)
            .w(unit(190.))
            .h(unit(30.))
            .px(unit(10.))
            .blue_text(TextRole::Body)
            .bg(rgb(palette::CANVAS));
        let control: AnyElement = if is_enabled {
            button
                .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, popup_window, _| {
                    let menu = crate::menus::bounded_popup(menu, popup_window);
                    choices.iter().fold(menu, |menu, &choice| {
                        let owner = owner.clone();
                        let expected = value.clone();
                        menu.item(crate::style::popup::item(label(choice)).on_click(
                            move |_, _, cx| {
                                let _ = owner.update(cx, |settings, cx| {
                                    if settings.project == expected && enabled(&settings.project) {
                                        *field(&mut settings.project) = choice;
                                        settings.changed(cx);
                                    }
                                });
                            },
                        ))
                    })
                })
                .into_any_element()
        } else {
            button.into_any_element()
        };
        let mut row = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(unit(4.))
            .child({
                let mut text = div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(palette::MUTED));
                if !is_enabled {
                    text = text.opacity(0.5);
                }
                text.child(title)
            })
            .child(div().debug_selector(move || id.into()).child(control));
        if indented {
            row = row.pl(unit(24.));
        }
        row
    }

    pub(super) fn project_panel(&self, panel: Div, cx: &Context<Self>) -> Div {
        let always = |_: &ProjectDefaults| true;
        panel
            .child(text_field(
                "settings-author",
                "Default Author",
                &self.author,
                400.,
            ))
            .child(
                checkbox("settings-mixer", "Mixer Enabled", self.mixer).on_click(cx.listener(
                    |this, value, _, cx| {
                        this.mixer = *value;
                        this.changed(cx);
                    },
                )),
            )
            .child(self.project_select(
                "settings-layer-group",
                "Default Layer Group",
                &DefaultLayerGroup::ALL,
                DefaultLayerGroup::label,
                |p| &mut p.layer_group,
                always,
                false,
                cx,
            ))
            .child(self.project_select(
                "settings-layer-height",
                "Default Layer Height",
                &LAYER_HEIGHT_INDICES,
                layer_height_label,
                |p| &mut p.layer_height_default,
                always,
                false,
                cx,
            ))
            .child(self.project_select(
                "settings-udo-style",
                "Default UDO Style",
                &DefaultUdoStyle::ALL,
                DefaultUdoStyle::label,
                |p| &mut p.udo_style,
                always,
                false,
                cx,
            ))
            .child(self.project_select(
                "settings-primary-time-base",
                "Primary Ruler",
                &TimeBaseChoice::ALL,
                TimeBaseChoice::label,
                |p| &mut p.primary_time_base,
                always,
                false,
                cx,
            ))
            .child(self.project_toggle(
                "settings-secondary-ruler-enabled",
                "Secondary Ruler Enabled",
                |p| &mut p.secondary_ruler_enabled,
                cx,
            ))
            .child(self.project_select(
                "settings-secondary-time-base",
                "Secondary Ruler",
                &TimeBaseChoice::ALL,
                TimeBaseChoice::label,
                |p| &mut p.secondary_time_base,
                |p| p.secondary_ruler_enabled,
                true,
                cx,
            ))
            .child(self.project_toggle(
                "settings-snap-enabled",
                "Snap Enabled",
                |p| &mut p.snap_enabled,
                cx,
            ))
            .child(self.project_select(
                "settings-snap-value",
                "Snap Value",
                &SnapValueChoice::ALL,
                SnapValueChoice::label,
                |p| &mut p.snap_value,
                |p| p.snap_enabled,
                true,
                cx,
            ))
            .child(self.project_select(
                "settings-smpte-format",
                "SMPTE Format",
                &SmpteFormatChoice::ALL,
                SmpteFormatChoice::label,
                |p| &mut p.smpte_format,
                always,
                false,
                cx,
            ))
    }
}

#[cfg(test)]
mod wording {
    use super::{DefaultUdoStyle, ProjectDefaults, SnapValueChoice, TimeBaseChoice};

    #[test]
    fn project_labels_leave_settings_and_new_document_tokens_intact() {
        assert_eq!(DefaultUdoStyle::Modern.label(), "Modern");
        assert_eq!(
            serde_json::to_value(DefaultUdoStyle::Modern).unwrap(),
            "MODERN"
        );
        for (base, label) in TimeBaseChoice::ALL.into_iter().zip([
            "Beats", "BBT", "BBST", "BBF", "Time", "Seconds", "SMPTE", "Samples",
        ]) {
            assert_eq!(base.label(), label);
            let model = ProjectDefaults {
                primary_time_base: base,
                secondary_time_base: base,
                ..Default::default()
            }
            .to_new_project_defaults();
            assert_eq!(serde_json::to_value(base).unwrap(), model.primary_time_base);
            assert_eq!(model.secondary_time_base, model.primary_time_base);
        }
        for (snap_value, label) in SnapValueChoice::ALL.into_iter().zip([
            "Bar", "1/2", "Beat", "1/8", "1/16", "1/32", "1/64", "1/4T", "1/8T", "1/16T", "1 sec",
            "100 ms", "10 ms", "1 ms", "Frame", "Sample", "Auto",
        ]) {
            let model = ProjectDefaults {
                snap_value,
                ..Default::default()
            }
            .to_new_project_defaults();
            assert_eq!(snap_value.label(), label);
            assert_eq!(serde_json::to_value(snap_value).unwrap(), model.snap_value);
        }
    }
}
