use super::*;
use blue_data::project::ProjectDocument;
use gpui_kit::{self as gpui, TestAppContext};

const SIGNAL: &str = include_str!("../../../../../../rust/fixtures/bsb-controls.blue");
#[cfg(target_os = "macos")]
const HIDDEN: &str =
    include_str!("../../../../../../examples/pieces/stevenYi/09_hidden_laws/hidden_laws.blue");
#[cfg(target_os = "macos")]
const PATTERNS: &str =
    include_str!("../../../../../../examples/general/patternsLayerGroupExample.blue");

fn fixture(xml: &str) -> BsbInterface {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "bsb-layout.blue", "layout-fixture");
    assert!(report.ok, "{report:?}");
    let id = doc
        .instrument_targets()
        .into_iter()
        .find(|target| target.arrangement_id == "1")
        .unwrap()
        .id;
    doc.bsb_interface(&id).unwrap()
}

fn by_name<'a>(layout: &'a Layout, name: &str) -> &'a Placed {
    layout
        .items
        .iter()
        .find(|item| item.widget.name == name)
        .unwrap()
}

#[gpui::test]
fn signal_uses_one_readout_and_authored_positions(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let interface = fixture(SIGNAL);
        let layout = Layout::new(&interface, cx);
        assert_eq!((layout.width, layout.height), (594., 385.));
        assert_eq!(layout.items.len(), 15);
        assert_eq!(layout.items[0].outer, Rect::new(12., 12., 245., 132.));
        let gain = by_name(&layout, "gain");
        assert_eq!(gain.outer, Rect::new(23., 43., 60., 92.));
        assert_eq!(gain.body, Rect::new(23., 59., 60., 60.));
        assert_eq!(gain.label.unwrap(), Rect::new(23., 43., 60., 16.));
        assert_eq!(gain.value.unwrap(), Rect::new(23., 119., 60., 16.));
        let pad = by_name(&layout, "pad");
        assert_eq!(pad.outer, Rect::new(274., 12., 124., 130.));
        assert_eq!(pad.body, Rect::new(275., 13., 122., 110.));
        assert_eq!(pad.value.unwrap(), Rect::new(275., 123., 122., 18.));
        let partials = by_name(&layout, "partials");
        assert!(pad.outer.bottom() < partials.outer.y);
        assert_eq!(partials.outer, Rect::new(274., 158., 150., 65.));
        assert_eq!(partials.sliders[1].body, Rect::new(275., 194., 100., 30.));
        assert_eq!(
            partials.sliders[1].value.unwrap(),
            Rect::new(375., 194., 50., 30.)
        );
        let weights = by_name(&layout, "weights");
        assert_eq!(weights.outer, Rect::new(479., 12., 105., 130.));
        assert_eq!(weights.sliders[1].body, Rect::new(535., 13., 50., 100.));
        assert_eq!(
            by_name(&layout, "desc").outer,
            Rect::new(12., 201., 102., 30.)
        );
        assert_eq!(
            by_name(&layout, "sample").outer,
            Rect::new(123., 201., 132., 30.)
        );
        let envelope = by_name(&layout, "envelope");
        assert_eq!(envelope.outer, Rect::new(12., 249., 324., 126.));
        assert_eq!(envelope.value.unwrap().h, 28.);
        assert!(matches!(
            interface.widgets[0].kind,
            BsbKind::Group {
                height: 20,
                width: 20,
                ..
            }
        ));
    });
}

#[gpui::test]
fn fitted_effect_uses_authored_control_positions_and_trailing_padding(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut interface = fixture(SIGNAL);
        let BsbKind::Group { children, .. } = &mut interface.widgets[0].kind else {
            panic!("expected fixture group");
        };
        let mut knob = children
            .iter()
            .find(|widget| widget.name == "gain")
            .unwrap()
            .clone();
        knob.x = 12;
        knob.y = 36;
        interface.widgets = vec![knob];

        let layout = Layout::effect(&interface, cx);
        assert_eq!(layout.items[0].outer, Rect::new(12., 36., 60., 92.));
        assert_eq!((layout.width, layout.height), (82., 136.));
    });
}

#[gpui::test]
fn group_growth_uses_each_childs_complete_display_extent_once(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        for (stored_w, stored_h, show, expected) in [
            (20, 20, true, (267., 174.)),
            (300, 200, true, (300., 220.)),
            (20, 20, false, (267., 154.)),
            (300, 20, true, (300., 174.)),
            (20, 200, true, (267., 220.)),
        ] {
            let mut interface = fixture(SIGNAL);
            let child = interface.widgets.remove(0);
            let mut rack = child.clone();
            rack.x = 8;
            rack.y = 9;
            let BsbKind::Group {
                width,
                height,
                title,
                title_enabled,
                children,
                ..
            } = &mut rack.kind
            else {
                unreachable!()
            };
            *width = stored_w;
            *height = stored_h;
            *title_enabled = show;
            *title = "Rack".into();
            *children = vec![child];
            interface.widgets = vec![rack];
            let layout = Layout::new(&interface, cx);
            let origin = if show { 42. } else { 22. };
            assert_eq!(
                layout.items[0].outer,
                Rect::new(8., 9., expected.0, expected.1)
            );
            // Rightmost is the slider plus its readout. Lowest is the
            // dial with both a label and a readout. Include the child title.
            let child_bounds = layout.items[1].outer;
            assert_eq!(child_bounds, Rect::new(21., origin, 245., 132.));
            let corner = (child_bounds.right(), child_bounds.bottom());
            let group_body = layout.items[0].body;
            assert!(!child_bounds.contains(corner));
            assert!(group_body.contains(corner));
            assert!(group_body.right() - corner.0 >= GROUP_PADDING - GROUP_BORDER);
            assert!(group_body.bottom() - corner.1 >= GROUP_PADDING - GROUP_BORDER);
            assert_eq!(
                by_name(&layout, "gain").body,
                Rect::new(32., origin + 47., 60., 60.)
            );
            assert_eq!(
                (layout.width, layout.height),
                (8. + expected.0 + 10., 9. + expected.1 + 10.)
            );
        }
    });
}

#[gpui::test]
fn empty_title_and_negative_child_bounds_do_not_rebase_the_group(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut interface = fixture(SIGNAL);
        interface.widgets.truncate(1);
        let BsbKind::Group {
            title,
            title_enabled,
            children,
            ..
        } = &mut interface.widgets[0].kind
        else {
            unreachable!()
        };
        let mut child = children.remove(0);
        children.clear();
        *title = "A very wide title for a small group".into();
        *title_enabled = true;
        let layout = Layout::new(&interface, cx);
        let group = &layout.items[0];
        let (width, height) = text_size(&group.text);
        assert_eq!(
            group.outer,
            Rect::new(12., 12., width + 2., 20. + height.max(20.))
        );
        let BsbKind::Group { title_enabled, .. } = &mut interface.widgets[0].kind else {
            unreachable!()
        };
        *title_enabled = false;
        assert_eq!(
            Layout::new(&interface, cx).items[0].outer,
            Rect::new(12., 12., 20., 20.)
        );
        let BsbKind::Knob {
            label_enabled,
            value_display_enabled,
            ..
        } = &mut child.kind
        else {
            unreachable!()
        };
        *label_enabled = false;
        *value_display_enabled = false;
        child.x = -15;
        child.y = -20;
        for (w, h, resolved) in [(20, 20, (55., 50.)), (120, 90, (120., 90.))] {
            let BsbKind::Group {
                width,
                height,
                children,
                ..
            } = &mut interface.widgets[0].kind
            else {
                unreachable!()
            };
            *width = w;
            *height = h;
            *children = vec![child.clone()];
            let layout = Layout::new(&interface, cx);
            assert_eq!(
                layout.items[0].body,
                Rect::new(12., 12., resolved.0, resolved.1)
            );
            assert_eq!(layout.items[1].body, Rect::new(-2., -7., 60., 60.));
        }
    });
}

#[gpui::test]
fn dropdowns_present_visible_names_without_exposing_markup(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        assert_eq!(option_text("", "Value", 1, cx), "Value");
        assert_eq!(option_text("", "", 2, cx), "Item 2");
        assert_eq!(
            option_text("<html><b>Bright</b> &amp; soft</html>", "1", 0, cx),
            "Bright & soft"
        );
    });
}

#[gpui::test]
fn nested_groups_use_each_border_and_title_with_optional_controls(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut interface = fixture(SIGNAL);
        let mut group = interface.widgets.remove(0);
        let BsbKind::Group { title_enabled, .. } = &mut group.kind else {
            panic!("expected fixture group");
        };
        *title_enabled = false;
        let mut child_group = group.clone();
        child_group.x = 3;
        child_group.y = 5;
        let BsbKind::Group {
            title_enabled,
            children,
            ..
        } = &mut child_group.kind
        else {
            unreachable!();
        };
        *title_enabled = true;
        children.truncate(1);
        let BsbKind::Knob {
            label_enabled,
            value_display_enabled,
            ..
        } = &mut children[0].kind
        else {
            panic!("expected fixture knob");
        };
        *label_enabled = false;
        *value_display_enabled = false;
        let BsbKind::Group { children, .. } = &mut group.kind else {
            unreachable!();
        };
        *children = vec![child_group];
        interface.widgets = vec![group];
        let layout = Layout::new(&interface, cx);
        assert_eq!(layout.items.len(), 3);
        assert_eq!(layout.items[0].body, Rect::new(12., 12., 93., 115.));
        assert_eq!(layout.items[1].outer, Rect::new(16., 18., 80., 100.));
        let knob = &layout.items[2];
        assert_eq!(knob.body, Rect::new(27., 49., 60., 60.));
        assert_eq!(knob.outer, knob.body);
        assert!(knob.label.is_none() && knob.value.is_none());
    });
}

#[cfg(target_os = "macos")]
fn native_measure() -> Measure {
    use gpui::TextSystem;
    use std::{borrow::Cow, sync::Arc};

    let backend = Arc::new(gpui_platform_apple::AppleTextSystem::new());
    let text = Arc::new(TextSystem::new(backend));
    let fonts: &[&[u8]] = &[
        include_bytes!("../../../../assets/fonts/Roboto-Regular.ttf"),
        include_bytes!("../../../../assets/fonts/Roboto-Bold.ttf"),
        include_bytes!("../../../../assets/fonts/Roboto-Italic.ttf"),
        include_bytes!("../../../../assets/fonts/Roboto-BoldItalic.ttf"),
    ];
    text.add_fonts(fonts.iter().copied().map(Cow::Borrowed).collect())
        .unwrap();
    Measure::new(WindowTextSystem::new(text), "Roboto")
}

#[cfg(target_os = "macos")]
#[test]
fn real_font_metrics_match_reference_projects_and_fallback_keeps_style() {
    use gpui::{FontStyle, FontWeight};

    let measure = native_measure();
    let hidden = Layout::measure(&fixture(HIDDEN), &measure);
    // System Regular falls back to different text shapers. Allow two
    // pixels of caption variance, but require exact group propagation.
    let space = hidden.items[0].outer;
    assert!((space.w - 253.).abs() <= 2.);
    assert_eq!((hidden.width, hidden.height), (340. + space.w, 182.));
    assert_eq!(space, Rect::new(330., 10., space.w, 162.));
    assert_eq!(hidden.items[0].body, Rect::new(330., 30., space.w, 142.));
    let cut = by_name(&hidden, "filt_cut");
    assert_eq!(cut.body, Rect::new(21., 57., 60., 60.));
    let gain = by_name(&hidden, "gain_adj");
    assert!(gain.outer.w > gain.body.w);
    assert!((gain.outer.w - 73.).abs() <= 2.);
    assert_eq!(space.w, 180. + gain.outer.w);
    assert_eq!(gain.body.x, gain.outer.x + (gain.outer.w - 60.) / 2.);
    assert_eq!(
        by_name(&hidden, "subchan_send").outer,
        Rect::new(441., 139., 121., 24.)
    );

    let patterns = Layout::measure(&fixture(PATTERNS), &measure);
    assert!((patterns.width - 645.).abs() <= 4.);
    assert_eq!(patterns.height, 410.);
    let heading = &patterns.items[0];
    assert_eq!(
        (heading.outer.x, heading.outer.y, heading.outer.h),
        (6., 2., 24.)
    );
    assert!((heading.outer.w - 90.).abs() <= 4.);
    assert_eq!(heading.text[0].runs[0].text, "Bass Drum");
    assert_eq!(heading.text[0].runs[0].size, 18.);
    let tune = by_name(&patterns, "bd_tune");
    assert_eq!(tune.outer, Rect::new(7., 49., 60., 76.));
    assert_eq!(tune.body, Rect::new(7., 49., 60., 60.));

    let mut missing = roboto(12.);
    missing.name = "Blue Missing Font 65".into();
    let lines = measure.label("<HTML><center><B><i>Wide &amp; scaled</i></B><br><font size='+1'>MM</font></center></HTML>", &missing);
    assert_eq!(lines.len(), 2);
    let run = &lines[0].runs[0];
    assert_eq!(run.text, "Wide & scaled");
    assert_eq!(run.font.family.as_ref(), "Roboto");
    assert_eq!(run.font.weight, FontWeight::BOLD);
    assert_eq!(run.font.style, FontStyle::Italic);
    assert!(lines.iter().all(|line| line.centered && line.width > 0.));
    assert_eq!(lines[1].runs[0].size, 18.);
}

#[cfg(target_os = "macos")]
#[test]
fn fallback_width_only_reserves_space_for_missing_faces() {
    let measure = native_measure();
    let caption = "%%%%%%%%";
    for style in 0..=3 {
        let mut roboto_font = roboto(12.);
        roboto_font.style = style;
        let roboto = measure.label(caption, &roboto_font);
        assert_eq!(text_size(&roboto).0, roboto[0].width.ceil());

        let mut arial_font = roboto_font.clone();
        arial_font.name = "Arial".into();
        let arial = measure.label(caption, &arial_font);
        assert_eq!(arial[0].runs[0].font.family.as_ref(), "Arial");
        assert!(arial[0].width > roboto[0].width);

        // A comma in the authored family is literal, as in Electron's
        // quoted CSS font family. This missing face paints in Roboto.
        let mut missing = roboto_font.clone();
        missing.name = "Arial, Roboto".into();
        let fallback = measure.label(caption, &missing);
        assert_eq!(fallback[0].runs[0].font, roboto[0].runs[0].font);
        assert_eq!(fallback[0].runs[0].width, roboto[0].runs[0].width);
        assert_eq!(text_size(&fallback).0, text_size(&arial).0);

        // Inline Swing overrides can list fallback families. The run in
        // Arial belongs between two Roboto runs, with no reservation gaps.
        let mixed = measure.label(
            "<html><center>%%<font face='Blue Missing, Arial'>%%</font>%%</center></html>",
            &missing,
        );
        let line = &mixed[0];
        assert!(line.centered);
        assert_eq!(line.runs.len(), 3);
        assert_eq!(line.runs[1].font, arial[0].runs[0].font);
        let expected_advance = measure.label("%%", &roboto_font)[0].width * 2.
            + measure.label("%%", &arial_font)[0].width;
        assert!((line.width - expected_advance).abs() < 0.01);
        assert!(text_size(&mixed).0 > line.width.ceil());
    }
}

#[test]
fn fractional_zoom_preserves_half_open_edges_and_continuous_drag_positions() {
    use super::super::gesture::canvas_point;
    use crate::zoom::preferences::Level;
    use gpui::{point, px};

    let body = Rect::new(40., 0., 60., 20.);
    let right = px(body.x * 1.2) + px(body.w * 1.2);
    assert_eq!(right, px(120.));
    let boundary = canvas_point(point(right, px(12.)), point(px(0.), px(0.)), 1.2);
    assert!(!body.contains(boundary));
    assert!(Rect::new(100., 0., 30., 20.).contains(boundary));
    let body = Rect::new(60., 49.5, 60., 60.);
    for percent in (50..=300).step_by(10) {
        let zoom = Level::new(percent).unwrap().factor();
        for origin in [point(px(0.), px(0.)), point(px(231.), px(-39.))] {
            let hit = |x, y| {
                let pointer = origin + point(px(x * zoom), px(y * zoom));
                canvas_point(pointer, origin, zoom)
            };
            assert!(body.contains(hit(body.x, body.y)));
            assert!(!body.contains(hit(body.right(), body.y)));
            assert!(!body.contains(hit(body.x, body.bottom())));
            assert!(!body.contains(hit(body.x - 0.01, body.y)));
            let inside = hit(body.right() - 0.01, body.bottom() - 0.01);
            assert!(body.contains(inside));
            assert!((inside.0 - (body.right() - 0.01)).abs() < 0.0001);
            assert!((inside.1 - (body.bottom() - 0.01)).abs() < 0.0001);
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn nested_groups_fit_the_authored_knob_caption_at_every_zoom() {
    use super::super::{gesture::canvas_point, numeric};
    use crate::zoom::preferences::Level;
    use gpui::{FontStyle, FontWeight, point, px};

    let measure = native_measure();
    let mut interface = fixture(SIGNAL);
    interface.widgets.truncate(1);
    let mut inner = interface.widgets[0].clone();
    inner.x = 7;
    inner.y = 9;
    let BsbKind::Group {
        children, title, ..
    } = &mut inner.kind
    else {
        unreachable!()
    };
    *title = "Inner".into();
    children.truncate(1);
    let BsbKind::Knob { label, font, .. } = &mut children[0].kind else {
        unreachable!()
    };
    *label = "Wide authored caption".into();
    *font = roboto(24.);
    font.style = 3;
    let BsbKind::Group { children, .. } = &mut interface.widgets[0].kind else {
        unreachable!()
    };
    *children = vec![inner];

    let layout = Layout::measure(&interface, &measure);
    let [outer, inner, knob] = layout.items.as_slice() else {
        unreachable!()
    };
    let run = &knob.text[0].runs[0];
    assert_eq!(run.size, 24.);
    assert_eq!(run.font.weight, FontWeight::BOLD);
    assert_eq!(run.font.style, FontStyle::Italic);
    assert!(knob.outer.w > knob.body.w);
    assert_eq!(knob.outer.w, run.width.ceil());
    assert_eq!(knob.body.w, 60.);
    assert_eq!(knob.body.x, knob.outer.x + (knob.outer.w - 60.) / 2.);
    for (parent, child) in [(outer, inner), (inner, knob)] {
        assert_eq!(parent.body.w, child.widget.x as f32 + child.outer.w + 10.);
        assert_eq!(parent.body.h, child.widget.y as f32 + child.outer.h + 10.);
        assert_eq!(child.outer.x, parent.body.x + 1. + child.widget.x as f32);
        assert_eq!(child.outer.y, parent.body.y + 1. + child.widget.y as f32);
    }
    let origin = point(px(-43.), px(231.));
    let regions = numeric::regions(knob);
    assert_eq!(regions, vec![(0, knob.body)]);
    for percent in (50..=300).step_by(10) {
        let zoom = Level::new(percent).unwrap().factor();
        let hit = |x, y| {
            let pointer = origin + point(px(x * zoom), px(y * zoom));
            canvas_point(pointer, origin, zoom)
        };
        let body = regions[0].1;
        assert!(body.contains(hit(body.x, body.y)));
        assert!(!body.contains(hit(body.x, knob.label.unwrap().y)));
        assert!(!body.contains(hit(body.x, knob.value.unwrap().y)));
        let padding = hit(knob.outer.right(), knob.outer.y);
        assert!(!knob.outer.contains(padding));
        assert!(inner.body.contains(padding));
    }
}

fn check_nested_banks(layout: &Layout) {
    use super::super::{gesture::canvas_point, numeric};
    use gpui::{point, px};

    let group = |id: &str| layout.items.iter().find(|i| i.widget.id == id).unwrap();
    let outer = group("outer");
    let inner = group("inner");
    assert_eq!(outer.outer, Rect::new(12., 390., inner.outer.w + 20., 210.));
    assert_eq!(
        inner.outer,
        Rect::new(23., 421., (text_size(&inner.text).0 + 2.).max(290.), 170.)
    );
    let h = by_name(layout, "partials");
    let v = by_name(layout, "weights");
    assert_eq!(h.outer, Rect::new(34., 452., 150., 65.));
    assert_eq!(v.outer, Rect::new(199., 452., 105., 130.));
    // The painted rails use full length, clipped to the bank's inset.
    // Two units of the last member lie outside that mask.
    for (item, expected) in [
        (
            h,
            [
                Rect::new(35., 453., 100., 30.),
                Rect::new(35., 488., 100., 28.),
            ],
        ),
        (
            v,
            [
                Rect::new(200., 453., 50., 100.),
                Rect::new(255., 453., 48., 100.),
            ],
        ),
    ] {
        let regions = numeric::regions(item);
        assert_eq!(regions, [(0, expected[0]), (1, expected[1])]);
        for (zoom, scroll) in [(1., 86.), (1.2, 356.25)] {
            let origin = point(px(312.), px(207. - scroll * zoom));
            let hit = |x, y| {
                let p = canvas_point(origin + point(px(x * zoom), px(y * zoom)), origin, zoom);
                regions.iter().find(|(_, r)| r.contains(p)).map(|(i, _)| *i)
            };
            for (index, rect) in expected.into_iter().enumerate() {
                let rail = item.sliders[index].body;
                assert_eq!(rail.clipped_to(item.body), rect);
                assert_eq!(hit(rect.x, rect.y), Some(index));
                assert_eq!(hit(rect.right() - 0.01, rect.bottom() - 0.01), Some(index));
                assert_eq!(hit(rect.right(), rect.y), None);
                assert_eq!(hit(rect.x, rect.bottom()), None);
                assert_eq!(hit(rect.x - 1., rect.y), None);
                assert_eq!(hit(rect.x, rect.y - 1.), None);
            }
            assert_eq!(hit(item.outer.right() + 2., item.outer.y + 5.), None);
        }
    }
}

#[gpui::test]
fn scrolled_nested_banks_hit_only_visible_rails(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        check_nested_banks(&Layout::new(
            &fixture(&crate::test_support::nested_banks()),
            cx,
        ));
    });
}

#[cfg(target_os = "macos")]
#[test]
fn native_bank_titles_keep_the_same_targets_after_font_substitution() {
    let measure = native_measure();
    for (name, style) in [("Roboto", 0), ("Roboto", 3), ("Missing Blue Font", 3)] {
        let xml = crate::test_support::nested_banks()
            .replace("Missing Blue Font", name)
            .replace("<style>3</style>", &format!("<style>{style}</style>"));
        let layout = Layout::measure(&fixture(&xml), &measure);
        check_nested_banks(&layout);
        let title = layout
            .items
            .iter()
            .find(|i| i.widget.id == "inner")
            .unwrap();
        let run = &title.text[0].runs[0];
        let regular = gpui::font("Roboto");
        let expected = if style == 0 {
            regular
        } else {
            regular.bold().italic()
        };
        assert_eq!(run.font, expected);
        assert!(run.width > 290.);
    }
}

#[gpui::test]
fn nested_line_and_xy_resolve_independent_edges_in_instrument_and_effect(cx: &mut TestAppContext) {
    use super::super::{gesture::canvas_point, line, numeric};
    use gpui::{point, px};

    cx.update(|cx| {
        gpui::init(cx);
        let study = crate::test_support::nested_banks().replace(
            "</lines>",
            r#"<line varName="second" version="2" min="0" max="1" bdresolution="0.01" rightBound="true" color="0x68cba6ff"><points>0,1 1,0</points></line></lines>"#,
        );
        let mut interface = fixture(&study);
        let widget = |id: &str| {
            interface
                .widgets
                .iter()
                .find(|w| w.id == id)
                .unwrap()
                .clone()
        };
        let mut outer = widget("outer");
        let mut envelope = widget("envelope");
        let mut pad = widget("pad");
        let BsbKind::Group { children, .. } = &mut outer.kind else {
            unreachable!()
        };
        let BsbKind::Group {
            title, children, ..
        } = &mut children[0].kind
        else {
            unreachable!()
        };
        *title = "Shape".into();
        // The line sets the width. The XY plane and readout set the height.
        envelope.y = 10;
        pad.x = 10;
        pad.y = 150;
        *children = vec![envelope, pad];
        let local = Layout::widgets(children, cx);
        interface.widgets = vec![outer];
        let instrument = Layout::new(&interface, cx);
        let effect = Layout::effect(&interface, cx);
        assert_eq!((instrument.width, instrument.height), (388., 750.));
        assert_eq!((effect.width, effect.height), (388., 748.));

        for layout in [&instrument, &effect] {
            let [outer, inner, envelope, pad] = layout.items.as_slice() else {
                unreachable!()
            };
            assert_eq!(outer.outer, Rect::new(12., 390., 366., 350.));
            assert_eq!(inner.outer, Rect::new(23., 421., 346., 310.));
            for (child, sibling) in [(envelope, &local.items[0]), (pad, &local.items[1])] {
                let mut translated = sibling.outer;
                translated.x += 24.;
                translated.y += 442.;
                assert_eq!(child.outer, translated);
            }
            assert_eq!(envelope.value.unwrap(), Rect::new(37., 549., 322., 28.));
            assert_eq!(pad.value.unwrap(), Rect::new(35., 703., 122., 18.));
            let stops = numeric::regions(pad);
            assert_eq!(stops, [(0, pad.body), (1, pad.body)]);
            let [_, next] = line::selector(envelope.value.unwrap());
            for zoom in [0.5, 1., 1.2, 2., 3.] {
                let origin = point(px(-13.), px(27. - 400.25 * zoom));
                let hit =
                    |x, y| canvas_point(origin + point(px(x * zoom), px(y * zoom)), origin, zoom);
                assert!(pad.body.contains(hit(156.99, 702.99)));
                assert!(!pad.body.contains(hit(156.99, 703.)));
                let press = |pos| line::press(envelope, 0, pos, false, Default::default());
                assert!(matches!(
                    press(hit(next.x, next.y)),
                    Some(line::Action::Select(1))
                ));
                assert!(press(hit(next.right(), next.y)).is_none());
            }
        }
    });
}

#[cfg(target_os = "macos")]
#[test]
fn small_authored_text_keeps_its_metrics_when_the_dropdown_selection_changes() {
    use gpui::{FontStyle, FontWeight};

    let measure = native_measure();
    let study = SIGNAL
        .replace("<size>14</size>", "<size>8</size>")
        .replace("<x>116</x><y>158</y>", "<x>180</x><y>158</y>")
        .replace("<selectedIndex>", "<fontSize>8</fontSize><selectedIndex>")
        .replace(
            "<name>Square</name>",
            "<name>Square with a long name</name>",
        );
    let first = Layout::measure(&fixture(&study), &measure);
    let label = first.items.iter().find(|i| i.widget.id == "head").unwrap();
    let run = &label.text[0].runs[0];
    assert_eq!(run.size, 8.);
    assert_eq!(run.font.family.as_ref(), "Roboto");
    assert_eq!(run.font.weight, FontWeight::BOLD);
    assert_eq!(run.font.style, FontStyle::Italic);
    assert_eq!(label.outer.h, 17.);

    let second = study.replace(
        "<selectedIndex>0</selectedIndex>",
        "<selectedIndex>1</selectedIndex>",
    );
    let second = Layout::measure(&fixture(&second), &measure);
    let short = by_name(&first, "wave");
    let long = by_name(&second, "wave");
    assert_eq!(short.text[0].runs[0].text, "Sine");
    assert_eq!(long.text[0].runs[0].text, "Square with a long name");
    assert_eq!(short.text[0].runs[0].size, 8.);
    assert_eq!(long.text[0].runs[0].size, 8.);
    assert_eq!(short.outer, long.outer);
    assert_eq!(long.outer.h, 24.);
    assert_eq!(long.outer.w, text_size(&long.text).0 + 34.);
    let output = first.items.iter().find(|i| i.widget.id == "out").unwrap();
    assert!(short.outer.right() <= output.outer.x);
}
