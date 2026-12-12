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
  objects:Opcode[] = [create(opcoderef("Shape")), create(opcoderef("Echo")), create(opcoderef("Cross")), create(opcoderef("Echo"))]
  kOrder[] fillarray 0, 1, 2
  aLeft init 0
  aRight init 0
  iSlot = 0
  while iSlot < lenarray(objects) do
    aUnusedLeft, aUnusedRight init objects[iSlot], aLeft, aRight
    iSlot += 1
  od

  aLeft = gaTrackLeft
  aRight = gaTrackRight
  kLength = 2
  if gkEdit == 1 then
    kOrder[0] = 1
    kOrder[1] = 0
    kOrder[2] = 2
    kLength = 3
  endif
  kSlot = 0
  while kSlot < kLength do
    aNextLeft, aNextRight perf objects[kOrder[kSlot]], aLeft, aRight
    aLeft = aNextLeft
    aRight = aNextRight
    kSlot += 1
  od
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
