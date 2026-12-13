opcode FixtureWet, a, a
  setksmps 1
  aPosition xin
  kPosition downsamp aPosition
  aValue = limit(kPosition, 0, 440) / 440
  xout aValue
endop

instr 100
  kFrame = (timeinstk() - 1) * ksmps
  aLeft = gaFirstL
  aRight = gaFirstR
  aOtherL = gaSecondL
  aOtherR = gaSecondR
  if kFrame >= @MOVE@ && kFrame < @CROSS@ then
    aLeft, aRight Shape aLeft, aRight
  elseif kFrame >= @CROSS@ && kFrame < @RESTORE_ORDER@ then
    aOtherL, aOtherR Shape aOtherL, aOtherR
  endif

  aPhase phasor sr / ksmps
  aTime = kFrame + int(aPhase * ksmps + 0.5) % ksmps
  if kFrame < @REMOVE@ + 441 || kFrame >= @RESTORE_TAIL@ then
    aWetL, aWetR FirstEcho aLeft, aRight
    if kFrame >= @RESTORE_TAIL@ && kFrame < @RESTORE_TAIL@ + 441 then
      aGain FixtureWet aTime - @RESTORE_TAIL@
    elseif kFrame >= @REMOVE@ && kFrame < @RESTORE_TAIL@ then
      aGain FixtureWet @REMOVE@ + 440 - aTime
    else
      aGain = 1
    endif
    if kFrame < @REMOVE@ || kFrame >= @RESTORE_TAIL@ + 441 then
      aLeft = aWetL
      aRight = aWetR
    else
      aLeft = aLeft + (aWetL - aLeft) * aGain
      aRight = aRight + (aWetR - aRight) * aGain
    endif
  endif

  aSendL = aLeft * 0.25
  aSendR = aRight * 0.25
  if kFrame < @MOVE@ || kFrame >= @RESTORE_ORDER@ then
    aLeft, aRight Shape aLeft, aRight
    if @WRONG_TAP@ == 1 then
      aSendL = aLeft * 0.25
      aSendR = aRight * 0.25
    endif
  endif

  aReturnL, aReturnR IndependentReturn aSendL + gaSecondL, aSendR + gaSecondR
  outc aLeft + aOtherL + aReturnL, aRight + aOtherR + aReturnR
  clear gaFirstL, gaFirstR, gaSecondL, gaSecondR
endin
