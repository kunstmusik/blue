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

  aEchoL = aLeft
  aEchoR = aRight
  if kFrame >= @REMOVE@ && kFrame < @RESTORE_TAIL@ then
    aEchoL = 0
    aEchoR = 0
  endif
  aWetL, aWetR FirstEcho aEchoL, aEchoR
  if kFrame >= @REMOVE@ && kFrame < @RESTORE_TAIL@ then
    aLeft = aLeft + aWetL
    aRight = aRight + aWetR
  else
    aLeft = aWetL
    aRight = aWetR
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
