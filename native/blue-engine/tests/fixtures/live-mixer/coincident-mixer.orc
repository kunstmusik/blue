;@blue-live-mixer-v1
;@blue-live-mixer-site 0 1024 1
;@blue-live-mixer-stereo 0 1
gkTap0 init 1
gkTap1 init 1
gkDry0 init 1
gkDry1 init 1
gkCoincidentCommit init 0
gkCoincidentApplied init 0
gkTap1 chnexport "tap-bank-1", 3
gkDry1 chnexport "dry-bank-1", 3
gkCoincidentCommit chnexport "bank-commit", 3
gkCoincidentApplied chnexport "bank-applied", 3

instr 100
  iReady blueMixerBind
  igoto Setup
  kgoto Running

Setup:
  objects:Opcode[] = [create(opcoderef("CoincidentEcho")), create(opcoderef("CoincidentShape"))]
  aZero init 0
  aTmpL, aTmpR init objects[0], aZero, aZero
  aTmpL, aTmpR init objects[1], aZero, aZero

Running:
  kCommit = gkCoincidentCommit
  kTapGate init i(gkTap0)
  kDryGate init i(gkDry0)
  kStep init ksmps / (0.005 * sr)
  kBank = kCommit % 2
  kTapGate += limit((kBank == 0 ? gkTap0 : gkTap1) - kTapGate, -kStep, kStep)
  kDryGate += limit((kBank == 0 ? gkDry0 : gkDry1) - kDryGate, -kStep, kStep)
  chnset kTapGate, "capture-tap-gate"
  chnset kDryGate, "capture-dry-gate"

  aLeft = gaInputL
  aRight = gaInputR
  aTapL = 0
  aTapR = 0
  kCount blueMixerCount 0
  kIndex = 0
  while kIndex < kCount do
    kSlot, kMode, kElapsed, kGain blueMixerEntry 0, kIndex
    if kSlot == 1024 then
      kTap = 0.25 * kTapGate
      aTapL = aLeft * kTap
      aTapR = aRight * kTap
    else
      aTmpL, aTmpR perf objects[kSlot], aLeft, aRight
      aLeft = aTmpL
      aRight = aTmpR
    endif
    kIndex += 1
  od

  aDryL = aLeft * kDryGate
  aDryR = aRight * kDryGate
  aReturnL, aReturnR CoincidentReturn aTapL + gaPeerL * 0.125, aTapR + gaPeerR * 0.125
  aMasterL = aDryL + gaPeerL + aReturnL
  aMasterR = aDryR + gaPeerR + aReturnR
  CoincidentMeters aDryL, aDryR, gaPeerL, gaPeerR, aTapL, aTapR, aReturnL, aReturnR, aMasterL, aMasterR
  outc aMasterL, aMasterR
  gkCoincidentApplied = kCommit
  clear gaInputL, gaInputR, gaPeerL, gaPeerR
  kComplete blueMixerEnd
endin
