sr = 44100
ksmps = 64
nchnls = 2
0dbfs = 1

gkFixtureA chnexport "fixture-a-level", 3
gkFixtureA init 0.125
gkFixtureB chnexport "fixture-b-level", 3
gkFixtureB init 0.25
gSFixtureA = "a"
gSFixtureA chnexport "fixture-a-file", 3
gSFixtureB = "bb"
gSFixtureB chnexport "fixture-b-file", 3

opcode FixtureA, a, a
  aSignal xin
  kLength strlenk gSFixtureA
  xout aSignal * gkFixtureA + gkFixtureA / 16 + kLength / 128
endop

opcode FixtureB, a, a
  aSignal xin
  kLength strlenk gSFixtureB
  xout aSignal * gkFixtureB + kLength / 128
endop

;@blue-live-mixer-v1
;@blue-live-mixer-site 0
;@blue-live-mixer-site 1
;@blue-live-mixer-controls 0 fixture-a-level
;@blue-live-mixer-controls 1 fixture-b-level
;@blue-live-mixer-strings 0 fixture-a-file
;@blue-live-mixer-strings 1 fixture-b-file

instr 2
  chnset 0.75, "fixture-a-level"
endin

instr 100
  iAttached blueMixerBind
  igoto Registry
  kgoto Mix
Registry:
  objects:Opcode[] = [create(opcoderef("FixtureA")), create(opcoderef("FixtureB"))]
  aZero init 0
  aUnused init objects[0], aZero
  aUnused init objects[1], aZero
Mix:
  aLeft = 0.25
  aRight = 0.25

  kCount blueMixerCount 0
  if kCount > 0 then
    kSlot, kMode, kElapsed, kInitialGain blueMixerEntry 0, 0
    if kSlot >= 0 then
      if kMode != 0 then
        aWet perf objects[kSlot], aLeft
        aGain blueMixerGain kMode, kElapsed, kInitialGain
        aLeft += (aWet - aLeft) * aGain
      else
        aLeft perf objects[kSlot], aLeft
      endif
    endif
  endif

  kCount blueMixerCount 1
  if kCount > 0 then
    kSlot, kMode, kElapsed, kInitialGain blueMixerEntry 1, 0
    if kSlot >= 0 then
      if kMode != 0 then
        aWet perf objects[kSlot], aRight
        aGain blueMixerGain kMode, kElapsed, kInitialGain
        aRight += (aWet - aRight) * aGain
      else
        aRight perf objects[kSlot], aRight
      endif
    endif
  endif

  outc aLeft, aRight
  kComplete blueMixerEnd
endin

instr 101
  kLevel init p4
  SFile strget p5
  chnset kLevel, "fixture-a-level"
  chnsetks SFile, "fixture-a-file"
endin
