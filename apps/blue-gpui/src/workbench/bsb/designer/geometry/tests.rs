use super::super::super::layout::Layout;
use super::*;
use blue_data::project::{BsbGridStyle, BsbInterface, ProjectDocument};
use gpui_kit::{self as gpui, TestAppContext};

const GRID: BsbGrid = BsbGrid {
    style: BsbGridStyle::None,
    width: 10,
    height: 12,
    snap: true,
};
const FREE: BsbGrid = BsbGrid {
    snap: false,
    ..GRID
};

fn fixture() -> BsbInterface {
    let xml = include_str!("../../../../../../../rust/crates/blue-data/tests/bsb-controls.blue");
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "bsb-controls.blue", "designer-geometry");
    assert!(report.ok, "{report:?}");
    let id = &doc.instrument_targets()[0].id;
    doc.bsb_interface(id).unwrap()
}

fn placed<'a>(layout: &'a Layout, id: &str) -> &'a Placed {
    layout
        .items
        .iter()
        .find(|item| item.widget.id == id)
        .unwrap()
}

fn point(positions: &[BsbPosition], id: &str) -> (i64, i64) {
    let position = positions.iter().find(|p| p.widget == id).unwrap();
    (position.x, position.y)
}

#[test]
fn insertion_uses_the_containing_grid_cell() {
    assert_eq!(snap((24.8, 31.9), GRID), (20, 24));
    assert_eq!(snap((24.8, 31.9), FREE), (25, 32));
    assert_eq!(snap((-8., -20.), GRID), (0, 0));
}

#[test]
fn selected_siblings_share_one_snapped_and_clamped_translation() {
    let mut interface = fixture();
    let BsbKind::Group { children, .. } = &mut interface.widgets[0].kind else {
        panic!("expected fixture group");
    };
    let selected = ["gain-control".into(), "head".into(), "wave".into()];
    let positions = movement(children, &selected, (15., -6.), GRID);
    assert_eq!(positions.len(), 2);
    assert_eq!(point(&positions, "gain-control"), (30, 10));
    assert_eq!(point(&positions, "head"), (110, 14));

    let positions = movement(children, &selected, (-25., -17.), GRID);
    assert_eq!(point(&positions, "gain-control"), (0, 0));
    assert_eq!(point(&positions, "head"), (80, 4));
    assert!(movement(children, &selected, (4., 5.), GRID).is_empty());

    let original = children.clone();
    apply_preview(children, &BsbEdit::MoveWidgets { positions });
    assert_eq!((children[0].x, children[0].y), (0, 0));
    assert_eq!((children[1].x, children[1].y), (80, 4));
    assert_eq!(children[2..], original[2..]);
    assert_eq!(children[0].kind, original[0].kind);
    assert_eq!(children[1].kind, original[1].kind);
}

#[gpui::test]
fn handles_follow_the_measured_box_and_supported_axes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let layout = Layout::new(&fixture(), cx);
        use Handle::*;
        let gain = placed(&layout, "gain-control");
        let bounds = gain.outer;
        assert_eq!(
            handles(gain),
            vec![
                (
                    Right,
                    Rect {
                        x: bounds.x + 55.,
                        y: bounds.y + 43.5,
                        w: 5.,
                        h: 5.
                    }
                ),
                (
                    Left,
                    Rect {
                        x: bounds.x,
                        y: bounds.y + 43.5,
                        w: 5.,
                        h: 5.
                    }
                ),
                (
                    Bottom,
                    Rect {
                        x: bounds.x + 27.5,
                        y: bounds.y + 87.,
                        w: 5.,
                        h: 5.
                    }
                ),
                (
                    Top,
                    Rect {
                        x: bounds.x + 27.5,
                        y: bounds.y,
                        w: 5.,
                        h: 5.
                    }
                ),
            ]
        );
        for (id, expected) in [
            ("section", &[Right, Left, Bottom, Top][..]),
            ("pad", &[Right, Left, Bottom, Top][..]),
            ("envelope", &[Right, Left, Bottom, Top][..]),
            ("note", &[Right, Left][..]),
            ("sample", &[Right, Left][..]),
            ("amount", &[Right, Left][..]),
            ("H-bank", &[Right, Left][..]),
            ("mix", &[Bottom, Top][..]),
            ("V-bank", &[Bottom, Top][..]),
            ("head", &[][..]),
            ("out", &[][..]),
            ("tone", &[][..]),
            ("wave", &[][..]),
            ("depth", &[][..]),
        ] {
            let actual: Vec<_> = handles(placed(&layout, id))
                .into_iter()
                .map(|(h, _)| h)
                .collect();
            assert_eq!(actual, expected, "{id}");
        }
    });
}

#[gpui::test]
fn leading_resize_uses_authored_origin_and_keeps_the_opposite_edge(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut interface = fixture();
        let layout = Layout::new(&interface, cx);
        let gain = placed(&layout, "gain-control");
        assert_eq!(
            gain.outer,
            Rect {
                x: 23.,
                y: 43.,
                w: 60.,
                h: 92.
            }
        );

        // The active group is displayed in its own coordinate space. The
        // measured root offset never becomes a child coordinate in the edit.
        let edit = resize(gain, Handle::Left, (-30., 0.), FREE).unwrap();
        assert!(matches!(
            &edit,
            BsbEdit::ResizeFrom {
                x: 0,
                y: 10,
                width: Some(70),
                height: None,
                ..
            }
        ));
        let BsbKind::Group { children, .. } = &mut interface.widgets[0].kind else {
            panic!("expected fixture group");
        };
        apply_preview(children, &edit);
        let preview = Layout::new(&interface, cx);
        let resized = placed(&preview, "gain-control").outer;
        assert_eq!(
            resized,
            Rect {
                x: 13.,
                y: 43.,
                w: 70.,
                h: 102.
            }
        );
        assert_eq!(resized.x + resized.w, gain.outer.x + gain.outer.w);

        let edit = resize(gain, Handle::Top, (0., 40.), GRID).unwrap();
        assert!(matches!(
            &edit,
            BsbEdit::ResizeFrom {
                x: 10,
                y: 40,
                width: None,
                height: Some(30),
                ..
            }
        ));
        let BsbKind::Group { children, .. } = &mut interface.widgets[0].kind else {
            unreachable!()
        };
        apply_preview(children, &edit);
        let preview = Layout::new(&interface, cx);
        let resized = placed(&preview, "gain-control").outer;
        assert_eq!(resized.y + resized.h, gain.outer.y + gain.outer.h);
        assert_eq!(resized.h, 62.);
        assert!(resize(gain, Handle::Right, (4., 0.), GRID).is_none());
    });
}

#[gpui::test]
fn resize_changes_authored_dimensions_and_remeasures_display_additions(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut interface = fixture();
        let layout = Layout::new(&interface, cx);

        for (id, handle, delta, width, height, measured) in [
            (
                "section",
                Handle::Right,
                (40., 0.),
                Some(60),
                None,
                (245., 132.),
            ),
            (
                "pad",
                Handle::Bottom,
                (0., 20.),
                None,
                Some(132),
                (124., 150.),
            ),
            (
                "sample",
                Handle::Right,
                (20., 0.),
                Some(122),
                None,
                (152., 30.),
            ),
            (
                "H-bank",
                Handle::Right,
                (20., 0.),
                Some(120),
                None,
                (170., 65.),
            ),
            (
                "V-bank",
                Handle::Bottom,
                (0., 20.),
                None,
                Some(120),
                (105., 150.),
            ),
            (
                "envelope",
                Handle::Bottom,
                (0., 20.),
                None,
                Some(118),
                (324., 146.),
            ),
        ] {
            let edit = resize(placed(&layout, id), handle, delta, FREE).unwrap();
            assert!(
                matches!(&edit, BsbEdit::Resize { widget, width: w, height: h }
                if widget == id && (*w, *h) == (width, height))
            );
            apply_preview(&mut interface.widgets, &edit);
            let preview = Layout::new(&interface, cx);
            let bounds = placed(&preview, id).outer;
            assert_eq!((bounds.w, bounds.h), measured, "{id}");
        }

        let section = placed(&layout, "section");
        for (edge, delta) in [
            (Handle::Left, (1., 0.)),
            (Handle::Top, (0., 1.)),
            (Handle::Right, (-1., 0.)),
            (Handle::Bottom, (0., -1.)),
        ] {
            assert!(resize(section, edge, delta, FREE).is_none());
        }
        let expand = resize(section, Handle::Left, (-2., 0.), FREE).unwrap();
        assert!(matches!(
            expand,
            BsbEdit::ResizeFrom {
                x: 10,
                y: 12,
                width: Some(22),
                ..
            }
        ));
        let grow_width = resize(section, Handle::Right, (280., 0.), FREE).unwrap();
        let grow_height = resize(section, Handle::Bottom, (0., 180.), FREE).unwrap();
        apply_preview(&mut interface.widgets, &grow_width);
        apply_preview(&mut interface.widgets, &grow_height);
        let preview = Layout::new(&interface, cx);
        assert_eq!(
            placed(&preview, "section").outer,
            Rect {
                x: 12.,
                y: 12.,
                w: 300.,
                h: 220.
            }
        );
        assert_eq!(
            placed(&preview, "gain-control").outer,
            placed(&layout, "gain-control").outer
        );
        assert!(resize(placed(&layout, "V-bank"), Handle::Right, (20., 0.), FREE).is_none());
    });
}
