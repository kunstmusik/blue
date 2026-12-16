#pragma once

#include <atomic>
#include <cstddef>
#include <cstdint>

namespace blue {

// Control owns preparation and destruction. The performer claims a queued
// slot using the same atomic transition as control uses to cancel it.
enum class SharedAuditionPhase : uint8_t { Staged, Queued, Cancelled, Claimed, Releasing, Retired };

inline bool cancelSharedAudition(std::atomic<SharedAuditionPhase> &phase) noexcept {
  auto current = phase.load(std::memory_order_acquire);
  while (current == SharedAuditionPhase::Staged || current == SharedAuditionPhase::Queued) {
    if (phase.compare_exchange_strong(current, SharedAuditionPhase::Cancelled, std::memory_order_acq_rel))
      return true;
  }
  return false;
}

inline bool claimSharedAudition(std::atomic<SharedAuditionPhase> &phase) noexcept {
  auto queued = SharedAuditionPhase::Queued;
  return phase.compare_exchange_strong(queued, SharedAuditionPhase::Claimed, std::memory_order_acq_rel);
}

inline constexpr std::size_t SharedAuditionSlots = 4;
inline constexpr std::size_t SharedTransactionQueueSize = 8;
inline constexpr std::size_t SharedTransactionReceiptCount = 64;

} // namespace blue
