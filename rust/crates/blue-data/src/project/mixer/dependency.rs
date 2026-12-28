//! Prove authored order only. Qualification, receipts and cancellation belong to the pass.
use super::{
    Effect, EffectEdit, Entry, MixerAction, MixerEdit, MixerEntryLocation, MixerEntryTransfer,
    MixerTap,
};
use crate::project::{HistoryState, ProjectDocument, Publication, editing::identity::NodeId};

#[derive(Retained, Clone, Copy, Debug)]
pub(in crate::project) enum PlacementIntent {
    Paste(MixerEntryLocation),
    MoveBefore {
        mover: NodeId,
        origin: MixerEntryLocation,
        successor: NodeId,
    },
    PreToPost {
        mover: NodeId,
        origin: MixerEntryLocation,
        successor: NodeId,
    },
    ChangeCode(NodeId),
    GroupBefore {
        successor: NodeId,
        count: usize,
    },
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
                channel,
                tap,
                after,
                ..
            } => {
                let (_, channel) = doc.resolve_mixer_channel(channel).ok()?;
                let index = match after {
                    Some(id) => {
                        let (_, location) = doc.resolve_mixer_entry(id).ok()?;
                        if location.channel != channel || location.tap != *tap {
                            return None;
                        }
                        location.index.checked_add(1)?
                    }
                    None => doc.identities.mixer_entry_keys(channel, *tap).len(),
                };
                Some(Self::Paste(MixerEntryLocation {
                    channel,
                    tap: *tap,
                    index,
                }))
            }
            MixerEdit::PasteEffectBefore {
                channel,
                tap,
                before,
                ..
            } => {
                let (_, channel) = doc.resolve_mixer_channel(channel).ok()?;
                let (_, at) = doc.resolve_mixer_entry(before).ok()?;
                (at.channel == channel && at.tap == *tap).then_some(Self::Paste(at))
            }
            MixerEdit::MoveEntry { target, tap, index }
            | MixerEdit::MoveEntryTo {
                target, tap, index, ..
            } => {
                let (mover, from) = doc.resolve_mixer_entry(target).ok()?;
                let to = if let MixerEdit::MoveEntryTo { channel, .. } = edit {
                    doc.resolve_mixer_channel(channel).ok()?.1
                } else {
                    from.channel
                };
                let processor = effect(doc, from)?;
                let successor = *doc.identities.mixer_entry_keys(to, *tap).get(*index)?;
                if from.channel == to {
                    return (from.tap == MixerTap::Pre
                        && *tap == MixerTap::Post
                        && processor.enabled)
                        .then_some(Self::PreToPost {
                            mover,
                            origin: from,
                            successor,
                        });
                }
                Some(Self::MoveBefore {
                    mover,
                    origin: from,
                    successor,
                })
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
                Some(Self::GroupBefore {
                    successor: successor(doc, anchor)?,
                    count: entries.len(),
                })
            }
            MixerEdit::EditEffect { target, edits } => {
                let [EffectEdit::Definition { code, .. }] = edits.as_slice() else {
                    return None;
                };
                let (key, at) = doc.resolve_mixer_entry(target).ok()?;
                (effect(doc, at)?.code != *code).then_some(Self::ChangeCode(key))
            }
            MixerEdit::RemoveEntry { target } => {
                Some(Self::Remove(doc.resolve_mixer_entry(target).ok()?.0))
            }
            _ => None,
        }
    }
}

fn effect(doc: &ProjectDocument, at: MixerEntryLocation) -> Option<&Effect> {
    match doc.project()?.mixer.channel(at.channel).chains[at.tap.slot()].get(at.index)? {
        Entry::Effect(effect) => Some(effect),
        Entry::Send(_) => None,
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

impl ProjectDocument {
    /// Prove an adjacent single-effect paste, without granting playback
    /// authority. History replay and detached route images are not new pastes.
    pub fn pasted_mixer_effect(&self, previous: &Publication, revision: u32, owner: &str) -> bool {
        let Some(PlacementIntent::Paste(at)) = observed(self, previous, revision) else {
            return false;
        };
        !self.routing_projection
            && effect(self, at).is_some()
            && self
                .identities
                .mixer_entry_keys(at.channel, at.tap)
                .get(at.index)
                .is_some_and(|&key| self.mixer_entry_id(key) == owner)
    }
}

#[derive(Debug)]
enum Waiting {
    Move,
    Group(Movement),
    Resolution {
        movement: Movement,
        count: usize,
    },
    Independent(Movement),
    Append,
    SecondMove(PreMove),
    RemoveFirst {
        first: PreMove,
        second: PreMove,
        moved: HistoryState,
    },
    Superseded(Supersession),
}

#[derive(Debug)]
struct PreMove {
    mover: NodeId,
    origin: MixerEntryLocation,
}

impl PreMove {
    fn restore(&self, image: &mut ProjectDocument) -> Option<()> {
        image
            .swap_mixer(&mut MixerAction::Move {
                key: self.mover,
                location: self.origin,
            })
            .ok()??;
        Some(())
    }
}

#[derive(Debug)]
struct Supersession {
    first: PreMove,
    second: PreMove,
    moved: HistoryState,
    removed: HistoryState,
    restored: bool,
    slot: u32,
}

impl Supersession {
    fn partial(&self, doc: &ProjectDocument, anchor: NodeId) -> Option<Box<ProjectDocument>> {
        let mut image = projection(doc, self.slot);
        // The second origin was captured after the first mover left Pre.
        // Reverse in that order even when the first originally preceded it.
        self.second.restore(&mut image)?;
        if self.restored {
            self.first.restore(&mut image)?;
        }
        image
            .swap_mixer(&mut MixerAction::Detach { key: anchor })
            .ok()??;
        Some(image)
    }
}

/// After a confirmed removal, only a correction precedes the current document.
/// The superseded move must never be submitted.
#[derive(Debug)]
pub enum SupersededMixerRelease {
    Current,
    Corrected(Box<ProjectDocument>),
}

#[derive(Debug)]
struct Movement {
    mover: NodeId,
    origin: MixerEntryLocation,
    paste_revision: u32,
    image: Box<ProjectDocument>,
}

fn projection(doc: &ProjectDocument, revision: u32) -> Box<ProjectDocument> {
    let mut image = Box::new(doc.clone());
    image.history_state = Default::default();
    image.set_revision(revision);
    image.identities.detach_allocator();
    image.next_redo = None;
    image.routing_projection = true;
    image
}

/// A pass may retain one waiting move image. Drop it on refusal, pass change or
/// any unrecognized publication. This proof cannot establish audible ownership.
#[derive(Debug)]
pub struct PendingMixerDependency {
    document: String,
    revision: u32,
    state: Publication,
    anchor: NodeId,
    waiting: Option<Waiting>,
}

impl PendingMixerDependency {
    /// Call only for a locally unavailable middle paste or Post append after a confirmed image.
    pub fn start(doc: &ProjectDocument, before: &Publication, revision: u32) -> Option<Self> {
        let PlacementIntent::Paste(at) = observed(doc, before, revision)? else {
            return None;
        };
        let chain = doc.identities.mixer_entry_keys(at.channel, at.tap);
        let anchor = *chain.get(at.index)?;
        if at.index == 0 {
            return None;
        }
        let waiting = if at.index + 1 < chain.len() {
            Waiting::Move
        } else if at.tap == MixerTap::Post {
            Waiting::Append
        } else {
            return None;
        };
        Some(Self {
            document: doc.document.clone(),
            revision: doc.revision,
            state: doc.publication(),
            anchor,
            waiting: Some(waiting),
        })
    }

    fn next(&self, doc: &ProjectDocument) -> Option<PlacementIntent> {
        if self.document != doc.document {
            return None;
        }
        observed(doc, &self.state, self.revision)
    }

    /// Observe a move and group, or two same-strip moves. An invalid observation ends the sequence.
    pub fn advance(&mut self, doc: &ProjectDocument) -> bool {
        self.waiting = match (self.waiting.take(), self.next(doc)) {
            (
                Some(Waiting::Move),
                Some(PlacementIntent::MoveBefore {
                    mover,
                    origin,
                    successor,
                }),
            ) if successor == self.anchor => {
                // Keep the anchor until we know whether it was removed or corrected.
                Some(Waiting::Group(Movement {
                    mover,
                    origin,
                    paste_revision: self.revision,
                    image: projection(doc, doc.revision),
                }))
            }
            (
                Some(Waiting::Group(movement)),
                Some(PlacementIntent::GroupBefore {
                    successor: key,
                    count,
                }),
            ) if movement.mover == key => Some(Waiting::Resolution { movement, count }),
            (
                Some(Waiting::Append),
                Some(PlacementIntent::PreToPost {
                    mover,
                    origin,
                    successor,
                }),
            ) if successor == self.anchor => Some(Waiting::SecondMove(PreMove { mover, origin })),
            (
                Some(Waiting::SecondMove(first)),
                Some(PlacementIntent::PreToPost {
                    mover,
                    origin,
                    successor,
                }),
            ) if successor == self.anchor && mover != first.mover => Some(Waiting::RemoveFirst {
                first,
                second: PreMove { mover, origin },
                moved: doc.history_state(),
            }),
            _ => return false,
        };
        self.state = doc.publication();
        self.revision = doc.revision;
        true
    }

    /// One disjoint paste after the group or removal of the first mover
    /// after two same-strip moves is still eligible.
    pub fn awaiting_resolution(&self) -> bool {
        matches!(
            self.waiting,
            Some(Waiting::Resolution { .. } | Waiting::RemoveFirst { .. })
        )
    }

    /// Observe the eligible independent paste or superseding removal. The returned
    /// view uses the first observed delivery slot. The pass must establish that
    /// all waiting slots were unused and confirm this view before resolution.
    /// Any other publication or failure consumes the proof.
    pub fn advance_independent(&mut self, doc: &ProjectDocument) -> Option<Box<ProjectDocument>> {
        let (mut movement, count, at) = match (self.waiting.take()?, self.next(doc)?) {
            (
                Waiting::RemoveFirst {
                    first,
                    second,
                    moved,
                },
                PlacementIntent::Remove(key),
            ) if key == first.mover => {
                // Use the unused append slot. Neither move was heard.
                let interrupted = Supersession {
                    first,
                    second,
                    moved,
                    removed: doc.history_state(),
                    restored: false,
                    slot: self.revision.checked_sub(2)?,
                };
                let removal = interrupted.partial(doc, self.anchor)?;
                self.waiting = Some(Waiting::Superseded(interrupted));
                self.state = doc.publication();
                self.revision = doc.revision;
                return Some(removal);
            }
            (Waiting::Resolution { movement, count }, PlacementIntent::Paste(at)) => {
                (movement, count, at)
            }
            _ => return None,
        };
        let destination = doc.identities.mixer_entry_location(self.anchor)?;
        if [movement.origin, destination]
            .iter()
            .any(|site| site.channel == at.channel && site.tap == at.tap)
            || !effect(doc, at)?.enabled
        {
            return None;
        }
        // A successful single paste inserts exactly one new key. Match both
        // halves of its chain against the previous movement, even on append.
        let original = movement
            .image
            .identities
            .mixer_entry_keys(at.channel, at.tap);
        let current = doc.identities.mixer_entry_keys(at.channel, at.tap);
        let inserted = *current.get(at.index)?;
        if movement
            .image
            .identities
            .mixer_entry_location(inserted)
            .is_some()
            || current[..at.index] != *original.get(..at.index)?
            || current[at.index + 1..] != *original.get(at.index..)?
        {
            return None;
        }

        // The only splice on the blocked chain since the movement was the
        // observed group. Resolve its exact members between the two images.
        let from = movement
            .image
            .identities
            .mixer_entry_location(movement.mover)?;
        let before = movement
            .image
            .identities
            .mixer_entry_keys(from.channel, from.tap);
        let after = doc.identities.mixer_entry_keys(from.channel, from.tap);
        let end = from.index.checked_add(count)?;
        if after.get(..from.index)? != &before[..from.index]
            || after.get(end..)? != &before[from.index..]
        {
            return None;
        }
        let mut moved = projection(doc, self.revision);
        for &key in after[from.index..end].iter().rev() {
            if movement
                .image
                .identities
                .mixer_entry_location(key)
                .is_some()
            {
                return None;
            }
            moved.swap_mixer(&mut MixerAction::Detach { key }).ok()??;
        }

        // Shift the two detached stages into the next two observed slots.
        let mut independent = projection(&moved, movement.paste_revision);
        independent
            .swap_mixer(&mut MixerAction::Move {
                key: movement.mover,
                location: movement.origin,
            })
            .ok()??;
        independent
            .swap_mixer(&mut MixerAction::Detach { key: self.anchor })
            .ok()??;
        movement.paste_revision = movement.image.revision;
        movement.image = moved;
        self.waiting = Some(Waiting::Independent(movement));
        self.state = doc.publication();
        self.revision = doc.revision;
        Some(independent)
    }

    /// The caller must confirm the independent removal before releasing the move.
    pub fn superseded(&self) -> bool {
        matches!(self.waiting, Some(Waiting::Superseded(_)))
    }

    /// Undo restored the first processor to its heard position. Both moves
    /// remain pending and cannot be released by the single-survivor path.
    pub fn restored(&self) -> bool {
        matches!(&self.waiting, Some(Waiting::Superseded(sequence)) if sequence.restored)
    }

    /// Observe only adjacent history travel across the original removal.
    /// The pass must confirm the preceding partial image before each step.
    /// A new removal with identical contents is a different history edge.
    pub fn advance_superseded_replay(
        &mut self,
        doc: &ProjectDocument,
    ) -> Option<Box<ProjectDocument>> {
        let Waiting::Superseded(mut sequence) = self.waiting.take()? else {
            return None;
        };
        let (before, key) = doc.last_removal_replay.as_ref()?;
        let destination = if sequence.restored {
            &sequence.removed
        } else {
            &sequence.moved
        };
        if doc.load_failed
            || doc.document != self.document
            || doc.revision != self.revision.checked_add(1)?
            || before != &self.state
            || *key != sequence.first.mover
            || &doc.history_state != destination
        {
            return None;
        }
        sequence.restored = !sequence.restored;
        sequence.slot = sequence.slot.checked_add(1)?;
        let image = sequence.partial(doc, self.anchor)?;
        self.waiting = Some(Waiting::Superseded(sequence));
        self.state = doc.publication();
        self.revision = doc.revision;
        Some(image)
    }

    /// Only the surviving mover remains. For a correction restore it temporarily
    /// on a detached copy of the corrected document, without resurrecting the
    /// removed processor. The caller must qualify each view before delivery.
    pub fn release_superseded(self, doc: &ProjectDocument) -> Option<SupersededMixerRelease> {
        let next = self.next(doc)?;
        let Waiting::Superseded(sequence) = self.waiting? else {
            return None;
        };
        if sequence.restored {
            return None;
        }
        match next {
            PlacementIntent::Remove(key) if key == self.anchor => {
                Some(SupersededMixerRelease::Current)
            }
            PlacementIntent::ChangeCode(key) if key == self.anchor => {
                let mut image = projection(doc, sequence.slot.checked_add(1)?);
                sequence.second.restore(&mut image)?;
                Some(SupersededMixerRelease::Corrected(image))
            }
            _ => None,
        }
    }

    fn resolution(waiting: Waiting) -> Option<Movement> {
        match waiting {
            Waiting::Resolution { movement, .. } | Waiting::Independent(movement) => Some(movement),
            _ => None,
        }
    }

    /// The caller must qualify this move and the final document independently.
    pub fn release(self, doc: &ProjectDocument) -> Option<Box<ProjectDocument>> {
        if !matches!(self.next(doc)?, PlacementIntent::Remove(key) if key == self.anchor) {
            return None;
        }
        let mut movement = Self::resolution(self.waiting?)?;
        let target = movement.image.mixer_entry_id(self.anchor);
        let mut removal = MixerAction::Edit(MixerEdit::RemoveEntry { target });
        movement.image.swap_mixer(&mut removal).ok()??;
        Some(movement.image)
    }

    /// Only an explicit, committed code change to this waiting anchor qualifies.
    /// This does not decide whether the corrected definition can run.
    pub fn is_correction(&self, doc: &ProjectDocument) -> bool {
        !self.restored() && self.is_waiting_correction(doc)
    }

    /// Recognize an edit to the blocked anchor even when Undo has restored
    /// its predecessor. This only selects the pending notice, never release.
    pub fn is_waiting_correction(&self, doc: &ProjectDocument) -> bool {
        matches!(
            self.waiting,
            Some(Waiting::Resolution { .. } | Waiting::Independent(_) | Waiting::Superseded(_))
        ) && matches!(self.next(doc), Some(PlacementIntent::ChangeCode(key)) if key == self.anchor)
    }

    /// Corrected paste, then move. Only for a locally excluded anchor.
    /// Independently qualify both images and the final authored group.
    pub fn release_correction(
        self,
        doc: &ProjectDocument,
    ) -> Option<(Box<ProjectDocument>, Box<ProjectDocument>)> {
        if !self.is_correction(doc) {
            return None;
        }
        let Movement {
            mover,
            origin,
            paste_revision,
            mut image,
        } = Self::resolution(self.waiting?)?;
        let target = doc.mixer_entry_id(self.anchor);
        let corrected = effect(doc, doc.identities.mixer_entry_location(self.anchor)?)?;
        // Undo only the captured relocation on its own frozen image. A
        // current project index cannot identify the original destination.
        let mut paste = projection(&image, paste_revision);
        let mut restore = MixerAction::Move {
            key: mover,
            location: origin,
        };
        paste.swap_mixer(&mut restore).ok()??;
        // Validate the single changed definition in each placement. A
        // definition cannot create widget, opcode or parameter identities.
        let mut definition = MixerAction::Edit(MixerEdit::EditEffect {
            target,
            edits: vec![EffectEdit::Definition {
                name: corrected.name.clone(),
                inputs: corrected.inputs,
                outputs: corrected.outputs,
                modern: corrected.modern,
                code: corrected.code.clone(),
                comments: corrected.comments.clone(),
            }],
        });
        paste.swap_mixer(&mut definition.clone()).ok()??;
        image.swap_mixer(&mut definition).ok()??;
        Some((paste, image))
    }
}

#[cfg(test)]
mod tests;
