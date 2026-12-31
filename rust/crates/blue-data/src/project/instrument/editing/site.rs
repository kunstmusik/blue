//! Where an instrument lives: in the Orchestra or on a Track. Editors take
//! either target, so both are edited by the same operations.
use crate::project::{
    BlueData, EditError,
    editing::{
        identity::{IdentityIndex, Kind, NodeId},
        target_key,
    },
    instrument::GenericInstrument,
    opcode::OpcodeOwner,
};

#[derive(Clone, Copy)]
pub(in crate::project) enum Site {
    Assignment(usize),
    /// Track group and row.
    Track(usize, usize),
}

/// Resolve an `instrument:` assignment target or a `layer:` Track target.
pub(in crate::project) fn locate_instrument<'a>(
    project: &'a BlueData,
    document: &str,
    index: &IdentityIndex,
    target: &str,
) -> Result<(NodeId, Site, &'a GenericInstrument), EditError> {
    let key = target
        .strip_prefix("instrument:")
        .or_else(|| target.strip_prefix("layer:"))
        .and_then(|target| target_key(document, target))
        .ok_or(EditError::InvalidInstrumentTarget)?;
    let site = Site::of(index, key)?;
    // A key belongs to one kind of owner.
    if target.starts_with("layer:") == site.assignment().is_some() {
        return Err(EditError::InvalidInstrumentTarget);
    }
    let instrument = match site {
        Site::Assignment(slot) => project.assignment.iter().as_slice().get(slot),
        Site::Track(..) => None,
    }
    .map(|assignment| &assignment.instrument)
    .or_else(|| match site {
        Site::Track(group, row) => project.score.track_instrument(group, row),
        Site::Assignment(_) => None,
    })
    .ok_or(EditError::MissingInstrumentTarget)?;
    Ok((key, site, instrument))
}

impl Site {
    pub(super) fn of(index: &IdentityIndex, key: NodeId) -> Result<Self, EditError> {
        if let Some(slot) = index.assignment_slot(key) {
            return Ok(Self::Assignment(slot));
        }
        match index.score_path(key, Kind::Layer).as_deref() {
            Some(&[group, row]) => Ok(Self::Track(group, row)),
            _ => Err(EditError::MissingAssignmentTarget),
        }
    }

    pub(in crate::project) fn assignment(self) -> Option<usize> {
        match self {
            Self::Assignment(slot) => Some(slot),
            Self::Track(..) => None,
        }
    }

    pub(in crate::project) fn instrument_mut(
        self,
        project: &mut BlueData,
    ) -> Option<&mut GenericInstrument> {
        match self {
            Self::Assignment(slot) => project
                .assignment
                .iter_mut()
                .nth(slot)
                .map(|assignment| &mut assignment.instrument),
            Self::Track(group, row) => project.score.track_instrument_mut(group, row),
        }
    }

    /// The elements that hold the instrument, for the nesting limit.
    pub(super) fn xml_path(self) -> &'static [&'static str] {
        match self {
            Self::Assignment(_) => &[
                "blueData",
                "arrangement",
                "instrumentAssignment",
                "instrument",
            ],
            Self::Track(..) => &[
                "blueData",
                "score",
                "trackLayerGroup",
                "tracks",
                "track",
                "instrument",
            ],
        }
    }

    /// Call only for a site that `locate_instrument` found an instrument at.
    pub(super) fn opcode_owner(self, project: &BlueData) -> OpcodeOwner<'_> {
        match self {
            Self::Assignment(slot) => OpcodeOwner::Instrument { project, slot },
            Self::Track(group, row) => {
                let instrument = project
                    .score
                    .track_instrument(group, row)
                    .expect("located Track instrument");
                let slot = project
                    .score
                    .track_instruments()
                    .position(|(_, other)| std::ptr::eq(other, instrument))
                    .expect("a Track with an instrument has an ID");
                OpcodeOwner::Track {
                    project,
                    instrument,
                    slot,
                }
            }
        }
    }
}
