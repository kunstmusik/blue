#pragma once

#include "protocol/MixerRevisionProtocol.h"
#include <string>

namespace blue::test {

// One stock Csound instance. Dispatch the physical rack returned by the host,
// independent of the authored processor token and its position in the chain.
inline std::string rackOrchestra() {
  std::string source = "sr = 48000\nksmps = 64\nnchnls = 2\n0dbfs = 1\n";
  for (int rack = 0; rack < MixerMaxColdStages; ++rack)
    source += "blueMixerCold" + std::to_string(rack) + "@global:Opcode = create(opcoderef(\"abs\"))\n";
  source += R"(
;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site

instr 1
  iRegistered blueMixerBind
  aLeft = 0.125
  aRight = 0.25
  kCount blueMixerCount 0
  kIndex = 0
  while kIndex < kCount do
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, kIndex
    if kEntry != -1 then
      aInputL = aLeft
      aInputR = aRight
)";
  for (int rack = 0; rack < MixerMaxColdStages; ++rack) {
    source += std::string(rack ? "      elseif" : "      if") + " kEntry == " +
              std::to_string(-2 - rack) + " then\n        aWetL, aWetR perf blueMixerCold" +
              std::to_string(rack) + ", aInputL, aInputR\n";
  }
  return source + R"(
      endif
      if kMode != 0 then
        aFade blueMixerGain kMode, kElapsed, kGain
        aLeft += (aWetL - aLeft) * aFade
        aRight += (aWetR - aRight) * aFade
      else
        aLeft = aWetL
        aRight = aWetR
      endif
    endif
    kIndex += 1
  od
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
)";
}

} // namespace blue::test
