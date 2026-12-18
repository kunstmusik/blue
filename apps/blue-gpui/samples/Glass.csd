<CsoundSynthesizer>
<CsOptions>
-odac
</CsOptions>
<CsInstruments>
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1

; Glass tones with a fading upper partial
instr 1
    iHz = cpsmidinn(p4)
    aEnv expon 0.18, p3, 0.0001
    aBell oscili aEnv, iHz
    aAir oscili aEnv * 0.32, iHz * 2.01
    aLeft, aRight pan2 aBell + aAir, p5
    out aLeft, aRight
endin
</CsInstruments>
<CsScore>
;   start   dur   note   pan
i 1 0       3     60     0.2
i 1 0.375   3     67     0.8
i 1 0.75    4     74     0.5
e
</CsScore>
</CsoundSynthesizer>
