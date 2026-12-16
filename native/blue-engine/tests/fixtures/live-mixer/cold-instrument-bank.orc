sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-instr-v1
;@blue-live-mixer-site

gaBlueMixerColdIn1_0 init 0
gaBlueMixerColdIn2_0 init 0
gaBlueMixerColdOut1_0 init 0
gaBlueMixerColdOut2_0 init 0

instr +blueMixerColdRunner0
endin
blueMixerColdDef0:InstrDef init nstrnum("blueMixerColdRunner0")
blueMixerColdInstr0@global:Instr = create(blueMixerColdDef0)
iBlueMixerColdStartup init blueMixerColdInstr0

instr +blueMixerColdCleanup0
  xtratim 0
  delete blueMixerColdInstr0
  blueMixerColdReleased 0
endin

instr 1
  iRegistered blueMixerBind
  aLeft = 0.125
  aRight = 0.25
  kCount blueMixerCount 0
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, 0
    if kEntry == -18 then
      if kMode == 1 then
        gaBlueMixerColdIn1_0 = 0
        gaBlueMixerColdIn2_0 = 0
      else
        gaBlueMixerColdIn1_0 = aLeft
        gaBlueMixerColdIn2_0 = aRight
      endif
      kStatus perf blueMixerColdInstr0
      if kMode == 1 then
        aFade blueMixerGain kMode, kElapsed, kGain
        aLeft += gaBlueMixerColdOut1_0 * aFade
      else
        aLeft = gaBlueMixerColdOut1_0
      endif
    endif
  endif
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
