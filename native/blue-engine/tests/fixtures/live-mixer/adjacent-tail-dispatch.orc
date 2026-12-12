;@blue-live-mixer-v1
@COLD_MARKER@
;@blue-live-mixer-site 0 1 2 1024
;@blue-live-mixer-stereo 0 1 2
blueMixerCold0@global:Opcode = create(opcoderef("abs"))

instr 100
  iReady blueMixerBind
  igoto Initialize
  kgoto Perform

Initialize:
  objects:Opcode[] = [create(opcoderef("AdjacentA")), create(opcoderef("AdjacentB")), create(opcoderef("AdjacentShape"))]
  aZero init 0
  aWetL, aWetR init objects[0], aZero, aZero
  aWetL, aWetR init objects[1], aZero, aZero
  aWetL, aWetR init objects[2], aZero, aZero

Perform:
  aLeft = gaAdjacentL
  aRight = gaAdjacentR
  aSendL = 0
  aSendR = 0
  kCount blueMixerCount 0
  kPosition = 0
  while kPosition < kCount do
    kEntry, kMode, kElapsed, kHeld blueMixerEntry 0, kPosition
    if kEntry == 1024 then
      aSendL = aLeft * 0.5
      aSendR = aRight * 0.5
    elseif kEntry != -1 then
      if kMode == 1 then
        aInL = 0
        aInR = 0
      else
        aInL = aLeft
        aInR = aRight
      endif
      if kEntry == -2 then
        aWetL, aWetR perf blueMixerCold0, aInL, aInR
      else
        aWetL, aWetR perf objects[kEntry], aInL, aInR
      endif
      if kMode == 0 then
        aLeft = aWetL
        aRight = aWetR
      else
        aGain blueMixerGain kMode, kElapsed, kHeld
        if kMode == 1 then
          aLeft += aWetL * aGain
          aRight += aWetR * aGain
        else
          aLeft = aLeft + (aWetL - aLeft) * aGain
          aRight = aRight + (aWetR - aRight) * aGain
        endif
      endif
    endif
    kPosition += 1
  od
  aReturnL, aReturnR AdjacentReturn aSendL, aSendR
  aMasterL, aMasterR AdjacentMaster aLeft + aReturnL + gaAdjacentPeer, aRight + aReturnR - gaAdjacentPeer
  outc aMasterL, aMasterR
  clear gaAdjacentL, gaAdjacentR, gaAdjacentPeer
  kComplete blueMixerEnd
endin
