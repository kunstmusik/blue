#include "OrchestraRevisionPublication.h"

#include <algorithm>
#include <system_error>
#include <tuple>
#include <utility>

namespace blue {
namespace {
using Outcome = OrchestraOutcome;

bool sameFence(const OrchestraRevisionRequest &a, const OrchestraRevisionRequest &b) noexcept {
  return std::tie(a.sessionId, a.generation, a.requestId, a.desiredRevision, a.baseRevision,
                  a.scoreRevision, a.mixerRevision) ==
         std::tie(b.sessionId, b.generation, b.requestId, b.desiredRevision, b.baseRevision,
                  b.scoreRevision, b.mixerRevision);
}

bool sameRequest(const OrchestraRevisionRequest &a, const OrchestraRevisionRequest &b,
                 bool includeBody) noexcept {
  return sameFence(a, b) &&
      (!includeBody || std::tie(a.ownerKey, a.target, a.definition, a.route, a.source, a.operations) ==
                         std::tie(b.ownerKey, b.target, b.definition, b.route, b.source, b.operations));
}

size_t sourceBytes(const OrchestraRevisionRequest &request) noexcept {
  return request.operations.empty() ? request.source.size() : request.operations.back().source.size();
}
} // namespace

OrchestraRevisionPublication::OrchestraRevisionPublication(
    uint64_t sessionId, uint64_t generation, Compile compile, Release release)
    : sessionId_(sessionId), generation_(generation), compile_(std::move(compile)),
      release_(std::move(release)) {}

OrchestraRevisionPublication::~OrchestraRevisionPublication() {
  end();
  joinCompiler();
}

bool OrchestraRevisionPublication::owns(const OrchestraRevisionRequest &intent) const noexcept {
  return intent.sessionId == sessionId_ && intent.generation == generation_;
}

bool OrchestraRevisionPublication::guards(const OrchestraRevisionRequest &intent,
                                          OrchestraFences observed) const noexcept {
  return !observed.changing && intent.scoreRevision == observed.score &&
      intent.mixerRevision == observed.mixer &&
      intent.baseRevision == appliedRevision_.load(std::memory_order_acquire);
}

OrchestraRevisionReceipt OrchestraRevisionPublication::receipt(
    Outcome outcome, uint64_t id, OrchestraFences observed) const {
  OrchestraRevisionReceipt result;
  result.sessionId = sessionId_;
  result.generation = generation_;
  result.requestId = id;
  result.appliedRevision = appliedRevision_.load(std::memory_order_acquire);
  result.scoreRevision = observed.score;
  result.mixerRevision = observed.mixer;
  result.outcome = outcome;
  if (outcome == Outcome::Stale) result.detail = "The sounding Score, mixer or Orchestra revision changed";
  else if (outcome == Outcome::Gap) result.detail = "The Orchestra receipt expired";
  return result;
}

OrchestraRevisionReceipt OrchestraRevisionPublication::current(Phase phase,
                                                               OrchestraFences observed) const {
  auto outcome = Outcome::Pending;
  switch (phase) {
  case Phase::Idle: outcome = Outcome::Invalid; break;
  case Phase::Ready: outcome = Outcome::Ready; break;
  case Phase::Submitted:
  case Phase::Checking:
  case Phase::Claimed: outcome = Outcome::Submitted; break;
  case Phase::Cancelling: outcome = closed_.load(std::memory_order_relaxed)
      ? Outcome::SessionEnded : Outcome::Pending; break;
  case Phase::Done: outcome = terminal_; break;
  default: break;
  }
  auto result = receipt(outcome, request_.requestId, observed);
  if (phase == Phase::Done) {
    result.scoreRevision = request_.scoreRevision;
    result.mixerRevision = request_.mixerRevision;
    result.frame = frame_;
    result.order = order_;
    if (outcome == Outcome::Applied) result.appliedRevision = terminalAppliedRevision_;
    if (!preparation_.detail.empty()) result.detail = preparation_.detail;
    if (claimDiagnostic_) result.detail = claimDiagnostic_;
    else if (outcome == Outcome::Unsupported && preparation_.outcome == Outcome::Ready)
      result.detail = "The expected source owner or preserved order of sounding notes changed";
  }
  return result;
}

void OrchestraRevisionPublication::drain() {
  if (phase_.load(std::memory_order_acquire) != Phase::Done) return;
  joinCompiler();
  auto result = current(Phase::Done, {request_.scoreRevision, request_.mixerRevision});
  const auto bytes = sourceBytes(request_);
  // Retry compares the exact bodies. Bound their aggregate storage even when
  // attempts were cancelled or rejected without charging the compiler budget.
  while (history_.size() == OrchestraMaxReceipts ||
         historySourceBytes_ > OrchestraMaxCompiledBytes - bytes) {
    historySourceBytes_ -= sourceBytes(history_.front().request);
    history_.pop_front();
  }
  history_.push_back({std::move(request_), std::move(result)});
  historySourceBytes_ += bytes;
  phase_.store(Phase::Idle, std::memory_order_release);
}

OrchestraRevisionReceipt OrchestraRevisionPublication::lookup(const OrchestraRevisionRequest &intent,
                                                              OrchestraFences observed,
                                                              bool includeBody) const {
  const auto phase = phase_.load(std::memory_order_acquire);
  if (phase != Phase::Idle && request_.requestId == intent.requestId)
    return sameRequest(request_, intent, includeBody) ? current(phase, observed)
        : receipt(Outcome::Invalid, intent.requestId, observed);
  for (const auto &old : history_) {
    if (old.request.requestId == intent.requestId)
      return sameRequest(old.request, intent, includeBody) ? old.receipt
          : receipt(Outcome::Invalid, intent.requestId, observed);
  }
  return receipt(intent.requestId <= highWater_ ? Outcome::Gap : Outcome::Invalid,
                 intent.requestId, observed);
}

OrchestraRevisionReceipt OrchestraRevisionPublication::status(
    OrchestraFences observed, std::optional<uint64_t> initializationAfter) {
  drain();
  OrchestraRevisionReceipt result;
  for (;;) {
    const auto preceding = rollbackPublication_.load(std::memory_order_acquire);
    if (preceding & 1) continue;
    const auto count = publishedFailures_.load(std::memory_order_acquire);
    result = receipt(closed_.load(std::memory_order_acquire) ? Outcome::SessionEnded : Outcome::Ready, 0, observed);
    result.includesInitializationFailure = initializationAfter.has_value();
    if (initializationAfter && *initializationAfter < count)
      result.initializationFailure = initializationFailures_[*initializationAfter];
    // Validate after all snapshot reads, including on weakly ordered CPUs.
    std::atomic_thread_fence(std::memory_order_acquire);
    if (rollbackPublication_.load(std::memory_order_relaxed) == preceding) return result;
  }
}

OrchestraRevisionReceipt OrchestraRevisionPublication::prepare(OrchestraRevisionRequest intent,
                                                               OrchestraFences observed) {
  drain();
  const auto id = intent.requestId;
  if (!owns(intent)) return receipt(Outcome::Stale, id, observed);
  if (closed_.load(std::memory_order_acquire)) return receipt(Outcome::SessionEnded, id, observed);
  if (id && id <= highWater_) return lookup(intent, observed, true);
  const bool valid = intent.operations.empty()
      ? intent.definition != 0 && intent.target != 0 &&
          intent.ownerKey == intent.target && intent.route == intent.target &&
          !intent.source.empty() && intent.source.size() <= OrchestraMaxCompiledBytes
      : intent.source.empty() && validOrchestraOperations(intent.operations);
  if (!id || intent.desiredRevision <= intent.baseRevision || !valid)
    return receipt(Outcome::Invalid, id, observed);
  if (!guards(intent, observed)) return receipt(Outcome::Stale, id, observed);
  if (phase_.load(std::memory_order_acquire) != Phase::Idle) {
    auto busy = receipt(Outcome::Capacity, id, observed);
    busy.detail = "A previous source preparation still owns the compiler";
    return busy;
  }
  std::lock_guard<std::mutex> lock(workerLock_);
  if (closed_.load(std::memory_order_acquire)) return receipt(Outcome::SessionEnded, id, observed);
  highWater_ = id;
  request_ = std::move(intent);
  preparation_ = {};
  claim_ = {};
  claimDiagnostic_ = nullptr;
  firstBlockedFrame_.reset();
  frame_ = 0;
  order_ = 0;
  phase_.store(Phase::Preparing, std::memory_order_release);
  try {
    worker_ = std::thread([this] { compile(); });
  } catch (const std::system_error &) {
    finish(Outcome::PreparationFailure);
    return receipt(Outcome::PreparationFailure, id, observed);
  }
  return receipt(Outcome::Pending, id, observed);
}

void OrchestraRevisionPublication::compile() {
  try {
    if (phase_.load(std::memory_order_acquire) == Phase::Preparing &&
        !closed_.load(std::memory_order_acquire)) preparation_ = compile_(request_);
    else preparation_.outcome = closed_.load(std::memory_order_acquire)
        ? Outcome::SessionEnded : Outcome::Cancelled;
  } catch (...) {
    preparation_ = {};
  }
  if (request_.operations.empty()) {
    claim_ = {request_.target, preparation_.address, 0, request_.ownerKey, request_.ownerKey};
  } else {
    for (const auto &operation : request_.operations) {
      claim_.ownerKey = operation.ownerKey;
      if (operation.kind == OrchestraOperationKind::Withdraw) {
        claim_.withdrawTarget = operation.target;
      } else {
        claim_.target = operation.target;
        claim_.address = preparation_.address;
        claim_.expectedOwnerKey = operation.expectedOwnerKey;
      }
    }
  }
  claim_.requestId = request_.requestId;
  auto expected = Phase::Preparing;
  const bool good = preparation_.outcome == Outcome::Ready &&
      ((claim_.target && claim_.address) || (!claim_.target && claim_.withdrawTarget));
  if (phase_.compare_exchange_strong(expected, good ? Phase::Ready : Phase::Finalizing,
                                      std::memory_order_acq_rel)) {
    if (!good) finish(preparation_.outcome == Outcome::Ready ? Outcome::PreparationFailure
                                                           : preparation_.outcome);
  } else {
    // The compiler keeps uncertain templates quarantined. A returned address
    // was checked and never published, so it can be compiled again.
    release(preparation_.address);
    finish(closed_.load(std::memory_order_acquire) ? Outcome::SessionEnded : Outcome::Cancelled);
  }
}

OrchestraRevisionReceipt OrchestraRevisionPublication::submit(const OrchestraRevisionRequest &intent,
                                                               OrchestraFences observed) {
  drain();
  if (!owns(intent)) return receipt(Outcome::Stale, intent.requestId, observed);
  const auto old = lookup(intent, observed, false);
  if (old.outcome != Outcome::Ready) return old;
  if (!guards(intent, observed)) {
    auto phase = Phase::Ready;
    if (phase_.compare_exchange_strong(phase, Phase::Finalizing, std::memory_order_acq_rel)) {
      release(preparation_.address);
      finish(Outcome::Stale);
    }
    return lookup(intent, observed, false);
  }
  auto phase = Phase::Ready;
  if (phase_.compare_exchange_strong(phase, Phase::Submitted, std::memory_order_acq_rel))
    return receipt(Outcome::Submitted, intent.requestId, observed);
  return lookup(intent, observed, false);
}

OrchestraRevisionReceipt OrchestraRevisionPublication::inspect(const OrchestraRevisionRequest &intent,
                                                                OrchestraFences observed) {
  drain();
  if (!owns(intent)) return receipt(Outcome::Stale, intent.requestId, observed);
  return lookup(intent, observed, false);
}

OrchestraRevisionReceipt OrchestraRevisionPublication::cancel(const OrchestraRevisionRequest &intent,
                                                               OrchestraFences observed) {
  drain();
  if (!owns(intent)) return receipt(Outcome::Stale, intent.requestId, observed);
  if (phase_.load(std::memory_order_acquire) != Phase::Idle && sameFence(request_, intent))
    invalidate();
  return lookup(intent, observed, false);
}

const OrchestraRevisionPublication::Claim *OrchestraRevisionPublication::probe(
    OrchestraFences observed, uint64_t frame, uint32_t order) noexcept {
  auto phase = Phase::Submitted;
  if (closed_.load(std::memory_order_relaxed) ||
      !phase_.compare_exchange_strong(phase, Phase::Checking, std::memory_order_acq_rel))
    return nullptr;
  if (!guards(request_, observed)) {
    if (finishCheck(Phase::Finalizing)) refuseClaim(nullptr, Outcome::Stale);
    return nullptr;
  }
  frame_ = frame;
  order_ = order;
  return &claim_;
}

bool OrchestraRevisionPublication::confirmClaim(bool ordered, uint64_t maxWaitFrames) noexcept {
  if (!ordered && !firstBlockedFrame_) firstBlockedFrame_ = frame_;
  const bool expired = !ordered && frame_ - *firstBlockedFrame_ >= maxWaitFrames;
  const auto next = ordered ? Phase::Claimed : expired ? Phase::Finalizing : Phase::Submitted;
  if (!finishCheck(next)) return false;
  if (expired) refuseClaim(OrchestraLeaseBusy, Outcome::Stale);
  return ordered;
}

bool OrchestraRevisionPublication::finishCheck(Phase next) noexcept {
  auto phase = Phase::Checking;
  if (!phase_.compare_exchange_strong(phase, next, std::memory_order_acq_rel)) {
    // Cancellation owns the decision but cannot reclaim the reservation
    // until the performer has finished reading the candidate.
    release(preparation_.address);
    finish(closed_.load(std::memory_order_acquire) ? Outcome::SessionEnded : Outcome::Cancelled);
    return false;
  }
  return true;
}

void OrchestraRevisionPublication::refuseClaim(const char *diagnostic, Outcome outcome) noexcept {
  claimDiagnostic_ = diagnostic;
  release(preparation_.address);
  finish(outcome);
}

void OrchestraRevisionPublication::reportInitializationFailure(uint64_t request, uint32_t target,
                                                                  uint64_t frame) noexcept {
  if (failuresWritten_ < initializationFailures_.size()) {
    initializationFailures_[failuresWritten_] = {failuresWritten_ + 1, request, frame, target};
    ++failuresWritten_;
  }
  if (phase_.load(std::memory_order_relaxed) == Phase::Claimed && claim_.requestId == request)
    initializationRefused_ = request;
  else ++delayedRollbacks_;
}

uint64_t OrchestraRevisionPublication::completeBlock(bool performed) noexcept {
  const bool claimed = phase_.load(std::memory_order_relaxed) == Phase::Claimed;
  const auto id = claimed ? request_.requestId : 0;
  const bool rejected = id != 0 && initializationRefused_ == id;
  const bool succeeded = claimed && performed && !rejected;
  const bool reported = rejected || delayedRollbacks_ != 0;
  if (reported) rollbackPublication_.fetch_add(1, std::memory_order_acq_rel);
  if (succeeded) terminalAppliedRevision_ = appliedRevision_.fetch_add(1, std::memory_order_release) + 1;
  if (delayedRollbacks_) appliedRevision_.fetch_add(delayedRollbacks_, std::memory_order_release);
  delayedRollbacks_ = 0;
  initializationRefused_ = 0;
  if (reported) {
    publishedFailures_.store(failuresWritten_, std::memory_order_release);
    rollbackPublication_.fetch_add(1, std::memory_order_release);
  }
  if (claimed) {
    if (rejected)
      claimDiagnostic_ = "A new note failed initialization. The previous definition was restored. See Csound output.";
    finish(!performed ? Outcome::Fault : rejected ? Outcome::PreparationFailure : Outcome::Applied);
  }
  return succeeded ? id : 0;
}

void OrchestraRevisionPublication::finish(Outcome outcome) noexcept {
  terminal_ = outcome;
  phase_.store(Phase::Done, std::memory_order_release);
}

void OrchestraRevisionPublication::release(uint32_t address) noexcept {
  if (address && release_) release_(address);
}

void OrchestraRevisionPublication::invalidate() noexcept {
  auto phase = phase_.load(std::memory_order_acquire);
  while (phase == Phase::Preparing || phase == Phase::Ready || phase == Phase::Submitted ||
         phase == Phase::Checking) {
    const bool inUse = phase == Phase::Preparing || phase == Phase::Checking;
    const auto next = inUse ? Phase::Cancelling : Phase::Finalizing;
    if (!phase_.compare_exchange_weak(phase, next, std::memory_order_acq_rel)) continue;
    if (next == Phase::Finalizing) {
      // Ready and submitted addresses have not been claimed by the performer.
      release(preparation_.address);
      finish(closed_.load(std::memory_order_acquire) ? Outcome::SessionEnded : Outcome::Cancelled);
    }
    return;
  }
}

void OrchestraRevisionPublication::end() noexcept {
  closed_.store(true, std::memory_order_release);
  invalidate();
}

void OrchestraRevisionPublication::joinCompiler() {
  std::lock_guard<std::mutex> lock(workerLock_);
  if (worker_.joinable()) worker_.join();
}

} // namespace blue
