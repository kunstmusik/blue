//! Always-on helpers are allocated after the optional end marker and before
//! automation helpers. Each projection has its own allocation and schedule.
use super::{CompileError, Mixer, Orchestra, blue_number, instrument, routing};
use crate::project::instrument::named_always_on_id;
use std::fmt::Write;

impl Orchestra {
    pub(super) fn add_always(
        &mut self,
        source: &str,
        text: &str,
        track: Option<&str>,
        mixer: &Mixer,
        count: u32,
    ) -> Result<(), CompileError> {
        if text.trim().is_empty() {
            return Ok(());
        }
        let rewritten = routing::rewrite_helper(text, source, track, mixer, count)?;
        self.always.push((source.to_owned(), rewritten));
        Ok(())
    }
    fn emit_helpers(&mut self, mut schedule: impl FnMut(&str, bool)) {
        for (source, text) in self.always.drain(..) {
            let named = named_always_on_id(&source);
            let numeric = named.is_none();
            let id = named.unwrap_or_else(|| {
                let id = self.next_id;
                self.next_id += 1;
                id.to_string()
            });
            let literal = if numeric {
                id.clone()
            } else {
                format!("\"{id}\"")
            };
            let expanded = text
                .replace("<INSTR_ID>", &literal)
                .replace("<INSTR_NAME>", &id);
            let mut block = instrument(&id, "untitled", &expanded);
            if self.shared && numeric {
                super::wrap_shared(&mut block);
            }
            self.body.push_str(&block);
            schedule(&literal, numeric);
        }
    }
    pub(super) fn finish_always(
        &mut self,
        lines: &mut Vec<String>,
        duration: f64,
    ) -> Result<(), CompileError> {
        let length = blue_number(duration + self.extra);
        self.emit_helpers(|id, _| lines.push(format!("i{id}\t0.0\t{length}")));
        Ok(())
    }
    pub(super) fn live_always(&mut self, score: &mut String) -> Result<(), CompileError> {
        self.emit_helpers(|id, numeric| {
            let space = if numeric { "" } else { " " };
            writeln!(score, "i{space}{id} 0 36000").unwrap();
        });
        Ok(())
    }
}
