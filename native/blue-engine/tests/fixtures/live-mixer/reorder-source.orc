sr = 44100
ksmps = 64
nchnls = 2
0dbfs = 1

gaFirstL init 0
gaFirstR init 0
gaSecondL init 0
gaSecondR init 0

opcode FirstEcho, aa, aa
  aLeft, aRight xin
  aMemoryL delayr 0.02
  aWetL deltapi 0.006
  delayw aLeft + aWetL * 0.75
  aMemoryR delayr 0.02
  aWetR deltapi 0.009
  delayw aRight + aWetR * 0.625
  xout aLeft * 0.25 + aWetL, aRight * 0.5 + aWetR
endop

opcode Shape, aa, aa
  aLeft, aRight xin
  xout aLeft * aLeft, aRight * aRight * -2
endop

opcode IndependentReturn, aa, aa
  aLeft, aRight xin
  aMemoryL delayr 0.08
  aWetL deltapi 0.047
  delayw aLeft + aWetL * 0.5
  aMemoryR delayr 0.08
  aWetR deltapi 0.063
  delayw aRight + aWetR * 0.75
  xout aWetL, aWetR
endop

instr 1
  kPulse = timeinstk() % 13
  if kPulse == 1 || kPulse == 2 then
    gaFirstL += 0.125
    gaFirstR -= 0.0625
  endif
endin

instr 2
  kPulse = timeinstk() % 7
  if kPulse == 2 || kPulse == 3 then
    gaSecondL += 0.03125
    gaSecondR += 0.015625
  endif
endin
