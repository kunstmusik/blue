<CsoundSynthesizer>
<CsOptions>
-d -m0 --format=wav:double -o @OUTPUT@
</CsOptions>
<CsInstruments>
sr = 48000
ksmps = 64
nchnls = 3
0dbfs = 1

gaLeft init 0
gaRight init 0
gaCenter init 0

instr 1
  aMedia diskin2 @MEDIA@, 1
  aDry = aMedia * p4
  gaLeft += aDry
  gaRight += aDry * -0.5
  gaCenter += aDry * 0.75
endin

instr 100
  kFrame = (timeinstk() - 1) * ksmps
  kSendRamp init 0
  if kFrame >= @SWITCH@ then
    kSendRamp += limit(1 - kSendRamp, 0, ksmps / (0.005 * sr))
  endif
  aWetL delay (gaLeft * 0.375) * kSendRamp, (3 * ksmps) / sr
  aWetR delay (gaRight * 0.375) * kSendRamp, (3 * ksmps) / sr
  aWetC delay (gaCenter * 0.375) * kSendRamp, (3 * ksmps) / sr
  outc gaLeft + aWetL, gaRight + aWetR, gaCenter + aWetC
  clear gaLeft, gaRight, gaCenter
endin
</CsInstruments>
<CsScore>
@SCORE@
</CsScore>
</CsoundSynthesizer>
