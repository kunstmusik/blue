;@blue-live-mixer-v1
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site 0
;@blue-live-mixer-stereo 0

opcode StereoPannerEffect, aa, aa
  aLeft, aRight xin
  xout aLeft * 0.5, aRight * 0.125
endop

instr 100
  iReady blueMixerBind
  igoto Initialize
  kgoto Perform
Initialize:
  object:Opcode = create(opcoderef("StereoPannerEffect"))
  aZero init 0
  aWetL, aWetR init object, aZero, aZero
Perform:
  aLeft oscili 0.125, 137
  aRight oscili 0.0625, 283
  kCount blueMixerCount 0
  if kCount > 0 then
    kEntry, kMode, kElapsed, kInitial blueMixerEntry 0, 0
    if kEntry == 0 then
      if kMode == 1 then
        aWetL, aWetR perf object, aLeft, aRight
        aGain blueMixerGain kMode, kElapsed, kInitial
        aLeft = aLeft + (aWetL - aLeft) * aGain
        aRight = aRight + (aWetR - aRight) * aGain
      else
        aLeft, aRight perf object, aLeft, aRight
      endif
    endif
  endif
  kStereo blueMixerStereo 0, 1
  if kStereo == 1 then
    aRight = aRight * 0.5
  else
    aLeft = aLeft * (1.4142135623730951 * cos(1.5707963267948966 * 0.25))
    aRight = aRight * (1.4142135623730951 * sin(1.5707963267948966 * 0.25))
  endif
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
