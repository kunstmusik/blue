use super::*;
use blue_data::project::ProjectDocument;
use gpui_kit::{self as gpui, TestAppContext};

const SIGNAL: &str =
    include_str!("../../../../../../rust/crates/blue-data/tests/bsb-controls.blue");
const HIDDEN: &str =
    include_str!("../../../../../../examples/pieces/stevenYi/09_hidden_laws/hidden_laws.blue");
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
#[test]
fn real_font_metrics_match_reference_projects_and_fallback_keeps_style() {
    use gpui::{FontStyle, FontWeight, TextSystem};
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
    let measure = Measure::new(WindowTextSystem::new(text), "Roboto");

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
