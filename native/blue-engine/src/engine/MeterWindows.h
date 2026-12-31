#pragma once

#include "csound/MeterTaps.h"

#include <atomic>
#include <thread>

namespace blue {

// One ordinary performance. The audio thread samples a preallocated layout
// and never waits for the control reader. Storage is bounded even if no reader
// polls for the whole pass. The control thread retains one reply until ack.
class MeterWindows {
public:
  struct Lane {
    float rms = 0;
    float peak = 0;
    float maxPeak = 0;
  };

  struct Frame {
    uint64_t sequence = 0;
    std::vector<Lane> lanes;
  };

  bool prepare(csound::CSOUND *csound, const OneShotMeterRequest &request) {
    if (!taps_.prepare(csound, request)) return false;
    const auto lanes = taps_.lanes();
    observation_.resize(lanes);
    pending_.lanes.resize(lanes);
    published_.lanes.resize(lanes);
    inFlight_.lanes.resize(lanes);
    return true;
  }

  void onCompletedBlock(uint64_t block) {
    if (taps_.due(block)) {
      ++sequence_;
      if (readTaps()) {
        for (size_t i = 0; i < observation_.size(); ++i) {
          auto &lane = pending_.lanes[i];
          const auto &latest = observation_[i];
          lane.rms = latest.rms;
          lane.peak = latest.peak;
          lane.maxPeak = pending_.sequence ? std::max(lane.maxPeak, latest.peak) : latest.peak;
        }
        pending_.sequence = sequence_;
      }
    }
    if (pending_.sequence && !guard_.test_and_set(std::memory_order_acquire)) {
      publishPending();
      guard_.clear(std::memory_order_release);
    }
  }

  // Called once by the performer after it has left the audio scheduling policy.
  void finish() {
    acquireGuard();
    publishPending();
    guard_.clear(std::memory_order_release);
    taps_.retire();
  }

  // Serialized by the lifecycle owner. Repeating an ack replays a response
  // that was lost. Acknowledging the current receipt advances to accumulated data.
  const Frame *read(uint64_t ack) {
    if (inFlight_.sequence && ack == inFlight_.sequence) {
      acknowledged_ = ack;
      inFlight_.sequence = 0;
    }
    if (ack != acknowledged_) return nullptr;
    if (!inFlight_.sequence) {
      acquireGuard();
      std::swap(inFlight_, published_);
      guard_.clear(std::memory_order_release);
    }
    return &inFlight_;
  }

private:
  bool readTaps() {
    for (size_t i = 0; i < observation_.size(); ++i) {
      auto &lane = observation_[i];
      if (!taps_.read(i, lane.rms, lane.peak)) return false;
    }
    return true;
  }

  void acquireGuard() {
    while (guard_.test_and_set(std::memory_order_acquire))
      std::this_thread::yield();
  }

  void publishPending() {
    if (!pending_.sequence) return;
    if (published_.sequence) {
      for (size_t i = 0; i < pending_.lanes.size(); ++i) {
        pending_.lanes[i].maxPeak = std::max(pending_.lanes[i].maxPeak, published_.lanes[i].maxPeak);
      }
    }
    std::swap(published_, pending_);
    pending_.sequence = 0;
  }

  MeterTaps taps_;
  std::vector<Lane> observation_;
  Frame pending_;
  Frame published_;
  Frame inFlight_;
  uint64_t sequence_ = 0;
  uint64_t acknowledged_ = 0;
  std::atomic_flag guard_ = ATOMIC_FLAG_INIT;
};

} // namespace blue
