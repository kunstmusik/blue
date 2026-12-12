instr 100
  kFrame = (timeinstk() - 1) * ksmps
  aLeft oscili 0.125, 137
  aRight oscili 0.0625, 283
  if kFrame >= @FIRST_STEREO@ && kFrame < @PLAIN_PANNER@ then
    if kFrame < @LAST_STEREO@ then
      aLeft = aLeft * 0.5
      aRight = aRight * 0.125
    endif
    aRight = aRight * 0.5
  else
    aLeft = aLeft * (1.4142135623730951 * cos(1.5707963267948966 * 0.25))
    aRight = aRight * (1.4142135623730951 * sin(1.5707963267948966 * 0.25))
  endif
  outc aLeft, aRight
endin
