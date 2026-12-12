<CsoundSynthesizer>
<CsOptions>
-n -d -m0
</CsOptions>
<CsInstruments>
; The host substitutes the active fixture's ordinary input/effect definitions
; and the acknowledged edit sample for these two placeholders.
@SOURCE@

opcode RefTailGain, a, a
  setksmps 1
  aWet xin
  kRelative init 0
  kGain = 1
  if kRelative >= 441000 then
    kGain = 0
  elseif kRelative >= 441000 - 441 then
    kGain = (441000 - 1 - kRelative) / (441 - 1)
  endif
  aGain = kGain
  kRelative += 1
  xout aWet * aGain
endop

instr 100
  kFrame = (timeinstk() - 1) * ksmps
  aLeft = gaFirstL
  aRight = gaFirstR
  aEchoInL = aLeft
  aEchoInR = aRight
  if kFrame >= @REMOVE@ then
    aEchoInL = 0
    aEchoInR = 0
  endif
  aEchoL, aEchoR FirstEcho aEchoInL, aEchoInR
  if kFrame >= @REMOVE@ then
    aTailL RefTailGain aEchoL
    aTailR RefTailGain aEchoR
    if @MUTATION@ == 1 && kFrame >= @REMOVE@ + 441000 - 441 then
      aTailL = 0
      aTailR = 0
    elseif @MUTATION@ == 2 then
      aTailL = aTailL + aTailL
      aTailR = aTailR + aTailR
    endif
    aLeft = aLeft + aTailL
    aRight = aRight + aTailR
  else
    aLeft = aEchoL
    aRight = aEchoR
  endif
  aSendL = aLeft * 0.25
  aSendR = aRight * 0.25
  aLeft, aRight Shape aLeft, aRight
  aOtherL = gaSecondL
  aOtherR = gaSecondR
  aReturnL, aReturnR IndependentReturn aSendL + gaSecondL, aSendR + gaSecondR
  outc aLeft + aOtherL + aReturnL, aRight + aOtherR + aReturnR
  clear gaFirstL, gaFirstR, gaSecondL, gaSecondR
endin
</CsInstruments>
<CsScore>
i1 0 -1
i2 0 -1
i100 0 -1
f0 z
</CsScore>
</CsoundSynthesizer>
