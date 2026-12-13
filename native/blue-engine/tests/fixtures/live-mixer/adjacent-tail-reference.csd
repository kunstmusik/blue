<CsoundSynthesizer>
<CsOptions>
-n -d -m0
</CsOptions>
<CsInstruments>
@SOURCE@

opcode FlatRelease, a, aii
  setksmps 1
  aOrdinal, iLastFrame, iStartGain xin
  kOrdinal downsamp aOrdinal
  kRemaining = iLastFrame - kOrdinal
  aGain = iStartGain * limit(kRemaining / @FADE_DENOM@, 0, 1)
  xout aGain
endop

opcode FlatRestore, a, a
  setksmps 1
  aOrdinal xin
  kOrdinal downsamp aOrdinal
  kElapsed = kOrdinal - @UNDO@
  aGain = @UNDO_GAIN@ + (1 - @UNDO_GAIN@) * limit(kElapsed / @FADE_DENOM@, 0, 1)
  xout aGain
endop

opcode FlatFresh, a, a
  setksmps 1
  aOrdinal xin
  kOrdinal downsamp aOrdinal
  kGain = limit((kOrdinal - @FRESH_FRAME@) / @FADE_DENOM@, 0, 1)
  aGain = kGain
  xout aGain
endop

instr 100
  kFrame = (timeinstk() - 1) * ksmps
  aPhase phasor sr / ksmps
  aOrdinal = kFrame + int(aPhase * ksmps + 0.5) % ksmps
  aDryL = gaAdjacentL
  aDryR = gaAdjacentR
  aJoinedL = aDryL
  aJoinedR = aDryR
  aWrongL = 0
  aWrongR = 0

  if @NEGATIVE@ == 3 && kFrame == @UNDO@ then
    reinit ResetEcho
  endif
ResetEcho:
  aEchoL, aEchoR AdjacentA aDryL, aDryR
  rireturn
  if kFrame < @REMOVE@ then
    aJoinedL = aEchoL
    aJoinedR = aEchoR
  else
    if kFrame >= @UNDO@ && kFrame < @REDO@ then
      aGain FlatRestore aOrdinal
    elseif kFrame >= @REDO@ then
      aGain FlatRelease aOrdinal, @SECOND_LAST@, @REDO_GAIN@
    else
      aGain FlatRelease aOrdinal, @FIRST_LAST@, 1
    endif
    if @NEGATIVE@ == 1 then
      aGain = 0
    endif
    if @NEGATIVE@ == 2 then
      aWrongL = (aEchoL - aDryL) * aGain
      aWrongR = (aEchoR - aDryR) * aGain
    else
      aJoinedL = aDryL + (aEchoL - aDryL) * aGain
      aJoinedR = aDryR + (aEchoR - aDryR) * aGain
    endif
    if @NEGATIVE@ == 4 || (@NEGATIVE@ == 5 && kFrame >= @UNDO@ && kFrame < @REDO@) then
      aJoinedL += aEchoL * aGain
      aJoinedR += aEchoR * aGain
    endif
  endif

  if kFrame >= @FRESH_FRAME@ then
    if kFrame == @FRESH_FRAME@ then
      reinit FreshIncarnation
    endif
FreshIncarnation:
    aFreshL, aFreshR AdjacentA aDryL, aDryR
    rireturn
    aFreshGain FlatFresh aOrdinal
    aJoinedL = aDryL + (aFreshL - aDryL) * aFreshGain
    aJoinedR = aDryR + (aFreshR - aDryR) * aFreshGain
  endif

  if kFrame <= @FIRST_LAST@ then
    aFeedbackL, aFeedbackR AdjacentB aJoinedL, aJoinedR
    if kFrame < @REMOVE@ then
      aJoinedL = aFeedbackL
      aJoinedR = aFeedbackR
    else
      aSecondRelease FlatRelease aOrdinal, @FIRST_LAST@, 1
      aJoinedL = aJoinedL + (aFeedbackL - aJoinedL) * aSecondRelease
      aJoinedR = aJoinedR + (aFeedbackR - aJoinedR) * aSecondRelease
    endif
  endif
  aShapedL, aShapedR AdjacentShape aJoinedL, aJoinedR
  aReturnL, aReturnR AdjacentReturn aShapedL * 0.5, aShapedR * 0.5
  aShapedL += aWrongL
  aShapedR += aWrongR
  aMasterL, aMasterR AdjacentMaster aShapedL + aReturnL + gaAdjacentPeer, aShapedR + aReturnR - gaAdjacentPeer
  outc aMasterL, aMasterR
  clear gaAdjacentL, gaAdjacentR, gaAdjacentPeer
endin
</CsInstruments>
<CsScore>
i 1 0 30
i 100 0 30
e
</CsScore>
</CsoundSynthesizer>
