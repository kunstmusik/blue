//! Timing XML follows the MIT TypeScript contract in `packages/blue-data/src/time/`
//! at `d88265794`. The score reader preserves the authored order of both maps.

mod editing;
mod historical;
mod object_time;
pub(super) use editing::TimingAction;
pub use editing::{ScoreTimingEdit, ScoreTimingPatch, ScoreTimingView};
pub(super) use historical::{
    extract_state, migrate_tempo, nearest_snap, prepare_states, ruler_interval,
};
pub use object_time::ObjectTimeBase;
pub(super) use object_time::{
    authored_time_for_beat, format_object_time, meter_edit_duration, parse_object_time,
};

/// Root layer group kind used when initializing a new project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultLayerGroup {
    #[default]
    Track,
    SoundObject,
}

/// Score, ruler, snap, and SMPTE defaults applied to a newly created project.
#[derive(Clone, Debug, PartialEq)]
pub struct NewProjectDefaults {
    pub layer_group: DefaultLayerGroup,
    /// 0..=8 (displayed as 1..=9 in Settings).
    pub layer_height_index: u8,
    pub primary_time_base: String,
    pub secondary_ruler_enabled: bool,
    pub secondary_time_base: String,
    pub snap_enabled: bool,
    pub snap_value: String,
    pub smpte_frame_rate: f64,
    pub smpte_drop_frame: bool,
}

impl Default for NewProjectDefaults {
    fn default() -> Self {
        Self {
            layer_group: DefaultLayerGroup::Track,
            layer_height_index: 0,
            primary_time_base: "BEATS".into(),
            secondary_ruler_enabled: false,
            secondary_time_base: "TIME".into(),
            snap_enabled: false,
            snap_value: "BEAT".into(),
            smpte_frame_rate: DEFAULT_RATE,
            smpte_drop_frame: false,
        }
    }
}

fn is_supported_smpte_rate(rate: f64) -> bool {
    matches!(
        rate,
        23.976 | 24.0 | 25.0 | 29.97 | 30.0 | 50.0 | 59.94 | 60.0
    )
}

fn is_drop_frame_rate(rate: f64) -> bool {
    matches!(rate, 29.97 | 59.94)
}

use crate::time::{
    Curve, MeterMap, TempoPoint, TimeContext, TimeInput, TimePosition, TimeSettings, TimeValue,
};

use super::xml::{Element, Result, Writer, double, number};

pub(super) const MAX_SAFE_INTEGER: i64 = (1_i64 << 53) - 1;
const DEFAULT_RATE: f64 = 24.0;
const DEFAULT_TEMPO: TempoPoint = TempoPoint {
    beat: 0.0,
    bpm: 60.0,
    curve: Curve::Constant,
};

#[derive(Retained, Clone, Debug, PartialEq)]
pub(super) struct ScoreTiming {
    tempo: TempoSettings,
    meter: Vec<MeterChange>,
    pub(super) state: TimeState,
}

impl ScoreTiming {
    pub(super) fn context(
        &self,
        sample_rate: u32,
    ) -> std::result::Result<crate::time::TimeContext, &'static str> {
        TimeContext::new(TimeSettings {
            sample_rate,
            enabled: self.tempo.enabled,
            points: self.tempo.points.clone(),
            meters: self.meters()?,
        })
    }

    fn meters(&self) -> std::result::Result<Vec<crate::time::MeterChange>, &'static str> {
        MeterChange::converted(&self.meter)
    }

    /// Electron's score panel uses the first authored point for its time
    /// and sample grid, even when playback ignores the map.
    pub(super) fn initial_tempo(&self) -> f64 {
        self.tempo.points.first().unwrap_or(&DEFAULT_TEMPO).bpm
    }

    /// Disabled maps contribute neither a tempo statement nor a render clock.
    pub(super) fn tempo_enabled(&self) -> bool {
        self.tempo.enabled
    }

    pub(super) fn active_tempos(&self) -> &[TempoPoint] {
        if self.tempo.enabled {
            &self.tempo.points
        } else {
            &[]
        }
    }

    pub(super) fn read(score: &Element) -> Result<Self> {
        let context = score.one("timeContext");
        let state_node = score.one("timeState");
        let mut state = TimeState::read(state_node)?;
        let mut tempo = TempoSettings::default();
        let mut meter = vec![MeterChange::default()];
        if let Some(context) = context {
            (tempo, meter) = read_context_maps(context)?;
            if let Some(rate_node) = context.one("smpteFrameRate") {
                let rate = read_frame_rate(rate_node)?;
                if state_node
                    .and_then(|node| node.one("smpteFrameRate"))
                    .is_some()
                    && rate != state.frame_rate
                {
                    return Err(rate_node.issue(
                        "conflict",
                        None,
                        None,
                        "Persisted TimeContext and TimeState frame rates disagree.",
                        "Choose one consistent SMPTE frame rate.",
                    ));
                }
                state.frame_rate = rate;
            }
        }
        Ok(Self {
            tempo,
            meter,
            state,
        })
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.open("timeContext", &[]);
        self.tempo.write(writer);
        writer.open("meterMap", &[]);
        for change in &self.meter {
            change.write(writer);
        }
        writer.close("meterMap");
        writer.leaf("smpteFrameRate", number(self.state.frame_rate));
        writer.close("timeContext");
        self.state.write(writer);
    }
}

/// Compare migrated maps before the Score reconciles its TimeState. A standalone
/// context defaults to 30 fps, while an omitted Score display rate defaults to 24.
pub(super) fn equivalent_contexts(a: &Element, b: &Element) -> Result<bool> {
    let (a_tempo, a_meter) = read_context_maps(a)?;
    let (b_tempo, b_meter) = read_context_maps(b)?;
    let rate = |node: &Element| -> Result<f64> {
        Ok(node
            .one("smpteFrameRate")
            .map(read_frame_rate)
            .transpose()?
            .unwrap_or(30.0))
    };
    Ok(rate(a)? == rate(b)? && a_tempo == b_tempo && a_meter == b_meter)
}

fn read_context_maps(context: &Element) -> Result<(TempoSettings, Vec<MeterChange>)> {
    context.shape(
        &[],
        &["tempoMap", "meterMap", "tempo", "smpteFrameRate"],
        &[],
    )?;
    let meter = read_meters(context)?;
    let tempo_map = context.one("tempoMap");
    let mut tempo = tempo_map
        .map(|map| TempoSettings::read(map, &meter))
        .transpose()?
        .unwrap_or_default();
    if let Some(scalar) = context.one("tempo") {
        let bpm = scalar.number()?;
        if bpm <= 0.0 {
            return Err(scalar.issue(
                "value",
                None,
                Some(scalar.text()?),
                "Tempo must be positive.",
                "Supply a positive BPM value.",
            ));
        }
        if tempo_map.is_some() {
            return Err(scalar.issue(
                "conflict",
                None,
                None,
                "Scalar tempo competes with an explicit tempo map.",
                "Keep one tempo representation.",
            ));
        }
        tempo.enabled = true;
        tempo.points[0].bpm = bpm;
    }
    Ok((tempo, meter))
}

#[derive(Retained, Clone, Debug, PartialEq)]
struct TempoSettings {
    enabled: bool,
    visible: bool,
    points: Vec<TempoPoint>,
    // Sorted by point index. Beat-only maps need no extra allocation.
    musical: Vec<(usize, TimeValue)>,
}

impl Default for TempoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            visible: false,
            points: vec![DEFAULT_TEMPO],
            musical: Vec::new(),
        }
    }
}

impl TempoSettings {
    fn read(map: &Element, meters: &[MeterChange]) -> Result<Self> {
        map.shape(
            &[],
            &["enabled", "visible", "tempoPoint", "beatTempoPair"],
            &["tempoPoint", "beatTempoPair"],
        )?;
        let pairs = map.one("beatTempoPair");
        if let Some(pair) = pairs
            && map.one("tempoPoint").is_some()
        {
            return Err(pair.issue(
                "conflict",
                None,
                None,
                "Historical and current tempo points coexist.",
                "Keep one point representation.",
            ));
        }
        let mut points = Vec::new();
        let mut musical = Vec::new();
        let meter_map = std::cell::OnceCell::new();
        let mut previous = -1.0;
        for node in map.many("tempoPoint").chain(map.many("beatTempoPair")) {
            let point = if pairs.is_some() {
                historical::read_pair(node)?
            } else {
                let (value, bpm, curve) = read_tempo_point(node)?;
                let beat = if let TimeValue::Beats(beat) = value {
                    beat
                } else {
                    let beat = meter_map
                        .get_or_init(|| MeterChange::meter_map(meters))
                        .as_ref()
                        .map_err(|&error| error)
                        .and_then(|map| map.musical_beats(TimeInput::Position(TimePosition(value))))
                        .map_err(|message| {
                            node.issue(
                                "value",
                                Some("timePosition"),
                                None,
                                message,
                                "Use a musical position inside the declared meter.",
                            )
                        })?;
                    musical.push((points.len(), value));
                    beat
                };
                TempoPoint { beat, bpm, curve }
            };
            if point.beat <= previous {
                return Err(node.issue(
                    "conflict",
                    None,
                    None,
                    "Tempo points must have distinct ascending positions.",
                    "Correct the tempo sequence without relying on automatic sorting.",
                ));
            }
            previous = point.beat;
            points.push(point);
        }
        if points.is_empty() {
            points.push(DEFAULT_TEMPO);
        }
        Ok(Self {
            enabled: map.bool_or("enabled", pairs.is_some())?,
            visible: map.bool_or("visible", false)?,
            points,
            musical,
        })
    }

    fn write(&self, writer: &mut Writer) {
        writer.open("tempoMap", &[]);
        writer.leaf("enabled", self.enabled);
        writer.leaf("visible", self.visible);
        let mut musical = self.musical.iter().peekable();
        for (index, point) in self.points.iter().enumerate() {
            let tempo = number(point.bpm);
            let curve = match point.curve {
                Curve::Constant => "CONSTANT",
                Curve::Linear => "LINEAR",
            };
            writer.open("tempoPoint", &[("tempo", &tempo), ("curve", curve)]);
            let value = musical
                .next_if(|(i, _)| *i == index)
                .map_or(TimeValue::Beats(point.beat), |(_, value)| *value);
            super::coordinate::write(writer, "timePosition", value, false);
            writer.close("tempoPoint");
        }
        writer.close("tempoMap");
    }
}

fn read_tempo_point(node: &Element) -> Result<(TimeValue, f64, Curve)> {
    node.shape(&["tempo", "curve", "beat"], &["timePosition"], &[])?;
    let position = node.one("timePosition");
    let bpm = match node.attr("tempo") {
        Some(_) => node.attr_number("tempo")?,
        None if position.is_some() => {
            return Err(node.issue(
                "cardinality",
                Some("@tempo"),
                None,
                "Typed tempo point requires tempo.",
                "Supply a tempo attribute.",
            ));
        }
        None => 60.0,
    };
    if bpm <= 0.0 {
        return Err(node.issue(
            "value",
            Some("@tempo"),
            node.attr("tempo"),
            "Tempo must be positive.",
            "Supply a positive BPM value.",
        ));
    }
    let curve = match node.attr("curve").unwrap_or("LINEAR") {
        "CONSTANT" => Curve::Constant,
        "LINEAR" => Curve::Linear,
        value => {
            return Err(node.issue(
                "value",
                Some("@curve"),
                Some(value),
                "Unknown tempo curve.",
                "Use CONSTANT or LINEAR.",
            ));
        }
    };
    let legacy = node
        .attr("beat")
        .map(|_| node.attr_number("beat"))
        .transpose()?;
    let value = match (position, legacy) {
        (Some(position), legacy) => {
            if position.attr("type").is_none() {
                return Err(time_type_issue(position, ""));
            }
            let value = super::coordinate::read(position, false)?;
            if legacy.is_some_and(|beat| value != TimeValue::Beats(beat)) {
                return Err(node.issue(
                    "conflict",
                    Some("@beat"),
                    node.attr("beat"),
                    "Legacy beat conflicts with typed position.",
                    "Keep one consistent position.",
                ));
            }
            match value {
                TimeValue::Time(..) | TimeValue::Frame(_) | TimeValue::Seconds(_) => {
                    return Err(position.unsupported("tempo positions in elapsed time"));
                }
                _ => value,
            }
        }
        (None, Some(beat)) => TimeValue::Beats(beat),
        (None, None) => {
            return Err(node.issue(
                "cardinality",
                Some("timePosition"),
                None,
                "Tempo point requires a position.",
                "Supply timePosition or the historical beat attribute.",
            ));
        }
    };
    if matches!(value, TimeValue::Beats(beat) if beat < 0.) {
        return Err(node.issue(
            "value",
            None,
            None,
            "Tempo point position must be nonnegative.",
            "Move the tempo point to a nonnegative position.",
        ));
    }
    Ok((value, bpm, curve))
}

#[derive(Retained, Clone, Debug, PartialEq, Eq)]
struct MeterChange {
    measure: i64,
    numerator: i64,
    denominator: i64,
}

impl Default for MeterChange {
    fn default() -> Self {
        Self {
            measure: 1,
            numerator: 4,
            denominator: 4,
        }
    }
}

fn read_meters(context: &Element) -> Result<Vec<MeterChange>> {
    Ok(context
        .one("meterMap")
        .map(MeterChange::read_map)
        .transpose()?
        .unwrap_or_else(|| vec![MeterChange::default()]))
}

impl MeterChange {
    fn converted(
        entries: &[Self],
    ) -> std::result::Result<Vec<crate::time::MeterChange>, &'static str> {
        use crate::time::MeterChange;
        let checked =
            |value: i64| u32::try_from(value).map_err(|_| "Meter outside the supported range.");
        entries
            .iter()
            .map(|m| {
                Ok(MeterChange {
                    bar: checked(m.measure)?,
                    numerator: checked(m.numerator)?,
                    denominator: checked(m.denominator)?,
                })
            })
            .collect()
    }

    fn meter_map(entries: &[Self]) -> std::result::Result<MeterMap, &'static str> {
        MeterMap::new(Self::converted(entries)?)
    }

    fn read_map(map: &Element) -> Result<Vec<Self>> {
        map.shape(&[], &["measureMeterPair"], &["measureMeterPair"])?;
        let mut entries: Vec<Self> = Vec::new();
        for node in map.many("measureMeterPair") {
            let change = Self::read(node)?;
            let in_order = entries.last().map_or(change.measure == 1, |previous| {
                change.measure > previous.measure
            });
            if !in_order {
                return Err(node.issue(
                    "conflict",
                    None,
                    None,
                    "Meter entries must begin at measure 1 and ascend without duplicates.",
                    "Correct the meter sequence.",
                ));
            }
            entries.push(change);
        }
        if entries.is_empty() {
            entries.push(Self::default());
        }
        Ok(entries)
    }

    fn read(node: &Element) -> Result<Self> {
        node.shape(&[], &["measureNumber", "measure", "meter"], &[])?;
        let mut change = Self::default();
        let current = node
            .one("measureNumber")
            .map(|field| field.integer(1, MAX_SAFE_INTEGER))
            .transpose()?;
        if let Some(alias) = node.one("measure") {
            let legacy = alias.integer(1, MAX_SAFE_INTEGER)?;
            if current.is_some_and(|measure| measure != legacy) {
                return Err(alias.issue(
                    "conflict",
                    None,
                    None,
                    "Conflicting measure aliases.",
                    "Keep one measure number.",
                ));
            }
            change.measure = legacy;
        } else if let Some(measure) = current {
            change.measure = measure;
        }
        if let Some(meter) = node.one("meter") {
            meter.shape(&[], &["numBeats", "beatLength"], &[])?;
            change.numerator = meter
                .one("numBeats")
                .map(|field| field.integer(1, MAX_SAFE_INTEGER))
                .transpose()?
                .unwrap_or(4);
            change.denominator = meter
                .one("beatLength")
                .map(|field| field.integer(1, MAX_SAFE_INTEGER))
                .transpose()?
                .unwrap_or(4);
        }
        Ok(change)
    }

    fn write(&self, writer: &mut Writer) {
        writer.open("measureMeterPair", &[]);
        writer.leaf("measureNumber", self.measure);
        writer.open("meter", &[]);
        writer.leaf("numBeats", self.numerator);
        writer.leaf("beatLength", self.denominator);
        writer.close("meter");
        writer.close("measureMeterPair");
    }
}

pub(super) const SNAP_VALUES: &[&str] = &[
    "BAR",
    "HALF",
    "BEAT",
    "EIGHTH",
    "SIXTEENTH",
    "THIRTY_SECOND",
    "SIXTY_FOURTH",
    "QUARTER_TRIPLET",
    "EIGHTH_TRIPLET",
    "SIXTEENTH_TRIPLET",
    "ONE_SECOND",
    "HUNDRED_MS",
    "TEN_MS",
    "ONE_MS",
    "FRAME",
    "SAMPLE",
    "AUTO",
];

pub(super) const DISPLAYS: &[&str] = &[
    "BEATS", "BBT", "BBST", "BBF", "TIME", "SMPTE", "SECONDS", "FRAME",
];

#[derive(Retained, Clone, Debug, PartialEq)]
pub(super) struct TimeState {
    historical_ruler: Option<i32>,
    zoom: i64,
    pub(super) snap_enabled: bool,
    pub(super) snap_value: &'static str,
    time_display: &'static str,
    secondary_display: &'static str,
    secondary_enabled: bool,
    tempo_visible: bool,
    meter_visible: bool,
    pub(super) markers_visible: bool,
    frame_rate: f64,
    drop_frame: bool,
}

impl Default for TimeState {
    fn default() -> Self {
        Self {
            historical_ruler: None,
            zoom: 0,
            snap_enabled: false,
            snap_value: "BEAT",
            time_display: "BEATS",
            secondary_display: "TIME",
            secondary_enabled: false,
            tempo_visible: true,
            meter_visible: true,
            markers_visible: true,
            frame_rate: DEFAULT_RATE,
            drop_frame: false,
        }
    }
}

impl TimeState {
    pub(super) fn displays(&self) -> [&'static str; 2] {
        [self.time_display, self.secondary_display]
    }

    pub(super) fn secondary_ruler_enabled(&self) -> bool {
        self.secondary_enabled
    }

    pub(super) fn smpte_frame_rate(&self) -> f64 {
        self.frame_rate
    }

    pub(super) fn smpte_drop_frame(&self) -> bool {
        self.drop_frame
    }

    fn set_smpte_format(
        &mut self,
        rate: f64,
        drop_frame: bool,
    ) -> std::result::Result<(), super::EditError> {
        if !is_supported_smpte_rate(rate) || (drop_frame && !is_drop_frame_rate(rate)) {
            return Err(super::EditError::InvalidSmpteFormat);
        }
        self.frame_rate = rate;
        self.drop_frame = drop_frame;
        Ok(())
    }

    pub(super) fn smpte_rate(&self) -> String {
        let suffix = if self.drop_frame { "df" } else { "" };
        format!("{}{suffix}", self.frame_rate)
    }

    pub(super) fn apply_new_project_defaults(
        &mut self,
        defaults: &NewProjectDefaults,
    ) -> std::result::Result<(), super::EditError> {
        use super::EditError;
        let primary = DISPLAYS
            .iter()
            .copied()
            .find(|value| *value == defaults.primary_time_base)
            .ok_or(EditError::InvalidTimeDisplay)?;
        let secondary = DISPLAYS
            .iter()
            .copied()
            .find(|value| *value == defaults.secondary_time_base)
            .ok_or(EditError::InvalidTimeDisplay)?;
        let snap = SNAP_VALUES
            .iter()
            .copied()
            .find(|value| *value == defaults.snap_value)
            .ok_or(EditError::UnknownSnapValue)?;
        self.set_smpte_format(defaults.smpte_frame_rate, defaults.smpte_drop_frame)?;
        self.time_display = primary;
        self.secondary_enabled = defaults.secondary_ruler_enabled;
        self.secondary_display = secondary;
        self.snap_enabled = defaults.snap_enabled;
        self.snap_value = snap;
        Ok(())
    }

    pub(super) fn read(node: Option<&Element>) -> Result<Self> {
        let Some(node) = node else {
            return Ok(Self::default());
        };
        node.shape(
            &["version"],
            &[
                "zoomIterations",
                "pixelSecond",
                "timeUnit",
                "snapEnabled",
                "snapValue",
                "timeDisplay",
                "secondaryTimeDisplay",
                "secondaryRulerEnabled",
                "tempoRowVisible",
                "meterRowVisible",
                "markersRowVisible",
                "smpteFrameRate",
                "smpteDropFrame",
            ],
            &[],
        )?;
        let version = node
            .attr("version")
            .map(|_| node.attr_int("version", 1, 4))
            .transpose()?
            .unwrap_or(1);
        let secondary_enabled = node.bool_or("secondaryRulerEnabled", false)?;
        if version == 1 && secondary_enabled {
            return Err(node.required("secondaryRulerEnabled")?.issue(
                "conflict",
                None,
                None,
                "Legacy version 1 cannot enable the secondary ruler.",
                "Convert the timing state in a compatible editor.",
            ));
        }
        let frame_rate = node
            .one("smpteFrameRate")
            .map(read_frame_rate)
            .transpose()?
            .unwrap_or(DEFAULT_RATE);
        let drop_frame = node.bool_or("smpteDropFrame", false)?;
        if drop_frame && !is_drop_frame_rate(frame_rate) {
            return Err(node.required("smpteDropFrame")?.issue(
                "conflict",
                None,
                None,
                "Drop-frame mode is incompatible with the SMPTE rate.",
                "Choose a supported rate/drop-frame pair.",
            ));
        }
        let snap_value = if let Some(snap) = node.one("snapValue") {
            let raw = snap.text()?.trim();
            let token = if raw == "QUARTER" { "SIXTEENTH" } else { raw };
            match SNAP_VALUES.iter().copied().find(|value| *value == token) {
                Some(name) => name,
                None => historical::numeric_snap(snap)?,
            }
        } else {
            "BEAT"
        };
        Ok(Self {
            historical_ruler: node
                .one("timeUnit")
                .map(historical::ruler_interval)
                .transpose()?,
            zoom: historical::zoom(node)?,
            snap_enabled: node.bool_or("snapEnabled", false)?,
            snap_value,
            time_display: read_display(node, "timeDisplay", "BEATS")?,
            secondary_display: read_display(node, "secondaryTimeDisplay", "TIME")?,
            secondary_enabled,
            tempo_visible: node.bool_or("tempoRowVisible", true)?,
            meter_visible: node.bool_or("meterRowVisible", true)?,
            markers_visible: node.bool_or("markersRowVisible", true)?,
            frame_rate,
            drop_frame,
        })
    }

    pub(super) fn write(&self, writer: &mut Writer) {
        writer.open("timeState", &[("version", "2")]);
        writer.leaf("zoomIterations", self.zoom);
        writer.leaf("snapEnabled", self.snap_enabled);
        writer.leaf("snapValue", self.snap_value);
        writer.leaf("timeDisplay", self.time_display);
        writer.leaf("secondaryTimeDisplay", self.secondary_display);
        writer.leaf("secondaryRulerEnabled", self.secondary_enabled);
        writer.leaf("tempoRowVisible", self.tempo_visible);
        writer.leaf("meterRowVisible", self.meter_visible);
        writer.leaf("markersRowVisible", self.markers_visible);
        writer.leaf("smpteFrameRate", double(self.frame_rate));
        if self.drop_frame {
            writer.leaf("smpteDropFrame", true);
        }
        if let Some(interval) = self.historical_ruler {
            writer.leaf("timeUnit", interval);
        }
        writer.close("timeState");
    }
}

fn read_display(node: &Element, name: &str, default: &'static str) -> Result<&'static str> {
    let Some(field) = node.one(name) else {
        return Ok(default);
    };
    let raw = field.text()?.trim();
    let token = match raw {
        "0" => "TIME",
        "1" | "CSOUND_BEATS" => "BEATS",
        value => value,
    };
    DISPLAYS
        .iter()
        .copied()
        .find(|value| *value == token)
        .ok_or_else(|| {
            field.issue(
                "value",
                Some(name),
                Some(raw),
                "Unsupported time display.",
                "Use a supported TimeBase name.",
            )
        })
}

fn read_frame_rate(node: &Element) -> Result<f64> {
    let raw = node.text()?.trim();
    let rate = match raw {
        "29.97df" => 29.97,
        "30df" => 30.0,
        _ => node.number()?,
    };
    if !is_supported_smpte_rate(rate) {
        return Err(node.issue(
            "value",
            None,
            Some(raw),
            "Unsupported SMPTE rate.",
            "Choose a supported SMPTE frame rate.",
        ));
    }
    Ok(rate)
}

fn time_type_issue(node: &Element, token: &str) -> Box<super::xml::Issue> {
    node.issue(
        "type",
        Some("@type"),
        Some(token),
        "Unknown or missing typed time discriminator.",
        "Choose a supported time type and supply its required fields.",
    )
}

pub(super) fn read_beats(node: &Element, duration: bool) -> Result<f64> {
    let token = node.attr("type").unwrap_or_default();
    match token {
        "BEATS" | "CSOUND_BEATS" => {}
        "BeatTime" if !duration => {}
        "DurationBeats" if duration => {}
        "BBT" | "BBST" | "BBF" | "TIME" | "SECONDS" | "FRAME" => {
            return Err(node.unsupported("time values in units other than Csound beats"));
        }
        _ => return Err(time_type_issue(node, token)),
    }
    node.shape(&["type"], &["csoundBeats"], &[])?;
    let field = node.one("csoundBeats").ok_or_else(|| {
        node.issue(
            "cardinality",
            Some("csoundBeats"),
            None,
            "Missing required typed time field csoundBeats.",
            "Supply all fields required by the selected time type.",
        )
    })?;
    let beats = field.number()?;
    if duration && beats < 0.0 {
        return Err(field.issue(
            "value",
            Some("#text"),
            Some(field.text()?),
            "The duration must be nonnegative.",
            "Supply a nonnegative duration.",
        ));
    }
    Ok(beats)
}

pub(super) fn write_beats(writer: &mut Writer, name: &str, beats: f64) {
    writer.open(name, &[("type", "BEATS")]);
    writer.leaf("csoundBeats", number(beats));
    writer.close(name);
}

impl TimeState {
    // Blue TimeBar rounds to a beat grid at the local tempo.
    pub(super) fn pixels_per_beat(&self) -> f64 {
        100. * 2f64.powf(self.zoom as f64 / 32.)
    }

    pub(super) fn snap_uses_frames(&self) -> bool {
        self.snap_enabled && self.snap_value == "FRAME"
    }

    pub(super) fn snap_uses_meter(&self) -> bool {
        matches!(self.snap_value, "BAR" | "AUTO")
    }

    pub(super) fn snap_step(
        &self,
        sample_rate: f64,
        seconds_per_beat: f64,
        pixels_per_beat: f64,
    ) -> Option<f64> {
        if !self.snap_enabled {
            return None;
        }
        snap_step(
            self.snap_value,
            sample_rate,
            seconds_per_beat,
            pixels_per_beat,
        )
    }
}

pub(super) fn snap_step(
    snap_value: &str,
    sample_rate: f64,
    seconds_per_beat: f64,
    pixels_per_beat: f64,
) -> Option<f64> {
    Some(match snap_value {
        "BAR" => 4.,
        "HALF" => 2.,
        "BEAT" => 1.,
        "EIGHTH" => 0.5,
        "SIXTEENTH" => 0.25,
        "THIRTY_SECOND" => 0.125,
        "SIXTY_FOURTH" => 0.0625,
        "QUARTER_TRIPLET" => 1. / 3.,
        "EIGHTH_TRIPLET" => 1. / 6.,
        "SIXTEENTH_TRIPLET" => 1. / 12.,
        "ONE_SECOND" => 1. / seconds_per_beat,
        "HUNDRED_MS" => 0.1 / seconds_per_beat,
        "TEN_MS" => 0.01 / seconds_per_beat,
        "ONE_MS" => 0.001 / seconds_per_beat,
        "SAMPLE" => 1. / sample_rate / seconds_per_beat,
        "AUTO" => {
            let target = 60. / pixels_per_beat;
            [4., 2., 1., 0.5, 0.25, 0.125]
                .into_iter()
                .find(|step| *step <= target)
                .unwrap_or(0.0625)
        }
        _ => return None,
    })
}

pub(super) fn time_base(time: crate::time::TimeValue) -> &'static str {
    ObjectTimeBase::from(time).as_str()
}

// Electron chooses the primary display for add and the existing time base
// for move. SMPTE is a display of clock time, not a serialized marker base.
pub(super) fn time_for_beat(
    beat: f64,
    base: &str,
    context: &crate::time::TimeContext,
) -> std::result::Result<crate::time::TimeValue, super::EditError> {
    use super::EditError;
    use crate::time::{TimeInput, TimePosition, TimeValue};
    if !beat.is_finite() || beat < 0. {
        return Err(EditError::InvalidProjectPosition);
    }
    let resolved = context
        .resolve(
            TimeInput::Position(TimePosition(TimeValue::Beats(beat))),
            None,
        )
        .map_err(|_| EditError::InvalidProjectPosition)?;
    // A finite nonnegative beat has already been validated, so only bar
    // overflow can make the musical position unavailable here.
    let musical_position = || {
        context
            .musical_position(beat)
            .map_err(|_| EditError::MusicalBarOverflow)
    };
    let time = match base {
        "BBT" => {
            let (bar, beat, tick) = musical_position()?.bbt;
            TimeValue::Bbt(bar, beat, tick)
        }
        "BBST" => {
            let (bar, beat, sixteenth, tick) = musical_position()?.bbst;
            TimeValue::Bbst(bar, beat, sixteenth, tick)
        }
        "BBF" => {
            let (bar, beat, fraction) = musical_position()?.bbf;
            TimeValue::Bbf(bar, beat, fraction)
        }
        "TIME" | "SMPTE" => {
            let total_ms = (resolved.seconds * 1000.).round();
            if total_ms < 0. || total_ms / 3_600_000. >= f64::from(u32::MAX) + 1. {
                return Err(EditError::InvalidProjectPosition);
            }
            let total_ms = total_ms as u64;
            TimeValue::Time(
                (total_ms / 3_600_000) as u32,
                (total_ms / 60_000 % 60) as u32,
                (total_ms / 1000 % 60) as u32,
                (total_ms % 1000) as u32,
            )
        }
        "SECONDS" => TimeValue::Seconds(resolved.seconds),
        "FRAME" => TimeValue::Frame(
            resolved
                .frames
                .try_into()
                .map_err(|_| EditError::InvalidProjectPosition)?,
        ),
        _ => TimeValue::Beats(beat),
    };
    if context
        .resolve(TimeInput::Position(TimePosition(time)), None)
        .is_err()
    {
        return Err(EditError::InvalidProjectPosition);
    }
    Ok(time)
}
