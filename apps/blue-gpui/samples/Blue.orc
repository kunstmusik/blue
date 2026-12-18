; Blue Synth Builder substitutes these values before Csound sees them.
; Try replacing <amp> and <freq> with 0.2 and 440.
aTone oscili <amp>, <freq>
outs aTone, aTone
