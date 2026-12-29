//! Authored placement is independent of the host's processor allocation.
//! Disabled new inserts have a position even before they have a token.
use super::*;
use crate::project::csd::live_mixer::{
    LiveMixerDelay, LiveMixerGain, LiveMixerPrivateGainOwner, LiveMixerProcessor,
    LiveMixerStateful, MAX_LIVE_MIXER_PROCESSORS, delay, private_gain, stereo_lanes,
};
use crate::project::{EnginePlan, LiveMixerGainAutomation};

#[derive(Clone, Debug, PartialEq)]
struct Insert {
    processor: LiveMixerProcessor,
    automation: Option<Arc<LiveMixerGainAutomation>>,
    private: Option<private_gain::Owner>,
    // The proposal carries the committed value separately from the
    // processor's definition so a knob write does not allocate a new token.
    manual_values: Vec<f64>,
    // Committed with the knob, but never part of the processor incarnation.
    selector: Option<&'static str>,
    strip: NodeId,
    tap: MixerTap,
    before: usize,
}

/// Authored order breaks ties between inserts following the same Send.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in super::super) struct Image(Vec<Insert>);

type Site = (String, usize, usize);

impl Image {
    pub(super) fn downstream_only(&self, doc: &ProjectDocument, project: &BlueData) -> bool {
        // Master Post runs downstream of the pan switch. Preserve the
        // ordinary route-only profile's independently qualified chain.
        let master = doc.identities.mixer_channel_key(MixerChannelSlot::Master);
        self.0.is_empty()
            || (self.0.iter().all(|item| {
                item.strip == master
                    && item.tap == MixerTap::Post
                    && item.processor.binding.is_none()
                    && item.private.is_none()
                    && item.processor.stateful.is_none()
                    && item.automation.is_none()
            }) && doc.qualified_post_chain(project, None).is_ok())
    }

    pub(super) fn mono_track_layout(
        &self,
        tracks: &HashMap<NodeId, String>,
        mixer: &Mixer,
        doc: &ProjectDocument,
        project: &BlueData,
    ) -> bool {
        use crate::project::csd::live_mixer::LiveMixerInput;
        if self.downstream_only(doc, project) {
            return true;
        }
        match self.0.as_slice() {
            [one] => {
                mixer.subs.is_empty()
                    && !mixer.channels().any(|(_, ch)| {
                        ch.automation.iter().any(|lane| lane.enabled)
                            || ch
                                .chains
                                .iter()
                                .flatten()
                                .any(|entry| matches!(entry, Entry::Send(_)))
                    })
                    && tracks.contains_key(&one.strip)
                    && one.private.is_none()
                    && one.processor.binding.is_none()
                    && one.processor.stateful.is_none()
                    && one.processor.lanes.map(|lane| lane.input)
                        == [LiveMixerInput::Left, LiveMixerInput::Right]
            }
            _ => false,
        }
    }

    fn inserted_gain_automation(&self) -> Option<&LiveMixerGainAutomation> {
        let [only] = self.0.as_slice() else {
            return None;
        };
        only.automation.as_deref()
    }

    /// The entire ordered subsequence must survive, including bypassed
    /// entries that never held a token. Private UDOs use a separate owner.
    pub(super) fn removes_only(&self, strip: NodeId, reduced: &Self) -> bool {
        self.private_owner().is_none()
            && self.0.len() > reduced.0.len()
            && self
                .0
                .iter()
                .filter(|entry| entry.strip != strip)
                .eq(&reduced.0)
    }

    pub(super) fn excludes_retired(&self, strip: NodeId, next: &Self) -> bool {
        self.0
            .iter()
            .filter(|entry| entry.strip == strip)
            .all(|old| {
                !next
                    .0
                    .iter()
                    .any(|new| new.processor.key == old.processor.key)
            })
    }

    // lanes() proves that the private UDO is the sole effect. Sends may
    // share its chain, so the count preceding it is part of the site.
    fn private_owner(&self) -> Option<&private_gain::Owner> {
        match self.0.as_slice() {
            [only] => only.private.as_ref(),
            _ => None,
        }
    }

    // walk() admits a private filter only as the sole insert on an
    // ordinary empty-start pass. Check both authored sites before allocation.
    fn changes_filter_cutoff(&self, next: &Self) -> bool {
        let ([old], [new]) = (self.0.as_slice(), next.0.as_slice()) else {
            return false;
        };
        let (a, b) = (&old.processor, &new.processor);
        old.strip == new.strip
            && old.tap == MixerTap::Post
            && new.tap == MixerTap::Post
            && old.before == 0
            && new.before == 0
            && a.enabled
            && b.enabled
            && a.key == b.key
            && a.lanes == b.lanes
            && a.binding.is_none()
            && b.binding.is_none()
            && a.stateful
                .as_ref()
                .zip(b.stateful.as_ref())
                .is_some_and(|(a, b)| a.changes_filter_cutoff(b))
    }

    fn confirms_filter_change<'a>(
        &self,
        next: &Self,
        audible: impl Iterator<Item = &'a LiveMixerProcessor>,
        rack: &LiveMixerCandidate,
    ) -> bool {
        self.changes_filter_cutoff(next)
            && audible.eq(self.0.iter().map(|entry| &entry.processor))
            && rack
                .processors
                .iter()
                .eq(next.0.iter().map(|entry| &entry.processor))
    }

    fn requires_isolation(&self) -> bool {
        self.0.iter().any(|insert| {
            insert
                .processor
                .stateful
                .as_ref()
                .is_some_and(LiveMixerStateful::requires_isolation)
        })
    }

    // walk() rules out mixed banks and duplicate authored owners.
    pub(super) fn manual_bank(&self) -> bool {
        self.0
            .first()
            .is_some_and(|entry| !entry.manual_values.is_empty())
    }

    fn manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.0
            .iter()
            .filter(|entry| !entry.manual_values.is_empty())
            .map(|entry| {
                (
                    entry.processor.key.as_str(),
                    entry.processor.manual_bindings(),
                    entry.manual_values.as_slice(),
                )
            })
            .collect()
    }

    fn manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.0
            .iter()
            .flat_map(|entry| {
                entry
                    .processor
                    .manual_bindings()
                    .iter()
                    .zip(&entry.manual_values)
                    .map(|(binding, &value)| (entry.processor.key.as_str(), binding, value))
            })
            .collect()
    }

    fn selectors(&self) -> Vec<(&str, &str)> {
        self.0
            .iter()
            .filter_map(|entry| Some((entry.processor.key.as_str(), entry.selector?)))
            .collect()
    }

    fn manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        let [only] = self.0.as_slice() else {
            return None;
        };
        let [value] = only.manual_values.as_slice() else {
            return None;
        };
        Some((only.processor.binding.as_ref()?, *value))
    }

    // Authored keys are unique in both images. All common keys must
    // retain the entire binding, and a retire-and-replace needs a removal
    // receipt first, even when other owners survive unchanged.
    fn preserves_manual_owners(&self, old: &Self) -> bool {
        if self.0.is_empty() || old.0.is_empty() {
            return true;
        }
        let shared = self
            .0
            .iter()
            .filter(|new| {
                old.0
                    .iter()
                    .any(|prior| prior.processor.matches_owner(&new.processor))
            })
            .count();
        shared == self.0.len().min(old.0.len())
    }

    // Keep unrelated edits. A new disabled owner has no token, while
    // a previously installed one still owns its last confirmed scalar.
    fn holding_bypass(&self, old: &Self) -> Option<Self> {
        if !self.manual_bank()
            || old.inserted_gain_automation().is_some()
            || self.0.iter().all(|insert| insert.processor.enabled)
            || !self.preserves_manual_owners(old)
        {
            return None;
        }
        let mut effective = self.clone();
        effective.0.retain_mut(|new| {
            if new.processor.enabled {
                return true;
            }
            let Some(prior) = old.0.iter().find(|p| p.processor.key == new.processor.key) else {
                return false;
            };
            new.manual_values.clone_from(&prior.manual_values);
            true
        });
        (effective != *self).then_some(effective)
    }

    // Gate-only openings may disregard pending bypass values, but never
    // an unrelated scalar, reorder, removal or enabled-state change.
    pub(super) fn can_hold_bypass(&self, old: &Self) -> bool {
        self.holding_bypass(old).as_ref() == Some(old)
    }

    fn same_private_site(&self, next: &Self) -> bool {
        matches!((self.0.as_slice(), next.0.as_slice()), ([old], [new])
            if old.private.is_some() && old.private == new.private
                && old.strip == new.strip && old.tap == new.tap && old.before == new.before)
    }

    pub(in super::super) fn rack(&self) -> LiveMixerCandidate {
        LiveMixerCandidate::from(
            self.0
                .iter()
                .map(|insert| insert.processor.clone())
                .collect::<Vec<_>>(),
        )
    }

    pub(in super::super) fn authored_sites(&self, keys: &[NodeId]) -> Vec<Site> {
        self.0
            .iter()
            .map(|insert| {
                let ordinal = keys
                    .iter()
                    .position(|key| *key == insert.strip)
                    .expect("qualified Mixer insert strip");
                insert.site(ordinal)
            })
            .collect()
    }

    pub(super) fn resolve(
        &self,
        strips: &Bank,
        owners: &LiveMixerRoutingOwners,
        revision: u32,
    ) -> Result<Arc<[Site]>, CompileError> {
        let previous = owners
            .confirmed
            .cold
            .as_ref()
            .ok_or_else(|| error("Missing cold Mixer startup."))?;
        // An installed curve cannot become a manual knob (or vice versa)
        // through a same-key Master replacement. Require an empty receipt
        // before changing the owner, placement or automation definition.
        if !previous.0.is_empty()
            && !self.0.is_empty()
            && (previous.inserted_gain_automation().is_some()
                || self.inserted_gain_automation().is_some())
            && previous != self
        {
            return Err(error(
                "Remove the installed processor before changing gain automation.",
            ));
        }
        // Only a cutoff edit can replace an enabled filter without first
        // confirming removal. Preserve the physical Master site as well.
        let master = owners.confirmed.graph.strips.last().map(|s| s.slot);
        // A safety mute may have consumed this revision while keeping the
        // prior filter. A proposal from that same revision is not a new edit.
        let replace_filter = revision > owners.revision
            && previous.changes_filter_cutoff(self)
            && strips.get(&self.0[0].strip).map(|o| o.slot) == master;
        if !previous.0.is_empty()
            && !self.0.is_empty()
            && (previous.requires_isolation() || self.requires_isolation())
            && !replace_filter
            && !matches!((previous.0.as_slice(), self.0.as_slice()), ([old], [new])
                if old.processor.matches_owner(&new.processor))
        {
            return Err(error(
                "Remove the installed processor before changing the isolated program.",
            ));
        }
        // Never infer identity from identical lowered lanes. A different
        // owner needs a confirmed removal before it can be installed.
        if !previous.0.is_empty()
            && !self.0.is_empty()
            && previous.private_owner() != self.private_owner()
        {
            return Err(error(
                "The private gain owner changed. Replay to hear this effect.",
            ));
        }
        if (previous.manual_bank() || self.manual_bank()) && !self.preserves_manual_owners(previous)
        {
            return Err(error(
                "Remove the installed gain before changing its control owner.",
            ));
        }
        let replace_definition = replace_filter
            || previous.same_private_site(self)
            || previous.0.len() == self.0.len()
                && previous.0.iter().zip(&self.0).all(|(old, new)| {
                    old.processor.key == new.processor.key
                        && old.processor.stateful.is_none()
                        && new.processor.stateful.is_none()
                        && old.strip == new.strip
                        && old.tap == MixerTap::Post
                        && new.tap == MixerTap::Post
                        && strips.get(&new.strip).map(|o| o.slot) == master
                });
        let mut sites = Vec::with_capacity(self.0.len());
        for insert in &self.0 {
            if !replace_definition
                && previous.0.iter().any(|old| {
                    old.processor.key == insert.processor.key
                        && !old.processor.matches_owner(&insert.processor)
                })
            {
                return Err(error(
                    "Replay to change an installed Mixer processor definition.",
                ));
            }
            let owner = strips
                .get(&insert.strip)
                .ok_or_else(|| error("Missing Mixer insert strip."))?;
            sites.push(insert.site(usize::from(owner.slot)));
        }
        Ok(sites.into())
    }
}

impl Insert {
    fn site(&self, slot: usize) -> Site {
        (
            self.processor.key.clone(),
            slot * 2 + self.tap.slot(),
            self.before,
        )
    }
}

/// Only the exact entries returned by this walk may be omitted from the
/// Send graph. Keep the ordinary Master and warm profiles independent.
pub(super) fn project<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    startup: &LiveMixerRoutingStartup,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    let strips = &startup.strips;
    if let Some(source) = &strips.numeric_source {
        // Gate-only projections also come through here. A missing proof
        // may tighten confirmed gates but must never authorize reopening.
        qualify(&project.mixer, &[], &[])?;
        if super::super::super::source_version(&startup.csd_text) != startup.startup_source.original
            || startup.assignment_layout_changed(doc)
            || doc.automation_parameters().iter().any(|p| p.enabled)
        {
            return Err(error(
                "Replay to change the live Mixer numeric macro source or its owners.",
            ));
        }
        let (image, entries) = walk(
            doc,
            project,
            Some(source.clock),
            false,
            true,
            DirectTaps::Numeric(source),
        )?;
        if entries.is_empty() && !source.matches(project, None) {
            return Err(error("The live Mixer numeric macro source changed."));
        }
        return Ok((image, entries));
    }
    walk(
        doc,
        project,
        strips.delay_layout,
        strips.private_gain_ports_clear,
        strips.shared_sources.is_none() && strips.startup_rack.processors.is_empty(),
        if strips.shared_sources.is_some() {
            DirectTaps::Unavailable
        } else {
            DirectTaps::Score
        },
    )
}

// At startup a private UDO must remain on its dedicated path. Only the
// ordinary independent processors can share the indexed bank.
pub(in super::super) fn startup<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    layout: Option<(u32, u32)>,
    shared: bool,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    walk(
        doc,
        project,
        layout,
        false,
        false,
        if shared {
            DirectTaps::SharedStartup
        } else {
            DirectTaps::ScoreStartup
        },
    )
}

#[derive(Clone, Copy)]
enum DirectTaps<'a> {
    Numeric(&'a delay::NumericSource),
    Unavailable,
    SharedStartup,
    ScoreStartup,
    Score,
}

fn walk<'a>(
    doc: &ProjectDocument,
    project: &'a BlueData,
    layout: Option<(u32, u32)>,
    private_ports_clear: bool,
    empty_score_start: bool,
    direct_taps: DirectTaps<'_>,
) -> Result<(Image, Vec<&'a Entry>), CompileError> {
    let refusal = || {
        error(
            "Cold Mixer inserts require independent stereo lanes, manual numeric gains, an isolated UDO or a private delay.",
        )
    };
    let mut image = Image::default();
    let mut parameters = None;
    let mut entries = Vec::new();
    for (slot, channel) in project.mixer.channels() {
        for tap in [MixerTap::Pre, MixerTap::Post] {
            let chain = &channel.chains[tap.slot()];
            let keys = doc.identities.mixer_entry_keys(slot, tap);
            if keys.len() != chain.len() {
                return Err(refusal());
            }
            for (index, (&key, entry)) in keys.iter().zip(chain).enumerate() {
                let Entry::Effect(fx) = entry else {
                    continue;
                };
                if image.0.len() == MAX_LIVE_MIXER_PROCESSORS {
                    return Err(error(format!(
                        "Cold routing supports up to {MAX_LIVE_MIXER_PROCESSORS} inserts across the Mixer."
                    )));
                }
                let entry_id = key;
                let key = doc.mixer_entry_id(key);
                if image.0.iter().any(|insert| insert.processor.key == key) {
                    return Err(refusal());
                }
                let sole_master_pre = empty_score_start
                    && slot == MixerChannelSlot::Master
                    && tap == MixerTap::Pre
                    && chain.len() == 1;
                let mut stateful = match direct_taps {
                    // A private definition must pass the separate Master Post
                    // filter checks below. Never fall through to other inserts.
                    DirectTaps::Numeric(_) if fx.opcodes.len() != 0 => None,
                    DirectTaps::Numeric(source) => {
                        if !sole_master_pre {
                            return Err(refusal());
                        }
                        Some(
                            LiveMixerStateful::stock_pi(project, fx, Some(source))
                                .ok_or_else(refusal)?,
                        )
                    }
                    mode => LiveMixerDelay::qualify(project, fx)
                        .or_else(|| match mode {
                            DirectTaps::SharedStartup => {
                                LiveMixerDelay::qualify_shared(project, fx)
                            }
                            DirectTaps::ScoreStartup => {
                                LiveMixerDelay::independent(project, fx, true)
                            }
                            DirectTaps::Score => LiveMixerDelay::independent(project, fx, true)
                                .or_else(|| LiveMixerStateful::stereo_filter(project, fx)),
                            _ => None,
                        })
                        .or_else(|| {
                            if !sole_master_pre {
                                return None;
                            }
                            LiveMixerStateful::stock_pi(project, fx, None).or_else(|| {
                                if !matches!(mode, DirectTaps::Score) {
                                    return None;
                                }
                                // Gate-only projections also use this walk. A new lane can
                                // close a gate but must not authorize a reader to resume.
                                let sample = LiveMixerStateful::sample(project, fx)?;
                                (!doc.automation_parameters().iter().any(|p| p.enabled))
                                    .then_some(sample)
                            })
                        }),
                };
                let mut private = None;
                let mut manual_values = Vec::new();
                let mut binding = None;
                let mut selector = None;
                let lanes = if fx.opcodes.len() != 0 {
                    if fx.opcodes.len() != 1 {
                        return Err(refusal());
                    }
                    let owner = private_gain::entry_owner(doc, entry_id, fx)?;
                    if !matches!(direct_taps, DirectTaps::Numeric(_))
                        && let Some(lanes) = private_gain::lanes(project, fx)
                    {
                        private = Some(owner);
                        lanes
                    } else if empty_score_start
                        && slot == MixerChannelSlot::Master
                        && tap == MixerTap::Post
                        && chain.len() == 1
                    {
                        let source = match direct_taps {
                            DirectTaps::Numeric(source) => Some(source),
                            _ => None,
                        };
                        stateful = Some(
                            LiveMixerStateful::filter(project, fx, owner, source)
                                .ok_or_else(refusal)?,
                        );
                        LiveMixerGain::lanes()
                    } else {
                        return Err(refusal());
                    }
                } else if stateful.is_some() {
                    LiveMixerGain::lanes()
                } else {
                    let (lanes, gain) = if empty_score_start
                        && matches!(direct_taps, DirectTaps::Score)
                        && LiveMixerGain::selector_site(slot, tap)
                        && fx.interface.requires_string_channels()
                    {
                        let (gain, value) = LiveMixerGain::cold_selector(fx).ok_or_else(refusal)?;
                        selector = Some(value);
                        (LiveMixerGain::lanes(), Some(gain))
                    } else if empty_score_start && fx.parameters.len() == 2 {
                        (
                            LiveMixerGain::lanes(),
                            Some(LiveMixerGain::cold_pair(fx).ok_or_else(refusal)?),
                        )
                    } else {
                        stereo_lanes(fx).ok_or_else(refusal)?
                    };
                    if let Some(gain) = gain {
                        if !empty_score_start {
                            return Err(refusal());
                        }
                        // The widget proves a local binding. The project inventory
                        // additionally rejects ambiguous IDs across owners.
                        let inventory =
                            parameters.get_or_insert_with(|| doc.automation_parameters());
                        for control in gain.controls() {
                            if !inventory.iter().any(|p| {
                                p.owner == key
                                    && p.id == control.parameter_id()
                                    && p.eligible
                                    && !p.enabled
                            }) {
                                return Err(refusal());
                            }
                            manual_values.push(control.cold_value(fx).ok_or_else(refusal)?);
                        }
                        binding = Some(gain);
                    }
                    lanes
                };
                if !image.0.is_empty() && image.manual_bank() == manual_values.is_empty() {
                    return Err(refusal());
                }
                entries.push(entry);
                image.0.push(Insert {
                    automation: None,
                    private,
                    manual_values,
                    selector,
                    processor: LiveMixerProcessor {
                        key,
                        enabled: fx.enabled,
                        lanes,
                        binding,
                        stateful,
                    },
                    strip: doc.identities.mixer_channel_key(slot),
                    tap,
                    // Count only Sends, including those currently disabled.
                    before: chain[..index]
                        .iter()
                        .filter(|entry| matches!(entry, Entry::Send(_)))
                        .count(),
                });
            }
        }
    }
    // Each selector owns a complete string and numeric pair. Neither a
    // bypassed gain nor a different program may occupy the other position.
    let selectors = image.0.iter().filter(|i| i.selector.is_some()).count();
    if selectors > 2 || (selectors != 0 && selectors != image.0.len()) {
        return Err(refusal());
    }
    // Gate-only projections skip Send qualification. A trailing Master
    // Send leaves the preceding-Send count unchanged, but neither Master
    // chain is an eligible Send owner, even when the Send is disabled.
    if image.manual_bank()
        && project
            .mixer
            .master
            .chains
            .iter()
            .flatten()
            .any(|entry| matches!(entry, Entry::Send(_)))
    {
        return Err(refusal());
    }
    // Numeric and string controls share native rack aliases. Check current
    // sources and the original pass even if its code has since changed.
    if (image.private_owner().is_some()
        || image.manual_bank()
        || image
            .0
            .iter()
            .any(|entry| entry.processor.sample_request().is_some()))
        && (layout.is_none() || !private_ports_clear || !delay::private_gain_ports_clear(project))
    {
        return Err(refusal());
    }
    // Isolated processors proved independence while qualifying their one
    // exceptional source. Every closed program must match the running clock.
    if !entries.is_empty()
        && ((!image.requires_isolation()
            && image.private_owner().is_none()
            && !delay::independent_sources(project))
            || !image.rack().matches_delay_layout(layout))
    {
        return Err(refusal());
    }
    Ok((image, entries))
}

impl ProjectDocument {
    /// Ordinary Score only. The host must stage this curve before publishing
    /// the processor and retain its writer until confirmed removal.
    pub fn live_mixer_routing_with_inserted_gain(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        if startup.shared {
            return Err(error(
                "An ordinary Score gain cannot use a shared launcher.",
            ));
        }
        self.inserted_gain_proposal(startup, plan, GatePolicy::Routes)
    }

    /// Propose a new automated Master Post gain on this exact launcher's
    /// project clock. Only routing adoption can install its private writer.
    pub fn shared_live_mixer_routing_with_inserted_gain(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        if !startup.shared {
            return Err(error("A project-beat gain requires a shared launcher."));
        }
        self.inserted_gain_proposal(startup, plan, GatePolicy::Routes)
    }

    /// Project points for an existing Score writer. This proposal has no
    /// routing authority, even if its current mix happens to match startup.
    pub fn live_mixer_inserted_gain_curve(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.inserted_gain_proposal(startup, plan, GatePolicy::Curve)
    }

    /// A release or restoration needs an existing receipt. This projection
    /// cannot authorize a new processor, a gate opening or a manual write.
    pub fn live_mixer_inserted_gain_mode(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.inserted_gain_proposal(startup, plan, GatePolicy::Mode)
    }

    /// Compare a committed fixed amount against an already released writer.
    /// This does not authorize releasing the curve or writing a preview.
    pub fn live_mixer_inserted_gain_amount(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        self.inserted_gain_proposal(startup, plan, GatePolicy::Amount)
    }

    fn inserted_gain_proposal(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
        policy: GatePolicy,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let profile = startup
            .dynamic
            .as_ref()
            .ok_or_else(|| error("An inserted gain requires dynamic Score routing."))?;
        profile.project(
            startup,
            self,
            self.compilable()?,
            &[],
            &[],
            Some((plan, policy)),
        )
    }

    /// Carry an exact identity witness for a previously installed gain on
    /// a switch-only proposal. This cannot install or retire any processor.
    pub fn live_mixer_gates_with_inserted_gain(
        &self,
        startup: &LiveMixerRoutingStartup,
        plan: &EnginePlan,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        let mismatch = || error("The installed automated gain no longer matches the Score.");
        let mut gates = self.live_mixer_routing_gates(startup)?;
        let profile = startup.dynamic.as_ref().ok_or_else(mismatch)?;
        let project = self.compilable()?;
        let (image, entry) = startup
            .inserted_gain(plan, self, project, GatePolicy::Only)
            .ok_or_else(mismatch)?;
        let mixer = &project.mixer;
        if startup.assignment_layout_changed(self) || mixer.panning != profile.panning {
            return Err(mismatch());
        }
        profile.check_inputs(&startup.strips, mixer, &Keys::new(self, mixer))?;
        let graph = project_graph(
            mixer,
            true,
            true,
            &[entry],
            &[],
            startup.strips.shared_sources.as_ref(),
        )?;
        if !profile.same_gain_routing(graph) {
            return Err(mismatch());
        }
        gates.dynamic.as_mut().ok_or_else(mismatch)?.cold = Some(image);
        Ok(gates)
    }
}

impl Startup {
    // Independently compiled faders and switches can diverge from startup.
    // Only compare a disposable copy. A curve still has to prove the current
    // switches against the acknowledged owners before delivery.
    pub(super) fn same_gain_routing(&self, mut graph: LiveMixerRoutingGraph) -> bool {
        for (strip, prior) in graph.strips.iter_mut().zip(&self.graph.strips) {
            strip.gate = prior.gate;
            strip.level_db = prior.level_db;
        }
        for (send, prior) in graph.sends.iter_mut().zip(&self.graph.sends) {
            send.gate = prior.gate;
        }
        graph == self.graph
    }
}

impl LiveMixerRoutingStartup {
    /// Describe the curve without granting ownership or manual write access.
    pub fn project_inserted_gain_automation(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Option<LiveMixerGainAutomation> {
        doc.live_mixer_routing_with_inserted_gain(self, plan)
            .ok()?
            .inserted_gain_automation()
            .cloned()
    }

    /// Describe an initial Master Post gain on this launcher's project beats.
    /// Do not expose the provisional route or grant a control writer.
    pub fn project_shared_inserted_gain_automation(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
    ) -> Option<LiveMixerGainAutomation> {
        doc.shared_live_mixer_routing_with_inserted_gain(self, plan)
            .ok()?
            .inserted_gain_automation()
            .cloned()
    }

    // Only the exact entry returned here can be omitted by project_graph.
    // The caller checks the resulting graph and compiled input identities.
    pub(super) fn inserted_gain<'a>(
        &self,
        plan: &EnginePlan,
        doc: &ProjectDocument,
        project: &'a BlueData,
        policy: GatePolicy,
    ) -> Option<(Image, &'a Entry)> {
        let profile = self.dynamic.as_ref()?;
        let mixer = &project.mixer;
        if !profile.mono_tracks.is_empty()
            || self.shared != plan.shared_mixer.is_some()
            || self.shared
                && (!matches!(policy, GatePolicy::Routes | GatePolicy::Only)
                    || self.requires_send_automation())
            || !self.matches_pass(plan, !self.shared)
            || self.strips.document != plan.document
            || plan.revision != profile.revision
            || doc.revision <= profile.revision
            || !profile.cold.as_ref()?.0.is_empty()
            || !self.strips.startup_rack.processors.is_empty()
            || self.strips.delay_layout.is_none()
            || !self.strips.private_gain_ports_clear
            || !delay::private_gain_ports_clear(project)
            || !delay::independent_sources(project)
            || doc.dynamic_route_keys() != profile.route_keys
        {
            return None;
        }

        // Master Post normally admits unrelated manual processors. Count
        // all effects here before passing the lone entry to the graph proof.
        let mut found = None;
        for (ordinal, (slot, channel)) in mixer.channels().enumerate() {
            for tap in MixerTap::ALL {
                let chain = &channel.chains[tap.slot()];
                let keys = doc.identities.mixer_entry_keys(slot, tap);
                if keys.len() != chain.len() {
                    return None;
                }
                for (before, (&key, entry)) in keys.iter().zip(chain).enumerate() {
                    let Entry::Effect(effect) = entry else {
                        continue;
                    };
                    if found.is_some() {
                        return None;
                    }
                    let strip = doc.identities.mixer_channel_key(slot);
                    found = Some((ordinal, strip, tap, before, key, entry, effect));
                }
            }
        }
        let (ordinal, strip, tap, before, key, entry, effect) = found?;
        if !effect.enabled || self.shared && ordinal * 2 + tap.slot() != self.post_site {
            return None;
        }
        let owner = doc.mixer_entry_id(key);
        let binding = LiveMixerGain::template(effect)?;
        let mut parameter = doc
            .automation_parameters()
            .into_iter()
            .find(|p| p.owner == owner && p.id == binding.parameter_id())?;
        // Shared switches may attest only to the enabled beat writer.
        // A switch cannot release the parameter to manual control.
        if self.shared && !parameter.enabled {
            return None;
        }
        let manual_value = if parameter.enabled {
            if policy == GatePolicy::Amount {
                return None;
            }
            None
        } else {
            if !matches!(
                policy,
                GatePolicy::Mode | GatePolicy::Amount | GatePolicy::Only
            ) {
                return None;
            }
            let value = binding.cold_value(effect)?;
            // Enable only this detached snapshot to validate and project
            // every retained point on the original clock. The authored
            // parameter remains disabled and outside the manual bank.
            parameter.enabled = true;
            Some(value)
        };
        let processor = LiveMixerProcessor {
            key: owner.clone(),
            enabled: true,
            lanes: LiveMixerGain::lanes(),
            binding: Some(binding.clone()),
            stateful: None,
        };
        let automation = LiveMixerGainAutomation {
            owner,
            site: ordinal * 2 + tap.slot(),
            before,
            binding,
            automation: plan.inserted_gain_curve(project, &parameter)?,
            manual_value,
            authored_points: parameter.points,
            shared_clock: self.shared.then(|| self.binding()),
        };
        let insert = Insert {
            processor,
            automation: Some(Arc::new(automation)),
            private: None,
            manual_values: Vec::new(),
            selector: None,
            strip,
            tap,
            before,
        };
        Some((Image(vec![insert]), entry))
    }
}

impl LiveMixerGainAutomation {
    fn replace_points(&mut self, other: &Self) {
        self.automation.points.clone_from(&other.automation.points);
        self.authored_points.clone_from(&other.authored_points);
    }
}

impl LiveMixerRoutingOwners {
    /// Prepare the receipt for a replacement on an already installed Score
    /// writer. Publish it only after the engine acknowledges the new curve.
    /// Assigning the enabled parameter to a Score row changes its editing
    /// location, not the identity of the audio writer.
    pub fn with_inserted_gain_curve(
        &self,
        proposal: LiveMixerRoutingCandidate,
        max_strips: usize,
        max_sends: usize,
    ) -> Result<Self, CompileError> {
        if proposal.inserted_gain_mode_only() {
            return Err(error("A mode proposal cannot replace a gain curve."));
        }
        if proposal.inserted_gain_amount_only() {
            return Err(error("An amount proposal cannot replace a gain curve."));
        }
        self.with_inserted_gain_control(proposal, max_strips, max_sends)
    }

    /// A detached release or restoration receipt for the same private
    /// writer. Only the host can confirm a change to the sounding mode.
    pub fn with_inserted_gain_mode(
        &self,
        proposal: LiveMixerRoutingCandidate,
        max_strips: usize,
        max_sends: usize,
    ) -> Result<Self, CompileError> {
        if !proposal.inserted_gain_mode_only() {
            return Err(error("Expected a dedicated inserted gain mode proposal."));
        }
        self.with_inserted_gain_control(proposal, max_strips, max_sends)
    }

    /// Replace just the fixed amount on a confirmed released Score writer.
    pub fn with_inserted_gain_amount(
        &self,
        proposal: LiveMixerRoutingCandidate,
        max_strips: usize,
        max_sends: usize,
    ) -> Result<Self, CompileError> {
        if !proposal.inserted_gain_amount_only() {
            return Err(error("Expected a dedicated inserted gain amount proposal."));
        }
        self.with_inserted_gain_control(proposal, max_strips, max_sends)
    }

    fn with_inserted_gain_control(
        &self,
        mut proposal: LiveMixerRoutingCandidate,
        max_strips: usize,
        max_sends: usize,
    ) -> Result<Self, CompileError> {
        let mismatch = || error("Expected a later control update for the confirmed inserted gain.");
        let lane = proposal.inserted_gain_automation().ok_or_else(mismatch)?;
        if lane.uses_project_beats() || proposal.revision <= self.revision {
            return Err(mismatch());
        }

        // Substitute only the requested field on a detached preimage.
        // Resolution still proves the complete insert, pass and physical
        // owners. A mode change must preserve even points outside the cut.
        let mut next = self.clone();
        let image = Arc::make_mut(&mut next.confirmed)
            .cold
            .as_mut()
            .ok_or_else(mismatch)?;
        let [only] = image.0.as_mut_slice() else {
            return Err(mismatch());
        };
        let old = Arc::make_mut(only.automation.as_mut().ok_or_else(mismatch)?);
        if proposal.inserted_gain_amount_only() {
            if old.manual_value.is_none() || lane.manual_value.is_none() {
                return Err(mismatch());
            }
            old.manual_value = lane.manual_value;
        } else if proposal.inserted_gain_mode_only() {
            // Rapid Undo/Redo can return to the sounding mode before a
            // queued transition is delivered. An exact newer receipt
            // fences the older revision without changing the writer.
            if old.manual_value.is_some() != lane.manual_value.is_some() {
                old.manual_value = lane.manual_value;
            } else if old != lane {
                return Err(mismatch());
            }
        } else if old.manual_value.is_none() && lane.manual_value.is_none() {
            old.replace_points(lane);
        } else {
            return Err(mismatch());
        }
        if proposal.inserted_gain_control_only() {
            // Resolve a private comparison copy only. Use the original
            // compiled levels for this comparison and leave every gate and
            // raw switch intact, including mutes masked by Solo.
            proposal.dynamic.as_mut().ok_or_else(mismatch)?.gates = GatePolicy::Routes;
            for (strip, prior) in proposal
                .graph
                .strips
                .iter_mut()
                .zip(&self.confirmed.graph.strips)
            {
                strip.level_db = prior.level_db;
            }
        }
        let resolved = proposal.resolve_dynamic(&next, max_strips, max_sends)?;
        if !self.same_switches(&resolved)
            || self.confirmed.graph != resolved.confirmed.graph
            || self.cold_sites != resolved.cold_sites
            || self.strips != resolved.strips
            || self.sends != resolved.sends
            || self.controls != resolved.controls
            || self.required != resolved.required
            || self.sites != resolved.sites
            || self.subchannels != resolved.subchannels
        {
            return Err(mismatch());
        }
        next.revision = proposal.revision;
        Ok(next)
    }

    pub(in super::super) fn matches_released_gain(
        &self,
        candidate: &LiveMixerRoutingCandidate,
    ) -> bool {
        let (Some(previous), Some(released)) = (
            self.inserted_gain_automation(),
            candidate.inserted_gain_automation(),
        ) else {
            return false;
        };
        if !candidate.matches_binding(&self.binding)
            || !candidate.inserted_gain_amount_only()
            || released.manual_value.is_none()
        {
            return false;
        }
        let mut expected = previous.clone();
        // An earlier point update may be awaiting acknowledgement. Compare
        // the authored control here, not its audible value. The serial
        // worker still requires the exact points before releasing the gain.
        expected.replace_points(released);
        expected.manual_value = released.manual_value;
        &expected == released
    }

    /// Only for classifying an independent compiled edit. A pending or
    /// refused point edit can differ from the sounding curve. Matching
    /// placement here cannot prove a writer, authorize a gate or retire
    /// an earlier refusal.
    pub fn same_inserted_gain_except_points(&self, witness: &LiveMixerRoutingCandidate) -> bool {
        self.same_inserted_gain_image(witness, false)
    }

    /// Classify only unrelated compiled edits across a pending or refused
    /// control transition. This comparison cannot grant control authority.
    pub fn same_inserted_gain_except_control(&self, witness: &LiveMixerRoutingCandidate) -> bool {
        self.same_inserted_gain_image(witness, true)
    }

    fn same_inserted_gain_image(
        &self,
        witness: &LiveMixerRoutingCandidate,
        allow_mode: bool,
    ) -> bool {
        if !witness.proves_inserted_gain_gate() || !witness.matches_binding(&self.binding) {
            return false;
        }
        let Some(old) = self.inserted_gain_automation() else {
            return false;
        };
        let Some(mut image) = witness.dynamic.as_ref().and_then(|p| p.cold.clone()) else {
            return false;
        };
        let [only] = image.0.as_mut_slice() else {
            return false;
        };
        let Some(lane) = &mut only.automation else {
            return false;
        };
        let lane = Arc::make_mut(lane);
        if allow_mode {
            lane.manual_value = old.manual_value;
        }
        lane.replace_points(old);
        self.confirmed.cold.as_ref() == Some(&image)
    }

    /// The installed Score writer, preserved when a gate alone is resolved.
    pub fn inserted_gain_automation(&self) -> Option<&LiveMixerGainAutomation> {
        self.confirmed.cold.as_ref()?.inserted_gain_automation()
    }

    /// Confirmed (processor key, label) pairs in placement order, retained across gate updates.
    pub fn cold_selectors(&self) -> Vec<(&str, &str)> {
        self.confirmed
            .cold
            .as_ref()
            .map_or_else(Vec::new, Image::selectors)
    }

    /// Confirmed manual processors in authored order, including bypassed owners.
    pub fn cold_manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.confirmed
            .cold
            .as_ref()
            .map_or_else(Vec::new, Image::manual_processors)
    }

    /// Confirmed manual knobs in processor then lane order, including bypassed owners.
    pub fn cold_manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.confirmed
            .cold
            .as_ref()
            .map_or_else(Vec::new, Image::manual_gains)
    }

    /// The last resolved manual binding and its value. A gate-only update
    /// preserves these even when newer authored values are still pending.
    pub fn cold_manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        self.confirmed.cold.as_ref()?.manual_gain()
    }

    /// Confirm a fresh filter installation against both physical receipts
    /// and the actual audible and proposed chains. A key alone cannot prove
    /// which definition is running after a refused revision.
    pub fn confirms_filter_change<'a>(
        &self,
        next: &Self,
        audible: impl Iterator<Item = &'a LiveMixerProcessor>,
        rack: &LiveMixerCandidate,
    ) -> bool {
        Arc::ptr_eq(&self.binding.0, &next.binding.0)
            && self.revision < next.revision
            && self.cold_sites == next.cold_sites
            && self
                .confirmed
                .cold
                .as_ref()
                .zip(next.confirmed.cold.as_ref())
                .is_some_and(|(a, b)| a.confirms_filter_change(b, audible, rack))
    }

    /// Both receipts identify one isolated gain UDO at the same physical
    /// and authored position. Numeric factors may change without a move.
    pub fn same_private_gain_site(&self, next: &Self) -> bool {
        Arc::ptr_eq(&self.binding.0, &next.binding.0)
            && self.cold_sites == next.cold_sites
            && self
                .confirmed
                .cold
                .as_ref()
                .zip(next.confirmed.cold.as_ref())
                .is_some_and(|(a, b)| a.same_private_site(b))
    }

    /// Startup and new inserts share the ordered placement bank.
    pub fn supports_cold_placements(&self) -> bool {
        self.confirmed.cold.is_some()
    }

    /// Check the physical rows before binding manual controls. A Subchannel
    /// can use a slot above Master and a reused slot has a new incarnation.
    /// Levels and gates may have changed through independent controls.
    pub fn matches_cold_rows(&self, graph: &LiveMixerRoutingGraph) -> bool {
        let expected = &self.confirmed.graph;
        self.supports_cold_placements()
            && expected.chains == graph.chains
            && expected.strips.len() == graph.strips.len()
            && expected.strips.iter().zip(&graph.strips).all(|(a, b)| {
                a.role == b.role && a.slot == b.slot && a.incarnation == b.incarnation
            })
    }

    /// Compare authored owners, bypass states and placement on the same pass,
    /// including disabled inserts which have not claimed any native token.
    pub fn matches_cold_inserts(&self, candidate: &LiveMixerRoutingCandidate) -> bool {
        self.supports_cold_placements()
            && !candidate.inserted_gain_mode_only()
            && !candidate.inserted_gain_amount_only()
            && candidate.matches_binding(&self.binding)
            && candidate
                .dynamic
                .as_ref()
                .is_some_and(|p| p.cold == self.confirmed.cold)
    }

    /// Authored key, physical site and number of preceding Sends (including
    /// disabled Sends). Match by key because new disabled inserts lack tokens.
    pub fn cold_placements(&self) -> &[(String, usize, usize)] {
        &self.cold_sites
    }
}

impl LiveMixerRoutingCandidate {
    /// Only an ordered receipt for the sounding definition can admit a
    /// changed cutoff. Physical allocation is still checked by resolution.
    pub fn retain_unavailable_effects_against<'a>(
        &mut self,
        audible: impl Iterator<Item = &'a LiveMixerProcessor> + Clone,
        owners: Option<&LiveMixerRoutingOwners>,
    ) -> bool {
        if !self.retain_effect()
            && let Some(owners) = owners
            && self.revision > owners.revision
            && self.matches_binding(&owners.binding)
            && let Some(projection) = &self.dynamic
            && projection.gates == GatePolicy::Routes
            && let Some((old, next)) = owners.confirmed.cold.as_ref().zip(projection.cold.as_ref())
            && old.confirms_filter_change(next, audible.clone(), &self.effect)
        {
            return false;
        }
        self.retain_unavailable_effects(audible)
    }

    /// Check the proposed witness against the actual receipt before reopening.
    pub fn proves_inserted_gain_gate(&self) -> bool {
        self.inserted_gain_gate_clock().is_some()
    }

    /// A switch can attest to a clock without exposing a publishable lane.
    /// True denotes shared project beats, false denotes Score seconds.
    pub fn inserted_gain_gate_clock(&self) -> Option<bool> {
        if !self.gates_only() {
            return None;
        }
        self.dynamic
            .as_ref()?
            .cold
            .as_ref()?
            .inserted_gain_automation()
            .map(LiveMixerGainAutomation::uses_project_beats)
    }

    /// Compare the image behind an independent edit to an earlier queued
    /// paste. Equality cannot establish that the engine adopted either one.
    pub fn witnesses_queued_gain(&self, queued: &Self) -> bool {
        self.proves_inserted_gain_gate()
            && !queued.inserted_gain_control_only()
            && queued.inserted_gain_automation().is_some()
            && self.matches_binding(&queued.binding)
            && self.dynamic.as_ref().map(|p| &p.cold) == queued.dynamic.as_ref().map(|p| &p.cold)
    }

    /// A control proposal cannot publish a routing revision.
    pub fn inserted_gain_control_only(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| p.gates.control_only())
    }

    /// Only the mode receipt path may consume this proposal.
    pub fn inserted_gain_mode_only(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| p.gates == GatePolicy::Mode)
    }

    /// Only the fixed amount receipt path may consume this proposal.
    pub fn inserted_gain_amount_only(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| p.gates == GatePolicy::Amount)
    }

    /// Only the curve receipt path may consume this proposal.
    pub fn inserted_gain_curve_only(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| p.gates == GatePolicy::Curve)
    }

    /// The projected Score lane, for installation or a private control comparison.
    pub fn inserted_gain_automation(&self) -> Option<&LiveMixerGainAutomation> {
        if self.gates_only() || self.retain_effect() {
            return None;
        }
        self.dynamic
            .as_ref()?
            .cold
            .as_ref()?
            .inserted_gain_automation()
    }

    /// A bypassed manual gain has no active destination for a scalar write.
    /// Defer only that owner’s pending write or disabled insertion.
    /// Publish independent edits. Never borrow a scalar across passes or replacement owners.
    pub fn hold_bypassed_gain(&mut self, owners: &LiveMixerRoutingOwners) -> bool {
        if self.gates_only() || !self.matches_binding(&owners.binding) {
            return false;
        }
        let Some(projection) = self
            .dynamic
            .as_mut()
            .filter(|p| !p.resolved && p.held_bypass.is_none())
        else {
            return false;
        };
        let Some((next, old)) = projection.cold.as_mut().zip(owners.confirmed.cold.as_ref()) else {
            return false;
        };
        let Some(effective) = next.holding_bypass(old) else {
            return false;
        };
        projection.held_bypass = Some(old.clone());
        *next = effective;
        self.effect = next.rack();
        true
    }

    /// Proposed (processor key, label) pairs in placement order. Gates carry no writes.
    pub fn cold_selectors(&self) -> Vec<(&str, &str)> {
        self.dynamic
            .as_ref()
            .filter(|_| !self.gates_only())
            .and_then(|projection| projection.cold.as_ref())
            .map_or_else(Vec::new, Image::selectors)
    }

    /// Proposed manual processors in authored order. A gate-only proposal
    /// carries no control updates, even when confirmed owners still exist.
    pub fn cold_manual_processors(&self) -> Vec<(&str, &[LiveMixerGain], &[f64])> {
        self.dynamic
            .as_ref()
            .filter(|_| !self.gates_only())
            .and_then(|projection| projection.cold.as_ref())
            .map_or_else(Vec::new, Image::manual_processors)
    }

    /// Proposed manual knobs in processor then lane order. A gate-only proposal
    /// carries no control updates, even when confirmed owners still exist.
    pub fn cold_manual_gains(&self) -> Vec<(&str, &LiveMixerGain, f64)> {
        self.dynamic
            .as_ref()
            .filter(|_| !self.gates_only())
            .and_then(|projection| projection.cold.as_ref())
            .map_or_else(Vec::new, Image::manual_gains)
    }

    /// Owner-local numeric port for the sole manual processor. A gate
    /// proposal cannot install a processor or change a committed value.
    pub fn cold_manual_gain(&self) -> Option<(&LiveMixerGain, f64)> {
        let projection = self.dynamic.as_ref().filter(|_| !self.gates_only())?;
        projection.cold.as_ref()?.manual_gain()
    }

    /// Compare alongside cold placements and lanes when coalescing proposals.
    pub fn cold_private_gain_owner(&self) -> Option<LiveMixerPrivateGainOwner> {
        let projection = self.dynamic.as_ref().filter(|_| !self.gates_only())?;
        projection
            .cold
            .as_ref()?
            .private_owner()
            .cloned()
            .map(LiveMixerPrivateGainOwner)
    }

    /// Compare authored positions before allocation. The site uses the strip
    /// ordinal, not a physical slot. Gate-only candidates offer no inserts.
    pub fn cold_placements(&self) -> Vec<(String, usize, usize)> {
        let Some(projection) = self.dynamic.as_ref().filter(|_| !self.gates_only()) else {
            return Vec::new();
        };
        let Some(image) = &projection.cold else {
            return Vec::new();
        };
        image.authored_sites(&projection.keys.strips)
    }
}
