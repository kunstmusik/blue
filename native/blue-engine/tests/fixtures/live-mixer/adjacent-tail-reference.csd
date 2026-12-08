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

instr 100
  kFrame = (timeinstk() - 1) * ksmps
  aPhase phasor sr / ksmps
  aOrdinal = kFrame + int(aPhase * ksmps + 0.5) % ksmps
  aDryL = gaAdjacentL
  aDryR = gaAdjacentR
  aInputAL = 0
  aInputAR = 0
  aInputBL = 0
  aInputBR = 0
  if kFrame < @REMOVE@ || (kFrame >= @UNDO@ && kFrame < @REDO@) then
    aInputAL = aDryL
    aInputAR = aDryR
  endif
  if @NEGATIVE@ == 3 && kFrame == @REMOVE@ then
    reinit ResetEcho
  endif
ResetEcho:
  aEchoL, aEchoR AdjacentA aInputAL, aInputAR
  rireturn
  if kFrame < @REMOVE@ then
    aInputBL = aEchoL
    aInputBR = aEchoR
  endif
  aFeedbackL, aFeedbackR AdjacentB aInputBL, aInputBR
  aDetachedL = 0
  aDetachedR = 0

  if kFrame < @REMOVE@ then
    aJoinedL = aFeedbackL
    aJoinedR = aFeedbackR
  else
    aJoinedL = aDryL
    aJoinedR = aDryR
    if kFrame >= @UNDO@ && kFrame < @REDO@ then
      aRestored FlatRestore aOrdinal
      aJoinedL = aDryL + (aEchoL - aDryL) * aRestored
      aJoinedR = aDryR + (aEchoR - aDryR) * aRestored
      if @NEGATIVE@ == 5 then
        aJoinedL += aEchoL * @UNDO_GAIN@
        aJoinedR += aEchoR * @UNDO_GAIN@
      endif
    elseif kFrame >= @REDO@ then
      aResumeDrain FlatRelease aOrdinal, @SECOND_LAST@, @REDO_GAIN@
      aJoinedL += aEchoL * aResumeDrain
      aJoinedR += aEchoR * aResumeDrain
    else
      aRelease FlatRelease aOrdinal, @FIRST_LAST@, 1
      if @NEGATIVE@ != 1 then
        aDetachedL = aEchoL * aRelease
        aDetachedR = aEchoR * aRelease
      endif
      if @NEGATIVE@ != 2 then
        aJoinedL += aDetachedL
        aJoinedR += aDetachedR
      endif
      if @NEGATIVE@ == 4 then
        aJoinedL += aDetachedL
        aJoinedR += aDetachedR
      endif
    endif
    aSecondRelease FlatRelease aOrdinal, @FIRST_LAST@, 1
    aJoinedL += aFeedbackL * aSecondRelease
    aJoinedR += aFeedbackR * aSecondRelease
  endif

  if kFrame >= @FRESH_FRAME@ then
    if kFrame == @FRESH_FRAME@ then
      reinit FreshIncarnation
    endif
FreshIncarnation:
    aJoinedL, aJoinedR AdjacentA aDryL, aDryR
    rireturn
  endif

  aShapedL, aShapedR AdjacentShape aJoinedL, aJoinedR
  aReturnL, aReturnR AdjacentReturn aShapedL * 0.5, aShapedR * 0.5
  if @NEGATIVE@ == 2 then
    aShapedL += aDetachedL
    aShapedR += aDetachedR
  endif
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
