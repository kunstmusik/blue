sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

gaInputL init 0
gaInputR init 0
gaPeerL init 0
gaPeerR init 0

opcode CoincidentEcho, aa, aa
  aLeft, aRight xin
  aMemoryL delayr 0.02
  aEchoL deltap 0.008
  delayw aLeft + aEchoL * 0.5
  aMemoryR delayr 0.02
  aEchoR deltap 0.012
  delayw aRight + aEchoR * 0.375
  xout aLeft * 0.5 + aEchoL, aRight * 0.25 + aEchoR
endop

opcode CoincidentShape, aa, aa
  aLeft, aRight xin
  xout aLeft * aLeft * 2, aRight * aRight * -1
endop

opcode CoincidentReturn, aa, aa
  aLeft, aRight xin
  aDelayL delay aLeft, 0.004
  aDelayR delay aRight, 0.004
  xout aLeft * 0.5 + aDelayL, aRight * 0.5 + aDelayR
endop

opcode CoincidentMeters, 0, aaaaaaaaaa
  aDryL, aDryR, aPeerL, aPeerR, aTapL, aTapR, aWetL, aWetR, aMasterL, aMasterR xin
  chnset aDryL, "capture-dry-l"
  chnset aDryR, "capture-dry-r"
  chnset aPeerL, "capture-peer-l"
  chnset aPeerR, "capture-peer-r"
  chnset aTapL, "capture-send-l"
  chnset aTapR, "capture-send-r"
  chnset aWetL, "capture-return-l"
  chnset aWetR, "capture-return-r"
  kTrg init 1
  kDryL maxk aDryL, kTrg, 1
  kDryR maxk aDryR, kTrg, 1
  kPeerL maxk aPeerL, kTrg, 1
  kPeerR maxk aPeerR, kTrg, 1
  kTapL maxk aTapL, kTrg, 1
  kTapR maxk aTapR, kTrg, 1
  kWetL maxk aWetL, kTrg, 1
  kWetR maxk aWetR, kTrg, 1
  kMasterL maxk aMasterL, kTrg, 1
  kMasterR maxk aMasterR, kTrg, 1
  chnset kDryL, "bm_meter_peak_0_0"
  chnset kDryR, "bm_meter_peak_0_1"
  chnset kPeerL, "bm_meter_peak_1_0"
  chnset kPeerR, "bm_meter_peak_1_1"
  chnset kTapL, "test_send_peak_0"
  chnset kTapR, "test_send_peak_1"
  chnset kWetL, "bm_meter_peak_sub_Return_0"
  chnset kWetR, "bm_meter_peak_sub_Return_1"
  chnset kMasterL, "bm_meter_peak_sub_Master_0"
  chnset kMasterR, "bm_meter_peak_sub_Master_1"
  kDryRmsL rms aDryL
  kDryRmsR rms aDryR
  kPeerRmsL rms aPeerL
  kPeerRmsR rms aPeerR
  kWetRmsL rms aWetL
  kWetRmsR rms aWetR
  kMasterRmsL rms aMasterL
  kMasterRmsR rms aMasterR
  chnset kDryRmsL, "bm_meter_rms_0_0"
  chnset kDryRmsR, "bm_meter_rms_0_1"
  chnset kPeerRmsL, "bm_meter_rms_1_0"
  chnset kPeerRmsR, "bm_meter_rms_1_1"
  chnset kWetRmsL, "bm_meter_rms_sub_Return_0"
  chnset kWetRmsR, "bm_meter_rms_sub_Return_1"
  chnset kMasterRmsL, "bm_meter_rms_sub_Master_0"
  chnset kMasterRmsR, "bm_meter_rms_sub_Master_1"
endop
