//! Typed XML coordinates for markers and audio. Aliases must describe the
//! same authored coordinate, even when two time bases could coincide.
use super::{
    timing::MAX_SAFE_INTEGER as MAX,
    xml::{Element, Result, Writer, number},
};
use crate::time::TimeValue::{self, *};

fn field<T: PartialEq>(
    node: &Element,
    names: &[&str],
    read: impl Fn(&Element) -> Result<T>,
) -> Result<T> {
    let mut values = names.iter().filter_map(|name| node.one(name));
    let first = values.next().ok_or_else(|| {
        node.issue(
            "cardinality",
            Some(names[0]),
            None,
            &format!("Missing required typed time field {}.", names[0]),
            "Supply all fields required by the selected time type.",
        )
    })?;
    let result = read(first)?;
    for other in values {
        if read(other)? != result {
            return Err(other.issue(
                "conflict",
                Some(names[0]),
                None,
                "Conflicting time field aliases.",
                "Keep one consistent time value.",
            ));
        }
    }
    Ok(result)
}

pub(super) fn read(node: &Element, duration: bool) -> Result<TimeValue> {
    let kind = node.require_attr("type")?;
    let base = match (duration, kind) {
        (_, "CSOUND_BEATS") | (true, "DurationBeats") | (false, "BeatTime") => "BEATS",
        (true, "DurationBBT") | (false, "BBTTime") => "BBT",
        (true, "DurationBBST") | (false, "BBSTTime") => "BBST",
        (true, "DurationBBF") | (false, "BBFTime") => "BBF",
        (true, "DurationTime") | (false, "TimeValue") => "TIME",
        (true, "DurationSeconds") | (false, "SecondsValue") => "SECONDS",
        (true, "DurationFrames") | (false, "FrameValue") => "FRAME",
        _ => kind,
    };
    let int = |names: &[&str], min, max| {
        field(node, names, |n| {
            u32::try_from(n.integer(min, max)?)
                .map_err(|_| n.unsupported("musical time field outside the Rust timing range"))
        })
    };
    Ok(match base {
        "BEATS" => Beats(super::timing::read_beats(node, duration)?),
        "SECONDS" => {
            node.shape(&["type"], &["totalSeconds", "seconds"], &[])?;
            let seconds = field(node, &["totalSeconds", "seconds"], Element::number)?;
            if seconds < 0.0 {
                return Err(node.unsupported("negative time in seconds"));
            }
            Seconds(seconds)
        }
        "FRAME" => {
            node.shape(&["type"], &["frameCount", "frameNumber"], &[])?;
            Frame(field(node, &["frameCount", "frameNumber"], |n| n.integer(0, MAX))? as u64)
        }
        "TIME" => {
            node.shape(
                &["type"],
                &["hours", "minutes", "seconds", "milliseconds"],
                &[],
            )?;
            Time(
                int(&["hours"], 0, MAX)?,
                int(&["minutes"], 0, 59)?,
                int(&["seconds"], 0, 59)?,
                int(&["milliseconds"], 0, 999)?,
            )
        }
        "BBT" | "BBST" | "BBF" => {
            let mut fields = vec!["bar", "beat"];
            if duration {
                fields.extend(["bars", "beats"]);
            }
            fields.push(if base == "BBF" { "fraction" } else { "ticks" });
            if base == "BBST" {
                fields.push("sixteenth");
            }
            node.shape(&["type"], &fields, &[])?;
            let min = i64::from(!duration);
            let bar = int(&["bars", "bar"][min as usize..], min, MAX)?;
            let beat = int(&["beats", "beat"][min as usize..], min, MAX)?;
            match base {
                "BBT" => Bbt(bar, beat, int(&["ticks"], 0, MAX)?),
                "BBST" => Bbst(
                    bar,
                    beat,
                    int(&["sixteenth"], min, min + 3)?,
                    int(&["ticks"], 0, MAX)?,
                ),
                _ => Bbf(bar, beat, int(&["fraction"], 0, 99)?),
            }
        }
        _ => {
            return Err(node.issue(
                "type",
                Some("@type"),
                Some(kind),
                "Unknown or missing typed time discriminator.",
                "Choose a supported time type and supply its required fields.",
            ));
        }
    })
}

pub(super) fn write(w: &mut Writer, name: &str, coordinate: TimeValue, duration: bool) {
    let kind = match coordinate {
        Beats(_) => "BEATS",
        Seconds(_) => "SECONDS",
        Frame(_) => "FRAME",
        Time(..) => "TIME",
        Bbt(..) => "BBT",
        Bbst(..) => "BBST",
        Bbf(..) => "BBF",
    };
    w.open(name, &[("type", kind)]);
    match coordinate {
        Beats(value) => w.leaf("csoundBeats", number(value)),
        Seconds(value) => w.leaf("totalSeconds", number(value)),
        Frame(value) => w.leaf(
            if duration {
                "frameCount"
            } else {
                "frameNumber"
            },
            value,
        ),
        Time(h, m, s, ms) => {
            w.leaf("hours", h);
            w.leaf("minutes", m);
            w.leaf("seconds", s);
            w.leaf("milliseconds", ms);
        }
        Bbt(b, t, _) | Bbst(b, t, _, _) | Bbf(b, t, _) => {
            w.leaf(if duration { "bars" } else { "bar" }, b);
            w.leaf(if duration { "beats" } else { "beat" }, t);
            match coordinate {
                Bbst(_, _, sixteenth, ticks) => {
                    w.leaf("sixteenth", sixteenth);
                    w.leaf("ticks", ticks);
                }
                Bbt(_, _, ticks) => w.leaf("ticks", ticks),
                Bbf(_, _, fraction) => w.leaf("fraction", fraction),
                _ => unreachable!(),
            }
        }
    }
    w.close(name);
}
