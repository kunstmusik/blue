//! Operate on measured siblings in authored order. Group descendants never
//! participate in a parent marquee or an alignment command.
use super::super::layout::Rect;
use super::{BsbSurface, Layout, Placed};
use blue_data::project::{BsbEdit, BsbPosition};
use std::collections::HashSet;

pub(super) fn marquee(start: (f32, f32), end: (f32, f32)) -> Option<Rect> {
    let (w, h) = ((end.0 - start.0).abs(), (end.1 - start.1).abs());
    (w > 3. || h > 3.).then_some(Rect {
        x: start.0.min(end.0),
        y: start.1.min(end.1),
        w,
        h,
    })
}

pub(super) fn toggle(selection: &mut Vec<String>, id: String) {
    if let Some(i) = selection.iter().position(|old| *old == id) {
        selection.remove(i);
    } else {
        selection.push(id);
    }
}

impl BsbSurface {
    pub(super) fn finish_marquee(&mut self, area: Option<Rect>, shift: bool) {
        let mut selection = if shift && area.is_some() {
            self.designer.selection.clone()
        } else {
            Vec::new()
        };
        if let (Some(area), Some(layout)) = (area, self.designer.layout.as_ref()) {
            let siblings: HashSet<_> = self.siblings().iter().map(|i| i.id.as_str()).collect();
            for item in &layout.items {
                let r = item.outer;
                if siblings.contains(item.widget.id.as_str())
                    && r.x < area.x + area.w
                    && r.x + r.w > area.x
                    && r.y < area.y + area.h
                    && r.y + r.h > area.y
                {
                    toggle(&mut selection, item.widget.id.clone());
                }
            }
        }
        self.designer.select(selection);
    }
}

#[derive(Clone, Copy)]
pub(super) enum Alignment {
    Start,
    End,
    Center,
    Distribute,
}

pub(super) fn arrange(
    layout: &Layout,
    ids: &[String],
    horizontal: bool,
    style: Alignment,
) -> Option<BsbEdit> {
    let wanted: HashSet<_> = ids.iter().map(String::as_str).collect();
    let mut items: Vec<_> = layout
        .items
        .iter()
        .filter(|i| wanted.contains(i.widget.id.as_str()))
        .collect();
    if items.len() < 2 || items.len() != ids.len() {
        return None;
    }
    let axis = |item: &Placed| {
        if horizontal {
            (item.widget.x as f64, f64::from(item.outer.w))
        } else {
            (item.widget.y as f64, f64::from(item.outer.h))
        }
    };
    let center = |item: &Placed| {
        let (p, size) = axis(item);
        p + size / 2.
    };
    let mut span = items.iter().map(|item| axis(item)).fold(
        (f64::INFINITY, f64::NEG_INFINITY),
        |(left, right), (p, size)| (left.min(p), right.max(p + size)),
    );
    let last = items.len() - 1;
    if matches!(style, Alignment::Distribute) {
        if last < 2 {
            return None;
        }
        items.sort_by(|a, b| center(a).total_cmp(&center(b)));
        span = (center(items[0]), center(items[last]));
    }
    let mut positions = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (p, size) = axis(item);
        let target = match style {
            Alignment::Start => span.0,
            Alignment::End => span.1 - size,
            Alignment::Center => (span.0 + span.1 - size) / 2.,
            Alignment::Distribute if i == 0 || i == last => continue,
            Alignment::Distribute => {
                span.0 + (span.1 - span.0) * i as f64 / last as f64 - size / 2.
            }
        }
        .round()
        .max(0.);
        if p == target {
            continue;
        }
        let mut pos = BsbPosition {
            widget: item.widget.id.clone(),
            x: item.widget.x,
            y: item.widget.y,
        };
        if horizontal {
            pos.x = target as i64;
        } else {
            pos.y = target as i64;
        }
        positions.push(pos);
    }
    (!positions.is_empty()).then_some(BsbEdit::MoveWidgets { positions })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workbench::bsb::layout::Rect;
    use blue_data::project::{BsbKind, ProjectDocument};
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn bank_members_in_design_mode_target_the_current_sibling(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(&crate::test_support::nested_banks(), "banks.blue", "design")
                .ok
        );
        let interface = doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap();
        cx.update(|cx| {
            let mut designer = super::super::Designer::new(cx);
            designer.active = true;
            let mut siblings = interface.widgets.as_slice();
            for (group, dx, dy) in [("outer", 35., 453.), ("inner", 22., 42.)] {
                designer.refresh(&interface, cx);
                for (x, y) in [(50., 15.), (50., 50.), (190., 50.), (245., 50.)] {
                    let hit = designer.hit(siblings, (dx + x, dy + y)).unwrap();
                    assert_eq!(hit.widget.id, group);
                }
                designer.path.push(group.into());
                siblings = super::super::group(siblings, group).unwrap().1;
            }
            designer.refresh(&interface, cx);
            for (x, y, id) in [
                (61., 26., "H-bank"),
                (61., 61., "H-bank"),
                (201., 61., "V-bank"),
                (256., 61., "V-bank"),
            ] {
                assert_eq!(designer.hit(siblings, (x, y)).unwrap().widget.id, id);
            }
            assert!(designer.hit(siblings, (168., 61.)).is_none());
        });
    }

    #[test]
    fn marquee_threshold_and_reverse_direction() {
        assert!(marquee((1., 1.), (4., 3.)).is_none());
        assert_eq!(
            marquee((8., 11.), (2., 4.)),
            Some(Rect {
                x: 2.,
                y: 4.,
                w: 6.,
                h: 7.
            })
        );
    }
    #[gpui::test]
    fn measured_oscillator_distribution_and_alignment(cx: &mut TestAppContext) {
        cx.update(gpui::init);
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../../rust/fixtures/bsb-controls.blue"),
                "Control study",
                "design"
            )
            .ok
        );
        let i = doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap();
        let BsbKind::Group { children, .. } = &i.widgets[0].kind else {
            panic!()
        };
        let mut layout = cx.read(|cx| Layout::widgets(children, cx));
        // The headless font provider has no native Roboto metrics. Use the
        // measured Electron control boxes to pin the distribution arithmetic.
        for (item, (w, h)) in
            layout
                .items
                .iter_mut()
                .zip([(60., 92.), (44., 19.), (145., 30.), (58., 20.)])
        {
            (item.outer.w, item.outer.h) = (w, h);
        }
        let ids: Vec<_> = children.iter().map(|w| w.id.clone()).collect();
        let BsbEdit::MoveWidgets { positions } =
            arrange(&layout, &ids, true, Alignment::Distribute).unwrap()
        else {
            panic!()
        };
        let x = |id: &str| positions.iter().find(|p| p.widget == id).unwrap().x;
        assert_eq!((x("head"), x("tone")), (59, 93));
        let BsbEdit::MoveWidgets { positions } =
            arrange(&layout, &ids, false, Alignment::Start).unwrap()
        else {
            panic!()
        };
        assert_eq!(positions.len(), 3);
        assert!(positions.iter().all(|p| p.y == 10));
        let BsbEdit::MoveWidgets { positions } =
            arrange(&layout, &ids, false, Alignment::End).unwrap()
        else {
            panic!()
        };
        assert_eq!(positions.iter().find(|p| p.widget == "tone").unwrap().y, 82);
        assert!(arrange(&layout, &ids[..2], true, Alignment::Distribute).is_none());
    }
}
