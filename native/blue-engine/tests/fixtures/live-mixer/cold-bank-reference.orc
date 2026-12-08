sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

opcode ReferenceCold, aa, aaii
  aLeft, aRight, iLeftGain, iRightGain xin
  aDelayL delay aLeft, 0.002
  aDelayR delay aRight, 0.003
  xout aLeft * 0.5 + aDelayL * iLeftGain, aRight * 0.5 - aDelayR * iRightGain
endop

instr 1
  kPulse = timeinstk() % 17
  aSource = (kPulse == 1 || kPulse == 2 ? 0.125 : 0)
  aOther = (kPulse == 8 || kPulse == 9 ? 0.25 : 0)
  kFrame = (timeinstk() - 1) * ksmps
  aLeft = aSource
  aRight = aOther
  if kFrame >= @FIRST@ then
    aLeft, aWet ReferenceCold aSource, aOther, 0.5, 0.25
  endif
  if kFrame >= @SECOND@ then
    aWet, aRight ReferenceCold aSource, aOther, 0.75, 0.5
  endif
  outc aLeft, aRight
endin
