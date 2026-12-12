sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

#define BLUE_EFFECT_FACTOR # 0.5 #
#define BLUE_FIXTURE_MULTIPLY(VALUE) # ($VALUE * $BLUE_EFFECT_FACTOR) #
#define BLUE_FIXTURE_SCALE(VALUE) # $BLUE_FIXTURE_MULTIPLY($VALUE) #
#define BLUE_EFFECT_FACTOR # 0.25 #
gkProjectGain init $BLUE_FIXTURE_SCALE(4)
#undef BLUE_EFFECT_FACTOR
#undef BLUE_FIXTURE_SCALE
#undef BLUE_FIXTURE_MULTIPLY
giProjectTable ftgen 1, 0, 8, -2, 0.5
blueMixerCold0@global:Opcode = create(opcoderef("abs"))
blueMixerCold1@global:Opcode = create(opcoderef("abs"))

;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
;@blue-live-mixer-site

instr 1
  iRegistered blueMixerBind
  kPulse = timeinstk() % 17
  aSource = (kPulse == 1 || kPulse == 2 ? 0.125 : 0)
  aOther = (kPulse == 8 || kPulse == 9 ? 0.25 : 0)
  aLeft = aSource
  aRight = aOther
  kCount blueMixerCount 0
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, 0
    if kEntry == -2 then
      aLeft, aWet perf blueMixerCold0, aSource, aOther
    endif
  endif
  kCount blueMixerCount 1
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry 1, 0
    if kEntry == -3 then
      aWet, aRight perf blueMixerCold1, aSource, aOther
    endif
  endif
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
