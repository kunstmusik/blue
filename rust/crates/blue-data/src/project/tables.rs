//! Render-local Csound table numbers. Follow the MIT Tables and
//! appendFtgenTableNumbers behavior in @blue/data at d88265794.
use super::{BlueData, instrument::Arrangement, opcode::active_code};
use std::collections::BTreeSet;

/// A fresh allocation cursor for one compilation. No reservations are serialized.
pub struct TableNumbers {
    used: BTreeSet<u32>,
    instrument_tables: BTreeSet<u32>,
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
            instrument_tables: BTreeSet::new(),
            next: 1,
        };
        // Match the public TypeScript allocator's unsigned Score syntax.
        for line in self.tables.lines() {
            if let Some(id) = line
                .trim_start()
                .strip_prefix('f')
                .and_then(|arg| digits(arg.trim_start()))
            {
                numbers.reserve(id);
            }
        }
        numbers.reserve_orchestra(&self.global_orc, false);
        numbers
    }

    // Timeline voices share Csound's table space with the emitted score and
    // expanded instruments. Keep these extra reservations local to this render.
    pub(super) fn timeline_table_numbers(&self, arrangement: &Arrangement) -> TableNumbers {
        let mut numbers = self.table_numbers();
        numbers.reserve_score(&active_code(&self.tables));
        numbers.reserve_score(&active_code(&self.global_sco));
        numbers.instrument_tables.extend(orchestra_numbers(
            &active_code(&self.opcodes.render()),
            true,
        ));
        numbers.reserve_orchestra(&self.global_orc, true);
        let mut base = 0;
        for assignment in arrangement.iter().filter(|a| a.enabled) {
            let voice = &assignment.instrument;
            let expand = |text| assignment.expand_target(&voice.expand_controls(text, base));
            if !voice.global_sco.is_empty() {
                numbers.reserve_score(&active_code(&expand(&voice.global_sco)));
            }
            if !voice.global_orc.is_empty() {
                numbers.reserve_orchestra(&expand(&voice.global_orc), true);
            }
            for body in [&voice.text, &voice.always_on, &voice.opcodes.render()] {
                if body.contains("ftgen") {
                    numbers
                        .instrument_tables
                        .extend(orchestra_numbers(&active_code(&expand(body)), true));
                }
            }
            base += voice.control_count();
        }
        numbers
    }
}

impl TableNumbers {
    fn global_reservations(score: &str, orchestra: &str) -> Self {
        let mut globals = Self {
            used: BTreeSet::new(),
            instrument_tables: BTreeSet::new(),
            next: 1,
        };
        globals.reserve_score(&active_code(score));
        globals.reserve_orchestra(orchestra, true);
        globals
    }

    pub(super) fn conflicts_with_globals(generated: &str, score: &str, orchestra: &str) -> bool {
        if generated.is_empty() {
            return false;
        }
        let globals = Self::global_reservations(score, orchestra);
        generated
            .lines()
            .filter_map(|line| digits(line.strip_prefix('f')?))
            .any(|number| globals.used.contains(&number))
    }

    pub(super) fn audio_conflicts_with_globals(ids: &[u32], score: &str, orchestra: &str) -> bool {
        if ids.is_empty() {
            return false;
        }
        let globals = Self::global_reservations(score, orchestra);
        ids.iter().any(|id| globals.used.contains(id))
    }

    // Stretch tables remain live during the clip. Refuse computed f IDs and
    // score preprocessing that can introduce assignments the allocator cannot see.
    pub(super) fn static_audio_score_tables(score: &str) -> bool {
        let code = active_code(score);
        !code.contains(['#', '$', '\\'])
            && code
                .lines()
                .filter_map(|line| line.trim_start().strip_prefix('f'))
                .all(|body| {
                    body.split_ascii_whitespace()
                        .next()
                        .is_some_and(|field| field.parse::<i32>().is_ok())
                })
    }
    fn reserve_score(&mut self, score: &str) {
        for line in score.split('\n') {
            if let Some(number) = line.trim_start().strip_prefix('f').and_then(|s| {
                let arg = s.trim_start();
                digits(arg.strip_prefix(['-', '+']).unwrap_or(arg))
            }) {
                self.reserve(number);
            }
        }
    }

    fn reserve_orchestra(&mut self, orchestra: &str, functional: bool) {
        self.used.extend(orchestra_numbers(orchestra, functional));
        if functional && orchestra.contains("/*") {
            self.used
                .extend(orchestra_numbers(&active_code(orchestra), true));
        }
    }

    pub(super) fn next_audio(&mut self) -> Option<u32> {
        while let Some(number) = self.next() {
            if !self.instrument_tables.contains(&number) {
                return Some(number);
            }
        }
        None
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

// Match literal ftgen numbers, including negative fixed-size reservations.
// Like the reference, scan the raw orchestra, including comments.
fn orchestra_numbers(orchestra: &str, functional: bool) -> impl Iterator<Item = u32> {
    orchestra.match_indices("ftgen").filter_map(move |(i, _)| {
        let tail = &orchestra[i + "ftgen".len()..];
        let tail = if functional {
            tail.strip_prefix(":i").unwrap_or(tail)
        } else {
            tail
        };
        let arg = tail.trim_start();
        let arg = if functional && let Some(rest) = arg.strip_prefix('(') {
            rest.trim_start()
        } else if tail.len() != arg.len() {
            arg
        } else {
            return None;
        };
        let arg = if functional {
            arg.strip_prefix('+').unwrap_or(arg)
        } else {
            arg
        };
        digits(arg.strip_prefix('-').unwrap_or(arg))
    })
}
