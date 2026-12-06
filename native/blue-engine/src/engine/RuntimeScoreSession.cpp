#include "RuntimeScoreSession.h"

#include <algorithm>
#include <cmath>
#include <chrono>
#include <cstdlib>
#include <cstdio>
#include <string_view>

namespace blue {
namespace {

using Code = RuntimeScoreResultCode;
using Rejection = RuntimeScoreRejectionKind;
using State = RuntimeScoreTransport::State;
using Transport = RuntimeScoreWireTransport;

Transport wireTransport(State state) noexcept {
  switch (state) {
  case State::Playing: return Transport::PLAYING;
  case State::Paused: return Transport::PAUSED;
  case State::Draining: return Transport::DRAINING;
  case State::Completed: return Transport::COMPLETED;
  case State::Stopped: return Transport::STOPPED;
  }
  return Transport::STOPPED;
}

bool validFrame(long double frame) noexcept {
  return frame >= 0 && frame <= 0x1p52;
}

uint64_t roundFrames(long double value) noexcept {
  if (!(value > 0)) return 0;
  return static_cast<uint64_t>(std::llround(value));
}

} // namespace

RuntimeScoreSession::RuntimeScoreSession(
    RuntimeScoreOwner owner, double sampleRate, uint32_t quantum,
    csound::CSOUND *csound, const csound::ScoreVoiceApi &host,
    AutomationManager::ChannelResolver channelResolver,
    AutomationManager::BindingGenerationProvider bindingGeneration, bool clips)
    : owner_(owner), sampleRate_(sampleRate), quantum_(quantum),
      capacity_(host.info.maxRecords), clips_(clips), csound_(csound), host_(host),
      channelResolver_(std::move(channelResolver)), bindingGeneration_(std::move(bindingGeneration)),
      transport_(sampleRate, quantum) {
  const size_t initialReserve = std::min<uint32_t>(capacity_, 4096);
  const char *profile = std::getenv("BLUE_RUNTIME_SCORE_PROFILE_BLOCKS");
  if (profile && std::string_view(profile) == "1") {
    blockProfile_ = std::make_unique<std::array<BlockProfile, 128>>();
  }
  voices_.reserve(initialReserve);
  replacements_.reserve(initialReserve);
}

RuntimeScoreSession::~RuntimeScoreSession() {
  if (blockProfile_) {
    for (size_t i = 0; i < profileCount_; ++i) {
      const auto &row = (*blockProfile_)[i];
      std::fprintf(stderr, "BLUE_SCORE_PROFILE %llu %lld %zu %lld %lld\n",
                   static_cast<unsigned long long>(row.revision),
                   static_cast<long long>(row.adoptionNs), row.dispatches,
                   static_cast<long long>(row.dispatchNs), static_cast<long long>(row.initNs));
    }
    std::fputs("BLUE_SCORE_PROFILE_END\n", stderr);
  }
}

bool RuntimeScoreSession::prepareHost() {
  if (capacity_ == 0 || capacity_ > 4096) {
    return false;
  }
  return host_.prepare(csound_, capacity_) == 0;
}

const std::string *RuntimeScoreSession::bindChannels(PreparedRevision &revision) {
  revision.bindingGeneration.reset();
  const auto generation = bindingGeneration_ ? bindingGeneration_() : 0;
  if (const auto *missing = revision.automation->bindProjectChannels(generation)) return missing;
  for (auto &channel : revision.fixedChannels) {
    channel.binding = channelResolver_ ? channelResolver_(channel.name) : nullptr;
    if (!channel.binding) return &channel.name;
  }
  revision.bindingGeneration = generation;
  return nullptr;
}

bool RuntimeScoreSession::bindInitialChannels(std::string &error) {
  // start() has rebuilt Csound's bindings and has not launched the perform thread yet.
  if (!initialRevision_) {
    error = "Runtime Score has no staged revision to bind";
    return false;
  }
  if (const auto *missing = bindChannels(*initialRevision_)) {
    error = "Runtime Score requires a Csound control channel named '" + *missing + "'";
    return false;
  }
  return true;
}

RuntimeScoreSession::PreparedRevision::Iterator
RuntimeScoreSession::PreparedRevision::firstAt(long double frame) const noexcept {
  return std::lower_bound(events.begin(), events.end(), frame,
                          [](const PreparedEvent &entry, long double value) {
    return entry.startFrame < value;
  });
}

RuntimeScoreSession::PreparedRevision::Iterator
RuntimeScoreSession::PreparedRevision::firstAtBeat(double beat) const noexcept {
  return std::lower_bound(events.begin(), events.end(), beat,
                          [](const PreparedEvent &entry, double value) {
    return entry.event.startBeat < value;
  });
}

std::pair<RuntimeScoreSession::PreparedRevision::Iterator, RuntimeScoreSession::PreparedRevision::Iterator>
RuntimeScoreSession::PreparedRevision::dueEvents(const RuntimeScoreTransport::Window &window) const noexcept {
  const auto after = [&](long double frame) {
    return std::upper_bound(events.begin(), events.end(), frame,
                            [](long double value, const PreparedEvent &entry) {
      return value < entry.startFrame;
    });
  };
  const auto first = window.firstBeat ? firstAtBeat(*window.firstBeat) :
                     window.includeBegin ? firstAt(window.begin) : after(window.begin);
  const auto last = window.exclusiveEndBeat ? firstAtBeat(*window.exclusiveEndBeat) :
                    window.includeEnd ? after(window.end) : firstAt(window.end);
  return {first, std::max(first, last)};
}

bool RuntimeScoreSession::PreparedRevision::fitsLoop(std::optional<RuntimeScoreTransport::Loop> loop,
                                                     double sampleRate, uint32_t quantum) const noexcept {
  if (!loop) return true;
  const long double start = tempo.secondsAt(loop->startBeat) * sampleRate;
  const long double end = tempo.secondsAt(loop->endBeat) * sampleRate;
  const auto first = firstAtBeat(loop->startBeat);
  const auto last = firstAtBeat(loop->endBeat);
  constexpr auto limit = RUNTIME_SCORE_MAX_DUE_EVENTS;
  if (last - first <= limit) return true;
  // Linear windows were checked during preparation. Only the last 64 onsets
  // can begin an overflowing 65-onset window that straddles the wrap.
  for (size_t outgoing = 1; outgoing <= limit; ++outgoing) {
    if ((end - (last - outgoing)->startFrame) +
        ((first + (limit - outgoing))->startFrame - start) < quantum) return false;
  }
  return true;
}

const RuntimeScoreSession::PreparedEvent *
RuntimeScoreSession::PreparedRevision::find(uint64_t key) const noexcept {
  const auto match = std::lower_bound(byKey.begin(), byKey.end(), key,
                                     [&](size_t index, uint64_t value) {
    return events[index].event.key < value;
  });
  if (match == byKey.end() || events[*match].event.key != key) {
    return nullptr;
  }
  return &events[*match];
}

std::unique_ptr<RuntimeScoreSession::PreparedRevision>
RuntimeScoreSession::prepare(RuntimeScoreCandidate candidate, RuntimeScoreRejection &failure) {
  failure.kind = Rejection::INVALID_SCORE;
  std::vector<RuntimeScoreTempoMap::Point> points;
  points.reserve(candidate.tempo.size());
  for (const auto &point : candidate.tempo) {
    points.push_back({point.beat, point.bpm, point.linear});
  }
  auto tempo = RuntimeScoreTempoMap::prepare(points);
  if (candidate.clips.has_value() != clips_ ||
      (clips_ && (!candidate.events.empty() || !candidate.automations.empty() ||
                   candidate.tempo.size() != 1 || candidate.tempo.front().linear ||
                   candidate.endBeat != 0 || candidate.tailSeconds != 0 || candidate.loop ||
                   candidate.reanchorBeat))) return nullptr;
  if (!tempo || !validFrame(tempo->secondsAt(candidate.endBeat) * sampleRate_)) {
    return nullptr;
  }

  auto store = std::make_shared<AutomationStore>();
  if (!candidate.automations.empty() &&
      store->createAutomations(candidate.automations) != AutomationPrepareError::Ok) {
    return nullptr;
  }
  std::unordered_set<std::string> automatedChannels;
  automatedChannels.reserve(candidate.automations.size());
  for (const auto &entry : candidate.automations) {
    if (entry.enabled) {
      automatedChannels.insert(entry.channelName);
    }
  }
  auto revision = std::make_unique<PreparedRevision>(PreparedRevision{
      candidate.revision, candidate.expectedAppliedRevision, candidate.endBeat,
      candidate.tailSeconds, std::move(*tempo), {}, {},
      std::make_unique<AutomationManager>(store, AutomationManager::ChannelWriter{},
                                          channelResolver_, bindingGeneration_),
      std::move(automatedChannels), candidate.loop, candidate.reanchorBeat, {}, std::nullopt, 0, {}, {}, {},
  });
  for (auto &[name, value] : candidate.fixedChannels) {
    revision->fixedChannels.push_back({std::move(name), value});
  }
  if (candidate.expectedAppliedRevision != 0) {
    if (const auto *missing = bindChannels(*revision)) {
      if (missing->size() < failure.channel.size()) {
        failure.kind = Rejection::MISSING_CHANNEL;
        std::copy(missing->begin(), missing->end(), failure.channel.begin());
      }
      return nullptr;
    }
  }
  revision->events.reserve(candidate.events.size());
  revision->byKey.reserve(candidate.events.size());
  for (auto &event : candidate.events) {
    const long double start = revision->tempo.secondsAt(event.startBeat) * sampleRate_;
    const long double end = revision->tempo.secondsAt(event.endBeat) * sampleRate_;
    if (!validFrame(start) || !validFrame(end) || start >= end || event.pfields.size() < 3 ||
        event.pfields.size() > RUNTIME_SCORE_MAX_PFIELDS ||
        event.pfields.size() > host_.info.maxPfields ||
        (host_.supportsTarget && !host_.supportsTarget(csound_, event.pfields[0]))) {
      return nullptr;
    }
    const auto size = revision->events.size();
    if (size >= RUNTIME_SCORE_MAX_DUE_EVENTS &&
        start - revision->events[size - RUNTIME_SCORE_MAX_DUE_EVENTS].startFrame < quantum_) {
      failure = {Rejection::STARTS_PER_BLOCK, RUNTIME_SCORE_MAX_DUE_EVENTS};
      return nullptr;
    }
    revision->byKey.push_back(size);
    revision->events.push_back({std::move(event), start, end});
  }
  std::sort(revision->byKey.begin(), revision->byKey.end(), [&](size_t left, size_t right) {
    return revision->events[left].event.key < revision->events[right].event.key;
  });
  if (clips_) {
    revision->launchMode = candidate.clipLaunchMode;
    if (revision->launchMode > ClipLaunchMode::FromProject ||
        candidate.clipLaunchGrid.size() > RUNTIME_SCORE_MAX_TEMPO_POINTS) return nullptr;
    const long double framesPerBeat = sampleRate_ * 60.0L / candidate.tempo.front().bpm;
    for (const auto &point : candidate.clipLaunchGrid) {
      const auto start = point.startBeat * framesPerBeat;
      const auto interval = point.intervalBeats * framesPerBeat;
      if (!validFrame(start) || !validFrame(interval) || interval <= 0 ||
          (revision->clipGrid.empty() ? start != 0 : start <= revision->clipGrid.back().startFrame)) return nullptr;
      revision->clipGrid.push_back({start, interval});
    }
    if (!prepareClips(std::move(*candidate.clips), framesPerBeat, *revision, failure)) return nullptr;
  } else if (!candidate.clipLaunchGrid.empty() || candidate.clipLaunchMode != ClipLaunchMode::FromStart) return nullptr;
  return revision;
}

RuntimeScoreResult RuntimeScoreSession::publish(RuntimeScoreCandidate candidate, uint64_t channelReceipt) {
  reclaim();
  const auto revision = candidate.revision;
  if (candidate.owner != owner_ || isClosed()) {
    return {revision, Code::STALE_OWNER};
  }
  if (revision == appliedRevision_) {
    return {revision, Code::APPLIED, appliedFrame_};
  }
  if (revision == acceptedRevision_) {
    return {revision, Code::ADMITTED};
  }
  if (revision != 0 && revision == rejectedRevision_.identity) {
    return rejectedRevision_;
  }
  if (revision <= highestRevision_) {
    return {revision, Code::DEPENDENCY};
  }
  if (acceptedRevision_ != appliedRevision_) {
    return {revision, Code::DEFERRED};
  }
  if (candidate.expectedAppliedRevision != appliedRevision_) {
    return {revision, Code::DEPENDENCY};
  }
  RuntimeScoreRejection rejection;
  auto prepared = prepare(std::move(candidate), rejection);
  if (!prepared) {
    highestRevision_ = revision;
    rejectedRevision_ = {revision, Code::REJECTED, 0, rejection};
    return rejectedRevision_;
  }
  prepared->channelReceipt = channelReceipt;
  auto *preparedPtr = prepared.get();
  std::unique_ptr<const PreparedRevision> pending = std::move(prepared);
  if (!publication_.enqueue(pending)) {
    return {revision, Code::DEFERRED};
  }
  if (appliedRevision_ == 0) {
    initialRevision_ = preparedPtr;
  }
  highestRevision_ = revision;
  acceptedRevision_ = revision;
  return {revision, Code::ADMITTED};
}

void RuntimeScoreSession::remember(RuntimeScoreResult result) noexcept {
  results_[nextResult_++ % results_.size()] = result;
}

void RuntimeScoreSession::reclaim() noexcept {
  while (const auto result = publication_.reclaim()) {
    initialRevision_ = nullptr;
    if (result->applied) {
      appliedRevision_ = result->revision;
      appliedFrame_ = result->frame;
      if (rejectedRevision_.identity == result->revision) {
        rejectedRevision_ = {};
      }
    } else {
      acceptedRevision_ = appliedRevision_;
      const auto reason = boundaryRejection_.load(std::memory_order_relaxed);
      RuntimeScoreRejection rejection{reason};
      if (reason == Rejection::STARTS_PER_BLOCK) rejection.limit = RUNTIME_SCORE_MAX_DUE_EVENTS;
      if (reason == Rejection::VOICE_RECORDS) rejection.limit = capacity_;
      rejectedRevision_ = {result->revision, Code::REJECTED, 0, rejection};
    }
  }
  const auto processed = controlProcessed_.load(std::memory_order_acquire);
  for (; controlReclaimed_ != processed; ++controlReclaimed_) {
    remember(controls_[controlReclaimed_ % controls_.size()].result);
  }
}

RuntimeScoreResult RuntimeScoreSession::lookup(uint64_t identity) const noexcept {
  if (identity == 0) {
    return {};
  }
  if (identity > lastCommandId_) {
    return {identity, Code::NOT_SEEN};
  }
  for (const auto &result : results_) {
    if (result.identity == identity) {
      return result;
    }
  }
  const auto write = controlWrite_.load(std::memory_order_relaxed);
  for (auto i = controlReclaimed_; i != write; ++i) {
    if (controls_[i % controls_.size()].request.commandId == identity) {
      return {identity, isClosed() ? Code::STALE_OWNER : Code::ADMITTED};
    }
  }
  return {identity, Code::EXPIRED};
}

RuntimeScoreResult RuntimeScoreSession::control(const RuntimeScoreControl &request) {
  reclaim();
  if (request.owner != owner_) {
    return {request.commandId, Code::STALE_OWNER};
  }
  if (request.commandId <= lastCommandId_) {
    const auto retained = lookup(request.commandId);
    // The resolution lookup retains NOT_SEEN for a lost fence reply. A delayed mutation is rejected.
    if (retained.code == Code::NOT_SEEN) return {request.commandId, Code::REJECTED};
    return retained;
  }
  if (isClosed()) {
    return {request.commandId, Code::STALE_OWNER};
  }
  if (request.requiredAppliedRevision != 0 &&
      request.requiredAppliedRevision != acceptedRevision_ &&
      request.requiredAppliedRevision != appliedRevision_) {
    lastCommandId_ = request.commandId;
    const RuntimeScoreResult rejected{request.commandId, Code::DEPENDENCY};
    remember(rejected);
    return rejected;
  }

  const auto write = controlWrite_.load(std::memory_order_relaxed);
  if (write - controlReclaimed_ == controls_.size()) {
    return {request.commandId, Code::DEFERRED};
  }
  controls_[write % controls_.size()].request = request;
  lastCommandId_ = request.commandId;
  controlWrite_.store(write + 1, std::memory_order_release);
  return {request.commandId, Code::ADMITTED};
}

uint64_t RuntimeScoreSession::processControls(uint64_t waitingRevision) noexcept {
  auto read = controlProcessed_.load(std::memory_order_relaxed);
  const auto end = controlWrite_.load(std::memory_order_acquire);
  for (; read != end; ++read) {
    auto &slot = controls_[read % controls_.size()];
    if (waitingRevision && slot.request.requiredAppliedRevision == waitingRevision) break;
    const auto code = apply(slot.request);
    slot.result = {slot.request.commandId, code, code == Code::APPLIED ? transport_.frame() : 0};
  }
  return read;
}

RuntimeScoreResultCode RuntimeScoreSession::apply(const RuntimeScoreControl &request) noexcept {
  const auto *active = publication_.active();
  if (!active || (request.requiredAppliedRevision != 0 &&
                  request.requiredAppliedRevision != active->revision)) {
    return Code::DEPENDENCY;
  }

  using Kind = RuntimeScoreCommandKind;
  if (clips_) {
    if (request.kind != Kind::STOP || clipsStopped_) return Code::REJECTED;
    clipsStopped_ = true;
    releaseAll();
    return Code::APPLIED;
  }
  auto staged = transport_;
  bool applied = false;
  switch (request.kind) {
  case Kind::PLAY: applied = staged.play(request.positionBeat); break;
  case Kind::PAUSE: applied = staged.pause(); break;
  case Kind::RESUME: applied = staged.resume(); break;
  case Kind::SEEK: applied = staged.seek(request.positionBeat); break;
  case Kind::SET_LOOP: {
    const auto loop = request.loopEnabled
        ? std::make_optional(RuntimeScoreTransport::Loop{request.loopStartBeat, request.loopEndBeat})
        : std::nullopt;
    applied = staged.setLoop(loop) && active->fitsLoop(loop, sampleRate_, quantum_);
    break;
  }
  case Kind::STOP: applied = staged.stop(); break;
  }
  if (!applied) return Code::REJECTED;
  if ((request.kind == Kind::PLAY || request.kind == Kind::RESUME ||
       request.kind == Kind::SEEK || request.kind == Kind::SET_LOOP) &&
      !reserveStarts(*active, nullptr, staged)) return Code::CAPACITY;
  transport_ = staged;
  if (request.kind == Kind::SET_LOOP && dispatchPass_ != transport_.pass()) replacements_.clear();
  if (request.kind == Kind::PAUSE || request.kind == Kind::SEEK || request.kind == Kind::STOP) {
    releaseAll();
  }
  return Code::APPLIED;
}

void RuntimeScoreSession::captureTransport() noexcept {
  const auto *active = publication_.active();
  auto &slot = statusSlots_[statusWrite_];
  slot.frame = transport_.frame();
  slot.beat = transport_.positionBeat();
  slot.seconds = transport_.positionSeconds();
  slot.revision = active ? active->revision : 0;
  slot.revisionFrame = activeRevisionFrame_;
  slot.pass = transport_.pass();
  slot.transport = clips_ && active && !clipsStopped_ ? Transport::PLAYING : wireTransport(transport_.state());
  slot.dispatchFailures = dispatchFailures_;
  slot.lastFailedTrigger = lastFailedTrigger_;
  slot.lastDispatchError = lastDispatchError_;
  slot.activeClipCount = 0;
  slot.queuedClipCount = 0;
  slot.clipFeedbackCount = 0;
  if (clips_ && active && !clipsStopped_) {
    const long double now = slot.frame;
    for (size_t index = 0; index < active->clips.size(); ++index) {
      const auto &cursor = clipCursors_[index];
      if (cursor.complete) continue;
      const auto id = active->clips[index]->id;
      auto &row = slot.clipFeedback[slot.clipFeedbackCount++];
      if (cursor.started) {
        slot.activeClipIds[slot.activeClipCount++] = id;
        const auto &playing = *cursor.playing;
        const uint64_t cycleFrames = std::max<uint64_t>(1, roundFrames(playing.duration));
        const long double cycleStart = cursor.origin + cursor.cycle * playing.duration;
        const long double elapsed = std::max(0.0L, now - cycleStart);
        const uint64_t phaseFrames = std::min(cycleFrames - 1, roundFrames(elapsed));
        row.instanceId = id;
        row.state = RuntimeScoreClipFeedbackState::ACTIVE;
        row.audibleRevision = playing.contentRevision;
        row.phaseFrames = phaseFrames;
        row.cycleFrames = cycleFrames;
        if (cursor.stopFrame.has_value()) {
          row.stopRevision = cursor.stopRevision;
          row.stopFrame = std::max<uint64_t>(1, roundFrames(*cursor.stopFrame));
        } else {
          row.stopRevision = 0;
          row.stopFrame = 0;
        }
      } else {
        slot.queuedClipIds[slot.queuedClipCount++] = id;
        row = {id, RuntimeScoreClipFeedbackState::QUEUED, 0, 0, 0, 0, 0};
      }
    }
  }
  statusWrite_ = statusMiddle_.exchange(statusWrite_ | kReadyBit, std::memory_order_acq_rel) &
                 ~kReadyBit;
}

const RuntimeScoreSession::TransportStatus &RuntimeScoreSession::readTransport() noexcept {
  if (statusMiddle_.load(std::memory_order_acquire) & kReadyBit) {
    statusRead_ = statusMiddle_.exchange(statusRead_, std::memory_order_acq_rel) & ~kReadyBit;
  }
  return statusSlots_[statusRead_];
}

RuntimeScoreResult RuntimeScoreSession::resolveRevision(uint64_t revision,
                                                       const TransportStatus &transport) noexcept {
  if (revision == transport.revision) return {revision, Code::APPLIED, transport.revisionFrame};
  if (revision == rejectedRevision_.identity) return rejectedRevision_;
  if (revision == abandonedRevision_) return {revision, Code::NOT_SEEN};
  if (isClosed()) return {revision, Code::STALE_OWNER};
  if (revision == acceptedRevision_) return {revision, Code::ADMITTED};
  if (revision <= highestRevision_) return {revision, Code::EXPIRED};
  // The control thread serializes this fence with publication. A delayed copy
  // arriving on an old connection can no longer switch a released mixer bank.
  highestRevision_ = abandonedRevision_ = revision;
  return {revision, Code::NOT_SEEN};
}

RuntimeScoreStatus RuntimeScoreSession::status(const RuntimeScoreStatusQuery &query) {
  reclaim();
  const auto transport = readTransport();
  RuntimeScoreStatus result;
  result.readiness = RuntimeScoreReadiness::READY;
  result.owner = owner_;
  result.sampleRate = sampleRate_;
  result.ksmps = quantum_;
  result.limits.voiceRecords = capacity_;
  result.limits.terminalRecords = capacity_;
  result.acceptedRevision = acceptedRevision_;
  result.appliedRevision = transport.revision;
  result.appliedFrame = transport.revisionFrame;
  result.frame = transport.frame;
  result.positionBeat = transport.beat;
  result.positionSeconds = transport.seconds;
  result.pass = transport.pass;
  result.transport = transport.transport;
  result.failedDispatchCount = transport.dispatchFailures;
  result.lastFailedTrigger = transport.lastFailedTrigger;
  result.lastDispatchError = transport.lastDispatchError;
  if (query.abandonUnseenCommand) {
    if (query.owner != owner_) {
      result.result = {query.commandId, Code::STALE_OWNER};
    } else if (!query.commandId || query.revision) {
      result.result = {query.commandId, Code::REJECTED};
    } else {
      result.result = lookup(query.commandId);
      if (query.commandId > lastCommandId_) {
        // The control thread fences the original ID before acknowledging cancellation.
        lastCommandId_ = query.commandId;
        remember(result.result);
      }
    }
  } else if (query.revision != 0) {
    if (query.owner != owner_) result.result = {query.revision, Code::STALE_OWNER};
    else if (query.commandId != 0) result.result = {query.revision, Code::REJECTED};
    else result.result = resolveRevision(query.revision, transport);
  } else if (query.owner.sessionId == 0 || query.owner == owner_) {
    result.result = lookup(query.commandId);
  } else {
    result.result = {query.commandId, Code::STALE_OWNER};
  }
  result.lastCommandId = lastCommandId_;
  return result;
}

RuntimeScoreClipsStatus RuntimeScoreSession::clipsStatus() noexcept {
  reclaim();
  const auto &transport = readTransport();
  return {RuntimeScoreReadiness::READY, owner_, transport.revision, transport.frame,
          transport.activeClipCount, transport.activeClipIds, transport.queuedClipCount, transport.queuedClipIds};
}

RuntimeScoreClipsFeedback RuntimeScoreSession::clipsFeedback() noexcept {
  reclaim();
  const auto &transport = readTransport();
  return {RuntimeScoreReadiness::READY, owner_, transport.revision, transport.frame,
          transport.clipFeedbackCount, transport.clipFeedback};
}

bool RuntimeScoreSession::isChannelAutomated(const std::string &name) const noexcept {
  if (isClosed()) {
    return false;
  }
  const auto *active = activeRevision_.load(std::memory_order_acquire);
  const auto *source = active ? active : initialRevision_;
  return source != nullptr &&
         source->automatedChannels.find(name) != source->automatedChannels.end();
}

RuntimeScoreSession::Boundary RuntimeScoreSession::boundary(uint64_t consumedChannelWrites) noexcept {
  currentProfile_ = nullptr;
  observeVoices();
  if (clips_ && faulted_) return Boundary::Failed;
  using Clock = std::chrono::steady_clock;
  using Nanos = std::chrono::nanoseconds;
  const auto adoptionStart = blockProfile_ ? Clock::now() : Clock::time_point{};
  uint64_t waitingRevision = 0;
  const auto channelsReady = [&](const PreparedRevision &next) {
    if (next.channelReceipt <= consumedChannelWrites) return true;
    waitingRevision = next.revision;
    return false;
  };
  const auto adoption = publication_.adoptWhen(transport_.frame(), channelsReady, [&](const auto &next, const auto *previous) {
    auto staged = transport_;
    auto loop = staged.loop();
    if (next.loop) {
      loop = next.loop->enabled
          ? std::make_optional(RuntimeScoreTransport::Loop{next.loop->startBeat, next.loop->endBeat})
          : std::nullopt;
    }
    auto reject = [&](Rejection reason) {
      boundaryRejection_.store(reason, std::memory_order_relaxed);
      return false;
    };
    if (next.predecessor != (previous ? previous->revision : 0)) return reject(Rejection::INVALID_SCORE);
    if (!staged.adopt(next.tempo, next.endBeat, next.tailSeconds, loop) ||
        (next.reanchorBeat && (loop || *next.reanchorBeat > next.endBeat || !staged.seek(*next.reanchorBeat)))) {
      return reject(Rejection::INVALID_TRANSPORT);
    }
    if (!next.fitsLoop(loop, sampleRate_, quantum_)) return reject(Rejection::STARTS_PER_BLOCK);
    if ((!next.fixedChannels.empty() || !next.automatedChannels.empty()) &&
        next.bindingGeneration != (bindingGeneration_ ? bindingGeneration_() : 0)) {
      return reject(Rejection::STALE_BINDINGS);
    }
    if (clips_) {
      const auto reason = adoptClips(next, previous);
      if (reason != Rejection::NONE) return reject(reason);
    } else if (!reserveStarts(next, previous, staged)) {
      return reject(capacity_ - voices_.size() < RUNTIME_SCORE_MAX_DUE_EVENTS
                    ? Rejection::VOICE_RECORDS : Rejection::STARTS_PER_BLOCK);
    }
    transport_ = staged;
    if (next.reanchorBeat) {
      releaseAll();
      dispatchPass_ = transport_.pass();
    } else if (previous && !clips_) {
      reconcile(next, *previous);
    }
    for (const auto &channel : next.fixedChannels) *channel.binding = channel.value;
    activeRevision_.store(&next, std::memory_order_release);
    activeRevisionFrame_ = transport_.frame();
    return true;
  });
  const bool adopted = adoption == decltype(publication_)::Adoption::Applied;
  const auto adoptionNs = blockProfile_ && adopted
      ? std::chrono::duration_cast<Nanos>(Clock::now() - adoptionStart).count() : -1;
  const auto processed = processControls(waitingRevision);
  if (clips_) {
    if (!clipsStopped_) {
      releaseDueVoices();
      if (const auto *active = publication_.active()) dispatchClips(*active);
    }
    captureTransport();
    controlProcessed_.store(processed, std::memory_order_release);
    if (faulted_) return Boundary::Failed;
    return clipsStopped_ ? Boundary::Stopped : Boundary::Continue;
  }
  // At a crossed loop end, release the outgoing pass between its final onsets
  // and the incoming head. This also covers shortened voices due in this block.
  if (dispatchPass_ == transport_.pass()) releaseDueVoices();
  const auto dispatchStart = blockProfile_ ? Clock::now() : Clock::time_point{};
  size_t dispatched = 0;
  for (const auto &replacement : replacements_) {
    if (++dispatched > RUNTIME_SCORE_MAX_DUE_EVENTS) {
      recordDispatchFailure(0, -3);
      break;
    }
    dispatch(*replacement.event, replacement.pass, replacement.remaining);
  }
  replacements_.clear();
  const auto windows = transport_.boundary(!voices_.empty());
  const auto *active = publication_.active();
  if (active) {
    for (size_t i = 0; i < windows.size; ++i) {
      const auto &window = windows.windows[i];
      if (window.pass != dispatchPass_) {
        releaseAll();
        dispatchPass_ = window.pass;
      }
      const auto [first, last] = active->dueEvents(window);
      for (auto event = first; event != last; ++event) {
        if (++dispatched > RUNTIME_SCORE_MAX_DUE_EVENTS) {
          recordDispatchFailure(0, -3);
          break;
        }
        dispatch(*event, window.pass, event->endFrame - event->startFrame);
      }
    }
    if (blockProfile_ && (adopted || dispatched) && profileCount_ < blockProfile_->size()) {
      const auto dispatchNs = std::chrono::duration_cast<Nanos>(Clock::now() - dispatchStart).count();
      currentProfile_ = &(*blockProfile_)[profileCount_++];
      *currentProfile_ = {active->revision, adoptionNs, dispatched, dispatchNs};
    }
    if (transport_.state() != State::Stopped) {
      active->automation->processAtProjectBeat(transport_.positionBeat());
    }
  }
  captureTransport();
  controlProcessed_.store(processed, std::memory_order_release);
  if (faulted_) {
    return Boundary::Failed;
  }
  if (transport_.state() == State::Completed) {
    return Boundary::Complete;
  }
  if (transport_.stopCompleted()) {
    return Boundary::Stopped;
  }
  return Boundary::Continue;
}

void RuntimeScoreSession::didPerformBlock() noexcept {
  if (host_.performed) {
    const auto initNs = host_.performed(csound_);
    if (currentProfile_) currentProfile_->initNs = initNs;
  }
  transport_.didPerformBlock();
}

void RuntimeScoreSession::finish() noexcept {
  closed_.store(true, std::memory_order_release);
  activeRevision_.store(nullptr, std::memory_order_release);
  clipsStopped_ = true;
  transport_.terminate();
  auto read = controlProcessed_.load(std::memory_order_relaxed);
  const auto write = controlWrite_.load(std::memory_order_acquire);
  while (read != write) {
    auto &slot = controls_[read++ % controls_.size()];
    slot.result = {slot.request.commandId, Code::STALE_OWNER};
  }
  captureTransport();
  controlProcessed_.store(read, std::memory_order_release);
}

} // namespace blue
