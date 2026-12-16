#pragma once

#include <array>
#include <atomic>
#include <cstdint>
#include <memory>
#include <optional>

namespace blue {

// One control producer and one performance consumer. Publish acknowledgments
// and old ownership in the same slot, so neither can be lost at adoption.
template <typename Candidate>
class RuntimeScorePublication {
public:
  enum class Adoption { Empty, Deferred, Applied, Rejected };

  struct Result {
    uint64_t revision;
    uint64_t frame;
    bool applied;
  };

  bool enqueue(std::unique_ptr<const Candidate> &candidate) noexcept {
    if (!candidate || pendingReady_.load(std::memory_order_acquire)) {
      return false;
    }
    pending_ = std::move(candidate);
    pendingReady_.store(true, std::memory_order_release);
    return true;
  }

  // May change dependent performance state only when invoked and returning
  // true. In that case the pending candidate becomes active in the same block.
  template <typename Adopt>
  Adoption adopt(uint64_t frame, Adopt adoptCandidate) noexcept {
    return adoptWhen(frame, [](const Candidate &) { return true; }, adoptCandidate);
  }

  template <typename Ready, typename Adopt>
  Adoption adoptWhen(uint64_t frame, Ready ready, Adopt adoptCandidate) noexcept {
    if (!pendingReady_.load(std::memory_order_acquire)) {
      return Adoption::Empty;
    }
    if (!ready(*pending_)) return Adoption::Deferred;
    const auto write = resultWrite_.load(std::memory_order_relaxed);
    if (write - resultRead_.load(std::memory_order_acquire) == completed_.size()) {
      return Adoption::Deferred;
    }
    auto &completion = completed_[write % completed_.size()];
    const bool applied = adoptCandidate(*pending_, active_.get());
    completion.result = {pending_->revision, frame, applied};
    if (applied) {
      completion.retired = std::move(active_);
      active_ = std::move(pending_);
    } else {
      completion.retired = std::move(pending_);
    }
    pendingReady_.store(false, std::memory_order_release);
    resultWrite_.store(write + 1, std::memory_order_release);
    return applied ? Adoption::Applied : Adoption::Rejected;
  }

  std::optional<Result> reclaim() noexcept {
    const auto read = resultRead_.load(std::memory_order_relaxed);
    if (read == resultWrite_.load(std::memory_order_acquire)) {
      return std::nullopt;
    }
    auto &completion = completed_[read % completed_.size()];
    const auto result = completion.result;
    completion.retired.reset();
    resultRead_.store(read + 1, std::memory_order_release);
    return result;
  }

  const Candidate *active() const noexcept { return active_.get(); }
  // Safe only when both the control publisher and the performer are quiescent.
  const Candidate *pendingWhileParked() const noexcept {
    return pendingReady_.load(std::memory_order_relaxed) ? pending_.get() : nullptr;
  }

private:
  struct Completion {
    Result result{};
    std::unique_ptr<const Candidate> retired;
  };

  std::unique_ptr<const Candidate> pending_;
  std::unique_ptr<const Candidate> active_;
  std::array<Completion, 2> completed_;
  alignas(64) std::atomic<bool> pendingReady_{false};
  alignas(64) std::atomic<uint64_t> resultWrite_{0};
  alignas(64) std::atomic<uint64_t> resultRead_{0};
};

} // namespace blue
