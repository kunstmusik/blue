//! Host projection adapted from MIT instruments/blue-x7/csound-target-generator.ts
//! at d88265794. The shared Csound module includes Google msfa lookup tables,
//! Copyright 2012 Google Inc., Apache-2.0. See resources/blue-x7-modern/ATTRIBUTION.md.
use super::BlueX7;
use std::fmt::Write;
const MODULE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/resources/blue-x7-modern/bluex7.orc"
));

fn mask(base: usize, initial: bool) -> String {
    (0..6)
        .map(|i| {
            let symbol = format!("gk_blue_auto{}", base + 40 + 22 * i);
            let value = if initial {
                format!("i({symbol})")
            } else {
                symbol
            };
            format!("({value} > 0 ? {} : 0)", 1 << i)
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn adaptation(offset: usize) -> String {
    let feedback = offset + 1;
    let pmd = offset + 6;
    let amd = offset + 7;
    let mut out = format!(
        "  ; generated scalar live adaptation: only explicitly live controls are read
  if kBlueX7Dirty == 1 then
    kFbAmt = (gk_blue_auto{feedback} == 0 ? 0 : 2 ^ (gk_blue_auto{feedback} - 8))
    kPmd = gk_blue_auto{pmd}
    kAmdPeak = 52.75 * (exp(0.0429 * gk_blue_auto{amd}) - 1) / (exp(0.0429 * 99) - 1)
"
    );
    for index in 0..6 {
        let output = format!("gk_blue_auto{}", offset + 35 + 22 * index);
        let prefix = format!("kBlueX7Op{}", index + 1);
        let base = 4 * index;
        writeln!(
            out,
            "    {prefix}NewOl = {output}
    {prefix}OldOl = kBlueX7LiveOutputLevelSeen[{index}]
    if {prefix}NewOl != {prefix}OldOl then
      {prefix}NewSol = ({prefix}NewOl >= 20 ? 28 + {prefix}NewOl : kLevLut[{prefix}NewOl])
      {prefix}NewCombined = {prefix}NewSol + iOlmScaleA[{index}]
      {prefix}NewCombined = ({prefix}NewCombined > 127 ? 127 : {prefix}NewCombined)
      {prefix}NewOlm = iOlmVelA[{index}] + {prefix}NewCombined * 32
      {prefix}OldOlm = kOlm[{index}]
      kOlm[{index}] = ({prefix}NewOlm < 0 ? 0 : {prefix}NewOlm)
      kEgLevel[{index}] += (kOlm[{index}] - {prefix}OldOlm) * 65536
      kEgLevel[{index}] = (kEgLevel[{index}] < 16 * 65536 ? 16 * 65536 : kEgLevel[{index}])
      kEgLevel[{index}] = (kEgLevel[{index}] > 285212672 ? 285212672 : kEgLevel[{index}])
      kBlueX7LiveOutputLevelSeen[{index}] = {prefix}NewOl
      if kEgIx[{index}] < 4 then
        {prefix}Stage = kEgIx[{index}]
        {prefix}Level = kEgL[{base} + {prefix}Stage]
        {prefix}Sol = ({prefix}Level >= 20 ? 28 + {prefix}Level : kLevLut[{prefix}Level])
        {prefix}Comp = int({prefix}Sol / 2) * 64 + kOlm[{index}] - 4256
        {prefix}Comp = ({prefix}Comp < 16 ? 16 : {prefix}Comp)
        kEgTarget[{index}] = {prefix}Comp * 65536
        kEgRis[{index}] = (kEgTarget[{index}] > kEgLevel[{index}] ? 1 : 0)
        {prefix}Qr = int(kEgR[{base} + {prefix}Stage] * 41 / 64) + kQrs[{index}]
        {prefix}Qr = ({prefix}Qr > 63 ? 63 : {prefix}Qr)
        kEgInc[{index}] = (4 + ({prefix}Qr % 4)) * 2 ^ (8 + int({prefix}Qr / 4))
      endif
    endif"
        )
        .unwrap();
    }
    writeln!(out, "    kBlueX7LiveMaskLocal = {}", mask(offset, false)).unwrap();
    for i in 0..6 {
        writeln!(
            out,
            "    kEnabled[{i}] = int(kBlueX7LiveMaskLocal / (2 ^ {i})) % 2"
        )
        .unwrap();
    }
    out.push_str("  endif\n");
    out
}

impl BlueX7 {
    pub fn global(base: usize, first: bool) -> String {
        let epoch = Self::epoch(base);
        if first {
            format!("{epoch} init 0\n{MODULE}")
        } else {
            format!("{epoch} init 0")
        }
    }

    pub fn coordinator(base: usize) -> String {
        let symbols = [1, 6, 7]
            .into_iter()
            .chain((0..6).flat_map(|i| [35 + 22 * i, 40 + 22 * i]))
            .map(|i| format!("gk_blue_auto{}", base + i))
            .collect::<Vec<_>>()
            .join(", ");
        let epoch = Self::epoch(base);
        format!(
            "; BlueX7 active-global change coordinator (one scan per instance)
kBlueX7CoordinatorChanged changed {symbols}
if kBlueX7CoordinatorChanged > 0 then
  {epoch} = {epoch} + 1
endif
"
        )
    }

    pub fn instrument(&self, base: usize) -> String {
        let mut body = String::from(
            "; BlueX7 modern renderer host target (generated direct-global form)
; Live values are resolved chnexport globals; no ftable/table publication is used.
iBlueX7MidiNote = (p4 < 15 ? ftom:i(cpspch:i(p4)) : ftom:i(p4))
iBlueX7GateSeconds = abs(p3)
iBlueX7Voice[] init 155
",
        );
        let mut slots = [None; 155];
        for (index, p) in self.params.iter().enumerate() {
            if let Some(slot) = p.slot {
                slots[slot] = Some(base + index);
            }
        }
        for (i, slot) in slots.into_iter().enumerate() {
            let value = slot.map_or("0".into(), |n| format!("i(gk_blue_auto{n})"));
            let adjust = match i {
                134 => " - 1",
                i if i < 126 && i % 21 == 20 => " + 7",
                _ => "",
            };
            writeln!(body, "iBlueX7Voice[{i}] = {value}{adjust}").unwrap();
        }
        writeln!(body, "iBlueX7OperatorMask = {}", mask(base, true)).unwrap();
        body.push_str(
            "kBlueX7LivePegRate[] init 4
kBlueX7LivePegLevel[] init 4
kBlueX7LiveOutputLevelSeen[] init 6
kBlueX7LiveStateInitialized init 0
if kBlueX7LiveStateInitialized == 0 then\n",
        );
        for (name, start) in [("PegRate", 126), ("PegLevel", 130)] {
            for i in 0..4 {
                writeln!(
                    body,
                    "  kBlueX7Live{name}[{i}] = iBlueX7Voice[{}]",
                    start + i
                )
                .unwrap();
            }
        }
        for i in 0..6 {
            writeln!(
                body,
                "  kBlueX7LiveOutputLevelSeen[{i}] = iBlueX7Voice[{}]",
                121 - i * 21
            )
            .unwrap();
        }
        let epoch = Self::epoch(base);
        writeln!(
            body,
            "  kBlueX7LiveStateInitialized = 1
endif
kBlueX7EpochSeen init -1
kBlueX7Dirty = ({epoch} != kBlueX7EpochSeen ? 1 : 0)
kBlueX7EpochSeen = {epoch}"
        )
        .unwrap();

        // Only specialize the maintained module text. User-provided post code
        // must never be affected by renderer variable substitutions.
        let (_, signature) = MODULE.split_once("opcode bluex7_voice(").unwrap();
        let (_, definition) = signature.split_once('\n').unwrap();
        let (source, _) = definition.split_once("\nendop").unwrap();
        let (head, adapt) = source
            .split_once("  ; live active-note adaptation (kLiveDirty == 1)")
            .unwrap();
        let (_, tail) = adapt.split_once("  kRel = release:k()").unwrap();
        let algorithm = self.params[0].value;
        let index = algorithm - 1;
        let dispatch = "aOut = dx7_render_algorithm(iAlgo, kGain, kDph, iPh0A, kFbAmt)";
        let inline = format!("{head}{}  kRel = release:k(){tail}", adaptation(base))
            .replace(dispatch,&format!("if iAlgo == {index} then\n      aOut = dx7_algo_{algorithm:02}(kGain, kDph, iPh0A, kFbAmt)\n    else\n      {dispatch}\n    endif"))
            .replace("kLiveVoice[130 + kPegIx]", "kBlueX7LivePegLevel[kPegIx]")
            .replace("kLiveVoice[126 + kPegIx]", "kBlueX7LivePegRate[kPegIx]")
            .replace("iMidiNote", "iBlueX7MidiNote")
            .replace("iVelocity","i(p5)")
            .replace("iVoice", "iBlueX7Voice")
            .replace("iOperatorMask", "iBlueX7OperatorMask")
            .replace("iGateSeconds", "iBlueX7GateSeconds")
            .replace("kLiveDirty", "kBlueX7Dirty")
            .replace("xout aOut", "aout = aOut");
        writeln!(body, "{inline}\n{}", self.post).unwrap();
        body
    }
}
