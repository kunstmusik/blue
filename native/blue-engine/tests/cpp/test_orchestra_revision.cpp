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

const OrchestraRevisionPublication::Claim *claimNow(OrchestraRevisionPublication &publication,
                                                     OrchestraFences fences, uint64_t frame, uint32_t order) {
  const auto *candidate = publication.probe(fences, frame, order);
  return candidate && publication.confirmClaim(true, 0) ? candidate : nullptr;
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
  const auto *claimed = claimNow(publication, initial, 0, 2);
  require(claimed && claimed->address == 65 && !claimNow(publication, initial, 0, 3),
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
  require(!claimNow(publication, {initial.score + 1, initial.mixer}, 64, 0) &&
              publication.inspect(proposed, initial).outcome == Outcome::Stale,
          "A Score revision passed a stale source claim");
  proposed = request(3, 1);
  publication.prepare(proposed, initial);
  require(settled(publication, proposed).outcome == Outcome::Ready &&
              publication.submit(proposed, initial).outcome == Outcome::Submitted &&
              claimNow(publication, initial, 128, 0) && publication.completeBlock(false) == 0 &&
              publication.inspect(proposed, initial).outcome == Outcome::Fault,
          "A real host fault must not look like applied audio");
}

void proveDeferredClaims() {
  unsigned released = 0, compiled = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &) {
    ++compiled;
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  }, [&](uint32_t) { ++released; });
  const auto blocked = [&](uint64_t id) {
    const auto intent = request(id);
    publication.prepare(intent, initial);
    require(settled(publication, intent).outcome == Outcome::Ready &&
                publication.submit(intent, initial).outcome == Outcome::Submitted &&
                publication.probe(initial, 0, 1) && !publication.confirmClaim(false, 128) &&
                !publication.changingBlock() && !publication.completeBlock(true) &&
                publication.inspect(intent, initial).outcome == Outcome::Submitted,
            "A blocked claim must remain submitted without consuming a revision");
    return intent;
  };
  const auto stopped = blocked(1);
  publication.invalidate();
  require(publication.inspect(stopped, initial).outcome == Outcome::Cancelled && released == 1,
          "Stop must release a deferred reservation once");
  for (const bool ordered : {true, false}) {
    const auto intent = blocked(released + 1);
    const auto prior = released;
    require(publication.probe(initial, 64, 1) &&
                publication.cancel(intent, initial).outcome == Outcome::Pending && released == prior &&
                !publication.confirmClaim(ordered, 128) && !publication.completeBlock(true) &&
                publication.inspect(intent, initial).outcome == Outcome::Cancelled && released == prior + 1,
            "A cancel during the order check must prevent adoption and await the reader");
  }
  const auto changed = blocked(4);
  require(!publication.probe({initial.score, initial.mixer + 1}, 64, 1) &&
              publication.inspect(changed, initial).outcome == Outcome::Stale && released == 4,
          "A deferred reservation must recheck the mixer fence");
  const auto expired = blocked(5);
  require(publication.probe(initial, 64, 1) && !publication.confirmClaim(false, 128) &&
              publication.probe(initial, 128, 1) && !publication.confirmClaim(false, 128),
          "A held note must preserve the frame limit across blocks");
  const auto failure = publication.inspect(expired, initial);
  require(failure.outcome == Outcome::Stale && failure.detail == OrchestraLeaseBusy &&
              released == 5 && compiled == 5 && publication.appliedRevision() == 0,
          "A sustained conflict must expire without recompilation or a false success");
}

void proveLargeRetryBodiesExpire() {
  unsigned compiles = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &) {
    ++compiles;
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  });
  auto first = request(1);
  first.source.resize(OrchestraMaxCompiledBytes / 2 + 1, ' ');
  auto second = request(2);
  second.source.resize(first.source.size(), ' ');
  const auto cancelPrepared = [&](const auto &proposal) {
    require(publication.prepare(proposal, initial).outcome == Outcome::Pending &&
                settled(publication, proposal).outcome == Outcome::Ready &&
                publication.cancel(proposal, initial).outcome == Outcome::Cancelled,
            "Could not prepare and cancel a large source");
  };
  cancelPrepared(first);
  require(publication.prepare(first, initial).outcome == Outcome::Cancelled && compiles == 1,
          "Identical retry did not recover the retained large body's receipt");
  cancelPrepared(second);
  require(publication.inspect(first, initial).outcome == Outcome::Gap &&
              publication.prepare(first, initial).outcome == Outcome::Gap && compiles == 2,
          "Retrying an evicted large body must report a gap without preparing it again");
  require(publication.prepare(second, initial).outcome == Outcome::Cancelled,
          "The newest receipt must remain available for exact retry");
}

void proveStructuralClaims() {
  unsigned prepared = 0, released = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &intent) {
    ++prepared;
    if (intent.operations.back().kind == OrchestraOperationKind::Withdraw)
      return OrchestraPreparation{Outcome::Ready, 0, {}};
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  }, [&](uint32_t address) { if (address == 65) ++released; });
  auto retire = request(1);
  retire.target = 0;
  retire.source.clear();
  retire.operations.push_back({OrchestraOperationKind::Withdraw, 7, 40001});
  require(publication.prepare(retire, initial).outcome == Outcome::Pending &&
              settled(publication, retire).outcome == Outcome::Ready &&
              publication.submit(retire, initial).outcome == Outcome::Submitted,
          "Withdrawing an owner must prepare without a private compile address");
  const auto *claim = claimNow(publication, initial, 64, 1);
  require(claim && claim->address == 0 && claim->withdrawTarget == 7 && claim->ownerKey == 40001 &&
              publication.completeBlock(true) == retire.requestId,
          "A withdrawal needs an exact owner and independent release boundary");

  auto move = request(2, 1);
  move.target = 0;
  move.source.clear();
  move.operations = {{OrchestraOperationKind::Withdraw, 7, 40001},
                     {OrchestraOperationKind::Install, 8, 40001, 0, 2, 8, "aSig = 0\noutc aSig, aSig"}};
  require(publication.prepare(move, initial).outcome == Outcome::Pending &&
              settled(publication, move).outcome == Outcome::Ready,
          "Renumber did not prepare as one fenced transaction");
  auto wrongOwner = move;
  wrongOwner.operations[0].ownerKey++;
  require(publication.prepare(wrongOwner, initial).outcome == Outcome::Invalid,
          "Retransmission changed the accepted owner under the same token");
  require(publication.submit(move, initial).outcome == Outcome::Submitted,
          "The renumber transaction was not submitted");
  const auto *renumber = claimNow(publication, initial, 128, 1);
  require(renumber && renumber->withdrawTarget == 7 && renumber->target == 8 &&
              renumber->ownerKey == 40001 && renumber->address == 65,
          "The claimant did not receive both owner changes together");
  publication.refuseClaim();
  require(publication.inspect(move, initial).outcome == Outcome::Unsupported &&
              publication.status(initial).appliedRevision == 1 && prepared == 2 && released == 1,
          "A refused transaction consumed a revision or retained a private address");
}

void proveRollbackAndConcurrentPublication() {
  OrchestraRevisionPublication publication(11, 27, [](const auto &) {
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  });
  const auto install = [&](const OrchestraRevisionRequest &intent) {
    require(publication.prepare(intent, initial).outcome == Outcome::Pending &&
                settled(publication, intent).outcome == Outcome::Ready &&
                publication.submit(intent, initial).outcome == Outcome::Submitted &&
                claimNow(publication, initial, 64, 1),
            "Could not claim the replacement body");
  };
  const auto original = request(1);
  install(original);
  require(publication.completeBlock(true) == 1, "Could not publish the original replacement");
  const auto concurrent = request(2, 1);
  install(concurrent);
  publication.reportInitializationFailure(original.requestId, 1, 64);
  require(publication.completeBlock(true) == concurrent.requestId &&
              publication.inspect(concurrent, initial).appliedRevision == 2,
          "A concurrent replacement must retain its own revision receipt");
  const auto observed = publication.status(initial, 0);
  require(observed.appliedRevision == 3 && observed.initializationFailure &&
              observed.initializationFailure->requestId == original.requestId &&
              !publication.status(initial, 1).initializationFailure,
          "The rolled back definition needs a new map revision and one scoped failure receipt");
  const auto failingAtClaim = request(3, 3);
  install(failingAtClaim);
  publication.reportInitializationFailure(failingAtClaim.requestId, 1, 128);
  require(publication.completeBlock(true) == 0 &&
              publication.inspect(failingAtClaim, initial).outcome == Outcome::PreparationFailure &&
              publication.status(initial, 1).appliedRevision == 3,
          "Failure before confirmation must not consume a map revision or report success");
}

void proveColdSourceWaitsForEffectCompiler() {
  std::mutex compilerAccess;
  std::unique_lock<std::mutex> coldEffect(compilerAccess);
  std::mutex observation;
  std::condition_variable waiting;
  bool reachedCompiler = false;
  bool sourceCompiled = false;
  unsigned released = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &) {
    {
      std::lock_guard<std::mutex> lock(observation);
      reachedCompiler = true;
    }
    waiting.notify_one();
    std::lock_guard<std::mutex> compiler(compilerAccess);
    sourceCompiled = true;
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  }, [&](uint32_t address) {
    if (address == 65) ++released;
  });

  auto cold = request(1);
  cold.target = 0;
  cold.source.clear();
  cold.operations = {{OrchestraOperationKind::Install, 8, 40001, 0, 1, 8, "aTone = 0\noutc aTone, aTone"}};
  const auto started = publication.prepare(cold, initial);
  bool waitingOnEffect;
  {
    std::unique_lock<std::mutex> lock(observation);
    waitingOnEffect = waiting.wait_for(lock, std::chrono::seconds(2), [&] { return reachedCompiler; });
  }
  const auto before = publication.inspect(cold, initial);
  const auto contender = publication.prepare(request(2), initial);
  const auto cancel = publication.cancel(cold, initial);
  const auto *claim = claimNow(publication, initial, 64, 1);
  coldEffect.unlock();
  publication.joinCompiler();
  require(started.outcome == Outcome::Pending && waitingOnEffect &&
              before.outcome == Outcome::Pending && contender.outcome == Outcome::Capacity &&
              cancel.outcome == Outcome::Pending && !claim && sourceCompiled && released == 1 &&
              publication.inspect(cold, initial).outcome == Outcome::Cancelled,
          "A cold effect holding compiler access must not expose its waiting source or block control operations");
  const auto retry = request(3);
  require(publication.prepare(retry, initial).outcome == Outcome::Pending &&
              settled(publication, retry).outcome == Outcome::Ready,
          "An edit after contention should enter an available compiler normally");
}

void proveCancellationAndExpiry() {
  std::mutex lock;
  std::condition_variable compiler;
  bool release = false, entered = false;
  unsigned released = 0;
  OrchestraRevisionPublication publication(11, 27, [&](const auto &intent) {
    if (intent.requestId == 1) {
      std::unique_lock<std::mutex> guarded(lock);
      entered = true;
      compiler.notify_one();
      compiler.wait(guarded, [&] { return release; });
    }
    return OrchestraPreparation{Outcome::Ready, 65, {}};
  }, [&](uint32_t address) {
    require(address == 65, "Incorrect cancelled address");
    ++released;
  });
  auto proposed = request(1);
  publication.prepare(proposed, initial);
  bool started;
  {
    std::unique_lock<std::mutex> guarded(lock);
    started = compiler.wait_for(guarded, std::chrono::seconds(3), [&] { return entered; });
  }
  const auto cancelled = publication.cancel(proposed, initial).outcome;
  const auto *claimed = claimNow(publication, initial, 64, 0);
  {
    std::lock_guard<std::mutex> guarded(lock);
    release = true;
  }
  compiler.notify_one();
  publication.joinCompiler();
  require(started, "Preparation worker never entered the compiler");
  require(cancelled == Outcome::Pending && !claimed,
          "Cancellation while the compiler is blocked must prevent claiming the source");
  require(publication.inspect(proposed, initial).outcome == Outcome::Cancelled && released == 1,
          "A cancellation racing a successful compile must return its address");
  require(publication.prepare(proposed, initial).outcome == Outcome::Cancelled,
          "Old preparation must retain the terminal outcome");
  auto stale = request(2);
  ++stale.generation;
  require(publication.prepare(stale, initial).outcome == Outcome::Stale,
          "A stale generation must fail before compiler admission");
  for (uint64_t token = 2; token <= OrchestraMaxReceipts + 2; ++token) {
    auto current = request(token);
    publication.prepare(current, initial);
    require(settled(publication, current).outcome == Outcome::Ready,
            "A prepared source was unavailable after an earlier cancellation");
    if (token % 2 == 0) {
      require(publication.submit(current, initial).outcome == Outcome::Submitted,
              "A prepared source could not be submitted");
      publication.invalidate(); // Stop can invalidate submitted work before the next block.
    } else {
      require(publication.cancel(current, initial).outcome == Outcome::Cancelled,
              "A prepared source could not be cancelled");
    }
    require(publication.inspect(current, initial).outcome == Outcome::Cancelled && released == token,
            "Each unpublished revision must return its address exactly once");
  }
  require(publication.inspect(proposed, initial).outcome == Outcome::Gap,
          "Disposed evidence must report a gap explicitly");
  auto final = request(OrchestraMaxReceipts + 3);
  publication.prepare(final, initial);
  publication.end();
  publication.joinCompiler();
  require(publication.inspect(final, initial).outcome == Outcome::SessionEnded &&
              !claimNow(publication, initial, 192, 0),
          "A stopped generation must invalidate prepared work");
}
} // namespace

int main() {
  try {
    proveClaimAndRetry();
    proveDeferredClaims();
    proveLargeRetryBodiesExpire();
    proveStructuralClaims();
    proveRollbackAndConcurrentPublication();
    proveColdSourceWaitsForEffectCompiler();
    proveCancellationAndExpiry();
    return EXIT_SUCCESS;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return EXIT_FAILURE;
  }
}
