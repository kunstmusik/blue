//! A placed object can share the inspector without owning a score text buffer.
//! Cache the selected pattern once per revision, never per paint or player tick.
use super::ProjectEditor;
use blue_data::project::{
    ObjectPropertiesKind, PatternGridEdit, PatternGridPatch, PatternGridProjection, PlacementKey,
};
use std::rc::Rc;

pub(super) struct Inspection {
    key: PlacementKey,
    pattern: Option<Rc<PatternBinding>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PatternBinding {
    pub(crate) document: String,
    pub(crate) revision: u32,
    pub(crate) grid: PatternGridProjection,
}

impl PatternBinding {
    pub(crate) fn patch(&self, op: PatternGridEdit) -> PatternGridPatch {
        PatternGridPatch {
            document: self.document.clone(),
            revision: self.revision,
            target: self.grid.id.clone(),
            op,
        }
    }

    pub(crate) fn matches(&self, patch: &PatternGridPatch) -> bool {
        self.document == patch.document
            && self.revision == patch.revision
            && self.grid.id == patch.target
    }
}

impl ProjectEditor {
    pub(super) fn inspect(&self, key: &PlacementKey) -> Option<Inspection> {
        let doc = self.history()?.document();
        let id = key.to_opaque_id();
        let pattern = match doc.object_properties(&id).ok()?.kind {
            ObjectPropertiesKind::GenericScore => return None,
            ObjectPropertiesKind::PolyObject => None,
            ObjectPropertiesKind::PatternObject => {
                let base = &self.draft.as_ref()?.base;
                Some(Rc::new(PatternBinding {
                    document: base.document.clone(),
                    revision: doc.revision(),
                    grid: doc.pattern_grid(&id).ok()?,
                }))
            }
        };
        Some(Inspection {
            key: key.clone(),
            pattern,
        })
    }

    pub(super) fn refresh_pattern(&mut self) {
        if let Some(inspection) = &self.inspection
            && inspection.pattern.is_some()
        {
            self.inspection = self.inspect(&inspection.key);
        }
    }

    pub(crate) fn inspected_pattern(&self) -> Option<Rc<PatternBinding>> {
        self.inspection.as_ref()?.pattern.clone()
    }

    pub(crate) fn inspected_object(&self) -> Option<&PlacementKey> {
        Some(&self.inspection.as_ref()?.key)
    }
}
