#pragma once

#include "CsoundLoader.h"

#include <algorithm>
#include <charconv>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <limits>
#include <optional>
#include <string>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace blue {

struct OneShotMeterRequest {
  size_t outputs = 0;
  std::vector<std::string> keys;
};

constexpr size_t kMaxOneShotMeterRequestBytes = 6 + 256 * (42 + 1) - 1;
constexpr size_t kMaxStrips = 256;
constexpr size_t kMaxOutputs = 256;
constexpr size_t kMaxLanes = 4096;
constexpr size_t kMaxKeyBytes = 42;
constexpr double kMeterWindowsPerSecond = 30;

inline bool meterKeyByte(char byte) {
  return (byte >= '0' && byte <= '9') || (byte >= 'A' && byte <= 'Z') ||
         (byte >= 'a' && byte <= 'z') || byte == '_';
}

inline std::optional<OneShotMeterRequest> parseOneShotMeterRequest(std::string_view text) {
  if (text.size() > kMaxOneShotMeterRequestBytes || text.substr(0, 2) != "1:") {
    return std::nullopt;
  }
  text.remove_prefix(2);
  const auto separator = text.find(':');
  if (separator == std::string_view::npos || separator == 0 || text.front() == '0') {
    return std::nullopt;
  }
  const char *end = text.data() + separator;
  OneShotMeterRequest result;
  const auto parsed = std::from_chars(text.data(), end, result.outputs);
  if (parsed.ec != std::errc{} || parsed.ptr != end || result.outputs == 0 ||
      result.outputs > kMaxOutputs) {
    return std::nullopt;
  }
  text.remove_prefix(separator + 1);
  std::unordered_set<std::string_view> seen;
  for (;;) {
    const auto comma = text.find(',');
    const auto key = text.substr(0, comma);
    if (key.empty() || key.size() > kMaxKeyBytes ||
        !std::all_of(key.begin(), key.end(), meterKeyByte) ||
        result.keys.size() >= kMaxStrips ||
        result.keys.size() >= kMaxLanes / result.outputs ||
        !seen.insert(key).second) {
      return std::nullopt;
    }
    result.keys.emplace_back(key);
    if (comma == std::string_view::npos) return result;
    text.remove_prefix(comma + 1);
  }
}

struct ControlPointers {
  const double *rms;
  const double *peak;
};

inline const double *findOutputControl(csound::CSOUND *csound, const std::string &name) {
  void *pointer = nullptr;
  // Type 0 probes without creating a missing channel. Asking for an output
  // channel directly could fabricate a valid-looking, always-silent source.
  const int type = CsoundLoader::csoundGetChannelPtr(csound, &pointer, name.c_str(), 0);
  if (type <= 0 || (type & csound::CSOUND_CHANNEL_TYPE_MASK) != csound::CSOUND_CONTROL_CHANNEL ||
      (type & csound::CSOUND_OUTPUT_CHANNEL) == 0) {
    return nullptr;
  }
  if (CsoundLoader::csoundGetChannelPtr(csound, &pointer, name.c_str(), type) !=
      csound::CSOUND_SUCCESS) {
    return nullptr;
  }
  return static_cast<const double *>(pointer);
}

inline bool normalizeMeterValue(double raw, double fullScale, float &out) {
  const double value = raw / fullScale;
  if (!std::isfinite(value) || value < 0 || value > std::numeric_limits<float>::max()) {
    return false;
  }
  out = static_cast<float>(value);
  return true;
}

// Bind only pre-existing output controls after csoundStart has installed the
// exports. Both playback paths sample the same windows and full-scale value.
class MeterTaps {
public:
  bool prepare(csound::CSOUND *csound, const OneShotMeterRequest &request) {
    if (!CsoundLoader::csoundGet0dBFS || !CsoundLoader::csoundGetChannels ||
        CsoundLoader::csoundGetChannels(csound, 0) != request.outputs) {
      return false;
    }
    fullScale_ = CsoundLoader::csoundGet0dBFS(csound);
    const double rate = CsoundLoader::csoundGetSr(csound);
    const int blockSize = CsoundLoader::csoundGetKsmps(csound);
    if (!std::isfinite(fullScale_) || fullScale_ <= 0 ||
        !std::isfinite(rate) || rate <= 0 || blockSize <= 0) {
      return false;
    }
    const double interval = std::ceil(rate / (kMeterWindowsPerSecond * blockSize));
    if (interval < 1 || interval >= static_cast<double>(std::numeric_limits<uint64_t>::max())) {
      return false;
    }
    bindings_.reserve(request.keys.size() * request.outputs);
    for (const auto &key : request.keys) {
      for (size_t lane = 0; lane < request.outputs; ++lane) {
        const auto suffix = key + "_" + std::to_string(lane);
        const auto rms = findOutputControl(csound, "bm_meter_rms_" + suffix);
        const auto peak = findOutputControl(csound, "bm_meter_peak_" + suffix);
        if (!rms || !peak) return false;
        bindings_.push_back({rms, peak});
      }
    }
    blocksPerWindow_ = static_cast<uint64_t>(interval);
    return true;
  }

  size_t lanes() const { return bindings_.size(); }
  bool due(uint64_t block) const { return blocksPerWindow_ && block % blocksPerWindow_ == 0; }

  bool read(size_t lane, float &rms, float &peak) const {
    const auto &binding = bindings_[lane];
    return normalizeMeterValue(*binding.rms, fullScale_, rms) &&
           normalizeMeterValue(*binding.peak, fullScale_, peak);
  }

  void retire() { bindings_.clear(); }

private:
  std::vector<ControlPointers> bindings_;
  double fullScale_ = 0;
  uint64_t blocksPerWindow_ = 0;
};

} // namespace blue
