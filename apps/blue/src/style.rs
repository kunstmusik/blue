//! Blue's existing Electron palette and 100% CSS-pixel baseline.
//! Authored score colors are computed separately by the score bar renderer.
mod button;
pub(crate) mod popup;
pub(crate) use button::{
    BlueButton, DialogActionRole, DialogButton, action_icon, compact_action, control_text,
    dialog_footer, inset_dialog_footer,
};
#[cfg(test)]
mod contrast;
#[cfg(test)]
pub(crate) mod probe;
pub(crate) mod text_selection;
mod transient;
#[cfg(test)]
pub(crate) use transient::dialog_title_width;
pub(crate) use transient::{dialog, dialog_close_fits, dialog_heading, drag_root, hint};
mod typography;
#[cfg(test)]
mod typography_audit;

use gpui_kit::{
    component::{
        Sizable, Size as InputSize, Theme, ThemeToken,
        input::{Textarea, TextareaState},
    },
    *,
};
pub(crate) use typography::{BlueTypography, TextRole};

/// Kit adds eight fixed pixels above and below even one-row textareas.
/// Keep their tab-preserving paste behavior, but center a Body line instead.
#[derive(IntoElement)]
pub(crate) struct CompactTextarea {
    input: Textarea,
    height: f32,
}

pub(crate) fn compact_textarea(input: Textarea, height: f32) -> CompactTextarea {
    CompactTextarea { input, height }
}

impl RenderOnce for CompactTextarea {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        // The frame stays one pixel wide at every zoom level.
        let inset = unit((self.height - TextRole::Body.line_height()) / 2.)
            .to_pixels(window.rem_size())
            - px(1.);
        self.input
            .with_size(InputSize::XSmall)
            .blue_text(TextRole::Body)
            .h(unit(self.height))
            .px(textarea_inset(window.rem_size()))
            .pt(inset)
    }
}

/// Match the eight-unit inset of a read-only value when editing starts.
pub(crate) fn textarea_inset(rem: Pixels) -> Pixels {
    (unit(8.).to_pixels(rem) - InputSize::XSmall.input_px()).max(px(0.))
}

/// The caller paints the frame and supplies the available interior height.
pub(crate) fn inline_textarea(state: &Entity<TextareaState>, height: f32) -> Textarea {
    Textarea::new(state)
        .with_size(InputSize::XSmall)
        .appearance(false)
        .bordered(false)
        .blue_text(TextRole::Body)
        .h(unit(height))
        .pt(unit((height - TextRole::Body.line_height()) / 2.))
}

/// Identify a label at its innermost layout boundary in rendered tests.
/// Pass a fixed name for dynamic content. Release builds return the child unchanged.
pub(crate) fn observed(
    name: impl Into<SharedString>,
    content: impl IntoElement,
) -> impl IntoElement {
    #[cfg(test)]
    {
        probe::Observed(name.into(), content.into_any_element())
    }
    #[cfg(not(test))]
    {
        let _ = name;
        content
    }
}

pub(crate) fn measured(text: impl Into<SharedString>) -> impl IntoElement {
    let text = text.into();
    #[cfg(test)]
    let text = observed(text.clone(), text);
    text
}

/// Kit resets its tab line height to 1em. Apply the role inside the tab.
pub(crate) fn tab_label(text: impl Into<SharedString>) -> Div {
    div()
        .blue_text(TextRole::Body)
        .font_weight(FontWeight::NORMAL)
        .child(measured(text))
}

pub(crate) const BASE_REM: f32 = 16.;

pub(crate) const fn rem_value(design_px: f32) -> f32 {
    design_px / BASE_REM
}

pub(crate) fn unit(design_px: f32) -> Rems {
    rems(rem_value(design_px))
}

pub(crate) fn scale(rem: Pixels) -> f32 {
    rem / px(BASE_REM)
}

/// Counts of regular English nouns in desktop labels.
pub(crate) fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

pub(crate) mod palette {
    pub(crate) const KEYBOARD_EDGE: u32 = 0x000000;
    pub(crate) const KEYBOARD_WHITE_PRESSED: u32 = 0x3b82f6;
    pub(crate) const KEYBOARD_BLACK_PRESSED: u32 = 0x2563eb;
    pub(crate) const LIVE_ENABLED_TEXT: u32 = 0x261600;
    pub(crate) const CLIP_FALLBACK: u32 = 0x404040;
    pub(crate) const CODE_BACKGROUND: u32 = 0x0d1524;
    pub(crate) const PROPERTY_SELECTED: u32 = 0x6b9ee81a;
    pub(crate) const FIELD_BACKGROUND: u32 = 0x0a0f1a;
    pub(crate) const MIXER_SCRIM: u32 = 0x00000080;
    pub(crate) const SCORE_PATTERN_CELL: u32 = 0xa5c3eb80;
    pub(crate) const SCORE_PATTERN_PREVIEW: u32 = 0xa5c3eb59;
    pub(crate) const PATTERN_EDGE: u32 = 0x888888;
    pub(crate) const PATTERN_LABEL: u32 = 0xe5e7eb;
    pub(crate) const PATTERN_MUTE_EDGE: u32 = 0xdc2626;
    pub(crate) const PATTERN_MUTED: u32 = 0x991b1bb3;
    pub(crate) const PATTERN_MUTED_LABEL: u32 = 0xfecaca;
    pub(crate) const PATTERN_ROW_EVEN: u32 = 0x101010;
    pub(crate) const PATTERN_ROW_ODD: u32 = 0x202020;
    pub(crate) const PATTERN_GRID: u32 = 0x444444;
    pub(crate) const PATTERN_ENABLED: u32 = 0xc6e2ff;
    pub(crate) const TIMING_REGION: u32 = 0x3c3c50;
    pub(crate) const TIMING_REGION_DISABLED: u32 = 0x1e1e28;
    pub(crate) const TIMING_REGION_HOVER: u32 = 0x50506e;
    pub(crate) const TIMING_REGION_EDGE: u32 = 0x646478;
    pub(crate) const TEMPO_CANVAS: u32 = 0x1a1a2d;
    pub(crate) const TEMPO_GRID: u32 = 0x333333;
    pub(crate) const TEMPO_CURVE: u32 = 0x22c55e;
    pub(crate) const TEMPO_CURVE_DISABLED: u32 = 0x555555;
    pub(crate) const TEMPO_POINT_ACTIVE_EDGE: u32 = 0xff0000;
    pub(crate) const TEMPO_POINT_FILL: u32 = 0x111111;
    pub(crate) const TEMPO_RISE: u32 = 0x506450b3;
    pub(crate) const TEMPO_FALL: u32 = 0x645050b3;
    pub(crate) const CURVE_ALERT: u32 = 0xef4444;
    pub(crate) const CURVE_DEFAULT: u32 = 0x808080;
    pub(crate) const CURVE_POINT: u32 = 0x05070d;
    // The first selected line in Electron's EditableLineCanvas.
    pub(crate) const MACHINE_ENVELOPE: u32 = 0x20dd00;
    // Electron's `--color-app-accent`, its automation playhead.
    pub(crate) const MACHINE_CURSOR: u32 = 0x6b9ee8;
    // Java's automation line colors, which Electron darkens behind the
    // selected line.
    pub(crate) const MACHINE_LINES: [u32; 30] = [
        0x20dd00, 0x0000ff, 0xffa500, 0x008b00, 0xff00ff, 0xcd3700, 0x68228b, 0x00688b, 0x2f4f4f,
        0xcd1076, 0x8b6914, 0x458b74, 0x8b4513, 0x4169e1, 0x8b7d6b, 0x000080, 0x7cfc00, 0x483d8b,
        0xffd700, 0x838b8b, 0x8b1a1a, 0x7fff00, 0x8b2323, 0x8b7355, 0x458b74, 0xfa8072, 0x8b3e2f,
        0x008b8b, 0x458b00, 0xa020f0,
    ];
    pub(crate) const AUTOMATION_LOCAL: u32 = 0x4ade80;
    pub(crate) const AUTOMATION_ELSEWHERE: u32 = 0xfb923c;
    pub(crate) const DIALOG_FOOTER: u32 = 0x0a101b;
    pub(crate) const DIALOG_FOCUS: u32 = 0x65adff;
    pub(crate) const DIALOG_PRIMARY: u32 = 0x2463b8;
    pub(crate) const DIALOG_PRIMARY_HOVER: u32 = 0x296ec8;
    pub(crate) const DIALOG_DANGER: u32 = 0xb1333a;
    pub(crate) const DIALOG_DANGER_HOVER: u32 = 0xc33942;
    pub(crate) const DIALOG_PRIMARY_EDGE: u32 = 0x4687d8;
    pub(crate) const DIALOG_DANGER_EDGE: u32 = 0xe0585e;
    pub(crate) const DIALOG_LABEL: u32 = BRIGHT;
    pub(crate) const DIALOG_SCRIM: u32 = 0x000000;
    pub(crate) const DIALOG_BACKGROUND: u32 = 0x0d1524;
    pub(crate) const DIALOG_DIVIDER: u32 = 0x1d2c45;
    pub(crate) const LIST_BACKGROUND: u32 = 0x000000;
    pub(crate) const BSB_NUMBER: u32 = 0x141d2d;
    pub(crate) const BSB_GROUP_FILL: u32 = 0x00000033;
    pub(crate) const BSB_PLACEHOLDER: u32 = 0x16213e4d;
    pub(crate) const BSB_PLACEHOLDER_EDGE: u32 = 0x273c5e66;
    pub(crate) const BSB_VALUE: u32 = 0xf0f0ff;
    pub(crate) const BSB_CONTROL: u32 = 0xd3d3d3;
    pub(crate) const BSB_LABEL: u32 = 0xe5e7eb;
    pub(crate) const BSB_MARQUEE: u32 = 0x60a5fa26;
    pub(crate) const BSB_GRID: u32 = 0x506ea04d;
    pub(crate) const X7_ENVELOPE_ACTIVE: u32 = 0x6fa6e6;
    pub(crate) const X7_DISABLED_EDGE: u32 = 0x475569;
    pub(crate) const X7_WIRE: u32 = 0x8da4c4;
    pub(crate) const X7_DISABLED: u32 = 0x0f172a;
    pub(crate) const X7_CARRIER: u32 = 0x1b4d3e;
    pub(crate) const X7_MODULATOR: u32 = 0x203a63;
    pub(crate) const X7_CARRIER_EDGE: u32 = 0x38a169;
    pub(crate) const X7_MODULATOR_EDGE: u32 = 0x5a85c3;
    pub(crate) const X7_TEXT: u32 = 0xf1f5f9;
    pub(crate) const X7_DISABLED_TEXT: u32 = 0x94a3b8;

    pub(crate) const BACKGROUND: u32 = 0x1a1a2e;
    pub(crate) const CANVAS: u32 = 0x0d0d1a;
    pub(crate) const ACTIVE_LINE: u32 = 0x141d33;
    pub(crate) const SURFACE: u32 = 0x16213e;
    pub(crate) const SIDEBAR: u32 = 0x10192a;
    pub(crate) const PANEL_HEADER: u32 = 0x151f36;
    pub(crate) const TAB_ACTIVE_EDGE: u32 = 0x6fa6e6;
    pub(crate) const SELECTED_TAB: u32 = 0x203556;
    pub(crate) const BORDER: u32 = 0x273c5e;
    pub(crate) const SURFACE_EDGE: u32 = 0x0f3460;
    pub(crate) const FOREGROUND: u32 = 0xdbe2ef;
    pub(crate) const MUTED: u32 = 0x9aa8c2;
    pub(crate) const EMPHASIS: u32 = 0xeef4ff;
    pub(crate) const PRIMARY: u32 = 0x6b9ee8;
    pub(crate) const ON_PRIMARY: u32 = 0x08101e;
    pub(crate) const PRIMARY_HOVER: u32 = 0x598cd6;
    pub(crate) const BRIGHT: u32 = 0xffffff;
    pub(crate) const AUDIO_HANDLE_EDGE: u32 = 0x000000;
    pub(crate) const POPOVER: u32 = 0x1e1e3a;
    pub(crate) const BUTTON: u32 = 0x172b49;
    pub(crate) const HOVER: u32 = 0x1d2c45;
    pub(crate) const BUTTON_HOVER: u32 = 0x29466d;
    pub(crate) const BUTTON_ACTIVE: u32 = 0x233c60;
    // Kit derives its dark field fill from the edge. Keep placeholders readable on it.
    pub(crate) const CONTROL_MUTED: u32 = 0xb3bfd6;
    pub(crate) const FILE_DROP_PREVIEW: u32 = 0x7373734d;
    pub(crate) const CONTROL_EDGE: u32 = 0x6498d4;
    // Kit paints the outer keyboard focus band at half opacity.
    pub(crate) const CONTROL_FOCUS: u32 = 0x99d5ff;
    pub(crate) const FOCUS: u32 = 0x60a5fa;
    pub(crate) const DANGER: u32 = 0xf87171;
    // Remain readable over both the popup and its translucent selection.
    pub(crate) const POPUP_DANGER: u32 = 0xffaaaa;
    pub(crate) const WARNING: u32 = 0xfac875;
    pub(crate) const SYNTAX_PAUSED: u32 = 0xabb6cc;
    pub(crate) const SYNTAX_RECOVERY: u32 = 0xf8bb65;
    pub(crate) const SYNTAX_VALID: u32 = 0x66d6b2;

    // PianoRollCanvas and PitchHeader use translucent lines over alternating octaves.
    pub(crate) const PIANO_OCTAVE_EDGE: u32 = 0x6496ff40;
    pub(crate) const PIANO_DEGREE_EDGE: u32 = 0xffffff0f;
    pub(crate) const PIANO_OCTAVE_NUMBER: u32 = 0xc6e2ffe6;
    pub(crate) const PIANO_DEGREE_NUMBER: u32 = 0xc6e2ff8c;
    pub(crate) const PIANO_SELECTED_PITCH: u32 = 0x22c55e;
    pub(crate) const PIANO_OCTAVE_EVEN: u32 = 0x1e233266;
    pub(crate) const PIANO_OCTAVE_ODD: u32 = 0x14192866;
    pub(crate) const PIANO_OCTAVE_LINE: u32 = 0xa0c6ff8c;
    pub(crate) const PIANO_GRID: u32 = 0xffffff1f;
    pub(crate) const PIANO_BAR: u32 = 0xffffff47;
    pub(crate) const PIANO_NOTE: u32 = 0x6b7280;
    pub(crate) const PIANO_NOTE_EDGE: u32 = 0x4b5563;
    pub(crate) const PIANO_SELECTED_EDGE: u32 = 0xd1d5db;

    pub(crate) const LAYER_HEADER: u32 = 0x101828;
    pub(crate) const LAYER_TEXT: u32 = 0xdce4f0;
    pub(crate) const LAYER_DETAIL: u32 = 0x9daac2;
    pub(crate) const LAYER_EDGE: u32 = 0x2a2a2a;
    pub(crate) const LAYER_TOGGLE_HOVER: u32 = 0xffffff24;
    pub(crate) const LAYER_TOGGLE_PRESSED: u32 = 0xffffff47;
    pub(crate) const LAYER_MUTE: u32 = 0xf59e0b;
    pub(crate) const LAYER_MUTE_TEXT: u32 = 0x261600;
    pub(crate) const LAYER_SOLO: u32 = 0x22c55e;
    pub(crate) const LAYER_SOLO_TEXT: u32 = 0x02260f;
    pub(crate) const GRID_LINE: u32 = 0x404040;
    pub(crate) const MARKER_LABEL: u32 = 0xe1bb6f;
    pub(crate) const SCORE_BAR_DARK_LABEL: u32 = 0x000000;
    pub(crate) const SCORE_BAR_SELECTED_EDGE: u32 = 0xffffff;
    pub(crate) const SCORE_WAVEFORM_SELECTED: u32 = 0xffffff80;
    pub(crate) const MARKER_FLAG_TEXT: u32 = 0x000000;
    pub(crate) const MARKER_FLAG: u32 = 0xffd68a;
    pub(crate) const RANGE_START: u32 = 0x05df72;
    pub(crate) const RANGE_END: u32 = 0xfdc700;
    pub(crate) const PLAYHEAD: u32 = 0xff6900;

    // RGBA, with the alpha byte last.
    pub(crate) const ACCENT: u32 = 0x5677b675;
    pub(crate) const MENU_DISABLED: u32 = 0x9aa7c18a;
    pub(crate) const MENU_BORDER: u32 = 0x546c9b47;
    pub(crate) const MENU_SEPARATOR: u32 = 0x5e77a83d;
    pub(crate) const MENU_SHADOW: u32 = 0x0307124d;
    pub(crate) const MENU_OUTLINE: u32 = 0xbccfff0a;
    pub(crate) const READOUT: u32 = 0x0d0d1ad9;
    pub(crate) const TEXT_SELECTION: u32 = 0x3870c5;
    pub(crate) const SELECTION: u32 = 0x6b9ee833;
    pub(crate) const SELECTION_EDGE: u32 = 0x6b9ee866;
    pub(crate) const DIVIDER: u32 = 0x0f346066;
    pub(crate) const FAINT_DIVIDER: u32 = 0x0f346033;
    pub(crate) const PIANO_SECONDARY_RULER: u32 = 0x0a0f1a;
    pub(crate) const PIANO_TICK_MAJOR: u32 = 0xffffff33;
    pub(crate) const PIANO_TICK_MINOR: u32 = 0xffffff17;
    pub(crate) const TICK_MAJOR: u32 = 0xffffff2e;
    pub(crate) const TICK_MINOR: u32 = 0xffffff14;
    pub(crate) const MARKER_FILL: u32 = 0xf59e0bb3;
    pub(crate) const MARKER_EDGE: u32 = 0xf59e0bcc;
    pub(crate) const LOOP_FILL: u32 = 0x00c9501a;
    pub(crate) const LOOP_EDGE: u32 = 0x00c95033;
    pub(crate) const RANGE_FILL: u32 = 0x00c9500d;
}

pub(crate) fn apply_theme(cx: &mut App) {
    Theme::update(cx, |t| {
        // Kit ties blur subscriptions to the window that created an input.
        // A buffer can move to another frame with its undo stack intact.
        // Bound caret timers even when that frame owns the eventual blur.
        t.cursor_blink = t
            .cursor_blink
            .with_idle_timeout(std::time::Duration::from_secs(5));
        t.background = rgb(palette::BACKGROUND).into();
        // Electron uses bg-black/50 behind mixer, score and insert dialogs.
        t.overlay = rgb(palette::DIALOG_SCRIM).opacity(0.5).into();
        t.foreground = rgb(palette::FOREGROUND).into();
        t.muted_foreground = rgb(palette::CONTROL_MUTED).into();
        t.border = rgb(palette::BORDER).into();
        t.selection = rgb(palette::TEXT_SELECTION).into();
        t.ring = rgb(palette::CONTROL_FOCUS).into();
        // Kit uses input as a border color, including on default buttons.
        t.input = rgb(palette::CONTROL_EDGE).into();
        t.primary = rgb(palette::PRIMARY).into();
        t.primary_foreground = rgb(palette::ON_PRIMARY).into();
        t.primary_hover = rgb(palette::PRIMARY_HOVER).into();
        t.primary_active = t.primary_hover;
        t.secondary_foreground = t.foreground;
        t.popover = rgb(palette::POPOVER).into();
        t.popover_foreground = rgb(palette::EMPHASIS).into();
        t.accent = rgba(palette::ACCENT).into();
        t.tokens.accent = t.accent.into();
        t.accent_foreground = rgb(palette::BRIGHT).into();
        t.tab_bar = rgb(palette::SURFACE).into();
        t.tab = rgb(palette::SURFACE_EDGE).into();
        t.tab_active = t.background;
        // Kit 1.0 paints a 2rem dock tab. Equal stops make a hard three-unit
        // edge across the entire selected tab, including its padding.
        let edge = 3. / (2. * BASE_REM);
        t.tokens.tab_active = ThemeToken::new(
            t.tab_active,
            linear_gradient(
                180.,
                linear_color_stop(rgb(palette::TAB_ACTIVE_EDGE), edge),
                linear_color_stop(t.tab_active, edge),
            ),
        );
        t.tab_active_foreground = rgb(palette::EMPHASIS).into();
        t.tab_foreground = t.foreground;
        t.button = rgb(palette::BUTTON).into();
        t.button_hover = rgb(palette::BUTTON_HOVER).into();
        t.button_active = rgb(palette::BUTTON_ACTIVE).into();
        // Outlined buttons also use this label over a 70% input tint when pressed.
        t.button_foreground = rgb(palette::BRIGHT).into();
        t.button_primary = t.primary;
        t.button_primary_hover = t.primary_hover;
        t.button_primary_active = t.primary_active;
        t.button_primary_foreground = t.primary_foreground;
        // Preserve the red destructive fill while maintaining contrast on press.
        t.button_danger_foreground = rgb(palette::BRIGHT).into();
        let style = &mut std::sync::Arc::make_mut(&mut t.highlight_theme).style;
        style.editor_background = Some(rgb(palette::CANVAS).into());
        style.editor_active_line = Some(rgb(palette::ACTIVE_LINE).into());
        style.editor_gutter_background = style.editor_background;
    });
}

#[cfg(test)]
mod tests {
    use super::{Theme, palette};
    use gpui_kit::{self as gpui, Hsla, TestAppContext, linear_color_stop, linear_gradient, rgb};

    #[test]
    fn desktop_counts_only_use_singular_for_one() {
        assert_eq!(super::count(0, "instrument"), "0 instruments");
        assert_eq!(super::count(1, "instrument"), "1 instrument");
        assert_eq!(super::count(2, "audio clip"), "2 audio clips");
    }

    #[gpui::test]
    fn control_tokens_keep_state_colors_and_the_full_tab_edge(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        cx.read(|cx| {
            let theme = Theme::global(cx);
            assert_eq!(theme.ring, Hsla::from(rgb(palette::CONTROL_FOCUS)));
            assert_eq!(theme.input, Hsla::from(rgb(palette::CONTROL_EDGE)));
            for (token, color) in [
                (theme.tokens.button, palette::BUTTON),
                (theme.tokens.button_hover, palette::BUTTON_HOVER),
                (theme.tokens.button_active, palette::BUTTON_ACTIVE),
                (theme.tokens.button_primary, palette::PRIMARY),
                (theme.tokens.button_primary_hover, palette::PRIMARY_HOVER),
                (theme.tokens.button_primary_active, palette::PRIMARY_HOVER),
                (theme.tokens.button_primary_foreground, palette::ON_PRIMARY),
            ] {
                assert_eq!(token.color, Hsla::from(rgb(color)));
            }
            // Catch a later theme update flattening the gradient to its fallback.
            assert_eq!(
                theme.tokens.tab_active.background,
                linear_gradient(
                    180.,
                    linear_color_stop(rgb(palette::TAB_ACTIVE_EDGE), 3. / 32.),
                    linear_color_stop(rgb(palette::BACKGROUND), 3. / 32.),
                ),
            );
        });
    }
}
