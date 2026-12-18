//! Render-local Csound table numbers. Follow the MIT Tables and
//! appendFtgenTableNumbers behavior in @blue/data at d88265794.
use super::BlueData;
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
        let mut used = BTreeSet::new();
        for line in self.tables.split('\n') {
            if let Some(number) = line
                .trim_start()
                .strip_prefix('f')
                .and_then(|s| digits(s.trim_start()))
            {
                used.insert(number);
            }
        }
        // Match literal ftgen numbers, including negative fixed-size reservations.
        // Like the reference, scan the raw orchestra, including comments.
        for (i, _) in self.global_orc.match_indices("ftgen") {
            let tail = &self.global_orc[i + "ftgen".len()..];
            let arg = tail.trim_start();
            if tail.len() != arg.len()
                && let Some(number) = digits(arg.strip_prefix('-').unwrap_or(arg))
            {
                used.insert(number);
            }
        }
        TableNumbers { used, next: 1 }
    }
}

impl TableNumbers {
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
