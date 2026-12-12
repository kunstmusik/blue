#include "engine/OrchestraRevisionPublication.h"

#include <chrono>
#include <condition_variable>
#include <cstdlib>
#include <iostream>
#include <mutex>
#include <stdexcept>
#include <thread>

namespace {
using namespace blue;
using Outcome = OrchestraOutcome;
constexpr OrchestraFences initial{7, 3};

void require(bool condition, const char *description) {
  if (!condition) throw std::runtime_error(description);
}

OrchestraRevisionRequest request(uint64_t token, uint64_t base = 0) {
  OrchestraRevisionRequest result;
  result.sessionId = 11;
  result.generation = 27;
  result.requestId = token;
  result.desiredRevision = token * 2;
  result.baseRevision = base;
  result.scoreRevision = initial.score;
  result.mixerRevision = initial.mixer;
  result.ownerKey = result.route = result.target = 1;
  result.definition = token;
  result.source = "aSignal = 0.125\noutc aSignal, aSignal";
  return result;
}

OrchestraRevisionReceipt settled(OrchestraRevisionPublication &publication,
                                  const OrchestraRevisionRequest &intent) {
  const auto expire = std::chrono::steady_clock::now() + std::chrono::seconds(3);
  do {
    auto current = publication.inspect(intent, initial);
    if (current.outcome != Outcome::Pending) return current;
    std::this_thread::yield();
  } while (std::chrono::steady_clock::now() < expire);
  throw std::runtime_error("Preparation never reached its next state");
}

void proveClaimAndRetry() {
  unsigned compiles = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &) {
    ++compiles;
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  });
  auto proposed = request(1);
  require(publication.prepare(proposed, initial).outcome == Outcome::Pending,
          "Prepare must submit privately");
  require(settled(publication, proposed).outcome == Outcome::Ready,
          "Prepared source never became ready");
  require(publication.prepare(proposed, initial).outcome == Outcome::Ready && compiles == 1,
          "Identical prepare retransmission compiled twice");
  auto changed = proposed;
  changed.source += "\n; changed";
  require(publication.prepare(changed, initial).outcome == Outcome::Invalid,
          "One token accepted two bodies");
  require(publication.submit(proposed, initial).outcome == Outcome::Submitted,
          "Ready candidate could not be published");
  const auto *claimed = publication.claim(initial, 0, 2);
  require(claimed && claimed->address == 65 && !publication.claim(initial, 0, 3),
          "A submitted source must be claimed once");
  require(publication.cancel(proposed, initial).outcome == Outcome::Submitted,
          "Cancellation after the claim rewrote the outcome");
  require(publication.completeBlock(true) == proposed.requestId,
          "The successful audio block did not emit a receipt");
  const auto actual = publication.inspect(proposed, initial);
  require(actual.outcome == Outcome::Applied && actual.frame == 0 && actual.order == 2 &&
              actual.appliedRevision == 1 && actual.scoreRevision == initial.score &&
              actual.mixerRevision == initial.mixer,
          "Inspect must recover frame zero, order and independently advancing revision");
  require(publication.submit(proposed, initial).outcome == Outcome::Applied,
          "Retransmitting Publish after a lost result must recover the same result");
  proposed = request(2, 1);
  publication.prepare(proposed, initial);
  require(settled(publication, proposed).outcome == Outcome::Ready &&
              publication.submit(proposed, initial).outcome == Outcome::Submitted,
          "Second private source was not prepared");
  require(!publication.claim({initial.score + 1, initial.mixer}, 64, 0) &&
              publication.inspect(proposed, initial).outcome == Outcome::Stale,
          "A Score revision passed a stale source claim");
  proposed = request(3, 1);
  publication.prepare(proposed, initial);
  require(settled(publication, proposed).outcome == Outcome::Ready &&
              publication.submit(proposed, initial).outcome == Outcome::Submitted &&
              publication.claim(initial, 128, 0) && publication.completeBlock(false) == 0 &&
              publication.inspect(proposed, initial).outcome == Outcome::Fault,
          "A real host fault must not look like applied audio");
}

void proveCancellationAndExpiry() {
  std::mutex lock;
  std::condition_variable compiler;
  bool release = false, entered = false;
  unsigned quarantines = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &intent) {
    if (intent.requestId == 1) {
      std::unique_lock<std::mutex> guarded(lock);
      entered = true;
      compiler.notify_one();
      compiler.wait(guarded, [&] { return release; });
    }
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  }, [&](uint32_t address, bool quarantine) {
    require(address == 65, "Incorrect cancelled address");
    if (quarantine) ++quarantines;
  });
  auto proposed = request(1);
  publication.prepare(proposed, initial);
  bool started;
  {
    std::unique_lock<std::mutex> guarded(lock);
    started = compiler.wait_for(guarded, std::chrono::seconds(3), [&] { return entered; });
  }
  const auto cancelled = publication.cancel(proposed, initial).outcome;
  const auto *claimed = publication.claim(initial, 64, 0);
  {
    std::lock_guard<std::mutex> guarded(lock);
    release = true;
  }
  compiler.notify_one();
  publication.joinCompiler();
  require(started, "Preparation worker never entered the compiler");
  require(cancelled == Outcome::Pending && !claimed,
          "Cancellation while the compiler is blocked must prevent claiming the source");
  require(publication.inspect(proposed, initial).outcome == Outcome::Cancelled && quarantines == 1,
          "A cancelled preparation must quarantine its compiled address");
  require(publication.prepare(proposed, initial).outcome == Outcome::Cancelled,
          "Old preparation must retain the terminal outcome");
  auto stale = request(2);
  ++stale.generation;
  require(publication.prepare(stale, initial).outcome == Outcome::Stale,
          "A stale generation must fail before compiler admission");
  for (uint64_t token = 2; token <= OrchestraMaxReceipts + 2; ++token) {
    auto current = request(token);
    publication.prepare(current, initial);
    require(settled(publication, current).outcome == Outcome::Ready &&
                publication.cancel(current, initial).outcome == Outcome::Cancelled,
            "A prepared source could not be cancelled");
  }
  require(publication.inspect(proposed, initial).outcome == Outcome::Gap,
          "Disposed evidence must report a gap explicitly");
  auto final = request(OrchestraMaxReceipts + 3);
  publication.prepare(final, initial);
  publication.end();
  publication.joinCompiler();
  require(publication.inspect(final, initial).outcome == Outcome::SessionEnded &&
              !publication.claim(initial, 192, 0),
          "A stopped generation must invalidate prepared work");
}
} // namespace

int main() {
  try {
    proveClaimAndRetry();
    proveCancellationAndExpiry();
    return EXIT_SUCCESS;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return EXIT_FAILURE;
  }
}
