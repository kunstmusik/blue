sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

opcode StartupEcho, aa, aa
  aLeft, aRight xin
  aL delay aLeft, 0.004
  aR delay aRight, 0.003
  xout aL, aR
endop

blueMixerCold0@global:Opcode = create(opcoderef("abs"))

;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site 7

instr 1
  iRegistered blueMixerBind
  igoto Init
  kgoto Mix
Init:
  original:Opcode create opcoderef("StartupEcho")
  aZero init 0
  aUnusedL, aUnusedR init original, aZero, aZero
Mix:
  aLeft = 0.125
  aRight = 0.25
  kCount blueMixerCount 0
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, 0
    if kEntry != -1 then
      if kMode == 1 then
        aInputL = 0
        aInputR = 0
      else
        aInputL = aLeft
        aInputR = aRight
      endif
      if kEntry == -2 then
        aWetL, aWetR perf blueMixerCold0, aInputL, aInputR
      else
        aWetL, aWetR perf original, aInputL, aInputR
      endif
      if kMode == 1 then
        aGain blueMixerGain kMode, kElapsed, kGain
        aLeft = aLeft + aWetL * aGain
        aRight = aRight + aWetR * aGain
      else
        aLeft = aWetL
        aRight = aWetR
      endif
    endif
  endif
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
