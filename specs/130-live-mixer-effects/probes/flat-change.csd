<CsoundSynthesizer>
<CsOptions>
-n -d -m0
</CsOptions>
<CsInstruments>

sr = 48000
ksmps = 16
nchnls = 2
0dbfs = 1

gaTrackLeft init 0
gaTrackRight init 0
gkEdit init 0

opcode Shape, aa, aa
  aLeft, aRight xin
  xout aLeft * aLeft * 2, aRight * aRight * -3
endop

opcode Echo, aa, aa
  aLeft, aRight xin
  aMemoryLeft delayr 0.008
  aWetLeft deltap 0.002
  delayw aLeft + aWetLeft * 0.625
  aMemoryRight delayr 0.008
  aWetRight deltap 0.003
  delayw aRight + aWetRight * 0.5
  xout aLeft * 0.5 + aWetLeft, aRight * 0.25 + aWetRight
endop

opcode Cross, aa, aa
  aLeft, aRight xin
  xout aLeft + aRight * 0.5, aRight - aLeft * 0.25
endop

instr 1
  if timeinstk() <= 4 then
    gaTrackLeft += 0.1875
    gaTrackRight -= 0.125
  endif
endin

instr 2
  gkEdit = p4
endin

instr BlueMixer
  aLeft = gaTrackLeft
  aRight = gaTrackRight
  if gkEdit == 0 then
    aLeft, aRight Shape aLeft, aRight
  endif
  aLeft, aRight Echo aLeft, aRight
  if gkEdit == 1 then
    aLeft, aRight Shape aLeft, aRight
    aLeft, aRight Cross aLeft, aRight
  endif
  outc aLeft, aRight
  clear gaTrackLeft, gaTrackRight
endin
</CsInstruments>
<CsScore>

i 1 0 0.032
i "BlueMixer" 0 0.032
i 2 0.008 0.001 1
f 0 0.032
</CsScore>
</CsoundSynthesizer>
