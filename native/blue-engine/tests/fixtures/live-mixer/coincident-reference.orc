instr 100
  kFrame = (timeinstk() - 1) * ksmps
  kTarget = kFrame < @BANK_FRAME@ ? 1 : 0
  kRamp init 1
  kStep init ksmps / (0.005 * sr)
  kRamp = kRamp + limit(kTarget - kRamp, -kStep, kStep)
  chnset kRamp, "capture-tap-gate"
  chnset kRamp, "capture-dry-gate"

  if kFrame >= @OWNER_FRAME@ then
    aBeforeL, aBeforeR CoincidentShape gaInputL, gaInputR
  else
    aBeforeL = gaInputL
    aBeforeR = gaInputR
  endif

  aAfterL, aAfterR CoincidentEcho aBeforeL, aBeforeR
  kSendGain = 0.25 * kRamp
  aTapL = aAfterL * kSendGain
  aTapR = aAfterR * kSendGain

  if kFrame < @OWNER_FRAME@ then
    aDryBeforeGateL, aDryBeforeGateR CoincidentShape aAfterL, aAfterR
  else
    aDryBeforeGateL = aAfterL
    aDryBeforeGateR = aAfterR
  endif

  aDryL = aDryBeforeGateL * kRamp
  aDryR = aDryBeforeGateR * kRamp
  aWetInL = aTapL + gaPeerL * 0.125
  aWetInR = aTapR + gaPeerR * 0.125
  aWetL, aWetR CoincidentReturn aWetInL, aWetInR
  aSumL = aDryL + gaPeerL + aWetL
  aSumR = aDryR + gaPeerR + aWetR
  CoincidentMeters aDryL, aDryR, gaPeerL, gaPeerR, aTapL, aTapR, aWetL, aWetR, aSumL, aSumR
  outc aSumL, aSumR
  clear gaInputL, gaInputR, gaPeerL, gaPeerR
endin
