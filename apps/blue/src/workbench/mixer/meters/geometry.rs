//! Shared meter layout in logical units, before app zoom is applied.

use super::{profile::MeterProfile, state::LaneDisplay};
use std::ops::Range;

const TRACK_INSET: f32 = 10.;
const LANE_PADDING: f32 = 1.;
const LANE_GAP: f32 = 1.;
const MIN_LABEL_GAP: f32 = 2.;
pub(super) const CLIP_TOP: f32 = 3.;
pub(super) const CLIP_HEIGHT: f32 = 4.;
pub(super) const RULER_WIDTH: f32 = 22.;
pub(super) const DEFAULT_LINE_HEIGHT: f32 = 14.;

pub(super) fn meter_width(channels: usize) -> f32 {
    match channels {
        0 | 1 => 10.,
        2 => 12.,
        _ => (2. * LANE_PADDING + channels as f32 * 3. + (channels - 1) as f32 * LANE_GAP)
            .clamp(12., 36.),
    }
}

pub(super) struct TrackGeometry {
    pub top: f32,
    pub bottom: f32,
    pub height: f32,
}

impl TrackGeometry {
    pub fn new(total_height: f32) -> Self {
        let top = TRACK_INSET;
        let bottom = (total_height - TRACK_INSET).max(top);
        Self {
            top,
            bottom,
            height: bottom - top,
        }
    }

    pub fn y(&self, fraction: f32) -> f32 {
        self.top + (1. - fraction) * self.height
    }

    pub fn stripe(&self, y: f32, height: f32, one_device_pixel: f32) -> (f32, f32) {
        let height = height.max(one_device_pixel).min(self.height);
        (
            y.clamp(self.top, (self.bottom - height).max(self.top)),
            height,
        )
    }
}

pub(super) struct LaneGeometry {
    pub x: f32,
    pub width: f32,
    outputs: Range<usize>,
}

impl LaneGeometry {
    pub fn reading(&self, readings: &[LaneDisplay]) -> Option<LaneDisplay> {
        readings
            .get(self.outputs.clone())?
            .iter()
            .copied()
            .reduce(|a, b| LaneDisplay {
                rms_db: a.rms_db.max(b.rms_db),
                peak_db: a.peak_db.max(b.peak_db),
                clipped: a.clipped || b.clipped,
            })
    }
}

pub(super) fn lane_geometry(
    width: f32,
    channels: usize,
    origin_in_device_pixels: f32,
    device_pixels_per_unit: f32,
) -> impl Iterator<Item = LaneGeometry> {
    let content = (width - 2. * LANE_PADDING).max(0.);
    let gaps = channels.saturating_sub(1) as f32;
    let gap = if gaps == 0. {
        0.
    } else if content - gaps * LANE_GAP < channels as f32 {
        // Reduce the gap before deciding whether individual outputs fit.
        content * 0.1 / gaps
    } else {
        LANE_GAP
    };
    let lane_width = (content - gaps * gap) / channels.max(1) as f32;
    let subpixel_lanes = lane_width * device_pixels_per_unit < 1.;
    let first_pixel = (origin_in_device_pixels + LANE_PADDING * device_pixels_per_unit).ceil();
    let last_pixel =
        (origin_in_device_pixels + (width - LANE_PADDING) * device_pixels_per_unit).floor();
    let pixel_count = (last_pixel - first_pixel).max(0.) as usize;
    let columns = if subpixel_lanes {
        pixel_count.min(channels)
    } else {
        channels
    };

    (0..columns).map(move |column| {
        if subpixel_lanes {
            // GPUI snaps both quad edges. Use whole device columns and
            // partition outputs in order so none vanish when they outnumber pixels.
            let left = column * pixel_count / columns;
            let right = (column + 1) * pixel_count / columns;
            LaneGeometry {
                x: (first_pixel + left as f32 - origin_in_device_pixels) / device_pixels_per_unit,
                width: (right - left) as f32 / device_pixels_per_unit,
                outputs: (column * channels / columns)..((column + 1) * channels / columns),
            }
        } else {
            LaneGeometry {
                x: LANE_PADDING + column as f32 * (lane_width + gap),
                width: lane_width,
                outputs: column..column + 1,
            }
        }
    })
}

pub(super) struct RulerLabel {
    pub label: &'static str,
    pub center_y: f32,
    pub is_zero: bool,
}

pub(super) fn select_labels(
    profile: &MeterProfile,
    total_height: f32,
    line_height: f32,
) -> Vec<RulerLabel> {
    let track = TrackGeometry::new(total_height);
    let ticks = profile.major_ticks;
    let zero = ticks.iter().find(|tick| tick.db == profile.zero_db);
    // The profile tables are sorted high-to-low. Give the reference, floor,
    // and ceiling priority over intermediate ticks when vertical space is tight.
    let ceiling = ticks.first();
    let floor = ticks.last();
    let candidates = zero
        .into_iter()
        .chain(floor)
        .chain(ceiling)
        .chain(ticks.iter().filter(|tick| {
            tick.db != profile.zero_db
                && Some(tick.db) != floor.map(|tick| tick.db)
                && Some(tick.db) != ceiling.map(|tick| tick.db)
        }));

    let mut labels: Vec<RulerLabel> = Vec::new();
    for tick in candidates {
        let center_y = track.y(profile.db_to_fraction(tick.db));
        if center_y - line_height / 2. < 0.
            || center_y + line_height / 2. > total_height
            || labels
                .iter()
                .any(|label| (label.center_y - center_y).abs() < line_height + MIN_LABEL_GAP)
        {
            continue;
        }
        labels.push(RulerLabel {
            label: tick.label,
            center_y,
            is_zero: tick.db == profile.zero_db,
        });
    }
    labels.sort_by(|left, right| left.center_y.total_cmp(&right.center_y));
    labels
}

#[cfg(test)]
mod tests {
    use super::super::profile::PROFILES;
    use super::*;

    #[test]
    fn normal_lane_counts_keep_the_existing_spacing() {
        for (channels, expected_width) in [(1, 10.), (2, 12.), (3, 13.), (8, 33.)] {
            let width = meter_width(channels);
            assert_eq!(width, expected_width);
            let lanes: Vec<_> = lane_geometry(width, channels, 0., 1.).collect();
            assert_eq!(lanes.len(), channels);
            assert_eq!(lanes.first().unwrap().x, LANE_PADDING);
            for lane in &lanes {
                assert!(lane.width > 0.);
            }
            assert!(
                lanes
                    .windows(2)
                    .all(|pair| pair[0].x + pair[0].width < pair[1].x)
            );
            let last = lanes.last().unwrap();
            assert!((last.x + last.width + LANE_PADDING - width).abs() < 1e-5);
        }
        assert_eq!(lane_geometry(12., 0, 0., 1.).count(), 0);
    }

    #[test]
    fn dense_lanes_use_nonempty_device_columns_and_preserve_all_outputs() {
        let outputs = 256;
        let width = meter_width(outputs);
        assert_eq!(width, 36.);
        // Use fractional positions like a scrolled, zoomed strip.
        let origin = 35.37;
        for device_scale in [1., 2.] {
            for zoom in [0.5, 1.] {
                let pixels_per_unit = device_scale * zoom;
                let columns: Vec<_> =
                    lane_geometry(width, outputs, origin, pixels_per_unit).collect();
                assert!(columns.len() > 2 && columns.len() < outputs);
                let snaps = |logical: f32| (logical * pixels_per_unit + origin - 0.5).ceil();
                let mut next_output = 0;
                let mut previous_right = snaps(LANE_PADDING);
                for column in &columns {
                    let left = snaps(column.x);
                    let right = snaps(column.x + column.width);
                    assert!(left >= previous_right);
                    assert!(right > left);
                    assert!(left >= (origin + LANE_PADDING * pixels_per_unit).ceil());
                    assert!(right <= (origin + (width - LANE_PADDING) * pixels_per_unit).floor());
                    assert_eq!(column.outputs.start, next_output);
                    assert!(!column.outputs.is_empty());
                    next_output = column.outputs.end;
                    previous_right = right;
                }
                assert_eq!(next_output, outputs);

                let silence = LaneDisplay {
                    rms_db: f32::NEG_INFINITY,
                    peak_db: f32::NEG_INFINITY,
                    clipped: false,
                };
                let mut readings = vec![silence; outputs];
                readings[0].rms_db = -12.;
                readings[0].peak_db = -6.;
                readings[outputs / 2].peak_db = -1.;
                readings[outputs - 1].clipped = true;
                let first = columns.first().unwrap();
                // Two neighboring outputs in this column keep distinct maxima.
                readings[first.outputs.end - 1].rms_db = -3.;
                let first_reading = first.reading(&readings).unwrap();
                assert_eq!(first_reading.rms_db, -3.);
                assert_eq!(first_reading.peak_db, -6.);
                assert!(!first_reading.clipped);
                let middle = columns
                    .iter()
                    .find(|column| column.outputs.contains(&(outputs / 2)))
                    .unwrap();
                let middle_reading = middle.reading(&readings).unwrap();
                assert_eq!(middle_reading.peak_db, -1.);
                assert_eq!(middle_reading.rms_db, f32::NEG_INFINITY);
                assert!(columns.last().unwrap().reading(&readings).unwrap().clipped);
                assert!(columns.iter().all(|column| column.reading(&[]).is_none()));
            }
        }
    }

    #[test]
    fn ticks_and_peak_keep_a_device_pixel_of_height_at_reduced_zoom() {
        let track = TrackGeometry::new(64.);
        for device_scale in [1., 2.] {
            let pixels_per_unit = device_scale * 0.5;
            let one_device_pixel = 1. / pixels_per_unit;
            for y in [track.top, track.y(0.5), track.bottom - 0.01] {
                for nominal_height in [1., 1.5] {
                    let (top, height) = track.stripe(y, nominal_height, one_device_pixel);
                    assert!(top >= track.top && top + height <= track.bottom);
                    for origin in [0., 0.37, 0.5] {
                        let snaps =
                            |logical: f32| (logical * pixels_per_unit + origin - 0.5).ceil();
                        assert!(snaps(top + height) - snaps(top) >= 1.);
                    }
                }
            }
        }
    }

    #[test]
    fn ruler_keeps_reference_and_never_overlaps_visible_labels() {
        for profile in PROFILES {
            let wide = select_labels(profile, 440., DEFAULT_LINE_HEIGHT);
            let track = TrackGeometry::new(440.);
            assert_eq!(wide.first().unwrap().center_y, track.top);
            assert_eq!(wide.last().unwrap().center_y, track.bottom);
            for height in [40., 65., 120., 440.] {
                let labels = select_labels(profile, height, DEFAULT_LINE_HEIGHT);
                let reference = labels.iter().find(|label| label.is_zero).unwrap();
                assert_eq!(reference.label, "0");
                let track = TrackGeometry::new(height);
                assert_eq!(
                    reference.center_y,
                    track.y(profile.db_to_fraction(profile.zero_db))
                );
                assert!(labels.windows(2).all(|pair| {
                    pair[1].center_y - pair[0].center_y >= DEFAULT_LINE_HEIGHT + MIN_LABEL_GAP
                }));
                assert!(labels.iter().all(|label| {
                    label.center_y >= DEFAULT_LINE_HEIGHT / 2.
                        && label.center_y <= height - DEFAULT_LINE_HEIGHT / 2.
                }));
            }
        }
        assert!(select_labels(PROFILES[0], 8., DEFAULT_LINE_HEIGHT).is_empty());
    }
}
