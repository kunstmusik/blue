//! Decode the keyed timeline's public tags at the desktop boundary.
use super::{PlacementKey, TimelineGroup, TimelineLayer, TimelineObject};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SectionKind {
    Poly,
    Tracks,
    Patterns,
    Nested,
    Unsupported,
}

impl SectionKind {
    pub(super) fn root(group: &TimelineGroup) -> Self {
        match group.kind {
            "poly" => Self::Poly,
            "tracks" => Self::Tracks,
            "patterns" => Self::Patterns,
            _ => Self::Unsupported,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Poly => "Sound layers",
            Self::Tracks => "Tracks",
            Self::Patterns => "Pattern sources",
            Self::Nested => "PolyObject",
            Self::Unsupported => "Unsupported layer group",
        }
    }
}

pub(super) struct Section<'a> {
    pub(super) name: &'a str,
    pub(super) kind: SectionKind,
    pub(super) placement_enabled: bool,
    pub(super) layers: &'a [TimelineLayer],
}

impl<'a> Section<'a> {
    pub(super) fn root(group: &'a TimelineGroup) -> Self {
        let kind = SectionKind::root(group);
        Self {
            name: &group.name,
            kind,
            placement_enabled: matches!(kind, SectionKind::Poly | SectionKind::Tracks),
            // Keep the group index and banner without exposing unknown rows to edits.
            layers: if kind == SectionKind::Unsupported {
                &[]
            } else {
                &group.layers
            },
        }
    }

    pub(super) fn child(&self, key: &PlacementKey) -> Option<(&'a TimelineObject, Self)> {
        let object = self
            .layers
            .iter()
            .flat_map(|l| &l.objects)
            .find(|o| &o.key == key && SourceKind::from_class(o.kind) == SourceKind::Poly)?;
        Some((
            object,
            Self {
                name: &object.name,
                kind: SectionKind::Nested,
                // A PolyObject inside a Pattern source stays a template at every depth.
                placement_enabled: self.placement_enabled,
                layers: &object.layers,
            },
        ))
    }
}

// Only these exact projected classes can open a nested view or Pattern source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceKind {
    Poly,
    Pattern,
    PianoRoll,
    Other,
}

impl SourceKind {
    pub(super) fn from_class(class: &str) -> Self {
        match class {
            "blue.soundObject.PolyObject" => Self::Poly,
            "blue.soundObject.PatternObject" => Self::Pattern,
            "blue.soundObject.PianoRoll" => Self::PianoRoll,
            _ => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TARGETS;
    use blue_data::project::ProjectDocument;

    #[test]
    fn nested_placement_follows_the_root_and_unknown_groups_are_inert() {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(TARGETS, "sections", "test").ok);
        let mut group = doc.keyed_score_timeline().remove(0);
        assert_eq!(Section::root(&group).kind, SectionKind::Poly);
        let objects = &group.layers[0].objects;
        assert!(Section::root(&group).child(&objects[0].key).is_none());
        let key = objects[1].key.clone();
        for (tag, kind, enabled) in [
            ("poly", SectionKind::Poly, true),
            ("tracks", SectionKind::Tracks, true),
            ("patterns", SectionKind::Patterns, false),
        ] {
            group.kind = tag;
            let section = Section::root(&group);
            assert_eq!(section.kind, kind);
            assert_eq!(section.placement_enabled, enabled);
            let (_, child) = section.child(&key).unwrap();
            assert_eq!(child.kind, SectionKind::Nested);
            assert_eq!(child.placement_enabled, enabled);
        }
        group.kind = "nested";
        let section = Section::root(&group);
        assert_eq!(section.kind, SectionKind::Unsupported);
        assert!(!section.placement_enabled);
        assert!(section.child(&key).is_none());
    }

    #[test]
    fn retained_and_suffix_only_classes_do_not_open_as_sources() {
        assert_eq!(
            SourceKind::from_class("blue.soundObject.PatternObject"),
            SourceKind::Pattern
        );
        assert_eq!(
            SourceKind::from_class("blue.soundObject.PianoRoll"),
            SourceKind::PianoRoll
        );
        for class in [
            "another.PianoRoll",
            "blue.soundObject.FrozenSoundObject",
            "blue.soundObject.ZakLineObject",
            "CSDSoundObject",
            "another.PolyObject",
            "blue.soundObject.OtherPatternObject",
        ] {
            assert_eq!(SourceKind::from_class(class), SourceKind::Other);
        }
    }
}
