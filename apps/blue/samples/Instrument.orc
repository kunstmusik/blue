; A Blue instrument body without instr / endin
iHz = cpsmidinn(p4)
kShape linseg 0, 0.025, 1, p3 - 0.025, 0
aTone oscili 0.15 * kShape, iHz
outs aTone, aTone
