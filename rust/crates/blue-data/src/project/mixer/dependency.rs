//! Prove authored order only. Qualification, receipts and cancellation belong to the pass.
use super::{Entry, MixerAction, MixerEdit, MixerEntryTransfer};
use crate::project::{ProjectDocument, Publication, editing::identity::NodeId};

#[derive(Retained, Clone, Copy, Debug)]
pub(in crate::project) enum PlacementIntent {
    PasteAfter(NodeId),
    MoveBefore { mover: NodeId, successor: NodeId },
    GroupBefore(NodeId),
    Remove(NodeId),
}

impl PlacementIntent {
    // Resolve requested neighbors before mutation. The document keeps this only
    // when the normal action validates and publishes exactly one explicit edit.
    pub(in crate::project) fn capture(doc: &ProjectDocument, action: &MixerAction) -> Option<Self> {
        let MixerAction::Edit(edit) = action else {
            return None;
        };
        match edit {
            MixerEdit::PasteEffect {
                after: Some(id), ..
            } => Some(Self::PasteAfter(doc.resolve_mixer_entry(id).ok()?.0)),
            MixerEdit::MoveEntryTo {
                target,
                channel,
                tap,
                index,
            } => {
                let (mover, from) = doc.resolve_mixer_entry(target).ok()?;
                let (_, to) = doc.resolve_mixer_channel(channel).ok()?;
                if from.channel == to
                    || !matches!(
                        doc.project()?.mixer.channel(from.channel).chains[from.tap.slot()]
                            .get(from.index)?,
                        Entry::Effect(_)
                    )
                {
                    return None;
                }
                let successor = *doc.identities.mixer_entry_keys(to, *tap).get(*index)?;
                Some(Self::MoveBefore { mover, successor })
            }
            MixerEdit::PasteChainEntries {
                after: Some(id),
                entries,
                ..
            } if !entries.is_empty()
                && entries
                    .iter()
                    .all(|e| matches!(e, MixerEntryTransfer::Effect { .. })) =>
            {
                let (anchor, _) = doc.resolve_mixer_entry(id).ok()?;
                Some(Self::GroupBefore(successor(doc, anchor)?))
            }
            MixerEdit::RemoveEntry { target } => {
                Some(Self::Remove(doc.resolve_mixer_entry(target).ok()?.0))
            }
            _ => None,
        }
    }
}

fn successor(doc: &ProjectDocument, key: NodeId) -> Option<NodeId> {
    let at = doc.identities.mixer_entry_location(key)?;
    doc.identities
        .mixer_entry_keys(at.channel, at.tap)
        .get(at.index + 1)
        .copied()
}

fn observed(doc: &ProjectDocument, state: &Publication, revision: u32) -> Option<PlacementIntent> {
    let (before, intent) = doc.last_placement.as_ref()?;
    (!doc.load_failed && revision.checked_add(1)? == doc.revision && before == state)
        .then_some(*intent)
}

#[derive(Debug)]
enum Waiting {
    Move,
    Group(NodeId, Box<ProjectDocument>),
    Removal(Box<ProjectDocument>),
}

/// A pass may retain one waiting move image. Drop it on refusal, pass change or
/// any intervening publication. This proof cannot establish audible ownership.
#[derive(Debug)]
pub struct PendingMixerDependency {
    document: String,
    revision: u32,
    state: Publication,
    anchor: NodeId,
    waiting: Option<Waiting>,
}

impl PendingMixerDependency {
    /// Call only for a locally unavailable middle paste after a confirmed image.
    pub fn start(doc: &ProjectDocument, before: &Publication, revision: u32) -> Option<Self> {
        let PlacementIntent::PasteAfter(previous) = observed(doc, before, revision)? else {
            return None;
        };
        let anchor = successor(doc, previous)?;
        successor(doc, anchor)?;
        Some(Self {
            document: doc.document.clone(),
            revision: doc.revision,
            state: doc.publication(),
            anchor,
            waiting: Some(Waiting::Move),
        })
    }

    fn next(&self, doc: &ProjectDocument) -> Option<PlacementIntent> {
        if self.document != doc.document {
            return None;
        }
        observed(doc, &self.state, self.revision)
    }

    /// Consume the move, then the group. An invalid observation ends the sequence.
    pub fn advance(&mut self, doc: &ProjectDocument) -> bool {
        self.waiting = match (self.waiting.take(), self.next(doc)) {
            (Some(Waiting::Move), Some(PlacementIntent::MoveBefore { mover, successor }))
                if successor == self.anchor =>
            {
                let mut projection = Box::new(doc.clone());
                let target = doc.mixer_entry_id(self.anchor);
                let mut removal = MixerAction::Edit(MixerEdit::RemoveEntry { target });
                if !matches!(projection.swap_mixer(&mut removal), Ok(Some(_))) {
                    return false;
                }
                // No commit, revision change, inverse or allocation of new keys.
                projection.history_state = Default::default();
                projection.publication = Publication::default();
                projection.identities.detach_allocator();
                projection.next_redo = None;
                projection.last_placement = None;
                projection.routing_projection = true;
                Some(Waiting::Group(mover, projection))
            }
            (Some(Waiting::Group(mover, projection)), Some(PlacementIntent::GroupBefore(key)))
                if mover == key =>
            {
                Some(Waiting::Removal(projection))
            }
            _ => return false,
        };
        self.state = doc.publication();
        self.revision = doc.revision;
        true
    }

    /// The caller must qualify this move and the final document independently.
    pub fn release(self, doc: &ProjectDocument) -> Option<Box<ProjectDocument>> {
        match (self.next(doc)?, self.waiting?) {
            (PlacementIntent::Remove(key), Waiting::Removal(projection)) if key == self.anchor => {
                Some(projection)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
