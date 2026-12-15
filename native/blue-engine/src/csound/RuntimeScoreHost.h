#pragma once

#include "CsoundTypes.h"
#include <limits>
#include <string>

namespace blue {
// Csound 7 sizes its peak and out-of-range statistics arrays with MAXCHNLS.
inline constexpr uint32_t CsoundMaxAudioChannels = 256;

inline bool supportsRuntimeScoreOutput(uint32_t channels, int32_t quantum) noexcept {
  // Csound stores the number of samples in its interleaved output block in int32_t.
  return channels > 0 && channels <= CsoundMaxAudioChannels && quantum > 0 &&
      static_cast<uint32_t>(quantum) <= std::numeric_limits<int32_t>::max() / channels;
}

class StockOrchestraRevision;
bool runtimeScoreHostBuilt() noexcept;
csound::ScoreVoiceApi runtimeScoreHostApi() noexcept;

// Only the generated Runtime Score orchestra declares its eligible targets.
// Compile with performance stopped. Reset invalidates opcode registration.
// Discard releases the registry before instance destruction.
int compileScoreOrchestra(csound::CSOUND *csound, const std::string &source);
void resetScoreHost(csound::CSOUND *csound) noexcept;
void discardScoreHost(csound::CSOUND *csound) noexcept;
bool hasScoreClipsHost(csound::CSOUND *cs) noexcept;
bool hasSharedPlaybackHost(csound::CSOUND *cs) noexcept;
bool hasSharedStockScore(csound::CSOUND *cs) noexcept;
bool hasProjectInputHost(csound::CSOUND *cs) noexcept;
StockOrchestraRevision *stockOrchestraRevision(csound::CSOUND *cs) noexcept;
bool hasScoreHost(csound::CSOUND *csound) noexcept;
} // namespace blue
