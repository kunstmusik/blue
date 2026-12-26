//! One frame's snap projection, shared by all visible SoundObject rows and the
//! tempo graph. Resolve the actual scroll clip during paint, after layout.
use super::Axis;
use blue_data::project::Transport;
use gpui_kit::*;
use std::{cell::RefCell, rc::Rc};

#[cfg(test)]
pub(super) type Probe = Rc<RefCell<Vec<Bounds<Pixels>>>>;

#[derive(Default)]
struct Visible {
    interval: Option<(f32, f32)>,
    offsets: Vec<f32>,
}

type BeatProjection = Box<dyn Fn(f64, f64) -> Vec<f64>>;

pub(super) struct Guides {
    axis: Axis,
    beats: Option<BeatProjection>,
    visible: RefCell<Visible>,
    #[cfg(test)]
    probe: Option<Probe>,
}

impl Guides {
    pub(super) fn new(
        axis: Axis,
        transport: Option<&Transport>,
        #[cfg(test)] probe: Option<Probe>,
    ) -> Self {
        Self {
            axis,
            beats: transport
                .map(|t| Box::new(t.snap_guides(axis.pixels_per_beat())) as BeatProjection),
            visible: RefCell::default(),
            #[cfg(test)]
            probe,
        }
    }

    pub(super) fn background(
        self: &Rc<Self>,
        color: u32,
        width: Pixels,
    ) -> impl IntoElement + use<> {
        let guides = self.clone();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                let clip = bounds.intersect(&window.content_mask().bounds);
                if clip.size.width <= px(0.) || clip.size.height <= px(0.) {
                    return;
                }
                let Some(beats) = &guides.beats else {
                    return;
                };
                let rem = window.rem_size();
                // One logical pixel of overscan absorbs inverse-axis rounding
                // at fractional zoom. Clip on the actual painted device edge.
                let left = (clip.left() - bounds.left() - px(1.)) / rem;
                let right = (clip.right() - bounds.left() + px(1.)) / rem;
                let mut visible = guides.visible.borrow_mut();
                if visible.interval != Some((left, right)) {
                    let axis = guides.axis;
                    visible.offsets = beats(axis.beat(left), axis.beat(right))
                        .into_iter()
                        .map(|beat| axis.x(beat))
                        .collect();
                    visible.interval = Some((left, right));
                }
                let width = width.max(px(1. / window.scale_factor()));
                for &offset in &visible.offsets {
                    let x = window.pixel_snap(bounds.left() + rem * offset);
                    if x < clip.left() || x >= clip.right() {
                        continue;
                    }
                    let line = Bounds::new(point(x, clip.top()), size(width, clip.size.height));
                    window.paint_quad(fill(line, rgb(color)));
                    #[cfg(test)]
                    if let Some(probe) = &guides.probe {
                        probe.borrow_mut().push(line);
                    }
                }
            },
        )
        .absolute()
        .size_full()
    }
}
