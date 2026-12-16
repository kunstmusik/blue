#pragma once

#include "engine/CsoundEngine.h"

#include <chrono>
#include <stdexcept>
#include <thread>

namespace blue::test {

template <typename Query> auto waitForMixer(
    Query check, std::chrono::seconds timeout = std::chrono::seconds(5)) {
  const auto deadline = std::chrono::steady_clock::now() + timeout;
  do {
    if (auto observed = check())
      return *observed;
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  } while (std::chrono::steady_clock::now() < deadline);
  throw std::runtime_error("Timed out waiting for the native mixer boundary");
}

inline MixerRevisionReceipt waitForMixerReceipt(CsoundEngine &engine,
                                               const MixerRevisionFence &fence) {
  return waitForMixer([&]() -> std::optional<MixerRevisionReceipt> {
    auto receipt = engine.inspectMixerRevision(fence);
    if (receipt.outcome == MixerOutcome::Prepared || receipt.outcome == MixerOutcome::Pending)
      return std::nullopt;
    return receipt;
  });
}

} // namespace blue::test
