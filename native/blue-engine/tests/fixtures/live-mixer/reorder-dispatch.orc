;@blue-live-mixer-v1
;@blue-live-mixer-site 0 1024 1
;@blue-live-mixer-site
;@blue-live-mixer-stereo 0

instr 100
  iAttached blueMixerBind
  igoto RackInit
  kgoto RackReady
RackInit:
  objects:Opcode[] = [create(opcoderef("FirstEcho")), create(opcoderef("Shape"))]
  aZero init 0
  aUnusedL, aUnusedR init objects[0], aZero, aZero
  aUnusedL, aUnusedR init objects[1], aZero, aZero
RackReady:
  aSendL = 0
  aSendR = 0

  aLeft = gaFirstL
  aRight = gaFirstR
  kCount blueMixerCount 0
  kIndex = 0
  while kIndex < kCount do
    kSlot, kMode, kElapsed, kStartGain blueMixerEntry 0, kIndex
    if kSlot == 1024 then
      aSendL = aLeft * 0.25
      aSendR = aRight * 0.25
    elseif kSlot >= 0 then
      if kMode == 1 then
        aWetL, aWetR perf objects[kSlot], aZero, aZero
        aGain blueMixerGain kMode, kElapsed, kStartGain
        aLeft = aLeft + aWetL * aGain
        aRight = aRight + aWetR * aGain
      elseif kMode == 2 then
        aWetL, aWetR perf objects[kSlot], aLeft, aRight
        aGain blueMixerGain kMode, kElapsed, kStartGain
        aLeft = aLeft + (aWetL - aLeft) * aGain
        aRight = aRight + (aWetR - aRight) * aGain
      else
        aLeft, aRight perf objects[kSlot], aLeft, aRight
      endif
    endif
    kIndex += 1
  od

  aOtherL = gaSecondL
  aOtherR = gaSecondR
  kCount blueMixerCount 1
  kIndex = 0
  while kIndex < kCount do
    kSlot, kMode, kElapsed, kStartGain blueMixerEntry 1, kIndex
    if kSlot >= 0 then
      aOtherL, aOtherR perf objects[kSlot], aOtherL, aOtherR
    endif
    kIndex += 1
  od

  aReturnL, aReturnR IndependentReturn aSendL + gaSecondL, aSendR + gaSecondR
  outc aLeft + aOtherL + aReturnL, aRight + aOtherR + aReturnR
  clear gaFirstL, gaFirstR, gaSecondL, gaSecondR
  kComplete blueMixerEnd
endin
