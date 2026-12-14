;@blue-live-mixer-v1
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-routing-v1 3
;@blue-live-mixer-route-strip 0 0 1 1 0 0 1
;@blue-live-mixer-route-strip 1 2 65535 1 0 0 1

instr 100
  iReady blueMixerBind
  kChanged blueMixerRouteBegin
  blueMixerRouteSeed 0, 0, ga_bluemix_0_0
  blueMixerRouteSeed 0, 1, ga_bluemix_0_1
  blueMixerRouteSeed 0, 2, ga_bluemix_0_2
  clear ga_bluemix_0_0, ga_bluemix_0_1, ga_bluemix_0_2

  kCount blueMixerRouteCount
  kIndex = 0
  while kIndex < kCount do
    kStrip blueMixerRouteSlot kIndex
    kRole, kDb, kPan, kGain blueMixerRouteControls kStrip
    kTarget blueMixerRouteOutput kStrip
    aLeft blueMixerRouteRead kStrip, 0
    aRight blueMixerRouteRead kStrip, 1
    aCenter blueMixerRouteRead kStrip, 2
    if kStrip == 0 then
      kSends blueMixerRouteChainCount 1
      if kSends > 0 then
        kToken, kMode, kElapsed, kHeld blueMixerRouteChainEntry 1, 0
        kSend, kAmount, kGate blueMixerRouteSend kToken
        blueMixerRouteAdd kSend, 0, (aLeft * kAmount) * kGate
        blueMixerRouteAdd kSend, 1, (aRight * kAmount) * kGate
        blueMixerRouteAdd kSend, 2, (aCenter * kAmount) * kGate
      endif
    elseif kStrip == 2 then
      aLeft delay aLeft, (3 * ksmps) / sr
      aRight delay aRight, (3 * ksmps) / sr
      aCenter delay aCenter, (3 * ksmps) / sr
    endif
    if kRole == 2 then
      outc aLeft, aRight, aCenter
    else
      blueMixerRouteAdd kTarget, 0, aLeft
      blueMixerRouteAdd kTarget, 1, aRight
      blueMixerRouteAdd kTarget, 2, aCenter
    endif
    kIndex += 1
  od
  kComplete blueMixerEnd
endin
