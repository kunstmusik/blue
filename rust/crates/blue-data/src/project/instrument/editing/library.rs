//! Detached instrument copies share the arrangement insertion boundary.
use super::{Assignment, InstrumentClipboard};
use crate::project::{
    BlueData, EditError, ProjectDocument,
    blue_x7::BLUE_X7,
    bsb::editing::{project_binding_ids, subchannels, validate_design_depth},
    instrument::{BSB, Builder, GENERIC, GenericInstrument, JS, PYTHON, RHINO},
    mixer::{Parameter, instrument_writer_targets},
    score::layers::TrackInstrumentKind,
    xml::{Element, Writer},
};
use std::{collections::HashSet, sync::Arc};

const PREFIX: &str = "library-instrument";

impl InstrumentClipboard {
    /// Validate independently stored XML and normalize accepted historical
    /// representations before giving it to the normal arrangement paste.
    pub fn from_library_xml(xml: &str) -> Result<Self, EditError> {
        let instrument = read(xml, true)?;
        Self::capture(&instrument)
    }

    pub fn xml(&self) -> &str {
        &self.instrument_xml
    }

    /// Classify a validated detached instrument for the Score transfer menu.
    pub fn is_blue_synth_builder(&self) -> bool {
        self.read().is_ok_and(|instrument| instrument.kind == BSB)
    }

    pub(super) fn capture(instrument: &GenericInstrument) -> Result<Self, EditError> {
        if !matches!(instrument.kind, GENERIC | BSB | BLUE_X7 | PYTHON | JS) {
            return Err(EditError::UnsupportedInstrumentClipboard);
        }
        let mut writer = Writer::for_effect_transfer();
        instrument.write(&mut writer);
        let instrument_xml = writer.finish();
        read(&instrument_xml, false)?;
        Ok(Self { instrument_xml })
    }

    pub(super) fn read(&self) -> Result<GenericInstrument, EditError> {
        read(&self.instrument_xml, false)
    }

    pub(in crate::project) fn read_machine_template(
        &self,
        project: &BlueData,
        seed: &str,
    ) -> Result<GenericInstrument, EditError> {
        let mut instrument = self.read()?;
        let builder = Arc::make_mut(
            instrument
                .builder
                .as_mut()
                .ok_or(EditError::MissingBsbInstrument)?,
        );
        validate_builder_channels(project, builder)?;
        builder.interface.root.rekey_machine_copy(
            seed,
            &mut used_widget_ids(project),
            builder.presets.as_mut(),
        )?;
        rekey_parameter_ids(project, &mut builder.parameters, seed);
        for parameter in &mut builder.parameters {
            let (min, max) = parameter.control().bounds;
            let automation = &mut parameter.automation;
            let (_, resolution) = automation.stored_curve();
            let seed = resolution.normalize_line_value(automation.fixed, min, max);
            if !resolution.is_stable_line_value(seed, min, max) {
                return Err(EditError::InvalidMachineAutomation);
            }
            automation.enabled = false;
            automation.points = vec![(0., seed), (1., seed)];
        }
        builder
            .interface
            .root
            .validate_transfer_bindings(&builder.parameters)?;
        Ok(instrument)
    }
}

impl ProjectDocument {
    /// Detached export preserves the code, controls, presets, and local
    /// UDOs. It does not export an assignment or project automation lanes.
    pub fn copy_library_instrument(&self, target: &str) -> Result<InstrumentClipboard, EditError> {
        let project = self.project().ok_or(EditError::NoProject)?;
        let (_, _, instrument) =
            super::locate_instrument(project, &self.document, &self.identities, target)?;
        InstrumentClipboard::capture(instrument)
    }
}

/// A detached, rekeyed copy of library instrument XML for one Track, checked
/// the same way as an instrument pasted into the arrangement.
pub(in crate::project) fn track_instrument_copy(
    project: &BlueData,
    xml: &str,
    track: &str,
) -> Result<GenericInstrument, EditError> {
    let mut assignment =
        Assignment::detached_track(track, InstrumentClipboard::from_library_xml(xml)?.read()?);
    prepare_assignment(project, &mut assignment)?;
    Ok(assignment.instrument)
}

/// A new instrument for one Track, with the Orchestra's defaults.
pub(in crate::project) fn new_track_instrument(
    project: &BlueData,
    kind: TrackInstrumentKind,
    track: &str,
) -> Result<GenericInstrument, EditError> {
    let instrument = match kind {
        TrackInstrumentKind::Generic => GenericInstrument::blank_generic(),
        TrackInstrumentKind::Python => GenericInstrument::python(),
        TrackInstrumentKind::JavaScript => GenericInstrument::javascript(),
        TrackInstrumentKind::BlueX7 => GenericInstrument::blue_x7(),
        TrackInstrumentKind::BlueSynthBuilder => GenericInstrument::blue_synth_builder(),
    };
    let mut assignment = Assignment::detached_track(track, instrument);
    prepare_assignment(project, &mut assignment)?;
    Ok(assignment.instrument)
}

pub(super) fn read_import(xml: &str) -> Result<GenericInstrument, EditError> {
    read(xml, true).map_err(|error| match error {
        EditError::InvalidInstrumentClipboard => EditError::InvalidInstrumentImport,
        EditError::UnsupportedInstrumentClipboard => EditError::UnsupportedInstrumentImport,
        error => error,
    })
}

fn read(xml: &str, normalize: bool) -> Result<GenericInstrument, EditError> {
    let invalid = EditError::InvalidInstrumentClipboard;
    let node = Element::parse(xml).map_err(|_| invalid)?;
    if node.name != "instrument" {
        return Err(invalid);
    }
    match node.attr("type") {
        Some(GENERIC | BSB | BLUE_X7 | PYTHON | JS) => {}
        Some(RHINO) if normalize => {}
        Some(_) if normalize => return Err(EditError::UnsupportedInstrumentClipboard),
        _ => return Err(invalid),
    }
    let mut warnings = Vec::new();
    let instrument = GenericInstrument::read(&node, &mut warnings, PREFIX).map_err(|_| invalid)?;
    if !normalize && !warnings.is_empty() {
        return Err(invalid);
    }
    Ok(instrument)
}

pub(super) fn prepare_assignment(
    project: &BlueData,
    assignment: &mut Assignment,
) -> Result<(), EditError> {
    instrument_writer_targets(assignment, &project.mixer)?;
    let seed = format!("{PREFIX}-{}", assignment.id);
    if let Some(voice) = &mut assignment.instrument.blue_x7 {
        voice.rekey(&seed, project_binding_ids(project));
    }
    if let Some(builder) = &mut assignment.instrument.builder {
        let builder = Arc::make_mut(builder);
        validate_builder_channels(project, builder)?;
        builder
            .interface
            .root
            .rekey_instrument_copy(&seed, &mut used_widget_ids(project))?;
        rekey_parameter_ids(project, &mut builder.parameters, &seed);
        builder
            .interface
            .root
            .validate_transfer_bindings(&builder.parameters)?;
        validate_design_depth(
            &builder.interface,
            builder.presets.as_ref(),
            &[
                "blueData",
                "arrangement",
                "instrumentAssignment",
                "instrument",
            ],
        )?;

        // Qualify the normal project encoding as well as detached XML.
        let mut writer = Writer::default();
        assignment.instrument.write(&mut writer);
        read(&writer.finish(), false)?;
    }
    Ok(())
}

fn validate_builder_channels(project: &BlueData, builder: &Builder) -> Result<(), EditError> {
    let available = subchannels(project);
    if builder
        .interface
        .root
        .subchannel_targets()
        .into_iter()
        .any(|name| !available.iter().any(|channel| channel == name))
    {
        return Err(EditError::InvalidBsbChannel);
    }
    Ok(())
}

fn used_widget_ids(project: &BlueData) -> HashSet<String> {
    let mut ids = HashSet::new();
    let arrangement = project.assignment.iter().map(|owner| &owner.instrument);
    let tracks = project
        .score
        .track_instruments()
        .map(|(_, instrument)| instrument);
    for instrument in arrangement
        .chain(tracks)
        .chain(project.machine_instruments())
    {
        if let Some(builder) = &instrument.builder {
            builder.interface.root.reserve_widget_ids(&mut ids);
        }
    }
    ids
}

fn rekey_parameter_ids(project: &BlueData, parameters: &mut [Parameter], seed: &str) {
    let mut used = project_binding_ids(project);
    used.extend(parameters.iter().map(|parameter| parameter.id.clone()));
    let mut fresh = (0..).map(|index| format!("{seed}-parameter-{index}"));
    for parameter in parameters {
        parameter.id = fresh
            .find(|id| used.insert(id.clone()))
            .expect("finite set of identities");
    }
}
