//! Plain names take the lowest free positive numbers, in declaration order.
//! Count emitted instruments, not assignment rows. Disabled and empty rows
//! reserve IDs but do not fill gaps. No address is inferred from Score text.
use super::{CompileError, Orchestra, routing::error};
use crate::project::{instrument::named_always_on_id, opcode::active_code_with_spans};
use std::collections::BTreeSet;

const LIMIT: u64 = i16::MAX as u64;

// RuntimeScoreHost.cpp appends BlueScoreControl_v1 for managed playback.
// engine_plan/machine.rs can append BlueEngineApply and BlueEngineApplyCommit.
// Reserve all three even when the final host profile is not yet known. They
// follow a plain BlueMixer but take free slots before any + name is assigned.
const HOST_PLAIN_NAMES: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::project::csd) struct MixerAddress(Option<u32>);

impl MixerAddress {
    /// A numeric-only startup with no other helpers or reserved slots.
    pub(in crate::project::csd) fn for_numbers(numbers: &[u32]) -> Result<Self, CompileError> {
        let occupied: BTreeSet<_> = numbers.iter().copied().collect();
        Self::choose(&occupied, 0, &BTreeSet::new(), false)
    }

    fn choose(
        occupied: &BTreeSet<u32>,
        names: usize,
        reserved: &BTreeSet<u32>,
        force_number: bool,
    ) -> Result<Self, CompileError> {
        let highest = u64::from(occupied.last().copied().unwrap_or(0));
        // If every hole below H is filled before the Mixer, its ordinary
        // name will already land after all writers. Otherwise pin it above
        // both the last numbered source and all preceding name allocations.
        let next = (occupied.len() + names) as u64 + 1;
        let capacity =
            || error("No Mixer address remains after the source instruments (maximum 32767).");
        if occupied.contains(&0) || highest >= LIMIT || next > LIMIT {
            return Err(capacity());
        }
        if next > highest && !force_number && !reserved.contains(&(next as u32)) {
            return Ok(Self(None));
        }
        (next.max(highest + 1)..=LIMIT)
            .map(|id| id as u32)
            .find(|id| !reserved.contains(id))
            .map(|id| Self(Some(id)))
            .ok_or_else(capacity)
    }

    pub(in crate::project::csd) fn header(self) -> String {
        let id = self
            .0
            .map_or_else(|| "BlueMixer".into(), |id| id.to_string());
        format!("\tinstr {id}\t;Blue Mixer Instrument\n")
    }

    fn target(self) -> String {
        self.0
            .map_or_else(|| "\"BlueMixer\"".into(), |id| id.to_string())
    }

    pub(in crate::project::csd) fn shared_event(self) -> String {
        format!("i{}\t0.0\t-1", self.target())
    }

    pub(super) fn event(self, duration: f64) -> String {
        if duration == -1. {
            self.shared_event()
        } else {
            format!("i{}\t0.0\t{}", self.target(), super::blue_number(duration))
        }
    }

    pub(super) fn live_event(self) -> String {
        match self.0 {
            Some(id) => format!("i{id} 0 36000\n"),
            None => "i \"BlueMixer\" 0 36000\n".into(),
        }
    }
}

#[derive(Default)]
pub(super) struct Order {
    numbers: BTreeSet<u32>,
    names: BTreeSet<String>,
    reserved: BTreeSet<u32>,
    force_number: bool,
    priority_names: bool,
}

impl Order {
    pub(super) fn reserve(&mut self, number: Option<u32>, id: &str) {
        if let Some(id) = number {
            self.reserved.insert(id);
        }
        self.force_number |= id == "BlueMixer";
    }

    pub(super) fn declare(&mut self, number: Option<u32>, id: &str) {
        if let Some(id) = number {
            self.numbers.insert(id);
        } else {
            self.names.insert(id.to_owned());
        }
    }

    // Account for static global declarations only. This is not a Csound
    // preprocessor. Includes, runtime compilation and externally generated
    // code must not introduce competing instrument definitions.
    pub(super) fn globals(&mut self, text: &str) -> Result<(), CompileError> {
        let code = active_code_with_spans(text, |_, _| {});
        // A declaration in a macro or conditional can disappear. Treat
        // all declarations in that section as an upper bound for numeric
        // allocation, never as evidence that a hole is filled. A macro
        // unrelated to instruments does not itself change the layout.
        // Csound accepts horizontal space after # for definitions.
        // Scan the masked delimiters directly, including on CR-only input.
        let optional = code.split('#').skip(1).any(|tail| {
            let directive = tail.trim_start_matches([' ', '\t']);
            directive.starts_with("define") || directive.starts_with("if")
        });
        // A macro's first declaration can share a line with its opening
        // delimiter. Strings and comments have already been masked.
        for line in code.split(['\n', '\r', '#']) {
            let Some(ids) = line.trim().strip_prefix("instr") else {
                continue;
            };
            if ids.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            self.force_number |= optional;
            for id in ids.split(',').map(str::trim) {
                if id.bytes().all(|c| c.is_ascii_digit())
                    && let Ok(n @ 1..) = id.parse::<u32>()
                {
                    self.declare(Some(n), id);
                    continue;
                }
                // Csound's second name pass assigns + names after all
                // plain names, including those emitted after the Mixer.
                let name = if let Some(name) = id.strip_prefix('+') {
                    self.priority_names = true;
                    name.trim_start()
                } else {
                    id
                };
                if name == "BlueMixer"
                    || !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                    || !name.bytes().all(|c| c == b'_' || c.is_ascii_alphanumeric())
                {
                    return Err(error(
                        "Cannot order the Mixer after this global instrument declaration.",
                    ));
                }
                self.declare(None, name);
            }
        }
        Ok(())
    }

    /// Keep each contiguous block of numbered helpers off reserved rows
    /// and static globals without emitting dummy instruments for gaps.
    pub(super) fn allocate(&mut self, mut first: u64, count: usize) -> u64 {
        if count == 0 {
            return first;
        }
        let mut index = first;
        while index < first + count as u64 && index <= LIMIT {
            let id = index as u32;
            if self.numbers.contains(&id) || self.reserved.contains(&id) {
                first = index + 1;
            }
            index += 1;
        }
        // An out-of-range end marker is allocated through the infallible
        // reserve_id API. Fail when resolving the Mixer, before publication.
        if first + count as u64 > LIMIT {
            self.numbers.insert(LIMIT as u32);
        } else {
            self.numbers
                .extend((first..first + count as u64).map(|id| id as u32));
        }
        first
    }

    fn address(&self, later_plain_names: usize) -> Result<MixerAddress, CompileError> {
        if self.numbers.len() == 1
            && self.names.is_empty()
            && self.reserved.is_empty()
            && !self.force_number
            && let Some(id) = self.numbers.first()
        {
            return MixerAddress::for_numbers(std::slice::from_ref(id));
        }
        MixerAddress::choose(
            &self.numbers,
            self.names.len()
                + if self.priority_names {
                    later_plain_names + HOST_PLAIN_NAMES
                } else {
                    0
                },
            &self.reserved,
            self.force_number || self.priority_names,
        )
    }
}

impl Orchestra {
    pub(super) fn mixer_address(
        &mut self,
        disk_curves: usize,
        live: bool,
    ) -> Result<MixerAddress, CompileError> {
        let mut numeric = disk_curves;
        for (source, _) in &self.always {
            if let Some(name) = named_always_on_id(source) {
                self.order.declare(None, &name);
            } else {
                numeric += 1;
            }
        }
        self.next_id = self.order.allocate(self.next_id, numeric);
        // Closed effects have a one-shot named probe. Blue Live appends
        // its all-notes-off helper. Both precede any + names in Csound.
        self.order
            .address(self.closed_effects.len() + usize::from(live))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_emitted_numbers_and_names_fill_holes() {
        assert_eq!(
            MixerAddress::for_numbers(&[3, 1, 2]).unwrap(),
            MixerAddress(None)
        );
        assert_eq!(
            MixerAddress::for_numbers(&[3, 3, 1]).unwrap(),
            MixerAddress(Some(4))
        );
        let mut order = Order::default();
        order.declare(Some(3), "3");
        order.reserve(Some(1), "1");
        order.reserve(Some(4), "4");
        order.declare(None, "Source");
        assert_eq!(order.address(0).unwrap(), MixerAddress(Some(5)));
        order.declare(None, "Other");
        assert_eq!(order.address(0).unwrap(), MixerAddress(Some(5)));
        order.declare(None, "Third");
        let named = order.address(0).unwrap();
        assert_eq!(
            named.header(),
            "\tinstr BlueMixer\t;Blue Mixer Instrument\n"
        );
        assert_eq!(named.shared_event(), "i\"BlueMixer\"\t0.0\t-1");
        assert_eq!(named.live_event(), "i \"BlueMixer\" 0 36000\n");
    }

    #[test]
    fn static_globals_ignore_quoted_and_commented_declarations() {
        let mut order = Order::default();
        order.globals("/*\ninstr 999\n*/\nSmsg = {{\ninstr 998\n}}\n; instr 997\n\tinstr /*note*/ 7, Lead ; 800\nendin").unwrap();
        let numeric = order.address(0).unwrap();
        assert_eq!(numeric.header(), "\tinstr 8\t;Blue Mixer Instrument\n");
        assert_eq!(numeric.event(1.5), "i8\t0.0\t1.5");
        assert_eq!(numeric.shared_event(), "i8\t0.0\t-1");
        assert_eq!(numeric.live_event(), "i8 0 36000\n");
        for unknown in [
            "instr +BlueMixer",
            "instr $NUMBER",
            "instr BlueMixer",
            "instr 1,",
        ] {
            assert!(Order::default().globals(unknown).is_err());
        }
    }

    #[test]
    fn a_macro_or_conditional_cannot_fill_a_numbering_gap() {
        for text in [
            "#define UNUSED #\ninstr 1\nendin\n#",
            "#define UNUSED #instr 1\nendin#",
            "# define UNUSED #\ninstr 1\nendin\n#",
            "; prelude\r\t#\t define UNUSED #\rinstr 1\rendin\r#",
            "#ifdef MAYBE\ninstr 1\nendin\n#endif",
            "giValue init 0\r#ifndef FLAG\rinstr 1\rendin\r#end",
            "#\tifdef FLAG\r\n#else\r\ninstr 1\r\nendin\r\n#endif",
        ] {
            let mut order = Order::default();
            order.declare(Some(2), "2");
            order.globals(text).unwrap();
            assert_eq!(order.address(0).unwrap(), MixerAddress(Some(3)));
        }
        // A masked directive is not a reason to renumber a dense Mixer.
        let mut plain = Order::default();
        plain
            .globals("; # define UNUSED\rS = \"#ifdef FLAG\"\rinstr 1\rendin")
            .unwrap();
        assert_eq!(plain.address(0).unwrap(), MixerAddress(None));

        let mut dense = Order::default();
        dense.declare(Some(1), "1");
        dense
            .globals("#define VALUE #42#\n; instr 8\nSnote = \"instr +Late\"")
            .unwrap();
        assert_eq!(dense.address(0).unwrap(), MixerAddress(None));
    }

    #[test]
    fn host_helpers_displace_priority_writers_but_not_a_plain_mixer() {
        let mut order = Order::default();
        order.declare(Some(1), "1");
        assert_eq!(order.address(0).unwrap(), MixerAddress(None));
        order.globals("instr +Late\nendin").unwrap();
        // Source 1, possible host helpers 2..4, then Late at 5.
        assert_eq!(order.address(0).unwrap(), MixerAddress(Some(6)));
        order.reserve(Some(6), "6");
        assert_eq!(order.address(0).unwrap(), MixerAddress(Some(7)));
    }

    #[test]
    fn priority_names_follow_even_the_later_plain_helpers() {
        let mut order = Order::default();
        order
            .globals("instr 1, +Late, Lead, +Other\nendin")
            .unwrap();
        assert_eq!(order.address(0).unwrap(), MixerAddress(Some(8)));
        assert_eq!(order.address(2).unwrap(), MixerAddress(Some(10)));
        let mut sparse = Order::default();
        sparse
            .globals("instr +Late\nendin\ninstr 12\nendin")
            .unwrap();
        assert_eq!(sparse.address(1).unwrap(), MixerAddress(Some(13)));
    }

    #[test]
    fn helper_numbers_do_not_alias_the_mixer_or_reserved_instruments() {
        let mut orc = Orchestra {
            next_id: 8,
            mixer_body: String::from("body"),
            ..Default::default()
        };
        orc.order.declare(Some(7), "7");
        orc.order.reserve(Some(9), "9");
        orc.order.globals("instr 11\nendin").unwrap();
        assert_eq!(orc.reserve_id(), 8);
        orc.always.push(("7".into(), String::new()));
        // Two curve instruments and one numeric helper form a single block.
        let address = orc.mixer_address(2, false).unwrap();
        assert_eq!(orc.next_id, 12);
        assert_eq!(address, MixerAddress(Some(15)));
    }

    #[test]
    fn fail_before_using_an_unrepresentable_number() {
        assert_eq!(
            MixerAddress::for_numbers(&[32766]).unwrap(),
            MixerAddress(Some(32767))
        );
        for id in [0, 32767, 32768, u32::MAX] {
            assert!(MixerAddress::for_numbers(&[id]).is_err());
        }
    }
}
