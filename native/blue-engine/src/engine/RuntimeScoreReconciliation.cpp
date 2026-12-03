#include "RuntimeScoreSession.h"

#include <algorithm>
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
    if (voice.releasing || voice.pass != pass) {
      return false;
    }
    const auto *before = previous.find(voice.key);
    const auto *after = next.find(voice.key);
    if (!before || !after || before->event.startBeat != after->event.startBeat) {
      return release(voice);
    }

    if (!sameFields(before->event, after->event)) {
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
  const auto firstFinished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    uint32_t state = 0;
    const auto result = host_.activation(csound_, &voice.activation, &state);
    if (result == 0 && state == kFailedVoice) {
      recordDispatchFailure(voice.trigger, kInitializationFailure);
      if (host_.acknowledge(csound_, voice.trigger) == 0) return true;
      faulted_ = true;
      return false;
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
}

void RuntimeScoreSession::recordDispatchFailure(uint64_t trigger, int32_t error) noexcept {
  ++dispatchFailures_;
  lastFailedTrigger_ = trigger;
  lastDispatchError_ = error;
}

void RuntimeScoreSession::dispatch(const PreparedEvent &event, uint64_t pass,
                                   long double remaining) noexcept {
  if (voices_.size() >= capacity_) {
    recordDispatchFailure(0, kDispatchCapacity);
    return;
  }
  if (nextTrigger_ == 0) {
    recordDispatchFailure(0, kTrackingFault);
    faulted_ = true;
    return;
  }

  std::array<double, RUNTIME_SCORE_MAX_PFIELDS> fields;
  std::copy(event.event.pfields.begin(), event.event.pfields.end(), fields.begin());
  fields[2] = static_cast<double>(remaining / sampleRate_);
  const uint64_t id = nextTrigger_++;
  const auto result = host_.dispatch(csound_, id, fields.data(),
                                     static_cast<uint32_t>(event.event.pfields.size()));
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
                    std::numeric_limits<long double>::infinity(), false});
}

} // namespace blue
