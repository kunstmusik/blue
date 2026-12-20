#pragma once

#include "CsoundTypes.h"
#include "LiveSourceCompiler.h"
#include <memory>
#include "../engine/MixerRevisionPublication.h"

namespace blue {

struct StockMixerMacros;

// Resolve only values provable for this already configured orchestra.
std::shared_ptr<const StockMixerMacros> readStockMixerMacros(csound::CSOUND *cs, std::string_view orchestra);

bool stockColdBankAvailable() noexcept;
MixerRevisionPublication::PrepareCold openStockColdBank(
    csound::CSOUND *cs, MixerRevisionPublication *publication = nullptr,
    std::shared_ptr<const StockMixerMacros> macros = {}, LiveSourceCompiler compile = {});
void recordStockColdInitialization(csound::CSOUND *cs, uint16_t rack) noexcept;

// Shared playback and the cold mixer use the same message callback. Scoped
// capture observes compiler diagnostics without consuming Csound's output.
void installProjectEvaluationMessages(csound::CSOUND *cs);
struct OrchestraEvaluation {
  int32_t compilerResult;
  bool initializerError;
};
OrchestraEvaluation evaluateProjectOrchestra(csound::CSOUND *cs, const std::string &text);

} // namespace blue
