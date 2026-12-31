#pragma once

#include "CsoundTypes.h"
#include "../engine/MixerRevisionPublication.h"

#include <string_view>

namespace blue {

enum class MixerStartupResult { Absent, Valid, Invalid };

MixerStartupResult readMixerStartup(std::string_view orchestra, MixerStartup &startup);
bool liveMixerHostBuilt() noexcept;
bool liveMixerHostAvailable() noexcept;
bool installLiveMixerHost(csound::CSOUND *cs, MixerRevisionPublication *publication,
                          size_t &installedOpcodes) noexcept;
void clearLiveMixerHost(csound::CSOUND *cs) noexcept;
MixerStringChannel reserveMixerString(csound::CSOUND *cs, const std::string &channel);

} // namespace blue
