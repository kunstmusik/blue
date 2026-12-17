#pragma once

#include "../protocol/SharedPrivateProtocol.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <map>
#include <memory>
#include <tuple>

namespace blue {

struct RuntimeScorePrivateDefinition {
  uint32_t routeTarget, address;
  uint16_t controlCount;
  std::string source;
  uint32_t requestedRoute = 0;
  std::vector<std::string> mixerRoute;

  // Moving the fractional identity to a larger slot can round up one instrument.
  double dispatchP1(double audible) const noexcept {
    const double fraction = std::abs(audible - std::trunc(audible));
    return std::min(address + fraction, std::nextafter(address + 1.0, 0.0));
  }
};

struct RuntimeScorePrivateVoice {
  std::shared_ptr<const RuntimeScorePrivateDefinition> definition;
  SharedPrivateOccurrence occurrence;

  RuntimeScorePrivateVoice(std::shared_ptr<const RuntimeScorePrivateDefinition> code, SharedPrivateOccurrence controls)
      : definition(std::move(code)), occurrence(std::move(controls)) {
    for (size_t i = 0; i < occurrence.controls.size(); ++i)
      values_[i].store(occurrence.controls[i].value, std::memory_order_relaxed);
  }

  // Only the performer reads or replaces the attack definition. Swapping
  // leaves retirement of an earlier definition with the transaction owner.
  const RuntimeScorePrivateDefinition &attackDefinition() const noexcept {
    return *(nextDefinition_ ? nextDefinition_ : definition);
  }

  void exchangeAttackDefinition(std::shared_ptr<const RuntimeScorePrivateDefinition> &staged) const noexcept {
    nextDefinition_.swap(staged);
  }

  void setUnautomatedValue(size_t index, double value) const noexcept {
    if (controlAt(index).points.empty())
      values_[index].store(value, std::memory_order_relaxed);
  }

  // The performer swaps prebuilt data. The transaction owns any displaced
  // curve until it is reclaimed off the audio thread.
  void exchangeControl(size_t index, std::shared_ptr<const SharedPrivateControl> &staged) const noexcept {
    values_[index].store(staged->value, std::memory_order_relaxed);
    controls_[index].swap(staged);
  }

  double valueAt(size_t index, double occurrenceSeconds) const noexcept {
    if (index >= occurrence.controls.size()) return 0;
    const auto &control = controlAt(index);
    const auto phase = std::clamp(occurrenceSeconds / occurrence.spanSeconds, 0.0, 1.0);
    const auto next = std::upper_bound(control.points.begin(), control.points.end(), phase,
        [](double time, const SharedPrivatePoint &point) { return time < point.phase; });
    if (next == control.points.begin()) return values_[index].load(std::memory_order_relaxed);
    const auto &left = *std::prev(next);
    if (next == control.points.end() || control.curve == SharedPrivateCurve::Step) return left.value;
    const auto fraction = (phase - left.phase) / (next->phase - left.phase);
    if (control.curve == SharedPrivateCurve::Exponential && left.value > 0 && next->value > 0)
      return std::exp(std::log(left.value) * (1 - fraction) + std::log(next->value) * fraction);
    return left.value * (1 - fraction) + next->value * fraction;
  }

private:
  const SharedPrivateControl &controlAt(size_t index) const noexcept {
    return controls_[index] ? *controls_[index] : occurrence.controls[index];
  }

  mutable std::shared_ptr<const RuntimeScorePrivateDefinition> nextDefinition_;
  mutable std::array<std::shared_ptr<const SharedPrivateControl>, SharedPrivateMaxControls> controls_;
  mutable std::array<std::atomic<double>, SharedPrivateMaxControls> values_{};
};

struct RuntimeScorePrivateControlWrite {
  std::shared_ptr<const RuntimeScorePrivateVoice> voice;
  size_t index;
  double value;
  std::shared_ptr<const SharedPrivateControl> replacement;
};

struct RuntimeScorePrivateRebinding {
  std::shared_ptr<const RuntimeScorePrivateVoice> voice;
  std::shared_ptr<const RuntimeScorePrivateDefinition> definition;
};

using RuntimeScorePrivateBindings =
    std::map<std::pair<uint64_t, uint64_t>, std::shared_ptr<const RuntimeScorePrivateVoice>>;

} // namespace blue
