// SPDX-License-Identifier: MIT
#pragma once

#include "../csound/CsoundTypes.h"

namespace blue {

// One instance per freshly created performer, including a replacement after
// live compilation. Acquire and release on that thread, outside the block loop.
class AudioThreadScheduling {
public:
  AudioThreadScheduling(csound::CSOUND *instance, double sampleRate, bool enabled) noexcept;
  ~AudioThreadScheduling() { restore(); }
  AudioThreadScheduling(const AudioThreadScheduling &) = delete;
  AudioThreadScheduling &operator=(const AudioThreadScheduling &) = delete;
  void restore() noexcept;

  // Zero means this performance has no eligible device clock.
  uint32_t blockFrames() const noexcept { return frames_; }

private:
  uint32_t frames_ = 0;
  bool active_ = false;
#if defined(__APPLE__) || defined(_WIN32)
  void *handle_ = nullptr; // QoS override or MMCSS registration
#endif
  int priority_ = 0;
  int requestError_ = 0;
};
} // namespace blue
