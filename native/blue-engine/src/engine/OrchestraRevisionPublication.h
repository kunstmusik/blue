#pragma once

#include "../protocol/OrchestraRevisionProtocol.h"

#include <array>
#include <atomic>
#include <deque>
#include <functional>
#include <mutex>
#include <thread>

namespace blue {

inline constexpr char OrchestraLeaseBusy[] =
    "Waiting for sounding notes to release before replacing this source.";

struct OrchestraFences {
  uint64_t score = 0;
  uint64_t mixer = 0;
  bool changing = false;
  uint64_t appliedMixer = 0;
};

struct OrchestraPreparation {
  OrchestraOutcome outcome = OrchestraOutcome::PreparationFailure;
  uint32_t address = 0;
  std::string detail;
};

// Control owns request bodies and receipt storage. A worker prepares one inactive
// address at a time. The sole performer claims a submitted request and records
// its terminal frame after processing, with no locks, allocations or destruction.
class OrchestraRevisionPublication {
public:
  using Compile = std::function<OrchestraPreparation(const OrchestraRevisionRequest &)>;
  using Release = std::function<void(uint32_t)>;

  OrchestraRevisionPublication(uint64_t sessionId, uint64_t generation, Compile compile,
                                Release release = {});
  ~OrchestraRevisionPublication();

  OrchestraRevisionReceipt status(OrchestraFences observed, std::optional<uint64_t> initializationAfter = {});
  OrchestraRevisionReceipt prepare(OrchestraRevisionRequest intent, OrchestraFences observed);
  OrchestraRevisionReceipt submit(const OrchestraRevisionRequest &intent, OrchestraFences observed);
  OrchestraRevisionReceipt cancel(const OrchestraRevisionRequest &intent, OrchestraFences observed);
  OrchestraRevisionReceipt inspect(const OrchestraRevisionRequest &intent, OrchestraFences observed);

  struct Claim {
    uint32_t target = 0;
    uint32_t address = 0;
    uint32_t withdrawTarget = 0;
    uint64_t ownerKey = 0;
    uint64_t expectedOwnerKey = 0;
    uint64_t requestId = 0;
  };
  // Performer only. Pair every non-null probe with confirmClaim. Control can
  // still cancel during the order check, before any dispatch binding changes.
  const Claim *probe(OrchestraFences observed, uint64_t frame, uint32_t order) noexcept;
  bool confirmClaim(bool ordered, uint64_t maxWaitFrames) noexcept;
  uint64_t appliedRevision() const noexcept { return appliedRevision_.load(std::memory_order_acquire); }
  bool changingBlock() const noexcept { return phase_.load(std::memory_order_acquire) == Phase::Claimed; }
  void refuseClaim(const char *diagnostic = nullptr,
                   OrchestraOutcome outcome = OrchestraOutcome::Unsupported) noexcept;
  uint64_t completeBlock(bool performed) noexcept;
  // Appends an exact per-note initialization failure after a successful,
  // local rollback. The reader retains the lease on each record for the run.
  void reportInitializationFailure(uint64_t request, uint32_t target, uint64_t frame) noexcept;
  void invalidate() noexcept;
  void end() noexcept;
  void joinCompiler(); // After leaving the audio scheduling policy, before Csound reset.

private:
  enum class Phase { Idle, Preparing, Cancelling, Ready, Submitted, Checking, Claimed, Finalizing, Done };
  struct History {
    OrchestraRevisionRequest request;
    OrchestraRevisionReceipt receipt;
  };
  void compile();
  void drain();
  bool owns(const OrchestraRevisionRequest &intent) const noexcept;
  bool guards(const OrchestraRevisionRequest &intent, OrchestraFences observed) const noexcept;
  bool finishCheck(Phase next) noexcept;
  void finish(OrchestraOutcome outcome) noexcept;
  void release(uint32_t address) noexcept;
  OrchestraRevisionReceipt receipt(OrchestraOutcome outcome, uint64_t id,
                                     OrchestraFences observed) const;
  OrchestraRevisionReceipt current(Phase phase, OrchestraFences observed) const;
  OrchestraRevisionReceipt lookup(const OrchestraRevisionRequest &intent,
                                    OrchestraFences observed, bool includeBody) const;

  const uint64_t sessionId_;
  const uint64_t generation_;
  const Compile compile_;
  const Release release_;
  std::atomic<bool> closed_{false};
  std::atomic<Phase> phase_{Phase::Idle};
  std::atomic<uint64_t> appliedRevision_{0};
  OrchestraRevisionRequest request_;
  OrchestraPreparation preparation_;
  Claim claim_;
  OrchestraOutcome terminal_ = OrchestraOutcome::Invalid;
  const char *claimDiagnostic_ = nullptr;
  uint64_t terminalAppliedRevision_ = 0;
  std::array<OrchestraInitializationFailure, OrchestraMaxPrograms> initializationFailures_{};
  std::atomic<uint64_t> publishedFailures_{0};
  std::atomic<uint64_t> rollbackPublication_{0};
  uint64_t failuresWritten_ = 0, initializationRefused_ = 0, delayedRollbacks_ = 0;
  std::optional<uint64_t> firstBlockedFrame_;
  uint64_t frame_ = 0;
  uint32_t order_ = 0;
  uint64_t highWater_ = 0;
  std::deque<History> history_;
  size_t historySourceBytes_ = 0;
  std::mutex workerLock_;
  std::thread worker_;
};

} // namespace blue
