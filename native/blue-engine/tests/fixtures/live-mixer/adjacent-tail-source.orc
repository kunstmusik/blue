sr = @RATE@
ksmps = 64
nchnls = 2
0dbfs = 1

gaAdjacentL init 0
gaAdjacentR init 0
gaAdjacentPeer init 0

opcode AdjacentA, aa, aa
  aLeft, aRight xin
  aMemoryL delayr 0.04
  aTailL deltap 432 / sr
  delayw aLeft + aTailL
  aMemoryR delayr 0.04
  aTailR deltap 432 / sr
  delayw aRight + aTailR
  xout aTailL, aTailR
endop

opcode AdjacentB, aa, aa
  aLeft, aRight xin
  aSeedL mpulse 0.125, 0
  aSeedR mpulse -0.0625, 0
  aMemoryL delayr 0.04
  aTailL deltap 432 / sr
  delayw aLeft + aSeedL + aTailL * 0.75
  aMemoryR delayr 0.04
  aTailR deltap 432 / sr
  delayw aRight + aSeedR + aTailR * 0.75
  xout aLeft * 0.25 + aTailL, aRight * 0.25 + aTailR
endop

opcode AdjacentShape, aa, aa
  aLeft, aRight xin
  xout aLeft * aLeft * 2, aRight * aRight * -1
endop

opcode AdjacentReturn, aa, aa
  aLeft, aRight xin
  aDelayedL delay aLeft, 128 / sr
  aDelayedR delay aRight, 192 / sr
  xout aDelayedL, aDelayedR
endop

opcode AdjacentMaster, aa, aa
  aLeft, aRight xin
  aRoomL, aRoomR reverbsc aLeft, aRight, 0.625, 4800
  xout aLeft + aRoomL * 0.125, aRight + aRoomR * 0.125
endop

instr 1
  aSeedL mpulse 0.25, 0
  aSeedR mpulse -0.125, 0
  kFrame = (timeinstk() - 1) * ksmps
  aMovingDry oscili 0.015625, 73
  aPeer oscili 0.0078125, 169
  gaAdjacentPeer += aPeer
  if kFrame < @REMOVE@ then
    gaAdjacentL += aSeedL + 0.03125
    gaAdjacentR += aSeedR - 0.03125
  else
    gaAdjacentL += aMovingDry + 0.03125
    gaAdjacentR += aMovingDry * -0.5 - 0.015625
  endif
endin
