#include "RuntimeScoreSession.h"
#include "csound/StockOrchestraRevision.h"

#include <algorithm>
#include <cmath>
#include <limits>

namespace blue {
namespace {

constexpr uint32_t kActivated = 1;
constexpr uint32_t kAwaitingInit = 4;
constexpr uint32_t kFailedVoice = 4;
constexpr uint32_t kInitializationFailed = 2;
constexpr uint32_t kSelfTurnoff = 3;
constexpr uint32_t kSounding = 1;
constexpr uint32_t kReleasing = 2;
constexpr uint32_t kFinished = 3;
constexpr int32_t kDispatchCapacity = -3;
constexpr int32_t kTrackingFault = -7;
constexpr int32_t kInitializationFailure = -100;

bool sameFields(const RuntimeScoreEvent &left, const RuntimeScoreEvent &right) noexcept {
  return left.pfields[0] == right.pfields[0] &&
         left.pfields[1] == right.pfields[1] &&
         std::equal(left.pfields.begin() + 3, left.pfields.end(),
                    right.pfields.begin() + 3, right.pfields.end());
}

} // namespace

bool RuntimeScoreSession::reserveStarts(const PreparedRevision &next,
                                       const PreparedRevision *previous,
                                       RuntimeScoreTransport staged) noexcept {
  // The host may retain every released activation through a tail. Count new
  // starts against free records before making any irreversible host call.
  const auto limit = std::min<size_t>(RUNTIME_SCORE_MAX_DUE_EVENTS, capacity_ - voices_.size());
  size_t count = 0;
  const auto windows = staged.boundary(!voices_.empty());
  for (size_t i = 0; i < windows.size; ++i) {
    const auto [first, last] = next.dueEvents(windows.windows[i]);
    count += static_cast<size_t>(last - first);
  }
  if (!previous) {
    // A seek starts a new pass and cancels replacements queued for the old one.
    const auto queued = staged.pass() == dispatchPass_ ? replacements_.size() : 0;
    return count + queued <= limit;
  }
  if (count > limit) return false;
  const auto projectFrame = staged.projectFrame();
  const auto pass = staged.pass();
  for (const auto &voice : voices_) {
    if (voice.releasing || voice.pass != pass) continue;
    const auto *before = previous->find(voice.key);
    const auto *after = next.find(voice.key);
    if (before && after && before->event.startBeat == after->event.startBeat &&
        after->endFrame > projectFrame && !sameFields(before->event, after->event)) {
      if (++count > limit) {
        replacements_.clear();
        return false;
      }
      replacements_.push_back({after, pass, after->endFrame - projectFrame});
    }
  }
  return true;
}

void RuntimeScoreSession::reconcile(const PreparedRevision &next,
                                   const PreparedRevision &previous) noexcept {
  const auto projectFrame = transport_.projectFrame();
  const auto beat = transport_.positionBeat();
  const bool samePosition = previous.tempo.secondsAt(beat) == next.tempo.secondsAt(beat);
  const auto frame = transport_.frame();
  const auto pass = transport_.pass();
  const auto firstFinished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    if (voice.releasing || voice.clipId || voice.pass != pass) {
      return false;
    }
    const auto *before = previous.find(voice.key);
    const auto *after = next.find(voice.key);
    if (!before || !after || before->trackKey != after->trackKey || before->event.startBeat != after->event.startBeat) {
      return release(voice);
    }

    if (!sameFields(before->event, after->event) || (shared_ && before->preparedReader != after->preparedReader)) {
      return release(voice);
    }

    if (samePosition && before->endFrame == after->endFrame) {
      return false;
    }
    const auto remaining = after->endFrame - projectFrame;
    const auto deadline = static_cast<long double>(frame) + std::max(0.L, remaining);
    voice.releaseFrame = deadline < voice.originalScoreEnd
        ? deadline
        : std::numeric_limits<long double>::infinity();
    return false;
  });
  voices_.erase(firstFinished, voices_.end());
}

bool RuntimeScoreSession::release(Voice &voice) noexcept {
  if (voice.releasing) {
    return false;
  }
  uint32_t state = 0;
  if (host_.release(csound_, &voice.activation, &state) != 0 ||
      (state != kReleasing && state != kFinished)) {
    faulted_ = true;
    return false;
  }
  voice.releasing = true;
  if (shared_) recordSharedRelease(voice);
  if (state == kFinished) {
    if (host_.acknowledge(csound_, voice.trigger) == 0) {
      return true;
    }
    faulted_ = true;
  }
  return false;
}

void RuntimeScoreSession::releaseAll() noexcept {
  replacements_.clear();
  const auto firstFinished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    return release(voice);
  });
  voices_.erase(firstFinished, voices_.end());
}

void RuntimeScoreSession::releaseDueVoices() noexcept {
  const auto frame = transport_.frame();
  const auto firstFinished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    return voice.releaseFrame <= frame && release(voice);
  });
  voices_.erase(firstFinished, voices_.end());
}

void RuntimeScoreSession::observeVoices() noexcept {
  struct FailedStart { uint64_t trigger; double authoredP1, dispatchedP1; };
  std::array<FailedStart, RUNTIME_SCORE_MAX_DUE_EVENTS> failedStarts;
  size_t failedCount = 0;
  const auto firstFinished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    uint32_t state = 0;
    const auto result = host_.activation(csound_, &voice.activation, &state);
    if (result == 0 && state == kFailedVoice) {
      if (host_.acknowledge(csound_, voice.trigger) != 0) {
        recordDispatchFailure(voice.trigger, kTrackingFault);
        faulted_ = true;
        return false;
      }
      if (orchestra_ && voice.orchestraAddress && failedCount < failedStarts.size())
        failedStarts[failedCount++] = {voice.trigger, voice.orchestraP1, voice.orchestraAddress};
      else recordDispatchFailure(voice.trigger, kInitializationFailure);
      return true;
    }
    if (result != 0 || state < kSounding || state > kFinished) {
      faulted_ = true;
      return false;
    }
    if (state == kFinished) {
      if (host_.acknowledge(csound_, voice.trigger) == 0) {
        return true;
      }
      faulted_ = true;
    }
    voice.releasing = state != kSounding;
    return false;
  });
  voices_.erase(firstFinished, voices_.end());
  // Failed starts hold a stock address until acknowledgement. Drain all of
  // them before asking whether any successfully initialized notes still use
  // the replacement. Identical failed addresses share a single recovery.
  const auto end = failedStarts.begin() + failedCount;
  for (auto next = failedStarts.begin(); next != end; ++next) {
    if (!next->trigger) continue;
    const auto target = static_cast<uint32_t>(next->authoredP1);
    const auto edit = orchestraLayout_->recoverInitializationFailure(next->authoredP1, next->dispatchedP1);
    if (edit) orchestra_->reportInitializationFailure(edit, target, transport_.frame());
    for (auto event = next; event != end; ++event) {
      if (event->trigger && static_cast<uint32_t>(event->authoredP1) == target &&
          std::trunc(event->dispatchedP1) == std::trunc(next->dispatchedP1)) {
        recordDispatchFailure(event->trigger, kInitializationFailure, edit != 0);
        event->trigger = 0;
      }
    }
  }
}

void RuntimeScoreSession::recordDispatchFailure(uint64_t trigger, int32_t error, bool recoverable) noexcept {
  ++dispatchFailures_;
  lastFailedTrigger_ = trigger;
  lastDispatchError_ = error;
  if (!recoverable && (clips_ || shared_)) faulted_ = true;
}

void RuntimeScoreSession::dispatch(const PreparedEvent &event, uint64_t pass,
                                   long double remaining, uint64_t clipId, long double deadline,
                                   double audibleStart, long double readerOffset,
                                   std::optional<double> audibleDuration, std::optional<double> scheduledDuration,
                                   std::optional<std::pair<double, double>> automationValues, double resolvedP1) noexcept {
  if (voices_.size() >= capacity_) {
    recordDispatchFailure(0, kDispatchCapacity);
    return;
  }
  if (nextTrigger_ == 0) {
    recordDispatchFailure(0, kTrackingFault);
    faulted_ = true;
    return;
  }

  const auto &fields = event.event.pfields;
  const double *payload = fields.data();
  if (automationValues) {
    auto &scratch = *sharedDispatchFields_;
    std::copy(fields.begin(), fields.end(), scratch.begin());
    scratch[3] = automationValues->first;
    if (fields.size() == 5) scratch[4] = automationValues->second;
    payload = scratch.data();
  } else if (shared_ && (readerOffset > 0 || (resolvedP1 && resolvedP1 != fields.front()))) {
    auto &scratch = *sharedDispatchFields_;
    std::copy(fields.begin(), fields.end(), scratch.begin());
    if (resolvedP1) scratch[0] = resolvedP1;
    if (readerOffset > 0) {
      const auto offset = static_cast<double>(readerOffset / sampleRate_);
      scratch[5] += offset;
      if (fields.size() == 14) scratch[13] += offset;
    }
    payload = scratch.data();
  }
  const uint64_t id = nextTrigger_++;
  const double duration = audibleDuration.value_or(static_cast<double>(remaining / sampleRate_));
  const auto count = static_cast<uint32_t>(fields.size());
  const double start = audibleStart < 0 ? fields[1] : audibleStart;
  int32_t result;
  if (event.privateVoice && scheduledDuration && host_.dispatchPrivate) {
    const auto occurrenceSeconds = static_cast<double>(event.startFrame / sampleRate_) -
        event.privateVoice->occurrence.originSeconds;
    result = host_.dispatchPrivate(csound_, id, payload, count, duration, start, *scheduledDuration,
                                   event.privateVoice.get(), occurrenceSeconds);
  } else if (shared_ && scheduledDuration && event.preparedReader && host_.dispatchWithReader) {
    result = host_.dispatchWithReader(csound_, id, payload, count, duration, start, *scheduledDuration,
                                      event.preparedReader.get());
  } else if (shared_ && scheduledDuration && host_.dispatchWithTiming) {
    result = host_.dispatchWithTiming(csound_, id, payload, count, duration, start, *scheduledDuration);
  } else if (shared_ && host_.dispatchWithStart) {
    result = host_.dispatchWithStart(csound_, id, payload, count, duration, start);
  } else {
    result = host_.dispatch(csound_, id, payload, count, duration);
  }
  if (result != 0) {
    recordDispatchFailure(id, result);
    faulted_ = faulted_ || result == kTrackingFault;
    return;
  }

  csound::ScoreTriggerResult outcome{};
  if (host_.trigger(csound_, id, &outcome) != 0 || outcome.triggerId != id) {
    recordDispatchFailure(id, kTrackingFault);
    faulted_ = true;
    return;
  }

  if (outcome.state != kActivated && outcome.state != kAwaitingInit) {
    if (outcome.state == kInitializationFailed) {
      recordDispatchFailure(id, outcome.detail == 0 ? kInitializationFailure : outcome.detail);
    } else if (outcome.state != kSelfTurnoff) {
      recordDispatchFailure(id, kTrackingFault);
      faulted_ = true;
      return;
    }
    if (host_.acknowledge(csound_, id) != 0) {
      recordDispatchFailure(id, kTrackingFault);
      faulted_ = true;
    }
    return;
  }

  const auto now = transport_.frame();
  const auto originalScoreEnd = static_cast<long double>(now) +
                                (event.endFrame - transport_.projectFrame());
  voices_.push_back({id, outcome.activation, event.event.key, pass, originalScoreEnd,
                    clipId ? deadline : std::numeric_limits<long double>::infinity(), false, clipId, event.trackKey,
                    clipId == 0 && event.trackKey != 0 && event.reader.has_value(),
                    event.reader ? event.reader->mediaRevision : 0, event.preparedReader,
                    payload[0], orchestraLayout_ && !event.privateVoice ? orchestraLayout_->dispatchP1(payload[0]) : 0,
                    soundingAudition_, event.privateVoice});
}

} // namespace blue
