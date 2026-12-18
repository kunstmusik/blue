//! Render-local Csound table numbers. Follow the MIT Tables and
//! appendFtgenTableNumbers behavior in @blue/data at d88265794.
use super::{BlueData, instrument::Arrangement};
use std::collections::BTreeSet;

/// A fresh allocation cursor for one compilation. No reservations are serialized.
pub struct TableNumbers {
    used: BTreeSet<u32>,
    next: u32,
}

fn digits(text: &str) -> Option<u32> {
    let length = text.bytes().take_while(u8::is_ascii_digit).count();
    text[..length].parse().ok()
}

impl BlueData {
    pub fn table_numbers(&self) -> TableNumbers {
        let mut numbers = TableNumbers {
            used: BTreeSet::new(),
            next: 1,
        };
        numbers.reserve_score(&self.tables);
        numbers.reserve_orchestra(&self.global_orc, false);
        numbers
    }

    // Timeline voices share Csound's table space with the emitted score and
    // expanded instruments. Keep these extra reservations local to this render.
    pub(super) fn timeline_table_numbers(&self, arrangement: &Arrangement) -> TableNumbers {
        let mut numbers = self.table_numbers();
        numbers.reserve_score(&self.global_sco);
        numbers.reserve_orchestra(&self.global_orc, true);
        let mut base = 0;
        for assignment in arrangement.iter().filter(|a| a.enabled) {
            let voice = &assignment.instrument;
            let expand = |text| assignment.expand_target(&voice.expand_controls(text, base));
            if !voice.global_sco.is_empty() {
                numbers.reserve_score(&expand(&voice.global_sco));
            }
            if !voice.global_orc.is_empty() {
                numbers.reserve_orchestra(&expand(&voice.global_orc), true);
            }
            base += voice.control_count();
        }
        numbers
    }
}

impl TableNumbers {
    pub(super) fn conflicts_with_globals(generated: &str, score: &str, orchestra: &str) -> bool {
        if generated.is_empty() {
            return false;
        }
        let mut globals = Self {
            used: BTreeSet::new(),
            next: 1,
        };
        globals.reserve_score(score);
        globals.reserve_orchestra(orchestra, true);
        generated
            .lines()
            .filter_map(|line| digits(line.strip_prefix('f')?))
            .any(|number| globals.used.contains(&number))
    }
    fn reserve_score(&mut self, score: &str) {
        for line in score.split('\n') {
            if let Some(number) = line
                .trim_start()
                .strip_prefix('f')
                .and_then(|s| digits(s.trim_start()))
            {
                self.reserve(number);
            }
        }
    }

    fn reserve_orchestra(&mut self, orchestra: &str, functional: bool) {
        // Match literal ftgen numbers, including negative fixed-size reservations.
        // Like the reference, scan the raw orchestra, including comments.
        for (i, _) in orchestra.match_indices("ftgen") {
            let tail = &orchestra[i + "ftgen".len()..];
            let arg = tail.trim_start();
            let arg = if functional && let Some(rest) = arg.strip_prefix('(') {
                rest.trim_start()
            } else if tail.len() != arg.len() {
                arg
            } else {
                continue;
            };
            if let Some(number) = digits(arg.strip_prefix('-').unwrap_or(arg)) {
                self.reserve(number);
            }
        }
    }

    /// Reserve another explicit number before requesting automatic numbers.
    pub fn reserve(&mut self, number: u32) {
        self.used.insert(number);
    }
}

impl Iterator for TableNumbers {
    type Item = u32;

    fn next(&mut self) -> Option<Self::Item> {
        while self.next != 0 {
            let number = self.next;
            self.next = number.wrapping_add(1);
            if !self.used.contains(&number) {
                return Some(number);
            }
        }
        None
    }
}
