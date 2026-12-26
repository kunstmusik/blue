//! A readout displays the current preview to two decimal places. Its draft
//! starts from the authored number, including precision hidden by that format.
use super::{
    MixerPanel,
    drafts::{Field, MixerDraft},
    inserts::Scope,
    level::{AUTOMATION_HINT, MAX_DB, MIN_DB},
};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::MixerChannel;
use gpui_kit::{
    component::{
        input::{AnyInputState, Input},
        tooltip::Tooltip,
    },
    *,
};

pub(super) fn level_label(db: f64) -> String {
    format!("{} dB", super::super::transport::format::fixed(db, 2))
}

pub(super) fn parse_level(text: &str, original: f64) -> Result<Option<f64>, &'static str> {
    let level = text
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or("Enter a finite number of decibels.")?;
    // Accepting the displayed spelling of a legacy outlier isn't a change.
    Ok((level != original).then(|| level.clamp(MIN_DB, MAX_DB)))
}

impl MixerPanel {
    pub(super) fn level_readout(
        &self,
        index: usize,
        channel: &MixerChannel,
        displayed_level: f64,
        scope: &Scope,
        cx: &Context<Self>,
    ) -> AnyElement {
        let base = div()
            .id(("mixer-level-value", index))
            .debug_selector(move || format!("mixer-level-value-{index}"))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(unit(20.))
            .blue_text(TextRole::Subheadline)
            .text_color(rgb(palette::MUTED));
        let name = super::view::display_name(channel, index);
        if let Some(MixerDraft {
            kind: Field::Level { target, .. },
            input: AnyInputState::Input(input),
            ..
        }) = &self.draft
            && *target == channel.id
        {
            return base
                .child(
                    div()
                        .debug_selector(move || format!("mixer-level-input-{index}"))
                        .flex()
                        .items_center()
                        .w(unit(56.))
                        .h(unit(18.))
                        .border(unit(1.))
                        .border_color(rgb(palette::FOCUS))
                        .rounded(unit(2.))
                        .bg(rgb(palette::CANVAS))
                        .text_color(rgb(palette::FOREGROUND))
                        .child(
                            Styled::h(Input::new(input), unit(16.))
                                .px(unit(2.))
                                .py(unit(0.))
                                .aria_label(format!("{name} level in dB"))
                                .appearance(false)
                                .blue_text(TextRole::Body)
                                .text_center(),
                        ),
                )
                .into_any_element();
        }
        let label = level_label(displayed_level);
        let base = base
            .aria_label(format!("{name} level {label}"))
            .child(label);
        if channel.level_automated {
            return base
                .tooltip(|w, cx| Tooltip::new(AUTOMATION_HINT).build(w, cx))
                .into_any_element();
        }
        let origin = scope.clone();
        let target = channel.id.clone();
        let original = channel.level;
        base.cursor_pointer()
            .hover(|el| el.text_color(rgb(palette::FOREGROUND)))
            .tooltip(|w, cx| Tooltip::new("Double-click to edit").build(w, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |panel, event: &MouseDownEvent, w, cx| {
                    if event.click_count == 2 {
                        w.prevent_default();
                        cx.stop_propagation();
                        panel.start_draft(
                            &origin,
                            Field::Level {
                                target: target.clone(),
                                original,
                            },
                            original.to_string(),
                            w,
                            cx,
                        );
                    }
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{level_label, parse_level};

    #[test]
    fn level_label_matches_electron_at_decimal_ties() {
        assert_eq!(level_label(-1.125), "-1.13 dB");
        assert_eq!(level_label(-1.005), "-1.00 dB");
        assert_eq!(level_label(-0.), "0.00 dB");
    }

    #[test]
    fn level_entry_accepts_only_complete_finite_numbers_and_keeps_legacy_outliers_on_noop() {
        for text in [
            "", "garbage", "-1.2 dB", "1,5", "1.0z", "NaN", "-inf", "1e400",
        ] {
            assert!(parse_level(text, 0.).is_err(), "{text}");
        }
        assert_eq!(parse_level("1.7e1", 17.), Ok(None));
        assert_eq!(parse_level("18", 17.), Ok(Some(12.)));
        assert_eq!(parse_level("-120", 0.), Ok(Some(-96.)));
        assert_eq!(parse_level(" -1.000001 ", 0.), Ok(Some(-1.000001)));
    }
}
