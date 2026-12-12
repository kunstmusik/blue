#pragma once

#include "CsoundTypes.h"
#include <memory>
#include "../engine/MixerRevisionPublication.h"

namespace blue {

struct StockMixerMacros;

// Resolve only values provable for this already configured orchestra.
std::shared_ptr<const StockMixerMacros> readStockMixerMacros(csound::CSOUND *cs, std::string_view orchestra);

MixerRevisionPublication::PrepareCold openStockColdBank(
    csound::CSOUND *cs, MixerRevisionPublication *publication = nullptr,
    std::shared_ptr<const StockMixerMacros> macros = {});
void recordStockColdInitialization(csound::CSOUND *cs, uint16_t rack) noexcept;

} // namespace blue
