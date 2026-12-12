#pragma once

#include "../protocol/OrchestraRevisionProtocol.h"

#include <atomic>
#include <deque>
#include <functional>
#include <mutex>
#include <thread>

namespace blue {

struct OrchestraFences {
  uint64_t score = 0;
  uint64_t mixer = 0;
  bool changing = false;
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
  using Release = std::function<void(uint32_t, bool quarantine)>;

  OrchestraRevisionPublication(uint64_t sessionId, uint64_t generation, Compile compile,
                                Release release = {});
  ~OrchestraRevisionPublication();

  OrchestraRevisionReceipt status(OrchestraFences observed);
  OrchestraRevisionReceipt prepare(OrchestraRevisionRequest intent, OrchestraFences observed);
  OrchestraRevisionReceipt submit(const OrchestraRevisionRequest &intent, OrchestraFences observed);
  OrchestraRevisionReceipt cancel(const OrchestraRevisionRequest &intent, OrchestraFences observed);
  OrchestraRevisionReceipt inspect(const OrchestraRevisionRequest &intent, OrchestraFences observed);

  struct Claim {
    uint32_t target = 0;
    uint32_t address = 0;
  };
  const Claim *claim(OrchestraFences observed, uint64_t frame, uint32_t order) noexcept;
  void refuseClaim() noexcept;
  uint64_t completeBlock(bool performed) noexcept;
  void invalidate() noexcept;
  void end() noexcept;
  void joinCompiler(); // After leaving the audio scheduling policy, before Csound reset.

private:
  enum class Phase { Idle, Preparing, Cancelling, Ready, Submitted, Claimed, Finalizing, Done };
  struct History {
    OrchestraRevisionRequest request;
    OrchestraRevisionReceipt receipt;
  };
  void compile();
  void drain();
  bool owns(const OrchestraRevisionRequest &intent) const noexcept;
  bool guards(const OrchestraRevisionRequest &intent, OrchestraFences observed) const noexcept;
  void finish(OrchestraOutcome outcome) noexcept;
  void release(uint32_t address, bool quarantine) noexcept;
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
  uint64_t frame_ = 0;
  uint32_t order_ = 0;
  uint64_t highWater_ = 0;
  std::deque<History> history_;
  std::mutex workerLock_;
  std::thread worker_;
};

} // namespace blue
