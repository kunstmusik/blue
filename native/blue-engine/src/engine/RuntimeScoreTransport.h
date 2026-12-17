#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <vector>

namespace blue {

class RuntimeScoreTempoMap {
public:
  struct Point {
    double beat;
    double bpm;
    bool linear;
  };

  static std::optional<RuntimeScoreTempoMap> prepare(const std::vector<Point> &points);
  bool sameTiming(const RuntimeScoreTempoMap &other) const noexcept;
  double secondsAt(double beat) const noexcept;
  double beatAt(double seconds) const noexcept;
  double firstEligibleBeat(long double frame, double sampleRate, bool includeFrame) const noexcept;

private:
  struct Segment {
    double beat;
    double seconds;
    double secondsPerBeat;
    double acceleration;
  };
  std::vector<Segment> segments_;
};

// The performance thread calls controls before boundary(), then acknowledges the
// block only after Csound completes it. Map storage belongs to the applied revision.
class RuntimeScoreTransport {
public:
  enum class State : uint8_t { Stopped, Playing, Paused, Draining, Completed };
  struct Loop {
    double startBeat;
    double endBeat;
    bool operator==(const Loop &other) const noexcept {
      return startBeat == other.startBeat && endBeat == other.endBeat;
    }
  };
  struct Window {
    long double begin;
    long double end;
    uint64_t pass;
    bool includeBegin;
    bool includeEnd;
    // Explicit range edges and tempo remaps can split onsets tied in frame space.
    std::optional<double> firstBeat;
    std::optional<double> exclusiveEndBeat;

    bool contains(long double projectFrame) const noexcept;
    bool contains(long double projectFrame, double onsetBeat) const noexcept;
  };
  struct Due {
    std::array<Window, 2> windows{};
    size_t size = 0;
    std::optional<double> boundedEnd;
  };

  RuntimeScoreTransport(double sampleRate, uint32_t quantum, bool nearest = false) noexcept;
  void setOpenEnded(bool openEnded) noexcept { openEnded_ = openEnded; }
  bool setBoundedEnd(std::optional<double> endBeat) noexcept;
  bool hasBoundedEnd() const noexcept { return boundedEnd_.has_value(); }
  bool openEnded() const noexcept { return openEnded_ && !boundedEnd_; }
  std::optional<uint64_t> frameAt(double beat, uint64_t pass) const noexcept;
  long double nominalStreamFrame(long double projectFrame, uint64_t pass) const noexcept;
  double firstOpenBeat() const noexcept;
  void rebindTiming(const RuntimeScoreTempoMap &map) noexcept { map_ = &map; }
  void park() noexcept;
  // Fresh timeline at the same continuous host frame.
  RuntimeScoreTransport freshTimeline() const noexcept;
  bool adopt(const RuntimeScoreTempoMap &map, double endBeat, double tailSeconds) noexcept;
  bool adopt(const RuntimeScoreTempoMap &map, double endBeat, double tailSeconds,
             std::optional<Loop> loop) noexcept;
  std::optional<Loop> loop() const noexcept { return loop_; }
  bool play(double beat) noexcept;
  bool pause() noexcept;
  bool resume() noexcept;
  bool seek(double beat) noexcept;
  bool setLoop(std::optional<Loop> loop) noexcept;
  bool stop() noexcept;

  Due boundary(bool hasVoices) noexcept;
  void didPerformBlock() noexcept;
  RuntimeScoreTransport projectedAtFrame(uint64_t frame) const noexcept;
  void terminate() noexcept;

  State state() const noexcept { return state_; }
  bool stopCompleted() const noexcept { return state_ == State::Stopped && stopRequested_; }
  uint64_t frame() const noexcept { return frame_; }
  uint64_t pass() const noexcept { return position().pass; }
  uint64_t processedPass() const noexcept { return lastDispatch_.pass; }
  long double projectFrame() const noexcept { return position().projectFrame; }
  double positionBeat() const noexcept;
  double positionSeconds() const noexcept;
  long double projectFrameAt(double beat) const noexcept;

private:
  struct Position {
    long double projectFrame = 0;
    uint64_t pass = 0;
  };

  Position position(long double advance = 0) const noexcept;
  double startBeatFor(double requestedBeat) const noexcept;
  bool wouldWrapTwice(std::optional<Loop> loop, const RuntimeScoreTempoMap &map,
                      Position current, long double previousFrame) const noexcept;
  double effectiveEndBeat() const noexcept { return boundedEnd_.value_or(endBeat_); }
  long double effectiveEnd() const noexcept { return boundedEnd_ ? projectFrameAt(*boundedEnd_) : end_; }
  void applyLoop(std::optional<Loop> loop, Position current) noexcept;
  void reanchor(Position where) noexcept;
  void startDrain(Position where) noexcept;
  bool validLoop(const RuntimeScoreTempoMap &map, const Loop &loop) const noexcept;

  double sampleRate_;
  uint32_t quantum_;
  bool nearest_;
  bool openEnded_ = false;
  std::optional<double> boundedEnd_;
  const RuntimeScoreTempoMap *map_ = nullptr;
  std::optional<Loop> loop_;
  std::optional<Loop> crossedLoop_; // Original range of a wrap awaiting boundary dispatch.
  long double loopStart_ = 0;
  long double loopEnd_ = 0;
  long double end_ = 0;
  double endBeat_ = 0;
  long double tailFrames_ = 0;
  long double drainDeadline_ = 0;
  State state_ = State::Stopped;
  uint64_t frame_ = 0;
  uint64_t anchorFrame_ = 0;
  Position anchor_{};
  double pausedBeat_ = 0;
  Position lastDispatch_{};
  bool includeLast_ = true;
  std::optional<double> firstBeat_;
  bool stopRequested_ = false;
};

} // namespace blue
