#include "RuntimeScoreTransport.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>

namespace blue {
namespace {

bool validProjectFrame(long double frame) noexcept {
  // Project timing arrives as binary64. Require whole frames to remain distinguishable.
  return frame >= 0 && frame <= 0x1p52;
}

} // namespace

std::optional<RuntimeScoreTempoMap>
RuntimeScoreTempoMap::prepare(const std::vector<Point> &points) {
  if (points.empty() || points.front().beat != 0) {
    return std::nullopt;
  }

  RuntimeScoreTempoMap map;
  map.segments_.reserve(points.size());
  double seconds = 0;
  for (size_t i = 0; i < points.size(); ++i) {
    const auto &point = points[i];
    const double rate = 60.0 / point.bpm;
    if (!std::isfinite(point.beat) || !std::isfinite(rate) || rate <= 0) {
      return std::nullopt;
    }
    double acceleration = 0;
    double nextSeconds = seconds;
    if (i + 1 < points.size()) {
      const auto &next = points[i + 1];
      const double length = next.beat - point.beat;
      if (!std::isfinite(length) || length <= 0) {
        return std::nullopt;
      }
      if (point.linear) {
        acceleration = (60.0 / next.bpm - rate) / length;
      }
      // The established Score curve interpolates seconds per beat between the BPM endpoints.
      nextSeconds = seconds + rate * length + 0.5 * acceleration * length * length;
      if (!std::isfinite(nextSeconds) || nextSeconds <= seconds) {
        return std::nullopt;
      }
    }
    map.segments_.push_back({point.beat, seconds, rate, acceleration});
    seconds = nextSeconds;
  }
  return map;
}

bool RuntimeScoreTempoMap::sameTiming(const RuntimeScoreTempoMap &other) const noexcept {
  return this == &other ||
         std::equal(segments_.begin(), segments_.end(), other.segments_.begin(), other.segments_.end(),
                    [](const Segment &a, const Segment &b) {
                      return a.beat == b.beat && a.secondsPerBeat == b.secondsPerBeat &&
                             a.acceleration == b.acceleration;
                    });
}

double RuntimeScoreTempoMap::secondsAt(double beat) const noexcept {
  const auto next = std::upper_bound(segments_.begin(), segments_.end(), beat,
                                    [](double value, const Segment &segment) {
                                      return value < segment.beat;
                                    });
  const auto &segment = next == segments_.begin() ? segments_.front() : *std::prev(next);
  const double offset = beat - segment.beat;
  return segment.seconds + offset * segment.secondsPerBeat +
         0.5 * segment.acceleration * offset * offset;
}

double RuntimeScoreTempoMap::beatAt(double seconds) const noexcept {
  const auto next = std::upper_bound(segments_.begin(), segments_.end(), seconds,
                                    [](double value, const Segment &segment) {
                                      return value < segment.seconds;
                                    });
  const auto &segment = next == segments_.begin() ? segments_.front() : *std::prev(next);
  const double elapsed = seconds - segment.seconds;
  const double rate = segment.secondsPerBeat;
  if (segment.acceleration == 0) {
    return segment.beat + elapsed / rate;
  }
  const double discriminant = std::max(0.0, rate * rate + 2 * segment.acceleration * elapsed);
  return segment.beat + 2 * elapsed / (std::sqrt(discriminant) + rate);
}

double RuntimeScoreTempoMap::firstEligibleBeat(long double frame, double sampleRate,
                                              bool includeFrame) const noexcept {
  const auto precedes = [&](double beat) {
    const auto mapped = secondsAt(beat) * sampleRate;
    return includeFrame ? mapped < frame : mapped <= frame;
  };
  const auto infinity = std::numeric_limits<double>::infinity();
  const auto estimated = beatAt(static_cast<double>(frame / sampleRate));
  if (std::isfinite(estimated) && estimated >= 0) {
    if (!precedes(estimated)) {
      if (estimated == 0 || precedes(std::nextafter(estimated, 0.0))) return estimated;
    } else {
      const auto next = std::nextafter(estimated, infinity);
      if (!std::isfinite(next) || !precedes(next)) return next;
    }
  }

  // Several neighbouring authored beats can round to one project frame.
  // Nonnegative binary64 bit patterns are ordered, so even a long run of
  // ties has a bounded search on the performance thread.
  uint64_t low = 0, high;
  static_assert(std::numeric_limits<double>::is_iec559 && sizeof(high) == sizeof(infinity));
  std::memcpy(&high, &infinity, sizeof(high));
  while (low < high) {
    const uint64_t middle = low + (high - low) / 2;
    double beat;
    std::memcpy(&beat, &middle, sizeof(beat));
    if (precedes(beat)) low = middle + 1;
    else high = middle;
  }
  double first;
  std::memcpy(&first, &low, sizeof(first));
  return first;
}

RuntimeScoreTransport::RuntimeScoreTransport(double sampleRate, uint32_t quantum, bool nearest) noexcept
    : sampleRate_(sampleRate), quantum_(quantum), nearest_(nearest) {}

bool RuntimeScoreTransport::Window::contains(long double projectFrame) const noexcept {
  return (projectFrame > begin || (includeBegin && projectFrame == begin)) &&
         (projectFrame < end || (includeEnd && projectFrame == end));
}

bool RuntimeScoreTransport::Window::contains(long double projectFrame, double onsetBeat) const noexcept {
  const bool afterStart = firstBeat ? onsetBeat >= *firstBeat :
                          projectFrame > begin || (includeBegin && projectFrame == begin);
  const bool beforeEnd = exclusiveEndBeat ? onsetBeat < *exclusiveEndBeat :
                         projectFrame < end || (includeEnd && projectFrame == end);
  return afterStart && beforeEnd;
}

long double RuntimeScoreTransport::projectFrameAt(double beat) const noexcept {
  return map_ ? map_->secondsAt(beat) * sampleRate_ : 0;
}

RuntimeScoreTransport::Position RuntimeScoreTransport::position(long double advance) const noexcept {
  if (state_ != State::Playing) {
    return anchor_;
  }
  const long double advanced = anchor_.projectFrame + (frame_ - anchorFrame_) + advance;
  if (!loop_) {
    return {openEnded() ? advanced : std::min(advanced, effectiveEnd()), anchor_.pass};
  }
  if (advanced < loopEnd_) {
    return {advanced, anchor_.pass};
  }

  const long double length = loopEnd_ - loopStart_;
  const long double sinceWrap = advanced - loopEnd_;
  const auto passes = static_cast<uint64_t>(std::floor(sinceWrap / length));
  const long double remainder = std::max(0.0L, sinceWrap - passes * length);
  const long double wrapped = loopStart_ + remainder;
  if (wrapped >= loopEnd_) {
    return {loopStart_, anchor_.pass + 1 + passes + 1};
  }
  return {wrapped, anchor_.pass + 1 + passes};
}

double RuntimeScoreTransport::positionBeat() const noexcept {
  if (state_ == State::Paused) return pausedBeat_;
  return map_ ? map_->beatAt(positionSeconds()) : 0;
}

double RuntimeScoreTransport::positionSeconds() const noexcept {
  return static_cast<double>(position().projectFrame / sampleRate_);
}

void RuntimeScoreTransport::reanchor(Position where) noexcept {
  anchor_ = where;
  anchorFrame_ = frame_;
}

bool RuntimeScoreTransport::validLoop(const RuntimeScoreTempoMap &map, const Loop &loop) const noexcept {
  const long double start = map.secondsAt(loop.startBeat) * sampleRate_;
  const long double end = map.secondsAt(loop.endBeat) * sampleRate_;
  return validProjectFrame(start) && validProjectFrame(end) && end - start >= quantum_;
}

bool RuntimeScoreTransport::adopt(const RuntimeScoreTempoMap &map, double endBeat,
                                 double tailSeconds) noexcept {
  return adopt(map, endBeat, tailSeconds, loop_);
}

bool RuntimeScoreTransport::adopt(const RuntimeScoreTempoMap &map, double endBeat,
                                 double tailSeconds, std::optional<Loop> loop) noexcept {
  const long double end = map.secondsAt(endBeat) * sampleRate_;
  const long double tailFrames = tailSeconds * sampleRate_;
  if (!std::isfinite(sampleRate_) || sampleRate_ <= 0 || quantum_ == 0 ||
      !validProjectFrame(end) || !validProjectFrame(tailFrames) ||
      state_ == State::Draining || state_ == State::Completed ||
      (loop && !validLoop(map, *loop))) {
    return false;
  }

  auto current = position();
  const bool sameTiming = map_ && map.sameTiming(*map_);
  const auto oldEnd = end_;
  long double previous = lastDispatch_.projectFrame;
  if (map_ && !sameTiming) {
    const auto remap = [&](long double frame) {
      const auto beat = state_ == State::Paused ? pausedBeat_
                                                : map_->beatAt(static_cast<double>(frame / sampleRate_));
      const auto seconds = map.secondsAt(beat);
      return seconds == map_->secondsAt(beat) ? frame : static_cast<long double>(seconds * sampleRate_);
    };
    current.projectFrame = remap(current.projectFrame);
    previous = remap(previous);
    if (!validProjectFrame(current.projectFrame) || !validProjectFrame(previous)) {
      return false;
    }
  }
  if (wouldWrapTwice(loop, map, current, previous)) return false;
  if (map_ && !sameTiming && !firstBeat_ && (state_ == State::Playing || state_ == State::Paused)) {
    firstBeat_ = map_->firstEligibleBeat(lastDispatch_.projectFrame, sampleRate_, includeLast_);
  }
  map_ = &map;
  end_ = end;
  endBeat_ = endBeat;
  tailFrames_ = tailFrames;
  lastDispatch_.projectFrame = previous;
  if (!(loop == loop_)) {
    applyLoop(loop, current);
    return true;
  }
  // An unrelated edit must leave the exact anchor and the open edge of the
  // last dispatch window intact. A beat round trip can cross a fractional onset.
  if (sameTiming && (loop_ || (current.projectFrame < oldEnd && current.projectFrame < effectiveEnd()))) {
    return true;
  }
  if (loop_) {
    loopStart_ = projectFrameAt(loop_->startBeat);
    loopEnd_ = projectFrameAt(loop_->endBeat);
  } else if (!openEnded() && current.projectFrame > effectiveEnd()) {
    current.projectFrame = effectiveEnd();
    if (state_ == State::Paused) pausedBeat_ = effectiveEndBeat();
  }
  reanchor(current);
  return true;
}

double RuntimeScoreTransport::startBeatFor(double requestedBeat) const noexcept {
  if (loop_) return requestedBeat >= loop_->endBeat ? loop_->startBeat : requestedBeat;
  return openEnded() ? requestedBeat : std::min(requestedBeat, effectiveEndBeat());
}

bool RuntimeScoreTransport::play(double beat) noexcept {
  const auto target = projectFrameAt(beat);
  if (!map_ || state_ != State::Stopped || !validProjectFrame(target)) {
    return false;
  }
  const auto startBeat = startBeatFor(beat);
  reanchor({projectFrameAt(startBeat), 0});
  firstBeat_ = startBeat;
  lastDispatch_ = anchor_;
  includeLast_ = true;
  stopRequested_ = false;
  crossedLoop_.reset();
  state_ = State::Playing;
  return true;
}

bool RuntimeScoreTransport::pause() noexcept {
  if (state_ != State::Playing) {
    return false;
  }
  const auto now = position();
  // A queued Seek or Play may be paused before its first dispatch. Its
  // authored target can be more precise than the inverse of this frame.
  const bool atPendingTarget = includeLast_ && firstBeat_ && now.pass == lastDispatch_.pass &&
                               now.projectFrame == lastDispatch_.projectFrame &&
                               now.projectFrame == projectFrameAt(*firstBeat_);
  pausedBeat_ = atPendingTarget ? *firstBeat_ : positionBeat();
  // Resume starts at the paused point. Retain a consumed edge when the last
  // dispatch reached it, including an exact beat cutoff from a tempo edit.
  if (now.pass != lastDispatch_.pass || now.projectFrame != lastDispatch_.projectFrame) {
    if (firstBeat_ && now.pass == lastDispatch_.pass) {
      firstBeat_ = std::max(*firstBeat_, map_->firstEligibleBeat(now.projectFrame, sampleRate_, true));
    } else {
      firstBeat_.reset();
    }
    lastDispatch_ = now;
    includeLast_ = true;
  }
  reanchor(now);
  crossedLoop_.reset();
  state_ = State::Paused;
  return true;
}

bool RuntimeScoreTransport::resume() noexcept {
  if (state_ != State::Paused) {
    return false;
  }
  reanchor(anchor_);
  state_ = State::Playing;
  return true;
}

bool RuntimeScoreTransport::seek(double beat) noexcept {
  const auto target = projectFrameAt(beat);
  if ((state_ != State::Playing && state_ != State::Paused) || !validProjectFrame(target)) {
    return false;
  }
  const auto targetBeat = startBeatFor(beat);
  reanchor({projectFrameAt(targetBeat), position().pass + 1});
  crossedLoop_.reset();
  firstBeat_ = targetBeat;
  if (state_ == State::Paused) pausedBeat_ = targetBeat;
  lastDispatch_ = anchor_;
  includeLast_ = true;
  return true;
}

bool RuntimeScoreTransport::setLoop(std::optional<Loop> loop) noexcept {
  if (!map_ || state_ == State::Draining || state_ == State::Completed ||
      (loop && !validLoop(*map_, *loop))) {
    return false;
  }
  if (loop == loop_) return true;
  const auto current = position();
  if (wouldWrapTwice(loop, *map_, current, lastDispatch_.projectFrame)) return false;
  applyLoop(loop, current);
  return true;
}

bool RuntimeScoreTransport::wouldWrapTwice(std::optional<Loop> loop, const RuntimeScoreTempoMap &map,
                                          Position current, long double previousFrame) const noexcept {
  if (!loop || state_ != State::Playing) return false;
  const long double end = map.secondsAt(loop->endBeat) * sampleRate_;
  if (current.projectFrame < end) return false;
  if (current.pass != lastDispatch_.pass && (loop_ || crossedLoop_)) return true;
  // A tempo edit can expand the elapsed window beyond one full new loop.
  const long double start = map.secondsAt(loop->startBeat) * sampleRate_;
  return previousFrame <= end && start + (current.projectFrame - end) >= end;
}

void RuntimeScoreTransport::applyLoop(std::optional<Loop> loop, Position current) noexcept {
  if (state_ == State::Playing && current.pass != lastDispatch_.pass && !crossedLoop_) {
    crossedLoop_ = loop_;
  }
  loop_ = loop;
  if (loop_) {
    loopStart_ = projectFrameAt(loop_->startBeat);
    loopEnd_ = projectFrameAt(loop_->endBeat);
    const bool atOrPastEnd = state_ == State::Paused ? pausedBeat_ >= loop_->endBeat
                                                     : current.projectFrame >= loopEnd_;
    if (atOrPastEnd) {
      if (state_ == State::Playing && lastDispatch_.projectFrame <= loopEnd_) {
        // The new end fell inside the block we just traversed. Dispatch its
        // outgoing tail and carry the elapsed remainder into the incoming pass.
        crossedLoop_ = loop_;
        current = {loopStart_ + (current.projectFrame - loopEnd_), current.pass + 1};
      } else {
        current = {loopStart_, current.pass + 1};
        lastDispatch_ = current;
        includeLast_ = true;
        firstBeat_ = loop_->startBeat;
        if (state_ == State::Paused) pausedBeat_ = loop_->startBeat;
      }
    }
  } else if (!openEnded() && current.projectFrame > effectiveEnd()) {
    current.projectFrame = effectiveEnd();
    if (state_ == State::Paused) pausedBeat_ = map_->beatAt(static_cast<double>(effectiveEnd() / sampleRate_));
  }
  if (!crossedLoop_ && (lastDispatch_.pass != current.pass ||
                        lastDispatch_.projectFrame > current.projectFrame)) {
    firstBeat_.reset();
    lastDispatch_ = current;
    includeLast_ = true;
  }
  reanchor(current);
}

void RuntimeScoreTransport::startDrain(Position where) noexcept {
  reanchor(where);
  state_ = State::Draining;
  drainDeadline_ = static_cast<long double>(frame_) + tailFrames_;
}

bool RuntimeScoreTransport::stop() noexcept {
  if (state_ != State::Playing && state_ != State::Paused) {
    return false;
  }
  stopRequested_ = true;
  crossedLoop_.reset();
  startDrain(position());
  return true;
}

RuntimeScoreTransport::Due RuntimeScoreTransport::boundary(bool hasVoices) noexcept {
  Due due;
  const bool keepMixerTail = nearest_ && !stopRequested_ && tailFrames_ > 0;
  if (state_ == State::Draining && ((!hasVoices && !keepMixerTail) || frame_ >= drainDeadline_)) {
    state_ = stopRequested_ ? State::Stopped : State::Completed;
  }
  if (state_ != State::Playing) {
    return due;
  }

  // Stock Score onsets round to the nearest control period with ties in the
  // incoming block. The upper midpoint is therefore an exclusive edge.
  const auto lookahead = nearest_ ? quantum_ / 2.L : 0;
  const auto now = position(lookahead);
  const auto nominalEnd = nominalStreamFrame(effectiveEnd(), now.pass);
  const bool endReached = !loop_ && !openEnded() &&
      (nearest_ ? nominalEnd < frame_ + lookahead : now.projectFrame >= effectiveEnd());
  const auto endBeat = endReached ? std::optional<double>{effectiveEndBeat()} : std::nullopt;
  if (now.pass != lastDispatch_.pass && (loop_ || crossedLoop_)) {
    const auto &range = crossedLoop_ ? *crossedLoop_ : *loop_;
    const auto start = crossedLoop_ ? projectFrameAt(crossedLoop_->startBeat) : loopStart_;
    const auto end = crossedLoop_ ? projectFrameAt(crossedLoop_->endBeat) : loopEnd_;
    const Window beforeWrap{lastDispatch_.projectFrame, end, lastDispatch_.pass,
                            includeLast_, false, firstBeat_, range.endBeat};
    if (beforeWrap.begin < beforeWrap.end || firstBeat_) {
      due.windows[due.size++] = beforeWrap;
    }
    due.windows[due.size++] = {std::min(start, now.projectFrame), now.projectFrame, now.pass,
                              true, !nearest_ && !endReached, range.startBeat, endBeat};
  } else if ((lastDispatch_.projectFrame < now.projectFrame || firstBeat_ || (includeLast_ && !endReached)) &&
             !(endBeat && firstBeat_ && *firstBeat_ >= *endBeat)) {
    due.windows[due.size++] = {lastDispatch_.projectFrame, now.projectFrame, now.pass,
                              includeLast_, !nearest_ && !endReached, firstBeat_, endBeat};
  }
  // A new projection can place even the old, already consumed onset past the
  // current numeric frame. Keep its beat cutoff until this pass catches up.
  if (now.pass != lastDispatch_.pass || (firstBeat_ && projectFrameAt(*firstBeat_) <= now.projectFrame)) {
    firstBeat_.reset();
  }
  lastDispatch_ = now;
  crossedLoop_.reset();
  includeLast_ = nearest_;

  if (endReached) {
    if (nearest_) due.boundedEnd = boundedEnd_;
    startDrain(now);
    if (keepMixerTail) {
      drainDeadline_ = std::floor((nominalEnd + tailFrames_) / quantum_ + 0.5L) * quantum_;
    }
    if (due.size == 0 && !hasVoices && !keepMixerTail) {
      state_ = State::Completed;
    }
  }
  return due;
}

void RuntimeScoreTransport::terminate() noexcept {
  if (state_ != State::Completed) {
    reanchor(position());
    state_ = State::Stopped;
  }
}

bool RuntimeScoreTransport::setBoundedEnd(std::optional<double> beat) noexcept {
  if (beat && (!map_ || !validProjectFrame(projectFrameAt(*beat)))) return false;
  boundedEnd_ = beat;
  return true;
}

long double RuntimeScoreTransport::nominalStreamFrame(long double projectFrame, uint64_t pass) const noexcept {
  const long double passes = pass >= anchor_.pass
      ? static_cast<long double>(pass - anchor_.pass)
      : -static_cast<long double>(anchor_.pass - pass);
  const long double elapsed = projectFrame - anchor_.projectFrame;
  return anchorFrame_ + (loop_ ? elapsed + passes * (loopEnd_ - loopStart_) : elapsed);
}

std::optional<uint64_t> RuntimeScoreTransport::frameAt(double beat, uint64_t pass) const noexcept {
  if (!map_ || state_ != State::Playing) return std::nullopt;
  const auto target = projectFrameAt(beat);
  const auto now = position();
  if (!validProjectFrame(target) || pass < now.pass ||
      (!loop_ && (pass != now.pass || (!openEnded() && target >= effectiveEnd()))) ||
      (loop_ && (target >= loopEnd_ || (pass > now.pass && target < loopStart_)))) return std::nullopt;
  long double delta = target - now.projectFrame;
  if (loop_ && pass > now.pass) delta += (pass - now.pass) * (loopEnd_ - loopStart_);
  const long double offset = std::floor(delta / quantum_ + 0.5L) * quantum_;
  if (offset < 0 || offset >= static_cast<long double>(UINT64_MAX - frame_)) return std::nullopt;
  return frame_ + static_cast<uint64_t>(offset);
}

double RuntimeScoreTransport::firstOpenBeat() const noexcept {
  if (!map_) return 0;
  const auto frame = std::max(0.L, position().projectFrame - quantum_ / 2.L);
  return map_->firstEligibleBeat(frame, sampleRate_, true);
}

void RuntimeScoreTransport::park() noexcept {
  reanchor(position());
  state_ = State::Stopped;
  crossedLoop_.reset();
}

RuntimeScoreTransport RuntimeScoreTransport::freshTimeline() const noexcept {
  RuntimeScoreTransport clock(sampleRate_, quantum_, nearest_);
  clock.frame_ = frame_;
  clock.anchorFrame_ = frame_;
  return clock;
}

RuntimeScoreTransport RuntimeScoreTransport::projectedAtFrame(uint64_t frame) const noexcept {
  auto clock = *this;
  clock.frame_ = std::max(frame_, frame);
  return clock;
}

void RuntimeScoreTransport::didPerformBlock() noexcept {
  frame_ += quantum_;
}

} // namespace blue
