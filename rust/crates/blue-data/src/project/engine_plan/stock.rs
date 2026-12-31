//! A shared transport with Csound retaining ownership of the score.
//! Compare @blue/data score/runtime-score.ts prepareSharedStockScore (MIT).
use super::{CompileError, EnginePlan, ProjectDocument, TempoPoint, clock_error};
use crate::time::Curve;

const DECLARATION: &str = ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets\n;@blue-score-shared-v1\n;@blue-score-shared-stock-v1\n";

#[derive(Clone, Debug)]
pub struct StockScore {
    pub plan: EnginePlan,
    /// An unbounded Csound score uses the pass origin as its end sentinel.
    pub end_beat: f64,
    pub tempo: Vec<TempoPoint>,
}

impl StockScore {
    /// Only the exact ordinary compilation may own this candidate's fallback.
    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        std::sync::Arc::ptr_eq(&self.plan.binding_generation, &plan.binding_generation)
            && self.plan.document == plan.document
            && self.plan.revision == plan.revision
            && self.plan.render_start == plan.render_start
    }
}

impl ProjectDocument {
    /// Derive from this pass's ordinary compilation. Do not rerun a host or
    /// mutate the input needed for fallback if native readiness is refused.
    pub fn prepare_stock_score(&self, plan: &EnginePlan) -> Result<StockScore, CompileError> {
        self.prepare_stock_score_with(plan, false)
    }

    /// Derive the stock candidate with an explicit metering request. A
    /// metered ordinary plan keeps its taps and binding map.
    pub fn prepare_stock_score_with(
        &self,
        plan: &EnginePlan,
        metering: bool,
    ) -> Result<StockScore, CompileError> {
        let data = self
            .project()
            .ok_or_else(|| clock_error("No project loaded."))?;
        if self.load_failed
            || plan.document != self.document
            || plan.revision != self.revision
            || plan.source_state != self.history_state
            || data.render_start != plan.render_start
            || data.render_end != plan.render_end
        {
            return Err(clock_error("Stale stock Score compilation."));
        }
        let playback = &plan.playback;
        let metered = !metering && playback.meter_binding_map.is_some();
        if data.loop_rendering
            || data.score.has_tracks()
            || !plan.controls.is_empty()
            || !playback.parameters.is_empty()
            || playback.mixer_gate_bindings.is_some()
            || metered
            || playback.panner_bindings.is_some()
            || !playback.blue_x7_bindings.is_empty()
        {
            return Err(clock_error(
                "Shared stock Score requires a track-free pass without live bindings or looping.",
            ));
        }
        let start = plan.render_start;
        let end = plan.render_end;
        let bounded = end >= 0. && (start != 0. || end != 0.);
        if !start.is_finite() || start < 0. || !end.is_finite() || (bounded && end <= start) {
            return Err(clock_error("Invalid stock Score range."));
        }
        let mut tempo = Vec::new();
        for mut point in plan.clock.map.points() {
            point.beat += start;
            if !point.beat.is_finite()
                || tempo
                    .last()
                    .is_some_and(|last: &TempoPoint| last.beat >= point.beat)
            {
                return Err(clock_error(
                    "Stock Score requires strictly increasing tempo positions.",
                ));
            }
            tempo.push(point);
        }
        if tempo.is_empty() {
            tempo.push(TempoPoint {
                beat: start,
                bpm: 60.,
                curve: Curve::Constant,
            });
        }
        if start > 0. {
            tempo.insert(
                0,
                TempoPoint {
                    beat: 0.,
                    bpm: tempo[0].bpm,
                    curve: Curve::Constant,
                },
            );
        }
        if tempo[0].beat != 0. || tempo.len() > 1024 {
            return Err(clock_error(
                "Stock Score exceeds the shared tempo contract.",
            ));
        }
        let mut plan = plan.clone();
        let text = &mut plan.playback.csd_text;
        let header = "\n<CsInstruments>\n";
        let at = text
            .find(header)
            .ok_or_else(|| clock_error("Missing stock Score orchestra."))?
            + header.len();
        if text.matches(header).count() != 1
            || text.contains(";@blue-score-")
            || text.contains(";@blue-clip-targets")
            || !text[at..].contains("</CsInstruments>\n\n<CsScore>\n")
            || !text.ends_with("</CsScore>\n\n</CsoundSynthesizer>")
        {
            return Err(clock_error("Ambiguous stock Score host declarations."));
        }
        text.insert_str(at, DECLARATION);
        Ok(StockScore {
            plan,
            end_beat: if bounded { end } else { start },
            tempo,
        })
    }
}
