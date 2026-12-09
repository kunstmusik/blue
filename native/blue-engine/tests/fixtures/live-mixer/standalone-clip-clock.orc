;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

gaClipOutput init 0
blueMixerCold0@global:Opcode = create(opcoderef("abs"))

;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
;@blue-live-mixer-site

instr 1
  blueClipVoice p1
  aClip = p4
  gaClipOutput += aClip
endin

#define APPLY_CLOCK_EFFECT(SITE) #
  kCount blueMixerCount $SITE
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry $SITE, 0
    if kEntry == -2 then
      if kMode == 1 then
        aInputL = 0
        aInputR = 0
      else
        aInputL = aLeft
        aInputR = aRight
      endif
      aWetL, aWetR perf blueMixerCold0, aInputL, aInputR
      if kMode == 1 then
        aTailGain blueMixerGain kMode, kElapsed, kGain
        aLeft += aWetL * aTailGain
        aRight += aWetR * aTailGain
      else
        aLeft = aWetL
        aRight = aWetR
      endif
    endif
  endif
#

instr 99
  iRegistered blueMixerBind
  aLeft = 0
  aRight = gaClipOutput
  $APPLY_CLOCK_EFFECT(0)
  $APPLY_CLOCK_EFFECT(1)
  outc aLeft, aRight
  clear gaClipOutput
  kComplete blueMixerEnd
endin
