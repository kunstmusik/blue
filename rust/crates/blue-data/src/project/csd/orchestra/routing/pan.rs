//! Mono/stereo panning and Csound macro from @blue/data blue-data/csd-mixer-codegen.ts
//! (MIT, see rust/LICENSE-blue-data-MIT). Realtime exposes all three modes;
//! disk generation specializes each channel to its authored mode.
use super::{Mixer, control};
use crate::project::{mixer::Channel, xml::number};
use std::fmt::Write;

const LAW: &str = "gk_blue_score_pan_law";
const BOOST: &str = "gk_blue_score_pan_boost";

pub(super) fn controls(m: &Mixer, channels: &[&Channel]) -> String {
    let mut text = String::new();
    control(&mut text, LAW, &number(m.law), true);
    control(&mut text, BOOST, if m.boost { "1" } else { "0" }, true);
    for (i, c) in channels.iter().enumerate() {
        let mode = match c.mode.as_str() {
            "dualPan" => "2",
            "stereoPan" => "1",
            _ => "0",
        };
        control(&mut text, &format!("gk_blue_pan_mode_{i}"), mode, true);
    }
    text.push('\n');
    text
}
fn expressions(m: &Mixer, disk: bool) -> (String, String) {
    if disk {
        (number(m.law), u8::from(m.boost).to_string())
    } else {
        (LAW.into(), BOOST.into())
    }
}
pub(super) fn boost(m: &Mixer, disk: bool) -> String {
    let (law, boost) = expressions(m, disk);
    format!(
        "if {boost} != 0 && {law} != 0 then\n  k_pan_boost_amount = pow(10, abs({law}) / 20) - 1\nelse\n  k_pan_boost_amount = 0\nendif\n"
    )
}
pub(super) fn mono(body: &mut String, m: &Mixer, bus: &[String], pan: &str, disk: bool) {
    let (law, boost) = expressions(m, disk);
    writeln!(
        body,
        "$BLUE_MIXER_CALC_PAN_GAINS({pan}'k_pan_l'k_pan_r'{law}'{boost})"
    )
    .unwrap();
    // The clip reader already wrote x / sqrt(2) to each leg.
    writeln!(body, "{} *= 1.4142135623730951 * k_pan_l", bus[0]).unwrap();
    writeln!(body, "{} *= 1.4142135623730951 * k_pan_r", bus[1]).unwrap();
}

pub(super) fn channel(
    body: &mut String,
    m: &Mixer,
    i: usize,
    c: &Channel,
    bus: &[String],
    [pan, width, left, right]: [String; 4],
    disk: bool,
) {
    let (l, r) = (&bus[0], &bus[1]);
    let (law, boost) = expressions(m, disk);
    let gains = format!(
        "$BLUE_MIXER_CALC_PAN_GAINS(k_pan_pl'k_pan_al'k_pan_bl'{law}'{boost})\n$BLUE_MIXER_CALC_PAN_GAINS(k_pan_pr'k_pan_ar'k_pan_br'{law}'{boost})"
    );
    let inputs = format!("a_pan_in_l = {l}\na_pan_in_r = {r}");
    let stereo = format!(
        "k_pan_c = {pan}\nk_pan_w = {width}\nk_pan_d = k_pan_w * min(k_pan_c, 1 - k_pan_c)\nk_pan_pl = k_pan_c - k_pan_d\nk_pan_pr = k_pan_c + k_pan_d"
    );
    let dual = format!("k_pan_pl = {left}\nk_pan_pr = {right}");
    if !disk {
        let stereo = stereo.replace('\n', "\n  ");
        writeln!(
            body,
            "{inputs}
if gk_blue_pan_mode_{i} < 0.5 then
  k_pan_al = min(1, 2 * (1 - {pan}))
  k_pan_br = min(1, 2 * {pan})
  k_pan_ar = 0
  k_pan_bl = 0
elseif gk_blue_pan_mode_{i} < 1.5 then
  {stereo}
{gains}
else
{dual}
{gains}
endif"
        )
        .unwrap();
    } else if c.mode == "balance" {
        writeln!(body,"k_bal_l = min(1, 2 * (1 - {pan}))\nk_bal_r = min(1, 2 * {pan})\n{l} *= k_bal_l\n{r} *= k_bal_r").unwrap();
        return;
    } else {
        let mode = if c.mode == "dualPan" { dual } else { stereo };
        writeln!(body, "{mode}\n{gains}\n{inputs}").unwrap();
    }
    writeln!(body,"{l} = k_pan_al * a_pan_in_l + k_pan_ar * a_pan_in_r\n{r} = k_pan_bl * a_pan_in_l + k_pan_br * a_pan_in_r").unwrap();
}

pub(super) const MACRO: &str = r#"#define BLUE_MIXER_CALC_PAN_GAINS(POS'LEFT'RIGHT'LAW'BOOST) #
$LEFT = ($LAW == 0 ? min(1, 2 * (1 - ($POS))) : $LAW == -3 ? cos(1.5707963267948966 * ($POS)) : $LAW == -4.5 ? (0.46189768862683755 * cos(1.5707963267948966 * ($POS)) + 0.5381023113731624 * (1 - ($POS))) : (1 - ($POS)))
$RIGHT = ($LAW == 0 ? min(1, 2 * ($POS)) : $LAW == -3 ? sin(1.5707963267948966 * ($POS)) : $LAW == -4.5 ? (0.46189768862683755 * sin(1.5707963267948966 * ($POS)) + 0.5381023113731624 * ($POS)) : ($POS))
if $BOOST != 0 && $LAW != 0 then
  k_pan_boost = 1 + k_pan_boost_amount * 2 * abs(($POS) - 0.5)
  $LEFT *= k_pan_boost
  $RIGHT *= k_pan_boost
endif
#

"#;
