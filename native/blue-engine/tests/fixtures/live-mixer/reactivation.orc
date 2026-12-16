sr = 44100
ksmps = 64
nchnls = 2
0dbfs = 1

gkShape chnexport "shape-gain", 3
gkShape init 1

opcode HistoryFreeShape, aa, aa
  aLeft, aRight xin
  xout aLeft * gkShape + gkShape * 0.125, aRight * gkShape
endop

;@blue-live-mixer-v1
;@blue-live-mixer-site 0
;@blue-live-mixer-reactivate 0
;@blue-live-mixer-controls 0 shape-gain

instr 1
  iAttached blueMixerBind
  igoto Init
  kgoto Mix
Init:
  object:Opcode create opcoderef("HistoryFreeShape")
  aZero init 0
  aUnusedL, aUnusedR init object, aZero, aZero
Mix:
  aLeft = 0.25
  aRight = -0.125
  kCount blueMixerCount 0
  if kCount > 0 then
    kSlot, kMode, kElapsed, kInitialGain blueMixerEntry 0, 0
    if kSlot == 0 then
      if kMode != 0 then
        aWetL, aWetR perf object, aLeft, aRight
        aGain blueMixerGain kMode, kElapsed, kInitialGain
        aLeft += (aWetL - aLeft) * aGain
        aRight += (aWetR - aRight) * aGain
      else
        aLeft, aRight perf object, aLeft, aRight
      endif
    endif
  endif
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
