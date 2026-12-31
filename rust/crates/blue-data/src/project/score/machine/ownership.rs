//! Which authored Machine can sound where. Interactive playback identifies its
//! private channels by these, never by name or channel order.
use super::super::{
    Content, Group, MAX_REFERENCE_DEPTH, Object, Score,
    nodes::{ScoreNode, ScoreNodeKind},
};
use super::Machine;
use crate::project::editing::identity::{IdentityIndex, NodeId};
use std::ops::ControlFlow;

/// The Machine that owns a control. Instances share their library source,
/// while every placed object is its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::project) enum MachineSource {
    Placement(NodeId),
    /// A shared definition and the layer and object slots down to the Machine.
    Shared(String, Vec<usize>),
}

pub(in crate::project) struct MachineSite<'a> {
    pub source: MachineSource,
    /// The placed object through which the source sounds.
    pub placement: NodeId,
    machine: &'a Machine,
    addresses: (usize, usize),
}

impl MachineSite<'_> {
    /// Whether a voice compiled from this same score belongs to this site.
    pub fn compiled(&self, machine: usize, placement: usize) -> bool {
        self.addresses == (machine, placement)
    }

    pub fn template(&self) -> &crate::project::instrument::GenericInstrument {
        &self.machine.template
    }

    pub fn output(&self) -> &str {
        &self.machine.output
    }

    /// The Score text its controls are substituted into, if it has any.
    pub fn score_text(&self) -> Option<String> {
        let machine = self.machine;
        (machine.output != "AUDIO").then(|| {
            machine.template.expand_score(if machine.scripted {
                &machine.code
            } else {
                &machine.notes
            })
        })
    }
}

impl Score {
    /// Placements outside Pattern sources, and the definitions they reach.
    pub(in crate::project) fn machine_sites<'a>(
        &'a self,
        identities: &'a IdentityIndex,
    ) -> Vec<MachineSite<'a>> {
        let mut sites = Vec::new();
        // Pattern sources have stable placement keys too, but their
        // per-step voices are compiled-only, never live editor targets.
        for group in self.keyed_groups(identities) {
            if matches!(group.node.0, ScoreNodeKind::Group(Group::Patterns(_))) {
                continue;
            }
            let _: ControlFlow<()> = group.visit(&mut |node| {
                let ScoreNode(ScoreNodeKind::Placement(object)) = node.node else {
                    return ControlFlow::Continue(());
                };
                match &object.content {
                    Content::Machine(machine) => sites.push(MachineSite {
                        source: MachineSource::Placement(node.key),
                        placement: node.key,
                        machine,
                        addresses: (address(object), address(object)),
                    }),
                    Content::Instance(id) => {
                        self.shared_sites(id, (object, node.key), 0, &mut sites);
                    }
                    _ => {}
                }
                ControlFlow::Continue(())
            });
        }
        sites
    }

    fn shared_sites<'a>(
        &'a self,
        id: &str,
        instance: (&'a Object, NodeId),
        depth: usize,
        sites: &mut Vec<MachineSite<'a>>,
    ) {
        if let Some((_, object)) = self.library.iter().find(|(key, _)| key == id)
            && depth < MAX_REFERENCE_DEPTH
        {
            self.definition_sites((id, object), &mut vec![], instance, depth, sites);
        }
    }

    fn definition_sites<'a>(
        &'a self,
        (id, object): (&str, &'a Object),
        path: &mut Vec<usize>,
        instance: (&'a Object, NodeId),
        depth: usize,
        sites: &mut Vec<MachineSite<'a>>,
    ) {
        match &object.content {
            Content::Machine(machine) => sites.push(MachineSite {
                source: MachineSource::Shared(id.to_owned(), path.clone()),
                placement: instance.1,
                machine,
                addresses: (address(object), address(instance.0)),
            }),
            Content::Poly(poly) => {
                for (layer, row) in poly.layers.iter().enumerate() {
                    for (slot, child) in row.objects.iter().enumerate() {
                        path.extend([layer, slot]);
                        self.definition_sites((id, child), path, instance, depth, sites);
                        path.truncate(path.len() - 2);
                    }
                }
            }
            Content::Instance(other) => self.shared_sites(other, instance, depth + 1, sites),
            _ => {}
        }
    }
}

fn address(object: &Object) -> usize {
    std::ptr::from_ref(object).addr()
}
