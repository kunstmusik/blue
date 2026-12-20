#pragma once

#include "CsoundTypes.h"

#include <cstddef>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

namespace blue {

struct OneShotMeterRequest {
  size_t outputs = 0;
  std::vector<std::string> keys;
};

constexpr size_t kMaxOneShotMeterRequestBytes = 6 + 256 * (42 + 1) - 1;
std::optional<OneShotMeterRequest> parseOneShotMeterRequest(std::string_view);

// One pass reserves the inherited meter endpoint and owns its sender. Csound pointers
// are only touched by the thread doing the one-shot performance.
class OneShotMeters {
public:
  static std::unique_ptr<OneShotMeters> prepare(const char *request);
  ~OneShotMeters();

  void start(csound::CSOUND *csound);
  void onCompletedBlock(uint64_t block);

private:
  struct State;
  explicit OneShotMeters(std::unique_ptr<State> state);
  std::unique_ptr<State> state_;
};

} // namespace blue
