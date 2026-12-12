#pragma once

#include "CsoundTypes.h"
#include <string>

namespace blue {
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
StockOrchestraRevision *stockOrchestraRevision(csound::CSOUND *cs) noexcept;
bool hasScoreHost(csound::CSOUND *csound) noexcept;
} // namespace blue
