#include "engine/RuntimeScorePublication.h"

#include <atomic>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <thread>

namespace {

void require(bool condition, const char *message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

struct Candidate {
  uint64_t revision;
  uint64_t predecessor;
  unsigned &destroyed;

  Candidate(uint64_t revision, uint64_t predecessor, unsigned &destroyed)
      : revision(revision), predecessor(predecessor), destroyed(destroyed) {}

  ~Candidate() { ++destroyed; }
};

void testPublicationAndRetirement() {
  using Publication = blue::RuntimeScorePublication<Candidate>;
  unsigned destroyed = 0;
  Publication publication;
  auto submit = [&](uint64_t revision, uint64_t predecessor) {
    auto candidate = std::make_unique<const Candidate>(revision, predecessor, destroyed);
    return publication.enqueue(candidate);
  };
  auto validate = [](const Candidate &candidate, const Candidate *active) {
    return candidate.predecessor == (active ? active->revision : 0);
  };

  require(submit(1, 0), "first candidate admitted");
  auto extra = std::make_unique<const Candidate>(2, 1, destroyed);
  require(!publication.enqueue(extra) && extra, "pending slot must not be overwritten");
  require(publication.adopt(64, validate) == Publication::Adoption::Applied,
          "first snapshot applied");
  require(submit(2, 1), "replacement admitted");
  require(publication.adopt(128, validate) == Publication::Adoption::Applied,
          "matching replacement applied");
  require(submit(3, 1), "candidate with stale predecessor sent for boundary validation");
  require(publication.adopt(192, validate) == Publication::Adoption::Deferred,
          "do not adopt or reject without space for result and retirement");
  require(publication.active()->revision == 2 && destroyed == 0,
          "retain prior revision and leave destruction to control side");

  const auto first = publication.reclaim();
  require(first && first->revision == 1 && first->frame == 64 && first->applied,
          "first acknowledgement retains the actual boundary");
  require(publication.adopt(256, validate) == Publication::Adoption::Rejected,
          "stale predecessor must be rejected when capacity returns");
  require(publication.active()->revision == 2 && destroyed == 0,
          "rejection leaves the previous revision in place");
  const auto second = publication.reclaim();
  require(second && second->revision == 2 && second->frame == 128 && second->applied,
          "acknowledgements remain in order");
  require(destroyed == 1, "control thread reclaims the replaced snapshot");
  const auto third = publication.reclaim();
  require(third && third->revision == 3 && third->frame == 256 && !third->applied,
          "rejection is a retained result");
  require(destroyed == 2, "control thread reclaims the rejected snapshot");
  require(!publication.reclaim(), "reclaim has drained all results");
}

void testReclaimObservingCompletionAllowsImmediateEnqueue() {
  using Publication = blue::RuntimeScorePublication<Candidate>;
  constexpr uint64_t kIterations = 5000;
  unsigned destroyed = 0;
  Publication publication;
  std::atomic<bool> done{false};

  std::thread consumer([&] {
    uint64_t applied = 0;
    while (applied < kIterations) {
      const auto adoption = publication.adopt(
          applied * 64, [](const Candidate &candidate, const Candidate *active) {
            return candidate.predecessor == (active ? active->revision : 0);
          });
      if (adoption == Publication::Adoption::Applied) {
        ++applied;
      } else if (adoption == Publication::Adoption::Rejected) {
        throw std::runtime_error("unexpected candidate rejection in handoff test");
      }
    }
    done.store(true, std::memory_order_release);
  });

  auto first = std::make_unique<const Candidate>(1, 0, destroyed);
  require(publication.enqueue(first), "initial enqueue must succeed");
  for (uint64_t rev = 2; rev <= kIterations; ++rev) {
    while (true) {
      if (const auto result = publication.reclaim()) {
        require(result->applied && result->revision == rev - 1,
                "reclaim must observe previous revision in order");
        break;
      }
    }
    auto next = std::make_unique<const Candidate>(rev, rev - 1, destroyed);
    require(publication.enqueue(next),
            "enqueue immediately after reclaim must not observe stale pendingReady_");
  }
  while (!publication.reclaim()) {
  }
  consumer.join();
  require(done.load(std::memory_order_acquire), "consumer completed all revisions");
  require(destroyed == kIterations - 1, "all replaced candidates reclaimed on control thread");
}

} // namespace

int main() {
  try {
    testPublicationAndRetirement();
    testReclaimObservingCompletionAllowsImmediateEnqueue();
    return 0;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
