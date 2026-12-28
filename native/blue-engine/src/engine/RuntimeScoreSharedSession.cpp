#include "RuntimeScoreSession.h"
#include "SharedPlaybackTransaction.h"
#include "csound/StockOrchestraRevision.h"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <limits>
#include <tuple>

namespace blue {
namespace {

using Kind = RuntimeScoreSharedKind;
using Code = RuntimeScoreSharedResultCode;
using Reason = RuntimeScoreSharedReason;
using Source = RuntimeScoreSharedSourceKind;
using Transport = RuntimeScoreWireTransport;
using State = RuntimeScoreTransport::State;
using Crossing = RuntimeScoreSharedCrossing;
using TxOutcome = SharedTransactionOutcome;
using TxReason = SharedTransactionReason;
using TxAction = SharedTransactionAction;
using TxMode = SharedTransactionMode;
using TxPhase = SharedAuditionPhase;
constexpr size_t kNoAudition = SharedAuditionSlots;
constexpr size_t kMembers = RUNTIME_SCORE_MAX_CLIPS;
constexpr size_t kResults = RUNTIME_SCORE_MAX_CONTROL_RESULTS;
constexpr size_t kCommands = RUNTIME_SCORE_MAX_PENDING_CONTROLS;
constexpr size_t kStarts = RUNTIME_SCORE_MAX_DUE_EVENTS;
// Seal the producer index in the same operation that captures the final queue.
constexpr uint64_t kQueueClosed = uint64_t{1} << 63;
// Each Track may own a playing Clip, its next loop revision, and one pending Clip.
constexpr size_t kRetainedClips = RUNTIME_SCORE_MAX_VOICE_RECORDS + 3 * kMembers;

bool sameSource(const RuntimeScoreSharedSource &a, const RuntimeScoreSharedSource &b) {
  return a.kind == b.kind && a.instanceId == b.instanceId;
}

bool sameCommand(const RuntimeScoreSharedControl &a, const RuntimeScoreSharedControl &b) {
  return a.kind == b.kind && a.requiredAppliedRevision == b.requiredAppliedRevision &&
         a.runToken == b.runToken && a.positionBeat == b.positionBeat && a.boundedEndBeat == b.boundedEndBeat &&
         a.clearBoundedEnd == b.clearBoundedEnd && a.expectedPending == b.expectedPending &&
         a.grid == b.grid && a.prepared == b.prepared && a.targetCommandId == b.targetCommandId && a.trackKeys == b.trackKeys &&
         a.expectedTrackKey == b.expectedTrackKey && a.expectedClipInstance == b.expectedClipInstance &&
         (!a.loop && !b.loop || a.loop && b.loop && a.loop->enabled == b.loop->enabled &&
          a.loop->startBeat == b.loop->startBeat && a.loop->endBeat == b.loop->endBeat) &&
         (!a.crossing && !b.crossing || a.crossing && b.crossing &&
          a.crossing->beat == b.crossing->beat && a.crossing->pass == b.crossing->pass) &&
         std::equal(a.changes.begin(), a.changes.end(), b.changes.begin(), b.changes.end(),
            [](const auto &x, const auto &y) {
              return x.trackKey == y.trackKey && x.entry == y.entry &&
                     x.expectedPending == y.expectedPending && sameSource(x.source, y.source);
            });
}

Transport wireState(State state) {
  constexpr Transport values[] = {
      Transport::STOPPED, Transport::PLAYING, Transport::PAUSED, Transport::DRAINING, Transport::COMPLETED,
  };
  return values[static_cast<size_t>(state)];
}

std::optional<Crossing> crossingFor(const RuntimeScoreSharedControl &request, const RuntimeScoreTransport &clock,
                                    const std::vector<ClipLaunchGridPoint> &grid) noexcept {
  if (clock.state() != State::Playing) return std::nullopt;
  if (request.crossing) {
    const auto frame = clock.frameAt(request.crossing->beat, request.crossing->pass);
    return frame ? std::optional<Crossing>{{*request.crossing, *frame}} : std::nullopt;
  }
  using Grid = RuntimeScoreSharedGrid;
  if (request.grid == Grid::IMMEDIATE) return Crossing{{clock.positionBeat(), clock.pass()}, clock.frame()};
  const double first = clock.firstOpenBeat();
  const auto pass = clock.pass();
  const auto loop = clock.loop();
  const auto nextGrid = [&](double beat) {
    double origin = 0;
    double step = 4;
    double nextSegment = std::numeric_limits<double>::infinity();
    if (request.grid == Grid::BAR) {
      const auto next = std::upper_bound(grid.begin(), grid.end(), beat, [](double position, const auto &point) {
        return position < point.startBeat;
      });
      if (next != grid.end()) nextSegment = next->startBeat;
      if (next != grid.begin()) {
        origin = (next - 1)->startBeat;
        step = (next - 1)->intervalBeats;
      }
    } else {
      constexpr double steps[] = {0, 0, 2, 1, 0.5, 0.25};
      step = steps[static_cast<uint8_t>(request.grid)];
    }
    return std::min(origin + std::ceil((beat - origin) / step) * step, nextSegment);
  };
  auto beat = nextGrid(first);
  auto targetPass = pass;
  if (loop && beat >= loop->endBeat) {
    beat = nextGrid(loop->startBeat);
    ++targetPass;
  }
  const auto frame = clock.frameAt(beat, targetPass);
  return frame ? std::optional<Crossing>{{{beat, targetPass}, *frame}} : std::nullopt;
}

long double clipPhase(long double elapsed, long double duration) {
  return std::max(0.L, elapsed - std::floor(elapsed / duration) * duration);
}

} // namespace

struct RuntimeScoreSession::SharedState {
  struct Result {
    uint64_t identity = 0;
    Kind kind = Kind::PUBLISH;
    Code code = Code::UNAVAILABLE;
    uint64_t run = 0, revision = 0, target = 0;
    std::optional<Crossing> crossing;
    std::optional<RuntimeScoreSharedEffective> effective;
    Reason reason = Reason::NONE;
    std::array<RuntimeScoreSharedMember, kMembers> members;
    size_t memberCount = 0;

    RuntimeScoreSharedResult wire() const {
      return {identity, kind, code, run, revision, crossing, effective, reason,
              {members.begin(), members.begin() + memberCount}, target};
    }
  };

  struct Record {
    uint64_t sequence = 0;
    Result result;
    std::array<RuntimeScoreSharedRelease, kStarts> releases;
    size_t releaseCount = 0;
    std::optional<RuntimeScoreLoop> loop;
  };

  struct Track {
    uint32_t key = 0;
    RuntimeScoreSharedSource source;
    ClipCursor clip;
    std::optional<double> scoreEntry;
  };

  struct Group {
    Result result;
    std::array<ClipLaunchMode, kMembers> entries{};
    bool ready = false;
  };

  struct Request {
    RuntimeScoreSharedControl control;
    std::optional<Crossing> crossing;
    bool observedRolling = false;
  };

  struct Audition {
    std::atomic<TxPhase> phase{TxPhase::Retired};
    std::atomic<bool> adoptEnqueued{false};
    SharedTransactionHeader header;
    double startBeat = 0, endBeat = 0;
    std::string wire, privateWire, valuesWire;
    SharedTransactionPurpose purpose = SharedTransactionPurpose::Audition;
    std::unique_ptr<const PreparedRevision> revision;
    std::vector<RuntimeScorePrivateControlWrite> privateWrites;
    std::vector<RuntimeScorePrivateRebinding> privateRebindings;
    void applyPrivateEdits() noexcept {
      for (auto &write : privateWrites) {
        if (write.replacement)
          write.voice->exchangeControl(write.index, write.replacement);
        else
          write.voice->setUnautomatedValue(write.index, write.value);
      }
      for (auto &binding : privateRebindings) binding.voice->exchangeAttackDefinition(binding.definition);
    }
    uint64_t adoptionCommand = 0; // Performer only after publication.
  };

  struct TransactionCommand {
    SharedTransactionDecision request;
    size_t slot = kNoAudition;
  };

  struct SubmittedTransaction {
    SharedTransactionDecision request;
    uint64_t queueIndex = 0;
    bool projectPublication = false;
  };

  struct View {
    uint64_t nextTransaction = 0, completedProjectTransaction = 0;
    TxMode transactionMode = TxMode::Project;
    double transactionBeat = 0;
    uint64_t nextTransactionReceipt = 1;
    std::array<SharedTransactionReceipt, SharedTransactionReceiptCount> transactionReceipts{};
    uint64_t version = UINT64_MAX;
    uint64_t revision = 0, run = 0, pass = 0, frame = 0, nextRecord = 1, evidenceLostThrough = 0;
    std::optional<uint64_t> faultFrame;
    double beat = 0;
    bool score = false;
    bool finished = false;
    Transport transport = Transport::STOPPED;
    std::shared_ptr<const SharedTiming> timing;
    std::optional<RuntimeScoreTransport> clock;
    std::array<RuntimeScoreSharedTrack, kMembers> tracks;
    size_t trackCount = 0;
    std::array<Result, kResults> results;
    size_t resultsWritten = 0;
    std::array<Record, kResults> records;
    uint64_t retirementThrough = 0;
    uint64_t nextTrigger = 0;
    size_t voiceCount = 0;
    std::array<RuntimeScoreSharedClipRetention, kRetainedClips> clips;
    size_t clipCount = 0;
  };

  std::array<Audition, SharedAuditionSlots> auditions;
  std::array<TransactionCommand, SharedTransactionQueueSize> transactions;
  std::atomic<uint64_t> txWrite{0}, txRead{0};
  std::array<SubmittedTransaction, SharedTransactionReceiptCount> submittedTransactions;
  uint64_t completedProjectTransaction = 0; // Performer, in project publication order.
  uint64_t highTransaction = 0, highCandidate = 0, highEpoch = 0;
  size_t stagedAudition = kNoAudition;
  size_t playingAudition = kNoAudition;
  TxMode transactionMode = TxMode::Project;
  double parkedBeat = 0;
  std::optional<RuntimeScoreTransport::Loop> projectLoop;
  std::array<SharedTransactionReceipt, SharedTransactionReceiptCount> transactionReceipts{};
  uint64_t nextTransactionReceipt = 1;

  void recordTransaction(SharedTransactionReceipt receipt) noexcept {
    receipt.sequence = nextTransactionReceipt++;
    transactionReceipts[receipt.sequence % transactionReceipts.size()] = receipt;
  }

  std::array<Request, kCommands> queue;
  std::atomic<uint64_t> write{0}, processed{0}, nextOpen{0};
  std::array<Request, kResults> submitted;
  uint64_t highCommand = 0, nextSubmitted = 0;
  std::array<std::pair<uint64_t, std::string>, RUNTIME_SCORE_MAX_RETAINED_GENERATIONS + 1> publications;
  size_t nextPublication = 0;
  std::array<Track, kMembers> tracks;
  size_t trackCount = 0;
  std::array<Group, kCommands> groups;
  std::array<Result, kResults> results;
  size_t resultsWritten = 0;
  std::array<Record, kResults> records;
  std::array<Record, kResults + 1> pendingRecords;
  size_t pendingCount = 0;
  uint64_t recordFrame = 0;
  uint32_t recordOrder = 0;

  uint32_t nextOrderAt(uint64_t frame) noexcept {
    if (recordFrame != frame) {
      recordFrame = frame;
      recordOrder = 0;
    }
    return recordOrder++;
  }
  Record *releaseEvidence = nullptr;
  uint64_t nextRecord = 1, evidenceLostThrough = 0, version = 0;
  uint64_t run = 0;
  uint64_t runOrigin = 0;
  uint64_t pausedAt = 0;
  uint64_t retirementThrough = 0;
  std::optional<uint64_t> faultFrame;
  bool score = false;
  bool launcher = false;
  bool finished = false;
  std::optional<double> scoreEntry;
  std::array<View, 3> views;
  std::atomic<uint32_t> viewMiddle{2};
  uint32_t viewWrite = 0, viewRead = 1;

  const View &read() {
    if (viewMiddle.load(std::memory_order_acquire) & kReadyBit) {
      viewRead = viewMiddle.exchange(viewRead, std::memory_order_acq_rel) & ~kReadyBit;
    }
    return views[viewRead];
  }

  void remember(const Result &result) {
    auto found = std::find_if(results.begin(), results.end(), [&](const auto &row) {
      return row.identity == result.identity;
    });
    if (found != results.end()) *found = result;
    else results[resultsWritten++ % kResults] = result;
    ++version;
  }

  void cancelGroups(Reason reason) {
    for (auto &group : groups) {
      if (!group.result.identity) continue;
      group.result.code = Code::CANCELLED;
      group.result.reason = reason;
      remember(group.result);
      group.result.identity = 0;
    }
  }

  void removePending(uint32_t track, uint64_t target, Reason reason,
                     std::optional<Source> source = std::nullopt) {
    for (auto &group : groups) {
      if (!group.result.identity || (target && group.result.identity != target)) continue;
      auto &result = group.result;
      for (size_t index = 0; index < result.memberCount; ++index) {
        const auto &member = result.members[index];
        if (member.trackKey != track || (source && member.source.kind != *source)) continue;
        std::move(result.members.begin() + index + 1, result.members.begin() + result.memberCount,
                  result.members.begin() + index);
        std::move(group.entries.begin() + index + 1, group.entries.begin() + result.memberCount,
                  group.entries.begin() + index);
        if (--result.memberCount == 0) {
          result.code = Code::CANCELLED;
          result.reason = reason;
        }
        remember(result);
        if (!result.memberCount) result.identity = 0;
        break;
      }
    }
  }
};

RuntimeScoreSession::SharedState *RuntimeScoreSession::makeSharedState() {
  return new SharedState();
}

void RuntimeScoreSession::destroySharedState(SharedState *state) noexcept { delete state; }

RuntimeScoreSharedResult RuntimeScoreSession::publishShared(RuntimeScoreSharedCandidate candidate,
                                                          uint64_t channelReceipt) {
  if (!shared_) return {candidate.score.revision};
  const auto revision = candidate.score.revision;
  auto &state = *sharedState_;
  RuntimeScoreSharedResult result{revision};
  result.runToken = state.read().run;
  result.revision = revision;
  if (candidate.score.owner == owner_ && !candidate.wireBytes.empty()) {
    const auto previous = std::find_if(state.publications.begin(), state.publications.end(), [&](const auto &entry) {
      return entry.first == revision;
    });
    if (previous != state.publications.end() && previous->second != candidate.wireBytes) {
      result.code = Code::REJECTED;
      result.reason = Reason::CONFLICT;
      return result;
    }
  }
  const auto previousHighest = highestRevision_;
  const auto admission = publishCandidate(std::move(candidate.score), channelReceipt, &candidate);
  if (highestRevision_ > previousHighest && highestRevision_ == revision && !candidate.wireBytes.empty()) {
    state.publications[state.nextPublication++ % state.publications.size()] =
        {revision, std::move(candidate.wireBytes)};
  }
  switch (admission.code) {
  case RuntimeScoreResultCode::ADMITTED: result.code = Code::READY; break;
  case RuntimeScoreResultCode::APPLIED:
    result.code = Code::APPLIED;
    result.effective = RuntimeScoreSharedEffective{admission.effectiveFrame, 0};
    break;
  case RuntimeScoreResultCode::STALE_OWNER:
    result.code = Code::STALE; result.reason = Reason::STALE_OWNER; break;
  case RuntimeScoreResultCode::DEPENDENCY:
    result.code = Code::STALE; result.reason = Reason::STALE_REVISION; break;
  case RuntimeScoreResultCode::REJECTED:
    result.code = Code::REJECTED;
    result.readerDiagnostic = rejectedReaderDiagnostic_;
    switch (admission.rejection.kind) {
    case RuntimeScoreRejectionKind::MISSING_CHANNEL:
    case RuntimeScoreRejectionKind::STALE_BINDINGS: result.reason = Reason::MISSING_BINDING; break;
    case RuntimeScoreRejectionKind::VOICE_RECORDS:
    case RuntimeScoreRejectionKind::STARTS_PER_BLOCK: result.reason = Reason::CAPACITY; break;
    default: result.reason = Reason::INVALID_TRANSPORT;
    }
    break;
  default: result.code = Code::REJECTED; result.reason = Reason::UNREADY; break;
  }
  return result;
}

bool RuntimeScoreSession::auditionOwnsTransport() const noexcept {
  return sharedState_->transactionMode != TxMode::Project;
}

bool RuntimeScoreSession::refreshAuditionChannelsWhileParked(std::string &error) {
  auto &state = *sharedState_;
  for (auto &slot : state.auditions) {
    const auto phase = slot.phase.load(std::memory_order_acquire);
    if (!slot.revision || (phase != TxPhase::Staged && phase != TxPhase::Queued && phase != TxPhase::Claimed)) continue;
    if (const auto *missing = bindChannels(*slot.revision); missing && phase == TxPhase::Claimed) {
      error = "Shared audition lost the Csound control channel '" + *missing + "'";
      return false;
    }
  }
  return true;
}

void RuntimeScoreSession::setSharedReturnLoop(const RuntimeScoreLoop &loop) noexcept {
  sharedState_->projectLoop = loop.enabled
      ? std::make_optional(RuntimeScoreTransport::Loop{loop.startBeat, loop.endBeat}) : std::nullopt;
}

std::optional<SharedTransactionReceipt> RuntimeScoreSession::checkSharedStage(const SharedTransactionStage &stage) {
  const auto &header = stage.header;
  SharedTransactionReceipt result{TxOutcome::Unavailable, TxReason::Unsupported, header.command, header.candidate};
  const bool audition = stage.purpose == SharedTransactionPurpose::Audition;
  const bool project = stage.purpose == SharedTransactionPurpose::Project ||
      stage.purpose == SharedTransactionPurpose::Apply;
  if (!shared_ || stockScore_ || (!audition && !project) || header.dependency) return result;
  auto &state = *sharedState_;
  const auto &view = state.read();
  result.frame = view.frame;
  result.run = view.run;
  result.project = view.revision;
  if (header.owner != owner_ || isClosed()) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Owner;
    return result;
  }
  if (!isNewSharedTransactionCommand(header.command) || !isNewSharedTransactionCandidate(header.candidate)) {
    const auto old = std::find_if(state.auditions.begin(), state.auditions.end(), [&](const auto &slot) {
      return (slot.phase.load(std::memory_order_acquire) == TxPhase::Staged ||
              slot.phase.load(std::memory_order_acquire) == TxPhase::Queued) &&
          slot.header.command == header.command;
    });
    if (old == state.auditions.end()) {
      result.outcome = TxOutcome::Expired;
      result.reason = TxReason::None;
    } else {
      const bool same = old->header == header && old->startBeat == stage.startBeat &&
          old->endBeat == stage.endBeat && old->purpose == stage.purpose &&
          old->wire == stage.score.wireBytes && old->privateWire == stage.privateWire &&
          old->valuesWire == stage.valuesWire;
      result.outcome = same ? TxOutcome::Staged : TxOutcome::Rejected;
      result.reason = same ? TxReason::None : TxReason::Conflict;
    }
    return result;
  }
  if (header.project != view.revision || header.run != view.run || header.epoch < state.highEpoch) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Dependency;
    return result;
  }
  return std::nullopt;
}

bool RuntimeScoreSession::isNewSharedTransactionCommand(uint64_t command) const noexcept {
  return command > sharedState_->highTransaction;
}

bool RuntimeScoreSession::isNewSharedTransactionCandidate(uint64_t candidate) const noexcept {
  return candidate > sharedState_->highCandidate;
}

void RuntimeScoreSession::observePrivateTransactionCommand(uint64_t command, uint64_t stagedCandidate) noexcept {
  sharedState_->highTransaction = std::max(sharedState_->highTransaction, command);
  sharedState_->highCandidate = std::max(sharedState_->highCandidate, stagedCandidate);
}

SharedTransactionReceipt RuntimeScoreSession::stageSharedTransaction(
    SharedTransactionStage stage, RuntimeScorePrivateBindings bindings,
    std::vector<RuntimeScorePrivateControlWrite> privateWrites,
    std::vector<RuntimeScorePrivateRebinding> privateRebindings) {
  if (auto refused = checkSharedStage(stage)) return *refused;
  auto &state = *sharedState_;
  const auto &view = state.views[state.viewRead];
  const auto &header = stage.header;
  const bool audition = stage.purpose == SharedTransactionPurpose::Audition;
  SharedTransactionReceipt result{TxOutcome::Unavailable, TxReason::Unsupported,
      header.command, header.candidate, 0, view.frame, view.run, view.revision};
  if (!audition && bindings.empty() && stage.privateValues.empty()) return result;
  state.highTransaction = header.command;
  auto slot = std::find_if(state.auditions.begin(), state.auditions.end(), [](const auto &entry) {
    return entry.phase.load(std::memory_order_acquire) == TxPhase::Retired;
  });
  if (slot == state.auditions.end()) {
    result.outcome = TxOutcome::Rejected;
    result.reason = TxReason::Capacity;
    return result;
  }
  reclaim();
  if (stage.purpose == SharedTransactionPurpose::Project && stage.score.score.revision <= highestRevision_) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Dependency;
    return result;
  }
  slot->revision.reset();
  RuntimeScoreRejection failure{};
  std::optional<RuntimeScoreSharedReaderDiagnostic> diagnostic;
  auto prepared = prepare(std::move(stage.score.score), failure, &stage.score, diagnostic, audition, &bindings);
  if (!prepared || (audition && std::any_of(prepared->events.begin(), prepared->events.end(), [&](const auto &event) {
        return event.event.startBeat < stage.startBeat ||
            (event.event.startBeat >= stage.endBeat && !(event.automation && event.event.startBeat == stage.endBeat)) ||
            event.event.endBeat > prepared->endBeat;
      }))) {
    result.outcome = TxOutcome::Rejected;
    result.reason = failure.kind == RuntimeScoreRejectionKind::STARTS_PER_BLOCK
        ? TxReason::Capacity : TxReason::Unsupported;
    prepared.reset();
    reclaim();
    return result;
  }
  if (state.stagedAudition != kNoAudition) cancelSharedAudition(state.auditions[state.stagedAudition].phase);
  slot->header = header;
  slot->startBeat = stage.startBeat;
  slot->endBeat = stage.endBeat;
  slot->wire = std::move(stage.score.wireBytes);
  slot->privateWire = std::move(stage.privateWire);
  slot->valuesWire = std::move(stage.valuesWire);
  slot->purpose = stage.purpose;
  slot->privateWrites = std::move(privateWrites);
  slot->privateRebindings = std::move(privateRebindings);
  slot->revision = std::move(prepared);
  slot->adoptionCommand = 0;
  state.highEpoch = header.epoch;
  state.highCandidate = header.candidate;
  state.stagedAudition = static_cast<size_t>(slot - state.auditions.begin());
  slot->phase.store(TxPhase::Staged, std::memory_order_release);
  result.outcome = TxOutcome::Staged;
  result.reason = TxReason::None;
  return result;
}

SharedTransactionReceipt RuntimeScoreSession::decideSharedTransaction(const SharedTransactionDecision &decision) {
  const auto &header = decision.header;
  SharedTransactionReceipt result{TxOutcome::Unavailable, TxReason::Unsupported, header.command, header.candidate};
  if (!shared_ || stockScore_ || header.dependency) return result;
  auto &state = *sharedState_;
  const auto &view = state.read();
  result.frame = view.frame;
  result.run = view.run;
  result.project = view.revision;
  if (header.owner != owner_ || isClosed()) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Owner;
    return result;
  }
  if (header.command <= state.highTransaction) {
    const auto &submitted = state.submittedTransactions[header.command % state.submittedTransactions.size()];
    if (submitted.request.header.command != header.command) {
      result.outcome = TxOutcome::Expired;
      result.reason = TxReason::None;
    } else if (!(submitted.request == decision)) {
      result.outcome = TxOutcome::Rejected;
      result.reason = TxReason::Conflict;
    } else {
      const auto first = view.nextTransactionReceipt > view.transactionReceipts.size()
          ? view.nextTransactionReceipt - view.transactionReceipts.size() : 1;
      for (auto sequence = view.nextTransactionReceipt; sequence > first;) {
        --sequence;
        const auto &old = view.transactionReceipts[sequence % view.transactionReceipts.size()];
        if (old.command == header.command && old.outcome != TxOutcome::Retired) return old;
      }
      const bool pending = submitted.projectPublication
          ? view.completedProjectTransaction < header.command : submitted.queueIndex >= view.nextTransaction;
      result.outcome = pending ? TxOutcome::Queued : TxOutcome::Expired;
      result.reason = TxReason::None;
    }
    return result;
  }
  state.highTransaction = header.command;
  if (header.epoch < state.highEpoch && decision.action != TxAction::Cancel) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Dependency;
    return result;
  }

  const auto write = state.txWrite.load(std::memory_order_relaxed);
  if (write & kQueueClosed) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Owner;
    return result;
  }
  if (write - state.txRead.load(std::memory_order_acquire) >= state.transactions.size()) {
    result.outcome = TxOutcome::Rejected;
    result.reason = TxReason::Capacity;
    return result;
  }
  size_t index = state.stagedAudition;
  auto *slot = index == kNoAudition ? nullptr : &state.auditions[index];
  if (decision.action == TxAction::Adopt) {
    if (!slot || slot->header.candidate != header.candidate || slot->header.epoch != header.epoch ||
        slot->header.run != header.run || slot->header.project != header.project ||
        slot->header.orchestra != header.orchestra || slot->header.mixer != header.mixer) {
      result.outcome = TxOutcome::Stale;
      result.reason = TxReason::Dependency;
      return result;
    }
    const bool publishProject = slot->purpose == SharedTransactionPurpose::Project;
    if (publishProject && (!slot->revision || slot->revision->revision <= highestRevision_ ||
        slot->revision->predecessor != view.revision)) {
      result.outcome = TxOutcome::Stale;
      result.reason = TxReason::Dependency;
      return result;
    }
    slot->adoptEnqueued.store(true, std::memory_order_release);
    auto staged = TxPhase::Staged;
    if (!slot->phase.compare_exchange_strong(staged, TxPhase::Queued, std::memory_order_acq_rel)) {
      slot->adoptEnqueued.store(false, std::memory_order_release);
      result.outcome = TxOutcome::Stale;
      result.reason = TxReason::Dependency;
      return result;
    }
    if (publishProject) {
      const auto revision = slot->revision->revision;
      slot->revision->projectTransaction = header;
      slot->revision->projectTransactionSlot = index;
      if (!publication_.enqueue(slot->revision)) {
        auto queued = TxPhase::Queued;
        slot->phase.compare_exchange_strong(queued, TxPhase::Staged, std::memory_order_acq_rel);
        slot->adoptEnqueued.store(false, std::memory_order_release);
        result.outcome = TxOutcome::Rejected;
        result.reason = TxReason::Capacity;
        return result;
      }
      highestRevision_ = acceptedRevision_ = revision;
      state.stagedAudition = kNoAudition;
      state.submittedTransactions[header.command % state.submittedTransactions.size()] = {decision, 0, true};
      result.outcome = TxOutcome::Queued;
      result.reason = TxReason::None;
      return result;
    }
  } else if (decision.action == TxAction::Cancel) {
    const auto target = std::find_if(state.auditions.begin(), state.auditions.end(), [&](const auto &entry) {
      const auto phase = entry.phase.load(std::memory_order_acquire);
      return (phase == TxPhase::Staged || phase == TxPhase::Queued) &&
          entry.header.candidate == header.candidate && header.epoch >= entry.header.epoch;
    });
    if (target == state.auditions.end() || !cancelSharedAudition(target->phase)) {
      result.outcome = TxOutcome::Stale;
      result.reason = TxReason::Dependency;
      return result;
    }
    if (slot == &*target) state.stagedAudition = kNoAudition;
    index = kNoAudition;
  } else {
    index = kNoAudition;
  }

  state.transactions[write % state.transactions.size()] = {decision, index};
  auto expected = write;
  if (!state.txWrite.compare_exchange_strong(expected, write + 1, std::memory_order_release)) {
    result.outcome = TxOutcome::Stale;
    result.reason = TxReason::Owner;
    return result;
  }
  if (decision.action == TxAction::Adopt) state.stagedAudition = kNoAudition;
  state.submittedTransactions[header.command % state.submittedTransactions.size()] = {decision, write};
  state.highEpoch = std::max(state.highEpoch, header.epoch);
  result.outcome = TxOutcome::Queued;
  result.reason = TxReason::None;
  return result;
}

SharedTransactionSnapshot RuntimeScoreSession::sharedTransactionSnapshot(const SharedTransactionRead &query) {
  if (!shared_ || stockScore_) return {};
  if (query.owner != owner_) return {TxOutcome::Stale};
  auto &state = *sharedState_;
  const auto &view = state.read();
  SharedTransactionSnapshot snapshot{TxOutcome::Applied, view.revision, 0, view.run,
      view.faultFrame.value_or(view.frame), view.transactionMode, view.transactionBeat,
      static_cast<uint32_t>(view.voiceCount)};
  for (auto &slot : state.auditions) {
    const auto phase = slot.phase.load(std::memory_order_acquire);
    if (phase == TxPhase::Retired) {
      slot.revision.reset();
      slot.wire.clear();
      slot.privateWire.clear();
      slot.privateWrites.clear();
      slot.privateRebindings.clear();
    } else if (phase == TxPhase::Staged || phase == TxPhase::Queued) {
      snapshot.pending = slot.header.candidate;
      ++snapshot.pendingCount;
    }
  }
  reclaim();
  const auto first = view.nextTransactionReceipt > view.transactionReceipts.size()
      ? view.nextTransactionReceipt - view.transactionReceipts.size() : 1;
  if (query.afterSequence < first - 1) snapshot.outcome = TxOutcome::Expired;
  auto sequence = std::max(first, std::min(query.afterSequence, view.nextTransactionReceipt - 1) + 1);
  for (; sequence < view.nextTransactionReceipt; ++sequence) {
    snapshot.receipts.push_back(view.transactionReceipts[sequence % view.transactionReceipts.size()]);
  }
  return snapshot;
}

RuntimeScoreSharedResult RuntimeScoreSession::controlShared(const RuntimeScoreSharedControl &request) {
  SharedState::Result result;
  result.identity = request.commandId;
  result.kind = request.kind;
  result.target = request.targetCommandId;
  if (!shared_) return result.wire();
  auto &state = *sharedState_;
  const auto &view = state.read();
  result.run = view.run;
  result.revision = view.revision;
  if (request.owner != owner_) {
    result.code = Code::STALE;
    result.reason = Reason::STALE_OWNER;
    return result.wire();
  }
  if (request.commandId <= state.highCommand) {
    const auto original = std::find_if(state.submitted.begin(), state.submitted.end(), [&](const auto &value) {
      return value.control.commandId == request.commandId;
    });
    if (original == state.submitted.end()) {
      result.code = Code::EXPIRED;
    } else if (!sameCommand(original->control, request)) {
      result.code = Code::REJECTED;
      result.reason = Reason::CONFLICT;
    } else {
      const auto retained = std::find_if(view.results.begin(), view.results.end(), [&](const auto &value) {
        return value.identity == request.commandId;
      });
      if (retained != view.results.end()) return retained->wire();
      if (view.finished) {
        result.code = Code::STALE;
        result.reason = Reason::STALE_OWNER;
        return result.wire();
      }
      result.code = request.kind == Kind::RESERVE ? Code::RESERVED : Code::READY;
      result.crossing = original->crossing;
      if (original->observedRolling && !original->crossing) result.code = Code::MISSED;
    }
    return result.wire();
  }
  if (request.commandId == 0 || request.requiredAppliedRevision == 0 ||
      request.changes.size() > kMembers || request.trackKeys.size() > kMembers) {
    result.code = Code::REJECTED;
    result.reason = Reason::INVALID_TRANSPORT;
    return result.wire();
  }
  auto write = state.write.load(std::memory_order_relaxed);
  if (isClosed() || (write & kQueueClosed)) {
    result.code = Code::STALE;
    result.reason = Reason::STALE_OWNER;
    return result.wire();
  }
  if (write - state.processed.load(std::memory_order_acquire) == kCommands) {
    result.code = Code::REJECTED;
    result.reason = Reason::CAPACITY;
    return result.wire();
  }
  // With no media preparation to wait for, the consuming boundary is the
  // first open period. A control-thread snapshot can race a block completion.
  const bool preparedImmediate = request.prepared && !request.crossing &&
      request.grid == RuntimeScoreSharedGrid::IMMEDIATE;
  const bool captureCrossing = request.kind == Kind::RESERVE &&
      view.transport == Transport::PLAYING && !preparedImmediate;
  if (captureCrossing && view.timing && view.clock) {
    auto clock = view.clock->projectedAtFrame(state.nextOpen.load(std::memory_order_acquire));
    if (std::any_of(request.changes.begin(), request.changes.end(),
                   [](const auto &change) { return change.source.kind == Source::CLIP; })) clock.setOpenEnded(true);
    result.crossing = crossingFor(request, clock, view.timing->grid);
  }
  const SharedState::Request submission{request, result.crossing, captureCrossing};
  state.queue[write % kCommands] = submission;
  if (!state.write.compare_exchange_strong(write, write + 1, std::memory_order_release,
                                            std::memory_order_relaxed)) {
    result.code = Code::STALE;
    result.reason = Reason::STALE_OWNER;
    return result.wire();
  }
  state.submitted[state.nextSubmitted++ % kResults] = submission;
  state.highCommand = request.commandId;
  result.code = request.kind == Kind::RESERVE ? Code::RESERVED : Code::READY;
  if (submission.observedRolling && !submission.crossing) result.code = Code::MISSED;
  return result.wire();
}

RuntimeScoreSharedSnapshot RuntimeScoreSession::sharedSnapshot(const RuntimeScoreSharedRead &query) {
  RuntimeScoreSharedSnapshot result;
  if (!shared_) return result;
  if (query.owner.sessionId && query.owner != owner_) {
    result.owner.generation = owner_.generation;
    result.readiness = RuntimeScoreSharedReadiness::STALE_OWNER;
    return result;
  }
  reclaim();
  auto &state = *sharedState_;
  const auto &view = state.read();
  if (view.faultFrame) result.readiness = RuntimeScoreSharedReadiness::HOST_FAULT;
  else if (!view.finished || stockScore_) result.readiness = RuntimeScoreSharedReadiness::READY;
  result.owner = owner_;
  result.sampleRate = sampleRate_;
  result.ksmps = quantum_;
  result.acceptedRevision = std::max(acceptedRevision_, view.revision);
  result.appliedRevision = view.revision;
  result.lastCommandId = state.highCommand;
  result.frame = view.faultFrame.value_or(view.frame);
  result.runToken = view.run;
  result.beat = view.beat;
  result.pass = view.pass;
  result.transport = view.faultFrame ? Transport::STOPPED : view.transport;
  result.scoreParticipating = !view.faultFrame && view.score;
  result.limits.voiceRecords = result.limits.terminalRecords = capacity_;
  result.tracks.assign(view.tracks.begin(), view.tracks.begin() + view.trackCount);
  if (result.readiness == RuntimeScoreSharedReadiness::READY) {
    const auto clipKey = [](const auto &clip) { return std::tie(clip.instanceId, clip.mediaRevision); };
    RuntimeScoreSharedRetirement retirement{view.retirementThrough,
        {view.clips.begin(), view.clips.begin() + view.clipCount}};
    auto &clips = retirement.clips;
    std::sort(clips.begin(), clips.end(), [&](const auto &a, const auto &b) { return clipKey(a) < clipKey(b); });
    clips.erase(std::unique(clips.begin(), clips.end(), [&](const auto &a, const auto &b) {
      return clipKey(a) == clipKey(b);
    }), clips.end());
    auto &scoreReaders = retirement.scoreReaders.emplace();
    // Reclaim removes assets whose only remaining reference is the control
    // registry. Published revisions and actual releasing voices keep theirs.
    for (const auto &asset : preparedReaderStorage_) {
      const auto &[path, mediaId, mediaRevision, score] = asset.first;
      if (score) scoreReaders.push_back({mediaId, mediaRevision});
    }
    const auto mediaKey = [](const auto &reader) { return std::tie(reader.mediaId, reader.mediaRevision); };
    std::sort(scoreReaders.begin(), scoreReaders.end(), [&](const auto &a, const auto &b) {
      return mediaKey(a) < mediaKey(b);
    });
    scoreReaders.erase(std::unique(scoreReaders.begin(), scoreReaders.end(), [&](const auto &a, const auto &b) {
      return mediaKey(a) == mediaKey(b);
    }), scoreReaders.end());
    result.retirement = std::move(retirement);
  }
  const auto resultBegin = view.resultsWritten > kResults ? view.resultsWritten - kResults : 0;
  for (auto sequence = resultBegin; sequence < view.resultsWritten; ++sequence) {
    result.results.push_back(view.results[sequence % kResults].wire());
  }
  const auto first = std::max<uint64_t>(1, view.nextRecord > kResults ? view.nextRecord - kResults : 1);
  result.overflow = query.afterRecord < first - 1 || query.afterRecord < view.evidenceLostThrough;
  const auto begin = query.afterRecord >= view.nextRecord ? view.nextRecord : query.afterRecord + 1;
  for (auto sequence = std::max(first, begin); sequence < view.nextRecord; ++sequence) {
    const auto &record = view.records[sequence % kResults];
    result.records.push_back({sequence, record.result.wire(),
                             {record.releases.begin(), record.releases.begin() + record.releaseCount}, record.loop});
  }
  return result;
}

void RuntimeScoreSession::captureShared() noexcept {
  auto &state = *sharedState_;
  auto &view = state.views[state.viewWrite];
  const auto *active = publication_.active();
  view.revision = active ? active->revision : 0;
  view.nextTransaction = state.txRead.load(std::memory_order_relaxed);
  view.completedProjectTransaction = state.completedProjectTransaction;
  view.transactionMode = state.transactionMode;
  view.transactionBeat = state.transactionMode == TxMode::Parked ? state.parkedBeat : transport_.positionBeat();
  if (view.nextTransactionReceipt != state.nextTransactionReceipt || state.faultFrame) {
    view.nextTransactionReceipt = state.nextTransactionReceipt;
    view.transactionReceipts = state.transactionReceipts;
  }
  view.run = state.run;
  view.frame = transport_.frame();
  view.faultFrame = state.faultFrame;
  view.finished = state.finished;
  view.beat = transport_.positionBeat();
  view.pass = transport_.pass();
  view.transport = stockScoreCompleted_ ? Transport::COMPLETED : wireState(transport_.state());
  view.score = state.score;
  view.retirementThrough = state.retirementThrough;
  const auto *sounding = state.playingAudition == kNoAudition ? active :
      state.auditions[state.playingAudition].revision.get();
  if (sounding) {
    view.timing = sounding->sharedTiming;
    view.clock = transport_;
    view.clock->rebindTiming(view.timing->tempo);
  } else {
    view.clock.reset();
    view.timing.reset();
  }
  const bool stateChanged = view.version != state.version;
  if (stateChanged) {
    view.version = state.version;
    view.trackCount = state.trackCount;
    for (size_t index = 0; index < state.trackCount; ++index) {
      const auto &track = state.tracks[index];
      auto &row = view.tracks[index];
      row = {track.key, track.source, {}};
      for (const auto &group : state.groups) {
        const auto &result = group.result;
        if (!result.identity) continue;
        const auto end = result.members.begin() + result.memberCount;
        const auto member = std::find_if(result.members.begin(), end, [&](const auto &value) {
          return value.trackKey == track.key;
        });
        if (member != end) {
          row.pending = RuntimeScoreSharedPending{result.identity, member->source, result.crossing};
          break;
        }
      }
    }
    view.nextRecord = state.nextRecord;
    view.evidenceLostThrough = state.evidenceLostThrough;
    view.resultsWritten = state.resultsWritten;
    view.results = state.results;
    view.records = state.records;
  }
  const bool showClipPhase = !view.faultFrame && !view.finished &&
      (view.transport == Transport::PLAYING || view.transport == Transport::PAUSED);
  const long double phaseFrame = view.transport == Transport::PAUSED ? state.pausedAt : view.frame;
  for (size_t index = 0; index < view.trackCount; ++index) {
    auto &row = view.tracks[index];
    const auto &cursor = state.tracks[index].clip;
    row.clipPhase.reset();
    if (showClipPhase && row.source.kind == Source::CLIP && cursor.playing) {
      const double duration = static_cast<double>(cursor.playing->duration);
      const long double cycleStart = cursor.origin + cursor.cycle * cursor.playing->duration;
      const double elapsed = static_cast<double>(std::max(0.L, phaseFrame - cycleStart));
      // Hold at the end until the scheduler actually reaches the next cycle.
      const double phase = elapsed < duration ? elapsed : std::nextafter(duration, 0.0);
      row.clipPhase = RuntimeScoreSharedClipPhase{phase, duration};
    }
  }
  if (stateChanged || view.nextTrigger != nextTrigger_ || view.voiceCount != voices_.size()) {
    view.nextTrigger = nextTrigger_;
    view.voiceCount = voices_.size();
    view.clipCount = 0;
    const auto retain = [&](uint64_t instanceId, const PreparedClip *clip) {
      const auto revision = clip && clip->audioReader && clip->events.front().reader
          ? clip->events.front().reader->mediaRevision : 0;
      view.clips[view.clipCount++] = {instanceId, revision};
    };
    const auto publishedClip = [&](uint64_t id) -> const PreparedClip * {
      if (!active) return nullptr;
      const auto index = active->clipIndex(id);
      return index < active->clips.size() ? active->clips[index].get() : nullptr;
    };
    for (size_t i = 0; i < view.trackCount; ++i) {
      const auto &track = view.tracks[i];
      if (track.source.kind == Source::CLIP) {
        const auto id = track.source.instanceId;
        const auto *playing = state.tracks[i].clip.playing.get();
        const auto *next = publishedClip(id);
        retain(id, playing);
        if (next && next != playing) retain(id, next);
      }
      if (track.pending && track.pending->source.kind == Source::CLIP) {
        const auto id = track.pending->source.instanceId;
        retain(id, publishedClip(id));
      }
    }
    for (const auto &voice : voices_) {
      if (voice.clipId) view.clips[view.clipCount++] = {voice.clipId, voice.mediaRevision};
    }
  }
  state.viewWrite = state.viewMiddle.exchange(state.viewWrite | kReadyBit, std::memory_order_acq_rel) & ~kReadyBit;
}

void RuntimeScoreSession::adoptSharedTracks(const PreparedRevision &next,
                                          const PreparedRevision *) noexcept {
  auto &state = *sharedState_;
  decltype(state.tracks) tracks;
  for (size_t i = 0; i < next.sharedTracks.size(); ++i) {
    tracks[i].key = next.sharedTracks[i];
    const auto end = state.tracks.begin() + state.trackCount;
    const auto previous = std::find_if(state.tracks.begin(), end, [&](const auto &track) {
      return track.key == tracks[i].key;
    });
    if (previous == end) continue;
    tracks[i] = *previous;
    if (previous->source.kind == Source::CLIP && next.clipIndex(previous->source.instanceId) >= next.clips.size()) {
      tracks[i].source = {Source::STOPPED, 0};
      tracks[i].clip = {};
    }
  }
  const auto finished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    if (voice.clipId && next.clipIndex(voice.clipId) >= next.clips.size()) return release(voice);
    return voice.trackKey &&
           !std::binary_search(next.sharedTracks.begin(), next.sharedTracks.end(), voice.trackKey) && release(voice);
  });
  voices_.erase(finished, voices_.end());
  state.tracks = std::move(tracks);
  state.trackCount = next.sharedTracks.size();
  ++state.version;
}

RuntimeScoreRejectionKind RuntimeScoreSession::sharedPublicationBudget(const PreparedRevision &next) const noexcept {
  const auto &state = *sharedState_;
  auto budget = state.score ? next.sharedBudgets[0] : PreparedRevision::SharedBudget{};
  for (size_t i = 0; i < next.sharedTracks.size(); ++i) {
    const auto key = next.sharedTracks[i];
    const auto end = state.tracks.begin() + state.trackCount;
    const auto current = std::lower_bound(state.tracks.begin(), end, key, [](const auto &track, uint32_t value) {
      return track.key < value;
    });
    if (current == end || current->key != key || current->source.kind == Source::SCORE) {
      if (state.score) {
        budget.starts += next.sharedBudgets[i + 1].starts;
        budget.voices += next.sharedBudgets[i + 1].voices;
      }
    } else if (current->source.kind == Source::CLIP) {
      const auto clip = next.clipIndex(current->source.instanceId);
      if (clip < next.clips.size()) {
        budget.starts += current->clip.playing->peakStartsThroughWrapTo(*next.clips[clip]);
        budget.voices += current->clip.playing->peakVoicesThroughWrapTo(*next.clips[clip]);
      }
    }
  }
  if (budget.starts > kStarts) return RuntimeScoreRejectionKind::STARTS_PER_BLOCK;
  if (budget.voices > capacity_) return RuntimeScoreRejectionKind::VOICE_RECORDS;
  return RuntimeScoreRejectionKind::NONE;
}

void RuntimeScoreSession::recordSharedRelease(const Voice &voice) noexcept {
  auto &state = *sharedState_;
  auto *record = state.releaseEvidence;
  if (!record) return;
  if (record->releaseCount < record->releases.size()) {
    record->releases[record->releaseCount++] = {
        voice.trackKey, static_cast<uint64_t>(voice.activation.slot) + 1, voice.activation.generation};
  } else {
    state.evidenceLostThrough = std::max(state.evidenceLostThrough,
        state.nextRecord + static_cast<uint64_t>(record - state.pendingRecords.data()));
  }
}

void RuntimeScoreSession::endSharedReleaseEvidence() noexcept {
  sharedState_->releaseEvidence = nullptr;
}

void RuntimeScoreSession::recordSharedPublication(const PreparedRevision &next) noexcept {
  auto &state = *sharedState_;
  auto &record = state.pendingRecords[state.pendingCount];
  record.result.identity = next.revision;
  record.result.kind = Kind::PUBLISH;
  record.result.code = Code::APPLIED;
  record.result.run = state.run;
  record.result.revision = next.revision;
  record.result.target = 0;
  record.result.reason = Reason::NONE;
  record.result.memberCount = 0;
  record.result.crossing.reset();
  const auto frame = transport_.frame();
  record.result.effective = RuntimeScoreSharedEffective{frame, state.nextOrderAt(frame)};
  ++state.pendingCount;
  record.releaseCount = 0;
  record.loop.reset();
  state.releaseEvidence = &record;
}

bool RuntimeScoreSession::claimSharedProjectTransaction(const PreparedRevision &next, OrchestraFences observed) noexcept {
  auto &state = *sharedState_;
  const auto &header = *next.projectTransaction;
  const auto &slot = state.auditions[next.projectTransactionSlot];
  if (slot.phase.load(std::memory_order_acquire) != TxPhase::Queued) {
    finishSharedProjectTransaction(next, TxOutcome::Cancelled, TxReason::None);
    return false;
  }
  const auto *project = publication_.active();
  if (header.run != state.run || header.project != (project ? project->revision : 0) ||
      header.orchestra != (orchestra_ ? orchestra_->appliedRevision() : 0) ||
      header.mixer != observed.appliedMixer || observed.changing) {
    finishSharedProjectTransaction(next, TxOutcome::Stale, TxReason::Dependency);
    return false;
  }
  const auto write = state.write.load(std::memory_order_acquire);
  for (auto index = state.processed.load(std::memory_order_relaxed); index != write; ++index) {
    const auto &request = state.queue[index % kCommands].control;
    if (request.kind == Kind::STOP && request.runToken == header.run && request.requiredAppliedRevision == header.project) {
      finishSharedProjectTransaction(next, TxOutcome::Cancelled, TxReason::None);
      return false;
    }
  }
  if (!claimSharedAudition(state.auditions[next.projectTransactionSlot].phase)) {
    finishSharedProjectTransaction(next, TxOutcome::Cancelled, TxReason::None);
    return false;
  }
  return true;
}

void RuntimeScoreSession::finishSharedProjectTransaction(
    const PreparedRevision &next, SharedTransactionOutcome outcome, SharedTransactionReason reason) noexcept {
  auto &state = *sharedState_;
  auto &slot = state.auditions[next.projectTransactionSlot];
  const auto &header = *next.projectTransaction;
  if (outcome == TxOutcome::Rejected && slot.phase.load(std::memory_order_acquire) == TxPhase::Cancelled) {
    outcome = TxOutcome::Cancelled;
    reason = TxReason::None;
  }
  if (outcome == TxOutcome::Applied) slot.applyPrivateEdits();
  const auto project = outcome == TxOutcome::Applied ? next.revision : header.project;
  state.recordTransaction({outcome, reason, header.command, header.candidate, 0,
                           transport_.frame(), state.run, project});
  state.completedProjectTransaction = header.command;
  // The normal Score publication now owns the revision, including its Machine
  // definitions. The transaction no longer owns an audition lease.
  slot.adoptEnqueued.store(false, std::memory_order_release);
  slot.phase.store(TxPhase::Retired, std::memory_order_release);
}

void RuntimeScoreSession::cancelSharedAuditionsAtBoundary() noexcept {
  for (auto &slot : sharedState_->auditions) cancelSharedAudition(slot.phase);
}

void RuntimeScoreSession::retireUnusedAuditions() noexcept {
  auto &state = *sharedState_;
  for (auto &slot : state.auditions) {
    const auto phase = slot.phase.load(std::memory_order_acquire);
    if ((phase != TxPhase::Releasing && phase != TxPhase::Cancelled) ||
        slot.adoptEnqueued.load(std::memory_order_acquire)) continue;
    const auto candidate = slot.header.candidate;
    if (std::any_of(voices_.begin(), voices_.end(),
                    [=](const Voice &voice) { return voice.auditionCandidate == candidate; })) continue;
    const auto *project = publication_.active();
    const auto command = slot.adoptionCommand ? slot.adoptionCommand : slot.header.command;
    if (phase == TxPhase::Cancelled && !slot.adoptionCommand) {
      state.recordTransaction({TxOutcome::Cancelled, TxReason::None, command, candidate, 0,
                               transport_.frame(), state.run, project ? project->revision : 0});
    }
    state.recordTransaction({TxOutcome::Retired, TxReason::None, command, candidate, 0,
                             transport_.frame(), state.run, project ? project->revision : 0});
    slot.phase.store(TxPhase::Retired, std::memory_order_release);
  }
}

void RuntimeScoreSession::sharedDidPerformBlock() noexcept {
  auto &state = *sharedState_;
  observeVoices();
  if (faulted_ && !state.faultFrame) state.faultFrame = transport_.frame();
  for (size_t i = 0; i < state.pendingCount; ++i) {
    auto &record = state.pendingRecords[i];
    if (faulted_) {
      record.result.code = Code::REJECTED;
      record.result.reason = Reason::HOST_FAULT;
    }
    if (record.result.kind != Kind::PUBLISH) state.remember(record.result);
    else ++state.version;
    record.sequence = state.nextRecord++;
    state.records[record.sequence % kResults] = record;
  }
  state.pendingCount = 0;
  if (!faulted_) retireUnusedAuditions();
}

void RuntimeScoreSession::finishShared() noexcept {
  auto &state = *sharedState_;
  const auto write = state.write.fetch_or(kQueueClosed, std::memory_order_acq_rel) & ~kQueueClosed;
  auto read = state.processed.load(std::memory_order_relaxed);
  state.cancelGroups(Reason::STALE_OWNER);
  state.score = false;
  ++state.run;
  if (state.pendingCount) {
    faulted_ = true;
    sharedDidPerformBlock();
  }
  if (faulted_ && !state.faultFrame) state.faultFrame = transport_.frame();
  if (faulted_) {
    for (auto &receipt : state.transactionReceipts) {
      if (receipt.outcome == TxOutcome::Applied && receipt.frame == transport_.frame()) {
        receipt.outcome = TxOutcome::RuntimeFault;
        receipt.reason = TxReason::None;
      }
    }
  }
  const auto *active = publication_.active();
  for (; read != write; ++read) {
    const auto &request = state.queue[read % kCommands].control;
    SharedState::Result result;
    result.identity = request.commandId;
    result.kind = request.kind;
    result.code = Code::STALE;
    result.reason = Reason::STALE_OWNER;
    result.run = state.run;
    result.revision = active ? active->revision : 0;
    result.target = request.targetCommandId;
    state.remember(result);
  }
  state.processed.store(read, std::memory_order_release);
  const auto txWrite = state.txWrite.fetch_or(kQueueClosed, std::memory_order_acq_rel) & ~kQueueClosed;
  auto txRead = state.txRead.load(std::memory_order_relaxed);
  for (; txRead != txWrite; ++txRead) {
    const auto &header = state.transactions[txRead % state.transactions.size()].request.header;
    state.recordTransaction({faulted_ ? TxOutcome::RuntimeFault : TxOutcome::Stale, TxReason::Owner,
                             header.command, header.candidate, 0, transport_.frame(), state.run,
                             active ? active->revision : 0});
  }
  state.txRead.store(txRead, std::memory_order_release);
  if (const auto *pending = publication_.pendingWhileParked(); pending && pending->projectTransaction) {
    finishSharedProjectTransaction(*pending, faulted_ ? TxOutcome::RuntimeFault : TxOutcome::Cancelled, TxReason::Owner);
  }
  if (state.playingAudition != kNoAudition) {
    const auto &slot = state.auditions[state.playingAudition];
    state.recordTransaction({faulted_ ? TxOutcome::RuntimeFault : TxOutcome::Ended, TxReason::None,
                             slot.adoptionCommand, slot.header.candidate, 0, transport_.frame(), state.run,
                             active ? active->revision : 0});
  }
  state.finished = true;
  captureShared();
}

RuntimeScoreSession::Boundary RuntimeScoreSession::sharedBoundary(
    const PreparedRevision *active, bool revisionUnavailable, OrchestraFences orchestraFences,
    uint64_t orchestraFrame) noexcept {
  auto &state = *sharedState_;
  const auto now = transport_.frame();
  state.nextOpen.store(now + quantum_, std::memory_order_release);
  const auto *project = active;
  const auto revision = project ? project->revision : 0;
  if (state.playingAudition != kNoAudition) active = state.auditions[state.playingAudition].revision.get();
  const auto resultFor = [&](const RuntimeScoreSharedControl &request) {
    SharedState::Result result;
    result.identity = request.commandId;
    result.kind = request.kind;
    result.run = state.run;
    result.revision = revision;
    result.target = request.targetCommandId;
    return result;
  };
  const auto trackIndex = [&](uint32_t key) {
    const auto end = state.tracks.begin() + state.trackCount;
    return static_cast<size_t>(std::lower_bound(state.tracks.begin(), end, key,
        [](const auto &track, uint32_t value) { return track.key < value; }) - state.tracks.begin());
  };
  const auto knownTrack = [&](uint32_t key) {
    const auto index = trackIndex(key);
    return index < state.trackCount && state.tracks[index].key == key;
  };
  const auto effect = [&](SharedState::Result result) -> SharedState::Record & {
    auto &record = state.pendingRecords[state.pendingCount];
    result.code = Code::APPLIED;
    result.run = state.run;
    result.revision = revision;
    result.effective = RuntimeScoreSharedEffective{now, state.nextOrderAt(now)};
    ++state.pendingCount;
    if (!result.crossing) result.crossing = Crossing{{transport_.positionBeat(), transport_.pass()}, now};
    record.result = result;
    record.releaseCount = 0;
    record.loop.reset();
    return record;
  };
  const auto releaseWhere = [&](const auto &matches, SharedState::Record *record) {
    state.releaseEvidence = record;
    const auto done = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
      return !voice.releasing && matches(voice) && release(voice);
    });
    voices_.erase(done, voices_.end());
    endSharedReleaseEvidence();
  };


  struct Start {
    const PreparedEvent *event;
    uint64_t pass, clipId;
    long double when, duration, end;
    long double readerOffset = 0;
    bool useRemainingDuration = false;
    std::optional<std::pair<double, double>> automationValues;
    double resolvedP1 = 0;
  };
  const auto collect = [&](auto &tracks, RuntimeScoreTransport &clock, bool score, std::optional<double> scoreEntry,
                           std::array<Start, kStarts> &starts, size_t &count) {
    const auto timing = clock;
    const auto countTracks = active->sharedTracks.size();
    const auto scheduleTrack = [&](uint32_t key) {
      return static_cast<size_t>(std::lower_bound(active->sharedTracks.begin(), active->sharedTracks.end(), key) -
                                 active->sharedTracks.begin());
    };
    const auto due = clock.boundary(!voices_.empty());
    const auto limit = std::min<size_t>(starts.size(), capacity_ - voices_.size());
    if (score) {
      for (size_t i = 0; i < due.size; ++i) {
        const auto &window = due.windows[i];
        if (window.pass != clock.processedPass()) continue;
        const auto [first, last] = active->dueEvents(window);
        for (auto event = first; event != last; ++event) {
          if (event->trackKey && tracks[scheduleTrack(event->trackKey)].source.kind != Source::SCORE) continue;
          const auto target = resolveOrchestraEvent(*event);
          if (!target) continue;
          if (count == limit) return false;
          const auto onset = timing.nominalStreamFrame(event->startFrame, window.pass);
          starts[count++] = {&*event, window.pass, 0, onset, event->endFrame - event->startFrame, 0};
          starts[count - 1].resolvedP1 = target;
        }
      }
      if (due.boundedEnd) {
        // Stock includes the final automation anchors at the end of a selected
        // range. The Score window remains exclusive for ordinary note onsets.
        for (auto event = active->firstAtBeat(*due.boundedEnd); event != active->events.end() &&
             event->event.startBeat == *due.boundedEnd; ++event) {
          if (!event->automation) continue;
          if (count == limit) return false;
          const auto pass = clock.processedPass();
          const auto onset = timing.nominalStreamFrame(event->startFrame, pass);
          starts[count++] = {&*event, pass, 0, onset, event->endFrame - event->startFrame, 0};
        }
      }
      if (due.size != 0 && due.windows[due.size - 1].pass != dispatchPass_ && clock.loop() && !scoreEntry) {
        scoreEntry = clock.loop()->startBeat;
      }
      if (scoreEntry && clock.state() == State::Playing) {
        const auto pass = clock.processedPass();
        const auto frame = timing.projectFrameAt(*scoreEntry);
        const auto onset = timing.nominalStreamFrame(frame, pass);
        for (const auto &lane : active->sharedAutomationLanes) {
          const auto target = static_cast<uint32_t>(lane.front()->event.pfields[0]);
          if (std::any_of(starts.begin(), starts.begin() + count, [&](const auto &start) {
                return start.pass == pass && start.event->automation &&
                       static_cast<uint32_t>(start.event->event.pfields[0]) == target;
              })) continue;
          const auto next = std::lower_bound(lane.begin(), lane.end(), *scoreEntry,
              [](const auto *event, double beat) { return event->event.startBeat < beat; });
          if (next == lane.begin()) continue;
          const auto *event = *std::prev(next);
          const auto &fields = event->event.pfields;
          const double endValue = fields.size() == 5 ? fields[4] : fields[3];
          const bool ramp = fields[3] != endValue && frame < event->endFrame;
          const double value = ramp
              ? fields[3] + (endValue - fields[3]) / (event->event.endBeat - event->event.startBeat) *
                                (*scoreEntry - event->event.startBeat)
              : endValue;
          const long double remaining = ramp ? event->endFrame - frame : 1.L;
          if (count == limit) return false;
          starts[count++] = {event, pass, 0, onset, remaining, 0, 0, true, {{value, endValue}}};
        }
      }
      const bool hasReaderEntry = scoreEntry || std::any_of(tracks.begin(), tracks.begin() + countTracks,
          [](const auto &track) { return track.scoreEntry.has_value(); });
      if (hasReaderEntry && clock.state() == State::Playing) {
        for (const auto &entry : active->sharedReaderEntries) {
          if (entry.clipInstanceId) continue;
          const auto *event = active->find(entry.eventKey);
          auto beat = scoreEntry;
          if (event->trackKey) {
            const auto &track = tracks[scheduleTrack(event->trackKey)];
            if (track.source.kind != Source::SCORE) continue;
            if (track.scoreEntry) beat = track.scoreEntry;
          }
          if (!beat || event->event.startBeat >= *beat || event->event.endBeat <= *beat) continue;
          if (std::any_of(starts.begin(), starts.begin() + count, [&](const Start &start) {
                return start.event == event;
              })) continue;
          const auto offset = std::round(clock.projectFrameAt(*beat) - event->startFrame);
          const auto mediaRemaining = entry.renderedEnd - entry.entryFrame;
          if (offset < 0 || offset >= mediaRemaining) continue;
          const auto duration = std::min(event->endFrame - clock.projectFrameAt(*beat), mediaRemaining - offset);
          if (duration <= 0) continue;
          if (count == limit) return false;
          starts[count++] = {event, clock.processedPass(), 0, static_cast<long double>(now), duration, 0, offset, true};
        }
        for (size_t i = 0; i < countTracks; ++i) tracks[i].scoreEntry.reset();
      }
    }
    if (clock.state() != State::Playing) return true;
    for (size_t i = 0; i < countTracks; ++i) {
      auto &track = tracks[i];
      if (track.source.kind != Source::CLIP) continue;
      auto &cursor = track.clip;
      const auto clipIndex = active->clipIndex(track.source.instanceId);
      if (clipIndex >= active->clips.size()) return false;
      while (true) {
        const auto &clip = *cursor.playing;
        const long double start = cursor.origin + cursor.cycle * clip.duration;
        const long double wrap = start + clip.duration;
        const long double through = now + quantum_ / 2.L;
        while (cursor.nextEvent < clip.events.size()) {
          const auto &event = clip.events[cursor.nextEvent];
          if (start + event.startFrame >= through) break;
          const auto eventStart = clip.audioReader && !cursor.started ?
              std::max(event.startFrame, cursor.entryReference) : event.startFrame;
          const auto readerOffset = clip.audioReader ? std::round(eventStart - event.startFrame) : 0.L;
          auto duration = event.endFrame - eventStart;
          if (clip.audioReader) {
            if (event.reader) {
              const auto renderedFrames = static_cast<long double>(event.reader->renderedEnd - event.reader->entryFrame);
              const auto remaining = renderedFrames - readerOffset;
              if (remaining <= 0 || std::round(duration) > remaining) duration = remaining;
            } else if (readerOffset >= std::round(event.endFrame - event.startFrame)) {
              duration = 0;
            }
          }
          const auto onset = start + eventStart;
          const bool enteredPartway = eventStart != event.startFrame;
          // A partial entry whose end rounds to this block has no audible
          // period left. Starting it would overlap the incoming cycle.
          const auto target = resolveOrchestraEvent(event);
          if (target && readerOffset >= 0 && duration > 0 &&
              (!enteredPartway || onset + duration >= through)) {
            if (count == limit) return false;
            const bool partialReader = clip.audioReader &&
                (enteredPartway || duration < event.endFrame - event.startFrame);
            starts[count++] = {&event, cursor.cycle, clip.id, onset, duration, onset + duration,
                               readerOffset, partialReader};
            starts[count - 1].resolvedP1 = target;
          }
          cursor.started = true;
          ++cursor.nextEvent;
        }
        if (wrap >= through) break;
        if (!clip.loop) {
          track.source = {Source::STOPPED, 0};
          track.clip = {};
          break;
        }
        if (cursor.playing != active->clips[clipIndex]) {
          cursor.playing = active->clips[clipIndex];
          cursor.origin = wrap;
          cursor.cycle = 0;
        } else {
          ++cursor.cycle;
        }
        cursor.nextEvent = 0;
      }
    }
    return true;
  };
  const auto validReaderStarts = [&](const auto &starts, size_t count) {
    return std::all_of(starts.begin(), starts.begin() + count, [&](const Start &start) {
      return preparedReaderEntry(*start.event, start.readerOffset);
    });
  };
  const auto preflight = [&](auto tracks, RuntimeScoreTransport clock, bool score, std::optional<double> scoreEntry,
                             bool switchingTimeline = false) {
    auto budget = score ? active->sharedBudgets[0] : PreparedRevision::SharedBudget{};
    for (size_t i = 0; i < active->sharedTracks.size(); ++i) {
      const auto &track = tracks[i];
      if (score && track.source.kind == Source::SCORE) {
        budget.starts += active->sharedBudgets[i + 1].starts;
        budget.voices += active->sharedBudgets[i + 1].voices;
      } else if (track.source.kind == Source::CLIP && track.clip.playing) {
        budget.starts += track.clip.playing->startsPerBlock;
        budget.voices += track.clip.playing->peakVoices;
      }
    }
    if (budget.starts > kStarts || budget.voices > capacity_ - (switchingTimeline ? voices_.size() : 0))
      return Reason::CAPACITY;
    std::array<Start, kStarts> starts;
    size_t count = 0;
    if (!collect(tracks, clock, score, scoreEntry, starts, count)) return Reason::CAPACITY;
    return validReaderStarts(starts, count) ? Reason::NONE : Reason::MISSING_BINDING;
  };

  const auto write = state.write.load(std::memory_order_acquire);
  auto read = state.processed.load(std::memory_order_relaxed);
  const auto txWrite = state.txWrite.load(std::memory_order_acquire);
  auto txRead = state.txRead.load(std::memory_order_relaxed);
  const auto matchesDependencies = [&](const SharedTransactionHeader &header) {
    return !revisionUnavailable && !orchestraFences.changing && header.project == revision &&
        header.run == state.run && header.mixer == orchestraFences.appliedMixer &&
        header.orchestra == (orchestra_ ? orchestra_->appliedRevision() : 0);
  };
  bool stopAtBoundary = false;
  for (auto index = read; index != write; ++index) {
    const auto &request = state.queue[index % kCommands].control;
    if (request.kind == Kind::STOP && request.runToken == state.run && request.requiredAppliedRevision == revision)
      stopAtBoundary = true;
  }
  for (auto index = txRead; index != txWrite; ++index) {
    const auto &request = state.transactions[index % state.transactions.size()].request;
    if (request.action == TxAction::Stop && auditionOwnsTransport() && matchesDependencies(request.header))
      stopAtBoundary = true;
  }

  const auto detachAudition = [&] {
    if (state.playingAudition == kNoAudition) return;
    state.auditions[state.playingAudition].phase.store(TxPhase::Releasing, std::memory_order_release);
    state.playingAudition = kNoAudition;
    soundingAudition_ = 0;
  };
  const auto finishAudition = [&](TxMode mode) {
    state.parkedBeat = transport_.positionBeat();
    transport_ = transport_.freshTimeline();
    if (project) {
      transport_.adopt(project->tempo, project->endBeat, project->tailSeconds, state.projectLoop);
      if (mode == TxMode::Project && project->bindingGeneration == (bindingGeneration_ ? bindingGeneration_() : 0)) {
        for (const auto &channel : project->fixedChannels) {
          if (channel.binding) *channel.binding = channel.value;
        }
      }
    }
    active = project;
    detachAudition();
    state.transactionMode = mode;
    state.score = false;
    state.launcher = false;
    state.scoreEntry.reset();
    state.cancelGroups(Reason::NONE);
    state.trackCount = project ? project->sharedTracks.size() : 0;
    for (size_t i = 0; i < state.trackCount; ++i) state.tracks[i] = {project->sharedTracks[i]};
    ++state.version;
  };
  for (; txRead != txWrite; ++txRead) {
    const auto &submission = state.transactions[txRead % state.transactions.size()];
    const auto &request = submission.request;
    const auto &header = request.header;
    SharedTransactionReceipt receipt{TxOutcome::Stale, TxReason::Dependency,
                                     header.command, header.candidate, 0, now, state.run, revision};
    auto *slot = submission.slot == kNoAudition ? nullptr : &state.auditions[submission.slot];
    if (request.action == TxAction::Cancel) {
      receipt.outcome = TxOutcome::Cancelled;
      receipt.reason = TxReason::None;
    } else if (request.action == TxAction::Stop && auditionOwnsTransport() && matchesDependencies(header)) {
      cancelSharedAuditionsAtBoundary();
      releaseWhere([](const Voice &) { return true; }, nullptr);
      finishAudition(TxMode::Project);
      receipt.run = ++state.run;
      receipt.outcome = TxOutcome::Applied;
      receipt.reason = TxReason::None;
    } else if (request.action == TxAction::Adopt && slot && slot->purpose == SharedTransactionPurpose::Apply) {
      if (stopAtBoundary) {
        receipt.outcome = TxOutcome::Cancelled;
        receipt.reason = TxReason::None;
      } else if (matchesDependencies(header)) {
        if (claimSharedAudition(slot->phase)) {
          slot->applyPrivateEdits();
          receipt.outcome = TxOutcome::Applied;
        } else {
          receipt.outcome = TxOutcome::Cancelled;
        }
        receipt.reason = TxReason::None;
      }
    } else if (!stopAtBoundary && matchesDependencies(header) &&
               ((request.action == TxAction::Adopt && slot) ||
                (request.action == TxAction::Return && project && auditionOwnsTransport()))) {
      const bool audition = request.action == TxAction::Adopt;
      const auto *previous = active;
      active = audition ? slot->revision.get() : project;
      const auto start = audition ? slot->startBeat : request.anchorBeat;
      auto clock = transport_.freshTimeline();
      auto loop = audition ? std::nullopt : state.projectLoop;
      auto tracks = decltype(state.tracks){};
      for (size_t i = 0; i < active->sharedTracks.size(); ++i) tracks[i].key = active->sharedTracks[i];
      const bool boundChannels = (active->fixedChannels.empty() && active->automatedChannels.empty()) ||
          active->bindingGeneration == (bindingGeneration_ ? bindingGeneration_() : 0);
      const bool validTargets = !orchestraLayout_ ||
          std::all_of(active->orchestraP1.begin(), active->orchestraP1.end(),
              [&](const auto &target) { return orchestraLayout_->canUse(target.first, 0, target.second); });
      const auto problem = boundChannels && validTargets &&
          clock.adopt(active->tempo, active->endBeat, active->tailSeconds, loop) && clock.play(start)
          ? preflight(tracks, clock, true, clock.positionBeat(), true) : Reason::MISSING_BINDING;
      if (problem != Reason::NONE) {
        active = previous;
        receipt.outcome = TxOutcome::Rejected;
        receipt.reason = problem == Reason::CAPACITY ? TxReason::Capacity : TxReason::Dependency;
      } else if (slot && !claimSharedAudition(slot->phase)) {
        active = previous;
        receipt.outcome = TxOutcome::Cancelled;
        receipt.reason = TxReason::None;
      } else {
        if (!auditionOwnsTransport()) state.projectLoop = transport_.loop();
        releaseWhere([](const Voice &) { return true; }, nullptr);
        state.cancelGroups(Reason::SUPERSEDED);
        transport_ = clock;
        detachAudition();
        if (audition) {
          state.playingAudition = submission.slot;
          soundingAudition_ = slot->header.candidate;
        } else {
          for (const auto &channel : active->fixedChannels) *channel.binding = channel.value;
        }
        state.transactionMode = audition ? TxMode::Audition : TxMode::Project;
        state.tracks = std::move(tracks);
        state.trackCount = active->sharedTracks.size();
        state.score = true;
        state.launcher = false;
        state.scoreEntry = clock.positionBeat();
        state.runOrigin = now;
        dispatchPass_ = clock.pass();
        receipt.run = ++state.run;
        receipt.outcome = TxOutcome::Applied;
        receipt.reason = TxReason::None;
        ++state.version;
      }
    } else if (stopAtBoundary && request.action == TxAction::Adopt) {
      receipt.outcome = TxOutcome::Cancelled;
      receipt.reason = TxReason::None;
    }
    if (slot) {
      slot->adoptionCommand = header.command;
      if (receipt.outcome != TxOutcome::Applied || slot->purpose == SharedTransactionPurpose::Apply) {
        if (slot->phase.load(std::memory_order_acquire) == TxPhase::Cancelled) {
          receipt.outcome = TxOutcome::Cancelled;
          receipt.reason = TxReason::None;
        }
        slot->phase.store(TxPhase::Releasing, std::memory_order_release);
      }
      slot->adoptEnqueued.store(false, std::memory_order_release);
    }
    state.recordTransaction(receipt);
  }
  state.txRead.store(txRead, std::memory_order_release);

  for (; read != write; ++read) {
    const auto &submission = state.queue[read % kCommands];
    const auto &request = submission.control;
    state.retirementThrough = request.commandId;
    auto result = resultFor(request);
    const auto reject = [&](Code code, Reason reason) {
      result.code = code;
      result.reason = reason;
      state.remember(result);
    };
    if (request.runToken != state.run) {
      reject(Code::STALE, Reason::STALE_RUN);
      continue;
    }
    if (!active || request.requiredAppliedRevision != revision) {
      reject(Code::STALE, Reason::STALE_REVISION);
      continue;
    }
    if (auditionOwnsTransport()) {
      if (request.kind != Kind::STOP) {
        reject(Code::STALE, Reason::STALE_RUN);
        continue;
      }
      cancelSharedAuditionsAtBoundary();
      ++state.run;
      auto &record = effect(result);
      releaseWhere([](const Voice &) { return true; }, &record);
      finishAudition(TxMode::Project);
      continue;
    }
    // A pending launch can cross after the control thread's snapshot and
    // restart the very same instance. Check membership before changing any
    // voice or superseding any member of an atomic reservation.
    const auto stillPending = [&](uint32_t key, uint64_t expected) {
      if (!expected) return true;
      for (const auto &group : state.groups) {
        const auto &pending = group.result;
        if (pending.identity != expected) continue;
        return std::any_of(pending.members.begin(), pending.members.begin() + pending.memberCount,
                           [key](const auto &member) { return member.trackKey == key; });
      }
      return false;
    };
    if ((request.kind == Kind::STOP_CLIP && !stillPending(request.expectedTrackKey, request.expectedPending)) ||
        (request.kind == Kind::RESERVE && std::any_of(request.changes.begin(), request.changes.end(),
            [&](const auto &change) { return !stillPending(change.trackKey, change.expectedPending); }))) {
      reject(Code::STALE, Reason::STALE_SOURCE);
      continue;
    }
    if (request.kind == Kind::STOP_CLIP) {
      if (!knownTrack(request.expectedTrackKey)) {
        reject(Code::STALE, Reason::STALE_SOURCE);
        continue;
      }
      auto &track = state.tracks[trackIndex(request.expectedTrackKey)];
      if (track.source.kind != Source::CLIP || track.source.instanceId != request.expectedClipInstance) {
        reject(Code::STALE, Reason::STALE_SOURCE);
        continue;
      }
      const auto old = track.source.instanceId;
      track.source = {Source::STOPPED, 0};
      track.clip = {};
      result.members[result.memberCount++] = {track.key, track.source, transport_.positionBeat()};
      auto &record = effect(result);
      releaseWhere([&](const Voice &voice) { return voice.trackKey == track.key && voice.clipId == old; }, &record);
      ++state.version;
      continue;
    }
    if (request.kind == Kind::STOP_ALL_CLIPS) {
      const auto withinScope = [&](const RuntimeScoreSharedMember &member) {
        return member.source.kind == Source::CLIP ||
            (knownTrack(member.trackKey) && state.tracks[trackIndex(member.trackKey)].source.kind == Source::CLIP);
      };
      for (size_t i = 0; i < state.trackCount; ++i) {
        const auto &track = state.tracks[i];
        if (track.source.kind == Source::CLIP) {
          result.members[result.memberCount++] = {track.key, {Source::STOPPED, 0}, 0};
        }
      }
      auto slot = state.groups.end();
      if (result.memberCount) {
        if (transport_.state() == State::Playing) {
          result.crossing = crossingFor(request, transport_, active->sharedTiming->grid);
          if (!result.crossing) {
            reject(Code::MISSED, Reason::INVALID_TRANSPORT);
            continue;
          }
        }
        slot = std::find_if(state.groups.begin(), state.groups.end(), [&](const auto &group) {
          return !group.result.identity || std::all_of(group.result.members.begin(),
              group.result.members.begin() + group.result.memberCount, withinScope);
        });
        if (slot == state.groups.end()) {
          reject(Code::REJECTED, Reason::CAPACITY);
          continue;
        }
      }
      for (size_t i = 0; i < state.trackCount; ++i) {
        const auto &track = state.tracks[i];
        state.removePending(track.key, 0, Reason::SUPERSEDED, track.source.kind == Source::CLIP
            ? std::nullopt : std::optional{Source::CLIP});
      }
      if (!result.memberCount) {
        effect(result);
        continue;
      }
      result.code = Code::RESERVED;
      slot->result = result;
      slot->ready = true;
      state.remember(result);
      continue;
    }
    if (request.kind == Kind::RESERVE) {
      if (request.changes.empty() ||
          std::any_of(request.changes.begin(), request.changes.end(), [&](const auto &change) {
            return !knownTrack(change.trackKey);
          })) {
        reject(Code::REJECTED, Reason::MISSING_BINDING);
        continue;
      }
      result.crossing = submission.crossing;
      if (!submission.observedRolling && transport_.state() == State::Playing) {
        result.crossing = crossingFor(request, transport_, active->sharedTiming->grid);
      }
      if ((result.crossing && result.crossing->frame < now) ||
          (!result.crossing && (submission.observedRolling || request.crossing || transport_.state() != State::Stopped))) {
        reject(Code::MISSED, Reason::INVALID_TRANSPORT);
        continue;
      }
      auto group = std::find_if(state.groups.begin(), state.groups.end(), [](const auto &value) {
        return !value.result.identity;
      });
      if (group == state.groups.end()) {
        group = std::find_if(state.groups.begin(), state.groups.end(), [&](const auto &value) {
          return std::all_of(value.result.members.begin(), value.result.members.begin() + value.result.memberCount,
              [&](const auto &member) {
                return std::any_of(request.changes.begin(), request.changes.end(),
                    [&](const auto &change) { return change.trackKey == member.trackKey; });
              });
        });
        if (group == state.groups.end()) {
          reject(Code::REJECTED, Reason::CAPACITY);
          continue;
        }
      }
      for (const auto &change : request.changes) {
        state.removePending(change.trackKey, 0, Reason::SUPERSEDED);
        group->entries[result.memberCount] = change.entry;
        result.members[result.memberCount++] = {change.trackKey, change.source, 0};
      }
      result.code = Code::RESERVED;
      group->result = result;
      group->ready = request.prepared;
      state.remember(result);
      continue;
    }
    if (request.kind == Kind::READY || request.kind == Kind::CANCEL) {
      const auto group = std::find_if(state.groups.begin(), state.groups.end(), [&](const auto &value) {
        return value.result.identity == request.targetCommandId;
      });
      if (group == state.groups.end() || group->result.run != state.run) {
        reject(Code::STALE, Reason::INVALID_TRANSPORT);
        continue;
      }
      result.crossing = group->result.crossing;
      if (request.kind == Kind::READY) {
        group->ready = true;
        group->result.code = Code::READY;
        state.remember(group->result);
        result.code = Code::READY;
      } else {
        result.code = Code::CANCELLED;
        for (size_t i = 0; i < group->result.memberCount; ++i) {
          const auto &member = group->result.members[i];
          if (request.trackKeys.empty() ||
              std::find(request.trackKeys.begin(), request.trackKeys.end(), member.trackKey) != request.trackKeys.end()) {
            result.members[result.memberCount++] = member;
          }
        }
        if (!result.memberCount) {
          reject(Code::STALE, Reason::INVALID_TRANSPORT);
          continue;
        }
        if (request.trackKeys.empty()) {
          group->result.code = Code::CANCELLED;
          state.remember(group->result);
          group->result.identity = 0;
        } else {
          for (auto key : request.trackKeys) state.removePending(key, request.targetCommandId, Reason::NONE);
        }
      }
      state.remember(result);
      continue;
    }

    if (stockScore_ && (request.kind == Kind::JOIN_SCORE || request.kind == Kind::SEEK ||
                        request.kind == Kind::SET_LOOP)) {
      reject(Code::REJECTED, Reason::INVALID_TRANSPORT);
      continue;
    }
    auto clock = transport_;
    bool score = state.score;
    bool valid = false;
    const bool positionedJoin = request.kind == Kind::PLAY && clock.state() == State::Playing && !score;
    switch (request.kind) {
    case Kind::PLAY:
      if (positionedJoin) {
        valid = !stockScore_ &&
            (!request.boundedEndBeat || *request.boundedEndBeat > request.positionBeat) &&
            clock.setBoundedEnd(request.boundedEndBeat) && clock.seek(request.positionBeat);
        if (valid) score = true;
      } else {
        // An intact unbounded Score declares its start beat as the candidate
        // end. Csound still owns the run's natural completion.
        if (stockScore_ && active && active->endBeat == request.positionBeat)
          clock.setOpenEnded(true);
        valid = clock.setBoundedEnd(request.boundedEndBeat) && clock.play(request.positionBeat);
        if (valid) score = true;
      }
      break;
    case Kind::JOIN_SCORE:
      valid = clock.state() == State::Playing && !score;
      if (valid) score = true;
      break;
    case Kind::PAUSE: valid = clock.pause(); break;
    case Kind::RESUME: valid = clock.resume(); break;
    case Kind::SEEK:
      // Stage both changes on the trial clock. A refused seek retains the old range.
      valid = (!request.clearBoundedEnd || clock.setBoundedEnd(std::nullopt)) &&
              clock.seek(request.positionBeat);
      break;
    case Kind::SET_LOOP:
      valid = clock.setLoop(request.loop
          ? std::make_optional(RuntimeScoreTransport::Loop{request.loop->startBeat, request.loop->endBeat})
          : std::nullopt);
      break;
    case Kind::STOP:
      clock.park();
      clock.setBoundedEnd(std::nullopt);
      clock.setOpenEnded(false);
      score = false;
      valid = true;
      break;
    default: break;
    }
    if (!valid) {
      reject(Code::REJECTED, Reason::INVALID_TRANSPORT);
      continue;
    }
    auto scoreEntry = state.scoreEntry;
    if (request.kind == Kind::PLAY || request.kind == Kind::JOIN_SCORE ||
        request.kind == Kind::SEEK || request.kind == Kind::RESUME) {
      scoreEntry = clock.positionBeat();
    }
    if (request.kind == Kind::STOP) scoreEntry.reset();
    std::optional<decltype(state.tracks)> resumedTracks;
    if (request.kind == Kind::RESUME) {
      resumedTracks = state.tracks;
      for (size_t i = 0; i < state.trackCount; ++i) {
        auto &cursor = (*resumedTracks)[i].clip;
        if (!cursor.playing) continue;
        cursor.origin += now - state.pausedAt;
        if (cursor.playing->audioReader) {
          cursor.entryReference = std::max(0.L, now - (cursor.origin + cursor.cycle * cursor.playing->duration));
          cursor.nextEvent = 0;
          cursor.started = false;
        }
      }
    }
    const auto problem = request.kind == Kind::STOP || request.kind == Kind::PAUSE ? Reason::NONE :
        preflight(resumedTracks ? *resumedTracks : state.tracks, clock, score, scoreEntry);
    if (problem != Reason::NONE) {
      reject(Code::REJECTED, problem);
      continue;
    }
    const bool restart = transport_.state() == State::Stopped && request.kind == Kind::PLAY;
    if (restart || request.kind == Kind::STOP) ++state.run;
    if (restart) state.runOrigin = now;
    transport_ = clock;
    state.score = score;
    state.scoreEntry = scoreEntry;
    if (resumedTracks) state.tracks = std::move(*resumedTracks);
    if (request.kind == Kind::PAUSE) state.pausedAt = now;
    auto &record = effect(result);
    if (request.kind == Kind::SET_LOOP) {
      record.loop = request.loop.value_or(RuntimeScoreLoop{false, 0, 0});
    }
    if (request.kind == Kind::STOP || request.kind == Kind::SEEK || request.kind == Kind::PAUSE ||
        positionedJoin) {
      state.cancelGroups(Reason::NONE);
      const bool keepsClips = request.kind == Kind::SEEK || positionedJoin;
      releaseWhere([&](const Voice &voice) { return !keepsClips || !voice.clipId; }, &record);
    }
    if (request.kind == Kind::STOP) {
      cancelSharedAuditionsAtBoundary();
      if (orchestra_) orchestra_->invalidate();
      state.launcher = false;
      for (size_t i = 0; i < state.trackCount; ++i) {
        state.tracks[i].source = {};
        state.tracks[i].clip = {};
        state.tracks[i].scoreEntry.reset();
      }
    }
  }
  state.processed.store(read, std::memory_order_release);

  if (stockScore_) {
    // Csound owns Score time, structural statements and natural completion.
    // Park without consuming a score event or advancing the orchestra clock.
    if (state.score && transport_.state() == State::Playing) {
      stockScoreStarted_ = true;
      return Boundary::Continue;
    }
    sharedDidPerformBlock();
    captureShared();
    if (stockScoreStarted_ && transport_.state() == State::Stopped) return Boundary::Stopped;
    return Boundary::WaitForScore;
  }

  if (!active) return Boundary::Continue;
  if (orchestra_ && !auditionOwnsTransport()) {
    orchestraFences.score = revision;
    if (const auto *claim = orchestra_->probe(orchestraFences, orchestraFrame, 1)) {
      const auto minimumP1 = [claim](const auto &minima) {
        const auto found = minima.find(claim->target);
        return found == minima.end() ? std::numeric_limits<double>::infinity() : found->second;
      };
      auto minimum = minimumP1(active->orchestraP1);
      for (size_t index = 0; index < state.trackCount; ++index) {
        const auto &clip = state.tracks[index].clip.playing;
        if (clip) minimum = std::min(minimum, minimumP1(clip->orchestraP1));
      }
      const auto originalTargetsValid = [&] {
        if (!claim->withdrawTarget) return true;
        for (const auto &[track, target] : active->orchestraTrackTargets) {
          if (target != claim->withdrawTarget) continue;
          const auto candidates = active->orchestraTrackFallbacks.find(track);
          if (candidates != active->orchestraTrackFallbacks.end() &&
              !validOrchestraFallbacks(candidates->second, target)) return false;
          for (const auto &clip : active->clips) {
            if (clip->trackKey == track && !validOrchestraFallbacks(clip->orchestraFallbacks, target))
              return false;
          }
          const auto index = trackIndex(track);
          if (index < state.trackCount && state.tracks[index].key == track) {
            const auto &playing = state.tracks[index].clip.playing;
            if (playing && !validOrchestraFallbacks(playing->orchestraFallbacks, target)) return false;
          }
        }
        return true;
      };
      // Hold the same prepared slot for up to 250 ms of audio. Short gaps
      // between Clip notes can be narrower than one control round trip.
      const bool ordered = !claim->target || orchestraLayout_->canUse(claim->target, claim->address, minimum);
      if (orchestra_->confirmClaim(ordered, static_cast<uint64_t>(sampleRate_ / 4))) {
        if (!originalTargetsValid())
          orchestra_->refuseClaim("Track notes have unresolved original instrument targets. Correct the original targets before clearing the Track instrument.");
        else if (!orchestraLayout_->adoptOwnerChange(*claim, minimum))
          orchestra_->refuseClaim();
      }
    }
  }
  releaseDueVoices();
  for (auto &group : state.groups) {
    auto &result = group.result;
    if (!result.identity || (result.crossing && result.crossing->frame > now) ||
        (!result.crossing && !group.ready)) continue;
    const auto rejectGroup = [&](Code code, Reason reason) {
      result.code = code;
      result.reason = reason;
      state.remember(result);
      result.identity = 0;
    };
    if (result.run != state.run) {
      rejectGroup(Code::STALE, Reason::STALE_RUN);
      continue;
    }
    if (!group.ready || (result.crossing && result.crossing->frame != now)) {
      rejectGroup(Code::MISSED, Reason::UNREADY);
      continue;
    }
    const auto end = result.members.begin() + result.memberCount;
    if (revisionUnavailable && std::any_of(result.members.begin(), end, [](const auto &member) {
          return member.source.kind == Source::SCORE;
        })) {
      rejectGroup(Code::REJECTED, Reason::UNREADY);
      continue;
    }
    if ((!active->fixedChannels.empty() || !active->automatedChannels.empty()) &&
        active->bindingGeneration != (bindingGeneration_ ? bindingGeneration_() : 0)) {
      rejectGroup(Code::REJECTED, Reason::MISSING_BINDING);
      continue;
    }
    auto clock = transport_;
    auto tracks = state.tracks;
    bool valid = true;
    // A fresh FromStart command can reuse a resident Clip instance.
    // Treat that as a new activation, even on a Track already playing
    // the same source. Retried command IDs are handled before this point.
    const auto retriggers = [&](size_t i) {
      return result.members[i].source.kind == Source::CLIP &&
             group.entries[i] == ClipLaunchMode::FromStart;
    };
    bool launch = false;
    for (size_t i = 0; i < result.memberCount; ++i) {
      auto &member = result.members[i];
      if (!knownTrack(member.trackKey)) {
        valid = false;
        break;
      }
      auto &track = tracks[trackIndex(member.trackKey)];
      if (!retriggers(i) && sameSource(track.source, member.source)) continue;
      if (member.source.kind != Source::CLIP) {
        track.source = member.source;
        track.clip = {};
        member.entryBeat = result.crossing ? result.crossing->position.beat : 0;
        track.scoreEntry = member.source.kind == Source::SCORE ? std::optional{member.entryBeat} : std::nullopt;
        continue;
      }
      const auto clipIndex = active->clipIndex(member.source.instanceId);
      if (clipIndex >= active->clips.size() || active->clips[clipIndex]->trackKey != member.trackKey) {
        valid = false;
        break;
      }
      const auto &clip = active->clips[clipIndex];
      if (orchestraLayout_ &&
          (std::any_of(clip->orchestraOwners.begin(), clip->orchestraOwners.end(), [&](const auto &binding) {
            return !orchestraLayout_->acceptsOwner(binding.first, binding.second);
          }) ||
          (clip->orchestraTrackTarget && !orchestraLayout_->dispatchP1(clip->orchestraTrackTarget) &&
           !validOrchestraFallbacks(clip->orchestraFallbacks)))) {
        valid = false;
        break;
      }
      long double phase = 0;
      if (group.entries[i] == ClipLaunchMode::FromProject && result.crossing) {
        phase = clipPhase(clock.projectFrameAt(result.crossing->position.beat), clip->duration);
      } else if (group.entries[i] == ClipLaunchMode::FromClip && track.clip.playing) {
        phase = clipPhase(now - track.clip.origin, track.clip.playing->duration);
        phase = clipPhase(phase, clip->duration);
      }
      member.entryBeat = static_cast<double>(phase / (clip->duration / clip->durationBeats));
      track.source = member.source;
      track.scoreEntry.reset();
      track.clip = {};
      track.clip.playing = clip;
      track.clip.origin = now - phase;
      track.clip.entryReference = phase;
      if (!clip->audioReader) {
        const auto firstOpen = phase - quantum_ / 2.L;
        track.clip.nextEvent = std::lower_bound(clip->events.begin(), clip->events.end(), firstOpen,
            [](const auto &event, long double frame) { return event.startFrame < frame; }) - clip->events.begin();
      }
      clock.setOpenEnded(true);
      launch = true;
    }
    if (!valid) {
      rejectGroup(Code::REJECTED, Reason::MISSING_BINDING);
      continue;
    }
    if (result.crossing && clock.frameAt(result.crossing->position.beat, result.crossing->position.pass) != now) {
      rejectGroup(Code::MISSED, Reason::UNREADY);
      continue;
    }
    const bool start = !result.crossing && clock.state() == State::Stopped;
    if (start && (!launch || !clock.play(0))) {
      rejectGroup(Code::REJECTED, Reason::INVALID_TRANSPORT);
      continue;
    }
    const auto problem = preflight(tracks, clock, state.score, state.scoreEntry);
    if (problem != Reason::NONE) {
      rejectGroup(Code::REJECTED, problem);
      continue;
    }
    transport_ = clock;
    if (start) {
      ++state.run;
      state.runOrigin = now;
    }
    state.launcher = state.launcher || launch;
    auto &record = effect(result);
    for (size_t i = 0; i < result.memberCount; ++i) {
      const auto key = result.members[i].trackKey;
      const auto index = trackIndex(key);
      if (!retriggers(i) && sameSource(state.tracks[index].source, tracks[index].source)) continue;
      const auto old = state.tracks[index].source.instanceId;
      releaseWhere([&](const Voice &voice) { return voice.trackKey == key && voice.clipId == old; }, &record);
    }
    state.tracks = std::move(tracks);
    result.identity = 0;
    ++state.version;
  }

  const bool startOrchestra = orchestraLayout_ && !orchestraClockStarted_ &&
      transport_.state() == State::Playing && (state.score || state.launcher);
  std::array<Start, kStarts> starts;
  size_t count = 0;
  auto clock = transport_;
  auto tracks = state.tracks;
  const bool pendingLaunch = std::any_of(state.groups.begin(), state.groups.end(), [](const auto &group) {
    return group.result.identity && std::any_of(group.result.members.begin(),
        group.result.members.begin() + group.result.memberCount,
        [](const auto &member) { return member.source.kind == Source::CLIP; });
  });
  clock.setOpenEnded(state.launcher || pendingLaunch);
  if (!collect(tracks, clock, state.score, state.scoreEntry, starts, count) ||
      !validReaderStarts(starts, count)) {
    recordDispatchFailure(0, -3);
    return Boundary::Failed;
  }
  transport_ = clock;
  if (state.score && clock.state() == State::Playing) state.scoreEntry.reset();
  for (size_t i = 0; i < state.trackCount; ++i) {
    if (!sameSource(state.tracks[i].source, tracks[i].source) ||
        state.tracks[i].clip.playing != tracks[i].clip.playing) ++state.version;
  }
  if (state.score && dispatchPass_ != transport_.processedPass()) {
    dispatchPass_ = transport_.processedPass();
    releaseWhere([&](const Voice &voice) { return !voice.clipId && voice.pass != dispatchPass_; }, nullptr);
  }
  if (transport_.state() == State::Draining) {
    const bool bounded = transport_.hasBoundedEnd();
    releaseWhere([bounded](const Voice &voice) { return voice.clipId != 0 || (bounded && voice.scoreReader); }, nullptr);
    state.cancelGroups(Reason::NONE);
  }
  std::sort(starts.begin(), starts.begin() + count, [](const auto &a, const auto &b) {
    const auto p1 = [](const Start &start) {
      return start.resolvedP1 ? start.resolvedP1 : start.event->event.pfields[0];
    };
    // Stock numeric score sorting compares the integer instrument number, then
    // warped duration, then authored row order. Dispatch still uses the exact p1.
    return std::tuple(a.when, std::trunc(p1(a)), a.duration, a.event->scoreOrder, a.clipId, a.event->event.key) <
           std::tuple(b.when, std::trunc(p1(b)), b.duration, b.event->scoreOrder, b.clipId, b.event->event.key);
  });
  for (size_t i = 0; i < count && !faulted_; ++i) {
    const auto &start = starts[i];
    if (start.clipId || start.pass == dispatchPass_) {
      const auto elapsed = std::max(0.L, start.when - state.runOrigin);
      const double secondsPerBeat = active->tempo.secondsAt(1);
      // The disk reference converts a binary64 frame position to beats. Dividing
      // in extended precision first can move a half-block release by one k-period.
      const double performedBeat = static_cast<double>(elapsed) / (sampleRate_ * secondsPerBeat);
      const double audibleStart = soundingAudition_ ? static_cast<double>(elapsed / sampleRate_) :
          performedBeat * secondsPerBeat;
      // Stock fixed-tempo Score warps the nominal endpoints before subtracting.
      const double warpedEnd = (performedBeat + start.event->event.pfields[2]) * secondsPerBeat;
      const double warpedDuration = warpedEnd - audibleStart;
      const double duration = !soundingAudition_ && !start.useRemainingDuration && warpedDuration > 0
          ? warpedDuration : static_cast<double>(start.duration / sampleRate_);
      const double periodsPerSecond = sampleRate_ / quantum_;
      const long double roundedEnd = std::floor((audibleStart + duration) * periodsPerSecond + 0.5) * quantum_;
      const long double elapsedAtDispatch = now - state.runOrigin;
      // Csound schedules from the injected block. Keep its release at the
      // stock rounded end even when the authored onset rounded separately.
      const double scheduledDuration = std::max(std::numeric_limits<double>::min(),
          static_cast<double>((roundedEnd - elapsedAtDispatch) / sampleRate_));
      dispatch(*start.event, start.pass, start.duration, start.clipId, start.end, audibleStart,
               start.readerOffset, duration, scheduledDuration, start.automationValues, start.resolvedP1);
    }
  }
  if (startOrchestra && !faulted_) beginOrchestraClock(now);
  // The previous cursors keep collected events alive across a wrap or One-shot end.
  state.tracks = std::move(tracks);
  if (!active->launcherAutomation && state.score && transport_.state() != State::Stopped) {
    active->automation->processAtProjectBeat(transport_.positionBeat());
  }
  if (transport_.state() == State::Completed && state.playingAudition != kNoAudition) {
    const auto &slot = state.auditions[state.playingAudition];
    state.recordTransaction({TxOutcome::Ended, TxReason::None, slot.adoptionCommand,
                             slot.header.candidate, 0, now, state.run, revision});
    finishAudition(TxMode::Parked);
  } else if (transport_.state() == State::Completed) {
    sharedNaturalCompletion_ = true;
    state.cancelGroups(Reason::NONE);
    state.score = false;
    state.launcher = false;
    state.scoreEntry.reset();
    ++state.run;
    transport_.park();
    transport_.setOpenEnded(false);
    transport_.setBoundedEnd(std::nullopt);
    for (size_t i = 0; i < state.trackCount; ++i) {
      state.tracks[i].source = {};
      state.tracks[i].clip = {};
      state.tracks[i].scoreEntry.reset();
    }
    ++state.version;
  }
  // Managed input can sound before launch and after Park. Evaluate the
  // opted-in lane at the final Mixer beat of this boundary, just like Sends.
  if (active && active->launcherAutomation)
    active->automation->processAtProjectBeat(mixerAutomationBeat());
  return faulted_ ? Boundary::Failed : Boundary::Continue;
}

void RuntimeScoreSession::beginOrchestraClock(uint64_t frame) noexcept {
  if (!orchestraLayout_ || orchestraClockStarted_) return;
  // Project helpers start on the first musical block, including an input-only
  // performance, and retain their state and tails for the whole host.
  orchestraLayout_->setClockOrigin(frame);
  if (orchestraLayout_->hasStartupHelpers()) orchestraLayout_->startHelpers(csound_);
  orchestraClockStarted_ = true;
}

} // namespace blue
