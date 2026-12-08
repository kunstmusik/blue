#pragma once

#include "CsoundTypes.h"
#include "../engine/MixerRevisionPublication.h"

namespace blue {

MixerRevisionPublication::PrepareCold openStockColdBank(csound::CSOUND *cs);
void recordStockColdInitialization(csound::CSOUND *cs, uint16_t rack) noexcept;

} // namespace blue
