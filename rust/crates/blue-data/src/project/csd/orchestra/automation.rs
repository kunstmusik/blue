//! Disk-only automation helpers follow the optional end marker in ID order.
//! As in Java CSDRender, discrete steps accumulate from the authored start
//! before clipping. Continuous segments instead interpolate clipped endpoints.
use super::{CompileError, Orchestra, blue_number, instrument};
use crate::project::java_double;

fn time(value: f64) -> String {
    java_double(blue_number(value).parse().unwrap_or(value))
}

impl Orchestra {
    pub(super) fn emit_automation(
        &mut self,
        lines: &mut Vec<String>,
        duration: f64,
    ) -> Result<(), CompileError> {
        let limit = self.start + duration;
        let mut budget = 1_000_000usize;
        for (name, label, curve) in &self.curves {
            let id = self.next_id;
            self.next_id += 1;
            let step = curve.resolution();
            let code = if step > 0.0 {
                format!("{name} init p4\nturnoff")
            } else {
                format!(
                    "if (p4 == p5) then\n{name} init p4\nturnoff\nelse\n{name} line p4, p3, p5\nendif"
                )
            };
            self.body.push_str(&instrument(
                &id.to_string(),
                &format!("Param: {label}"),
                &code,
            ));
            for (i, pair) in curve.points.windows(2).enumerate() {
                let (x, a) = pair[0];
                let (y, b) = pair[1];
                if y <= self.start || (limit > 0.0 && x >= limit) {
                    continue;
                }
                let last = i + 2 == curve.points.len();
                if x == y {
                    if last {
                        lines.push(format!(
                            "i{id}\t{}\t0.0001\t{}\t{}",
                            time(y),
                            blue_number(b),
                            blue_number(b)
                        ));
                    }
                    continue;
                }
                if step > 0.0 {
                    if a == b {
                        continue;
                    }
                    let steps = (((b - a) / step) + 0.5).floor().abs() as usize;
                    budget = budget.checked_sub(steps).ok_or_else(|| {
                        CompileError::new("/blueData/mixer", "Too many discrete automation events.")
                    })?;
                    if steps == 0 {
                        return Err(CompileError::new(
                            "/blueData/mixer",
                            "Zero-step automation segment.",
                        ));
                    }
                    let increment = (y - x) / steps as f64;
                    let mut t = x;
                    let mut value = a;
                    for n in 1..=steps {
                        t += increment;
                        value += step.copysign(b - a);
                        if limit > 0.0 && t >= limit {
                            break;
                        }
                        if n == steps {
                            value = b;
                        } else if t <= self.start {
                            continue;
                        }
                        lines.push(format!(
                            "i{id}\t{}\t0.0001\t{}",
                            time(t - self.start),
                            blue_number(value)
                        ));
                    }
                    continue;
                }
                let begin = x.max(self.start);
                let end = if limit > 0.0 { y.min(limit) } else { y };
                let len = if a == b {
                    f64::from(0.0001f32)
                } else {
                    end - begin
                };
                let first = if begin == x { a } else { curve.value_at(begin) };
                let value = if end == y { b } else { curve.value_at(end) };
                lines.push(format!(
                    "i{id}\t{}\t{}\t{}\t{}",
                    time(begin - self.start),
                    blue_number(len),
                    blue_number(first),
                    blue_number(value)
                ));
                if last {
                    lines.push(format!(
                        "i{id}\t{}\t0.0001\t{}\t{}",
                        time(begin - self.start + len),
                        blue_number(value),
                        blue_number(value)
                    ));
                }
            }
        }
        Ok(())
    }
}
