//! Executable desktop pairs from docs/color-accessibility.md. Follow paint order:
//! resolve the surface first, then the label or indicator on that surface.
//! Keep project-defined Score/BSB colors out of the application theme contract.
use super::{Theme, palette as p};
use gpui_kit::{self as gpui, Rgba, TestAppContext, component::Colorize as _, rgb, rgba};

const TEXT: f64 = 4.5;
const INDICATOR: f64 = 3.0;

fn luminance(color: Rgba) -> f64 {
    assert_eq!(color.a, 1., "resolve translucent backgrounds first");
    let linear = |component: f32| {
        let c = f64::from(component);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn ratio(ink: Rgba, surface: Rgba) -> f64 {
    let a = luminance(surface.blend(ink));
    let b = luminance(surface);
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[track_caller]
fn check(role: &str, ink: Rgba, surface: Rgba, floor: f64) {
    let actual = ratio(ink, surface);
    assert!(
        actual >= floor,
        "{role}: {ink:?} over {surface:?} measures {actual}:1, requires {floor}:1"
    );
}

#[test]
fn contrast_composites_before_linearizing_and_never_rounds_up() {
    let black = rgb(0);
    let white = rgb(0xffffff);
    assert_eq!(ratio(black, white), 21.);
    assert_eq!(ratio(white.opacity(0.), black), 1.);
    let gray = black.blend(white.opacity(0.5));
    assert!((ratio(black.opacity(0.5), gray) - 2.61748).abs() < 0.00001);
    let near = ratio(rgb(0x77767c), white);
    assert!(near > 4.4998 && near < TEXT);
    // Previously shipped pairs. Ignoring the alpha byte would pass the pitch label.
    assert!(ratio(rgba(0xc6e2ff73), rgb(0x10192a)) < TEXT);
    assert!(ratio(rgb(0x0f3460), rgb(0x172b49)) < INDICATOR);
    assert!(ratio(rgb(0x60a5fa).opacity(0.5), rgb(0x16213e)) < INDICATOR);
}

#[gpui::test]
fn applied_theme_controls_and_focus(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.read(|cx| {
        let t = Theme::global(cx);
        let tokens = &t.tokens;
        let edge = t.input.to_rgb();
        let focus = t.ring.to_rgb();
        // Kit 1.0 styled.rs::focus_style_in draws a solid edge and a 50% outer band.
        assert!(t.focus_ring);
        for surface in [t.background.to_rgb(), rgb(p::SURFACE), t.popover.to_rgb()] {
            check("body", t.foreground.to_rgb(), surface, TEXT);
            check("secondary", t.muted_foreground.to_rgb(), surface, TEXT);
            check("input outer edge", edge, surface, INDICATOR);
            let input = surface.blend(t.input_background().to_rgb());
            check("Kit placeholder", t.muted_foreground.to_rgb(), input, TEXT);
            check("Kit field text", t.foreground.to_rgb(), input, TEXT);
            check("Kit inner edge", edge, input, INDICATOR);
            check("Kit focus edge", focus, input, INDICATOR);
            // Kit ButtonVariant::outline_background uses the input tint for
            // default outlines. Selection reuses the pressed fill.
            for (state, tint) in [
                ("outline rest", t.input_background()),
                ("outline hover", t.input.mix_oklab(t.transparent, 0.5)),
                (
                    "outline pressed/selected",
                    t.input.mix_oklab(t.transparent, 0.7),
                ),
            ] {
                let fill = surface.blend(tint.to_rgb());
                check(state, t.button_foreground.to_rgb(), fill, TEXT);
                check("outline focus", focus, fill, INDICATOR);
            }
            check(
                "keyboard focus band",
                focus.opacity(0.5),
                surface,
                INDICATOR,
            );
        }
        let field = rgb(p::FIELD_BACKGROUND);
        check("field text", t.foreground.to_rgb(), field, TEXT);
        check("placeholder", t.muted_foreground.to_rgb(), field, TEXT);
        for adjacent in [field, t.background.to_rgb()] {
            check(
                "custom field edge",
                rgb(p::CONTROL_EDGE),
                adjacent,
                INDICATOR,
            );
            check(
                "Project Properties focus",
                rgb(p::FOCUS),
                adjacent,
                INDICATOR,
            );
            check("Settings field focus", focus, adjacent, INDICATOR);
        }
        for (state, button, primary) in [
            ("rest", tokens.button, tokens.button_primary),
            ("hover", tokens.button_hover, tokens.button_primary_hover),
            (
                "pressed",
                tokens.button_active,
                tokens.button_primary_active,
            ),
        ] {
            let fill = button.color.to_rgb();
            let action = primary.color.to_rgb();
            check(state, t.button_foreground.to_rgb(), fill, TEXT);
            check(state, edge, fill, INDICATOR);
            check(state, focus, fill, INDICATOR);
            check(state, t.button_primary_foreground.to_rgb(), action, TEXT);
            check(state, action, t.background.to_rgb(), INDICATOR);
        }

        for state in [
            tokens.button_danger,
            tokens.button_danger_hover,
            tokens.button_danger_active,
        ] {
            for surface in [p::DIALOG_BACKGROUND, p::POPOVER, p::SURFACE] {
                let face = rgb(surface).blend(state.color.to_rgb());
                check(
                    "destructive action",
                    t.button_danger_foreground.to_rgb(),
                    face,
                    TEXT,
                );
            }
        }

        // Kit TabVariant::Tab is transparent until selected.
        let bar = tokens.tab_bar.color.to_rgb();
        check("dock tab", t.tab_foreground.to_rgb(), bar, TEXT);
        check("hovered tab", t.tab_active_foreground.to_rgb(), bar, TEXT);
        let active = tokens.tab_active.color.to_rgb();
        check("active tab", t.tab_active_foreground.to_rgb(), active, TEXT);
        for adjacent in [active, bar] {
            check(
                "active tab stripe",
                rgb(p::TAB_ACTIVE_EDGE),
                adjacent,
                INDICATOR,
            );
        }
        let card = rgb(p::SURFACE).blend(rgba(p::READOUT));
        check("card label", t.muted_foreground.to_rgb(), card, TEXT);
        check("card value", rgb(p::BRIGHT), card, TEXT);
        let editor = &t.highlight_theme.style;
        for syntax in ["comment", "comment.doc"] {
            // Kit inherits the editor text color when a syntax style is absent.
            let ink = editor
                .syntax
                .style(syntax)
                .and_then(|style| style.color)
                .unwrap_or(t.foreground)
                .to_rgb();
            for line in [editor.editor_background, editor.editor_active_line] {
                check("code comment", ink, line.unwrap().to_rgb(), TEXT);
            }
        }
    });
}

#[test]
fn custom_labels_selection_and_indicators() {
    // Piano Roll pitch header and keyboard/pointer menu highlight.
    let sidebar = rgb(p::SIDEBAR);
    check("octave", rgba(p::PIANO_OCTAVE_NUMBER), sidebar, TEXT);
    check("degree", rgba(p::PIANO_DEGREE_NUMBER), sidebar, TEXT);
    check(
        "selected pitch",
        rgb(p::PIANO_SELECTED_PITCH).opacity(0.7),
        sidebar,
        INDICATOR,
    );
    let menu = rgb(p::POPOVER);
    check("menu", rgb(p::EMPHASIS), menu, TEXT);
    let highlighted = menu.blend(rgba(p::ACCENT));
    check("highlighted command", rgb(p::BRIGHT), highlighted, TEXT);
    for adjacent in [menu, highlighted] {
        check("command focus", rgb(p::FOCUS), adjacent, INDICATOR);
        check("destructive command", rgb(p::POPUP_DANGER), adjacent, TEXT);
    }

    // Settings section_link and status text.
    let rail = rgb(p::LIST_BACKGROUND);
    let selected = rail.blend(rgba(p::PROPERTY_SELECTED));
    check("section", rgb(p::MUTED), rail, TEXT);
    check("hovered section", rgb(p::MUTED), selected, TEXT);
    check("selected section", rgb(p::EMPHASIS), selected, TEXT);
    check("selected stripe", rgb(p::PRIMARY), selected, INDICATOR);
    let focused = rail.blend(rgba(p::SELECTION));
    for adjacent in [rail, focused] {
        check(
            "settings keyboard focus",
            rgb(p::FOCUS),
            adjacent,
            INDICATOR,
        );
    }
    for ink in [p::MUTED, p::EMPHASIS] {
        check("focused section", rgb(ink), focused, TEXT);
    }
    for status in [p::WARNING, p::DANGER] {
        let banner = rgb(p::BACKGROUND).blend(rgb(status).opacity(0.1));
        check("settings notice", rgb(status), banner, TEXT);
    }

    // Transport Follow toggle's directional on-fill text.
    let toolbar = rgb(p::SURFACE);
    check("Follow off", rgb(p::BRIGHT), rgb(p::SURFACE_EDGE), TEXT);
    for fill in [p::PRIMARY, p::PRIMARY_HOVER] {
        check("Follow on", rgb(p::ON_PRIMARY), rgb(fill), TEXT);
        check("Follow fill", rgb(fill), toolbar, INDICATOR);
    }

    // Layer headers paint the panel over the outer frame, then the selection.
    let panel = rgb(p::SURFACE);
    for header in [panel, panel.blend(rgba(p::SELECTION))] {
        check("layer name", rgb(p::LAYER_TEXT), header, TEXT);
        for fill in [header, rgb(p::HOVER), rgb(p::BUTTON_ACTIVE)] {
            check(
                "inactive M/S, empty N and A",
                rgb(p::LAYER_DETAIL),
                fill,
                TEXT,
            );
            check("populated N", rgb(p::CONTROL_FOCUS), fill, TEXT);
        }
        check("layer focus edge", rgb(p::FOCUS), header, INDICATOR);
        for (role, text, fill) in [
            ("mute", p::LAYER_MUTE_TEXT, p::LAYER_MUTE),
            ("solo", p::LAYER_SOLO_TEXT, p::LAYER_SOLO),
        ] {
            let base = rgb(fill);
            for face in [
                base,
                base.blend(rgba(p::LAYER_TOGGLE_HOVER)),
                base.blend(rgba(p::LAYER_TOGGLE_PRESSED)),
            ] {
                check(role, rgb(text), face, TEXT);
                check(role, face, header, INDICATOR);
            }
        }
    }
}

#[test]
fn custom_control_boundaries_stay_distinct_from_dividers() {
    let edge = rgb(p::CONTROL_EDGE);
    for surface in [
        p::CANVAS,
        p::SURFACE,
        p::SIDEBAR,
        p::PANEL_HEADER,
        p::BACKGROUND,
        p::FIELD_BACKGROUND,
        p::BUTTON,
        p::BUTTON_ACTIVE,
        p::BUTTON_HOVER,
        p::HOVER,
    ] {
        check("custom boundary", edge, rgb(surface), INDICATOR);
    }
    let preview = rgb(p::CANVAS).blend(rgba(p::FILE_DROP_PREVIEW));
    check("Score file preview", edge, preview, INDICATOR);
}

#[test]
fn preset_focus_ring_is_separated_from_every_idle_and_hovered_swatch() {
    use crate::color_picker::{PRESETS, preset_focus};
    for rem in [8., 16., 48.] {
        let shadows = preset_focus(gpui::px(rem));
        let [ring, separator] = shadows.as_slice() else {
            panic!("missing focus layers")
        };
        assert!(
            ring.spread_radius > separator.spread_radius && separator.spread_radius > gpui::px(0.)
        );
        let ring = ring.color.to_rgb();
        check("preset outer focus", ring, rgb(p::POPOVER), INDICATOR);
        for fill in PRESETS {
            for edge in [p::SURFACE_EDGE, p::PRIMARY] {
                let surface = rgb(fill).blend(rgb(edge)).blend(separator.color.to_rgb());
                check("preset inner focus", ring, surface, INDICATOR);
            }
        }
    }
}

#[test]
fn dialog_actions_and_focus_contrast() {
    use super::DialogActionRole::*;
    for role in [Neutral, Primary, Danger] {
        let (fill, hover, edge) = role.colors();
        for surface in [fill, hover] {
            check("dialog action", rgb(p::DIALOG_LABEL), rgb(surface), TEXT);
        }
        check(
            "dialog outline",
            rgb(edge),
            rgb(p::DIALOG_FOOTER),
            INDICATOR,
        );
    }
    check(
        "dialog focus ring",
        rgb(p::DIALOG_FOCUS),
        rgb(p::DIALOG_FOOTER),
        INDICATOR,
    );
}

#[gpui::test]
fn text_selection_contrast(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.read(|cx| {
        let theme = Theme::global(cx);
        let cobalt = theme.selection.to_rgb();
        assert_eq!(theme.selection, rgb(0x3870c5).into());
        assert_eq!(theme.tokens.selection.color, theme.selection);
        let ink = super::text_selection::foreground().color.unwrap().to_rgb();
        check("selected text", ink, cobalt, TEXT);
        for background in [
            p::FIELD_BACKGROUND,
            p::CANVAS,
            p::ACTIVE_LINE,
            p::CODE_BACKGROUND,
            p::BACKGROUND,
            p::SURFACE,
        ] {
            check("text selection", cobalt, rgb(background), INDICATOR);
        }
    });
}
