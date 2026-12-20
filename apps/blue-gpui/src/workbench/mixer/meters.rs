//! Meter readings live in the panel and belong to one Player pass. The Player's
//! existing poll drives both acquisition and decay, including in detached panels.
mod geometry;
mod profile;
mod state;
pub(super) mod view;

use super::{MixerPanel, Stamp};
use crate::engine::{MeterLayout, MeterObservation, Player};
use gpui_kit::*;
use std::{collections::HashMap, time::Instant};

pub(super) struct Meters {
    player: WeakEntity<Player>,
    focus: HashMap<String, [FocusHandle; 2]>,
    state: state::MeterDisplay,
    unavailable: bool,
}

impl Meters {
    pub(super) fn new(player: &Entity<Player>) -> Self {
        Self {
            player: player.downgrade(),
            focus: HashMap::new(),
            state: Default::default(),
            unavailable: false,
        }
    }

    fn focus(&self, target: &str) -> Option<&FocusHandle> {
        self.focus.get(target).map(|pair| &pair[0])
    }

    fn peak_focus(&self, target: &str) -> Option<&FocusHandle> {
        self.focus.get(target).map(|pair| &pair[1])
    }

    fn reset(&mut self) {
        self.state.reset();
        self.unavailable = false;
    }

    fn update(&mut self, player: &Player, stamp: &Stamp, now: Instant) -> bool {
        let before = (self.state.serial(), self.unavailable);
        let current = |layout: &MeterLayout| {
            layout.document() == stamp.document && layout.revision() == stamp.revision
        };
        match player.consume_meters() {
            MeterObservation::Data(frame) if current(&frame.layout) => {
                self.unavailable = false;
                self.state.bind(frame.pass, frame.layout.clone());
                self.state.ingest(&frame, now);
                // Repeated sequences can expire a hold but cannot relatch a peak.
                if self.state.needs_tick() {
                    self.state.advance(now);
                }
            }
            MeterObservation::Unavailable { pass, layout } if current(&layout) => {
                if !self.unavailable {
                    self.state.reset();
                }
                self.unavailable = true;
                self.state.bind(pass, layout);
            }
            MeterObservation::Unmetered => {
                self.state.reset();
                self.unavailable = true;
            }
            _ => self.reset(),
        }
        before != (self.state.serial(), self.unavailable)
    }
}

impl MixerPanel {
    pub(super) fn sync_meters(&mut self, cx: &mut Context<Self>) {
        let meters = &mut self.meters;
        let Some(projection) = self.state.as_ref().filter(|s| s.mixer.meters_enabled) else {
            meters.focus.clear();
            meters.reset();
            return;
        };
        let mut previous = std::mem::take(&mut meters.focus);
        for channel in &projection.mixer.channels {
            let pair = previous
                .remove(&channel.id)
                .unwrap_or_else(|| std::array::from_fn(|_| cx.focus_handle().tab_stop(true)));
            meters.focus.insert(channel.id.clone(), pair);
        }

        // A bypassed mixer still has a ruler and profile choices.
        if !projection.mixer.enabled {
            meters.reset();
        } else {
            self.update_meters(cx);
        }
    }

    pub(in crate::workbench) fn update_meters(&mut self, cx: &mut Context<Self>) {
        if let Some(projection) = &self.state
            && projection.mixer.enabled
            && projection.mixer.meters_enabled
            && let Some(player) = self.meters.player.upgrade()
            && self.meters.update(
                player.read(cx),
                &projection.stamp,
                cx.background_executor().now(),
            )
            && self.host.is_some()
        {
            cx.notify();
        }
    }

    fn clear_meter(&mut self, target: &str, cx: &mut Context<Self>) {
        let meters = &mut self.meters;
        if let Some(pass) = meters.state.pass()
            && let Some(player) = meters.player.upgrade()
            && let Some(sequence) = player.read(cx).clear_meter_peaks(pass, target)
        {
            let before = meters.state.serial();
            meters.state.clear_strip(target, sequence);
            if meters.state.serial() != before {
                cx.notify();
            }
        }
    }
}
