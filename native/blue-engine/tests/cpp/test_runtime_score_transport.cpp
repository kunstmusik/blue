#include "engine/RuntimeScoreTransport.h"

#include <cmath>
#include <iostream>
#include <stdexcept>

namespace {

using blue::RuntimeScoreTempoMap;
using blue::RuntimeScoreTransport;
using State = RuntimeScoreTransport::State;

void require(bool condition, const char *message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

void requireNear(double actual, double expected, const char *message) {
  require(std::abs(actual - expected) < 1e-10, message);
}

void testTempoMappingAndAdoption() {
  const auto ramp = RuntimeScoreTempoMap::prepare({{0, 60, true}, {4, 120, false}});
  const auto fast = RuntimeScoreTempoMap::prepare({{0, 120, false}});
  require(ramp && fast, "valid tempo maps should prepare");
  requireNear(ramp->secondsAt(2), 1.75, "60 to 120 reference midpoint");
  requireNear(ramp->secondsAt(4), 3, "60 to 120 reference endpoint");
  requireNear(ramp->beatAt(1.75), 2, "tempo inverse should agree with automation");
  requireNear(ramp->beatAt(4), 6, "final segment extrapolates at its own rate");
  require(!RuntimeScoreTempoMap::prepare({{0, 60, false}, {0, 120, false}}),
          "repeated tempo positions should be rejected");
  require(!RuntimeScoreTempoMap::prepare({{0, 0, false}}), "zero tempo should be rejected");

  RuntimeScoreTransport clock(8, 2);
  require(clock.adopt(*ramp, 8, 0.5), "initial timing should install");
  require(clock.play(2), "play from nonzero position");
  require(clock.boundary(false).size == 1, "start position should be included");
  clock.didPerformBlock();
  const double atAdoption = clock.positionBeat();
  require(clock.adopt(*fast, 8, 0.5), "new timing should adopt");
  requireNear(clock.positionBeat(), atAdoption, "new timing must preserve project anchor");
  require(clock.frame() == 2, "adoption should leave the engine clock alone");
  clock.boundary(false);
  clock.didPerformBlock();
  requireNear(clock.positionBeat(), atAdoption + 0.5, "subsequent advance uses new tempo");
}

void testTempoEditOnsets() {
  enum Edit { Control, FutureNote, FutureTempo, CurrentTempo };
  auto onsets = [](double bpm, double beat, uint64_t editFrame, Edit edit) {
    const auto original = RuntimeScoreTempoMap::prepare({{0, bpm, false}});
    std::vector<RuntimeScoreTempoMap::Point> points{{0, bpm, false}};
    if (edit == FutureTempo) points.push_back({20, 120, false});
    if (edit == CurrentTempo) points[0].bpm = bpm == 96 ? 76 : 124;
    const auto next = RuntimeScoreTempoMap::prepare(points);
    RuntimeScoreTransport clock(48000, 64);
    require(clock.adopt(*original, 20, 0) && clock.play(0), "start equivalent timing fixture");
    std::vector<uint64_t> dispatched;
    for (; clock.frame() <= editFrame + 128; clock.didPerformBlock()) {
      if (edit != Control && clock.frame() == editFrame) {
        const auto playhead = clock.positionBeat();
        require(clock.adopt(*next, 21, 0), "adopt revised score timing");
        requireNear(clock.positionBeat(), playhead, "tempo adoption preserves the musical playhead");
      }
      const auto due = clock.boundary(false);
      for (size_t i = 0; i < due.size; ++i) {
        if (due.windows[i].contains(clock.projectFrameAt(beat), beat)) dispatched.push_back(clock.frame());
      }
    }
    return dispatched;
  };
  auto compare = [&](double bpm, double beat, uint64_t editFrame) {
    const auto control = onsets(bpm, beat, editFrame, Control);
    require(control.size() == 1, "unedited clock dispatches the onset once");
    for (auto edit : {FutureNote, FutureTempo, CurrentTempo}) {
      require(onsets(bpm, beat, editFrame, edit) == control,
              "tempo adoption must preserve exactly which authored onsets have sounded");
    }
  };
  compare(96, 28.0 / 3, 280064);
  compare(75, 25.0 / 24, 40064);
  // The neighbouring pair collapses to one projected frame at 76 or 124 BPM.
  // Each note must stay on the side of the old dispatch boundary where it fell.
  compare(96, std::nextafter(28.0 / 3, 10.0), 280064);
  compare(75, std::nextafter(25.0 / 24, 1.0), 40064);
}

void testAuthoredRangeEdges() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 76, false}});
  const double earlier = 28.0 / 3;
  const double edge = std::nextafter(earlier, 10.0);
  const double span = 100.0 * 76 / (48000 * 60);
  using Loop = RuntimeScoreTransport::Loop;
  auto count = [&](double begin, double end, std::optional<Loop> loop, bool seek, int blocks) {
    RuntimeScoreTransport clock(48000, 64);
    require(clock.adopt(*map, end, 0, loop) && clock.play(begin), "start authored range fixture");
    const auto frame = clock.projectFrameAt(edge);
    require(clock.projectFrameAt(earlier) == frame, "fixture beats must project to the same frame");
    if (seek) require(clock.seek(edge), "seek to authored lower bound");
    std::array<int, 2> counts{};
    for (int i = 0; i < blocks; ++i) {
      const auto due = clock.boundary(false);
      for (size_t j = 0; j < due.size; ++j) {
        counts[0] += due.windows[j].contains(frame, earlier);
        counts[1] += due.windows[j].contains(frame, edge);
      }
      clock.didPerformBlock();
    }
    return counts;
  };
  const std::array<int, 2> lower{0, 1}, upper{1, 0};
  require(count(edge, 20, {}, false, 1) == lower, "Play includes only the authored lower edge");
  require(count(0, 20, {}, true, 1) == lower, "Seek includes only the authored lower edge");
  require(count(edge + span / 2, 20, Loop{edge, edge + span}, false, 2) == lower,
          "wrap includes only the authored loop start");
  require(count(edge - span, 20, Loop{edge - span, edge}, false, 3) == upper,
          "wrap dispatches the earlier beat before the exclusive end");
  require(count(edge - span, edge, {}, false, 3) == upper, "finite end excludes its authored beat");
  require(count(earlier, edge, {}, false, 1) == upper, "sub-frame play range includes its first note");
}

void testPausedLoopEndpointEdit() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 76, false}});
  const double earlier = 28.0 / 3;
  const double end = std::nextafter(earlier, 10.0);
  const RuntimeScoreTransport::Loop shorter{earlier - 0.02, end};
  const RuntimeScoreTransport::Loop original{shorter.startBeat, end + 1};
  auto check = [&](bool publish, double target, bool seekFirst) {
    RuntimeScoreTransport clock(48000, 64);
    require(clock.adopt(*map, 20, 0, original) && clock.play(0), "play the original range");
    require(seekFirst ? clock.seek(target) && clock.pause() : clock.pause() && clock.seek(target),
            "queue an exact paused target");
    require(publish ? clock.adopt(*map, 20, 0, shorter) : clock.setLoop(shorter),
            "install shortened loop at the paused target");
    require(clock.positionBeat() == (target == earlier ? earlier : shorter.startBeat),
            "only a paused target at the exclusive authored end wraps immediately");
    require(clock.resume(), "resume from the retained or wrapped paused target");
    const auto due = clock.boundary(false);
    int earlierCount = 0;
    int endCount = 0;
    for (size_t i = 0; i < due.size; ++i) {
      earlierCount += due.windows[i].contains(clock.projectFrameAt(earlier), earlier);
      endCount += due.windows[i].contains(clock.projectFrameAt(end), end);
    }
    require(earlierCount == (target == earlier ? 1 : 0) && endCount == 0,
            "Resume keeps the pending inside onset and excludes the endpoint");
  };
  for (bool publish : {false, true}) {
    for (double target : {earlier, end}) {
      check(publish, target, true);
      check(publish, target, false);
    }
  }
}

void testPausedTempoEditOnsets() {
  const auto old = RuntimeScoreTempoMap::prepare({{0, 96, false}});
  const auto revised = RuntimeScoreTempoMap::prepare({{0, 76, false}});
  const double first = 28.0 / 3;
  const double second = std::nextafter(first, 10.0);
  for (bool seek : {false, true}) {
    RuntimeScoreTransport clock(48000, 64);
    require(clock.adopt(*old, 20, 0) && clock.play(first), "start at first fractional onset");
    const auto played = clock.boundary(false);
    require(played.size == 1 && played.windows[0].contains(clock.projectFrameAt(first), first) &&
                !played.windows[0].contains(clock.projectFrameAt(second), second),
            "first onset is delivered and its neighbour is still pending");
    require(clock.pause(), "pause after the first onset was dispatched");
    if (seek) require(clock.seek(second), "seek to the undelivered neighbour while paused");
    require(clock.adopt(*revised, 20, 0) && clock.boundary(true).size == 0 && clock.resume(),
            "change timing without dispatch while paused");
    const auto resumed = clock.boundary(true);
    const bool secondDue = resumed.size && resumed.windows[0].contains(clock.projectFrameAt(second), second);
    require(!resumed.size || !resumed.windows[0].contains(clock.projectFrameAt(first), first),
            "Resume may not replay an already delivered onset after a paused tempo change");
    if (seek) require(secondDue, "paused Seek must start its authored target on Resume");
    clock.didPerformBlock();
    const auto next = clock.boundary(true);
    require(next.size == 1 && !next.windows[0].contains(clock.projectFrameAt(first), first) &&
                (secondDue != next.windows[0].contains(clock.projectFrameAt(second), second)),
            "after Resume the undelivered neighbour starts once and the old onset stays consumed");
  }
}

void testCrossedLoopAdoption() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  const RuntimeScoreTransport::Loop original{0, 96.0 / 48000};
  const RuntimeScoreTransport::Loop extended{0, 192.0 / 48000};
  for (bool revision : {false, true}) {
    for (bool change : {false, true}) {
      RuntimeScoreTransport clock(48000, 64);
      require(clock.adopt(*map, 1, 0, original) && clock.play(0), "start the 96-frame loop");
      clock.boundary(false);
      clock.didPerformBlock();
      clock.boundary(false);
      clock.didPerformBlock();
      const auto range = change ? extended : original;
      require(revision ? clock.adopt(*map, 1, 0, range) : clock.setLoop(range), "apply loop range");
      const auto due = clock.boundary(false);
      require(clock.projectFrame() == 32 && clock.pass() == 1 && due.size == 2,
              "a loop range change preserves the crossing at engine frame 128");
      require(due.windows[0].pass == 0 && due.windows[0].contains(80) &&
                  !due.windows[0].contains(96) && due.windows[1].pass == 1 &&
                  due.windows[1].contains(0) && due.windows[1].contains(32),
              "old exclusive end and inclusive start survive a range edit at the wrap");
    }
  }

  // The old pass has crossed even if several controls arrive before boundary().
  RuntimeScoreTransport clock(48000, 64);
  const RuntimeScoreTransport::Loop offset{128.0 / 48000, 224.0 / 48000};
  require(clock.adopt(*map, 1, 0, offset) && clock.play(offset.startBeat), "start offset loop");
  clock.boundary(false);
  clock.didPerformBlock();
  clock.boundary(false);
  clock.didPerformBlock();
  require(!clock.adopt(*map, 1, 0, original) && !clock.setLoop(original),
          "reject an edit or command that would require a second wrap in this block");
  require(clock.setLoop(std::nullopt) && clock.setLoop(extended) && clock.setLoop(extended),
          "ordered range changes can retain the crossing");
  const auto due = clock.boundary(false);
  requireNear(clock.projectFrame(), 160, "retain position after the original crossing");
  require(clock.pass() == 1 && due.size == 2 && due.windows[0].contains(210) &&
              !due.windows[0].contains(clock.projectFrameAt(offset.endBeat)) &&
              !due.windows[1].contains(0) && due.windows[1].contains(128),
          "ordered range changes retain the original outgoing end and incoming start");
}

void testFractionalLoops() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  RuntimeScoreTransport clock(48000, 64);
  require(clock.adopt(*map, 1, 0), "configure loop clock");
  constexpr double loopStart = 0;
  constexpr double loopEnd = 101.5 / 48000;
  require(!clock.setLoop(RuntimeScoreTransport::Loop{loopStart, 63.5 / 48000}),
          "sub-quantum loop should be rejected");
  require(clock.setLoop(RuntimeScoreTransport::Loop{loopStart, loopEnd}),
          "fractional-frame loop should be accepted");
  require(clock.play(loopStart), "start a loop from its inclusive edge");

  unsigned starts = 0;
  unsigned repeatedMiddle = 0;
  for (; starts < 150; clock.didPerformBlock()) {
    const auto due = clock.boundary(false);
    for (size_t i = 0; i < due.size; ++i) {
      const auto &window = due.windows[i];
      require(!window.contains(clock.projectFrameAt(loopEnd)), "loop end is exclusive");
      if (window.contains(clock.projectFrameAt(loopStart))) {
        require(window.pass == starts, "one inclusive start per pass");
        const double expectedFrame = 101.5 * starts++;
        require(clock.frame() >= expectedFrame, "no early loop onset");
        require(clock.frame() < expectedFrame + 64, "less than one quantum without drift");
      }
      if (window.contains(clock.projectFrameAt(45.0 / 48000))) {
        require(window.pass + 1 == starts, "cross-wrap dispatch remains in logical order");
        ++repeatedMiddle;
      }
    }
  }
  require(repeatedMiddle >= 149, "middle event should also repeat on every pass");
}

void testTransitionsAndDrain() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  RuntimeScoreTransport clock(8, 2);
  require(clock.adopt(*map, 1, 0.5) && clock.play(0), "start finite score");
  auto due = clock.boundary(false);
  require(due.windows[0].contains(0), "exact starting boundary is due");
  require(!due.windows[0].contains(clock.projectFrameAt(0.25)), "next exact boundary should not start early");
  clock.didPerformBlock();
  due = clock.boundary(false);
  require(due.windows[0].contains(clock.projectFrameAt(0.25)) && !due.windows[0].contains(0),
          "exact boundary onset should occur once and on time");
  clock.didPerformBlock();
  require(clock.pause(), "pause from playing");
  require(clock.boundary(true).size == 0, "pause closes dispatch");
  clock.didPerformBlock();
  requireNear(clock.positionBeat(), 0.5, "paused position freezes while frames advance");
  require(clock.seek(0.75), "seek while paused");
  require(clock.state() == State::Paused && clock.boundary(true).size == 0,
          "seek must preserve paused state");
  require(clock.resume(), "resume from the new target");
  due = clock.boundary(true);
  require(due.windows[0].contains(clock.projectFrameAt(0.75)), "resumed seek target is inclusive");
  clock.didPerformBlock();
  due = clock.boundary(true);
  require(clock.state() == State::Draining && !due.windows[0].contains(clock.projectFrameAt(1)),
          "natural endpoint closes the half-open dispatch range");
  clock.didPerformBlock();
  clock.boundary(true);
  require(clock.state() == State::Draining, "permitted tails remain active within the bound");
  clock.didPerformBlock();
  clock.boundary(true);
  require(clock.state() == State::Completed, "the drain deadline wins over remaining work");
  require(!clock.resume(), "finished session requires fresh Play");

  RuntimeScoreTransport empty(8, 2);
  require(empty.adopt(*map, 1, 0.5) && empty.play(1), "start at an empty endpoint");
  require(empty.boundary(false).size == 0 && empty.state() == State::Completed,
          "empty range completes without dispatch or tail wait");

  RuntimeScoreTransport stopped(8, 2);
  require(stopped.adopt(*map, 2, 0.5) && stopped.play(1) && stopped.pause(),
          "prepare a paused transport for Stop");
  require(stopped.stop(), "Stop is valid while paused");
  require(stopped.boundary(false).size == 0 && stopped.state() == State::Stopped &&
              stopped.stopCompleted(),
          "Stop should transition directly to Stopped when there are no voices");

  RuntimeScoreTransport stopDrain(8, 2);
  require(stopDrain.adopt(*map, 4, 0.5) && stopDrain.play(0),
          "prepare a playing transport for Stop with draining voices");
  require(stopDrain.boundary(false).size == 1, "initial window dispatches");
  require(stopDrain.stop(), "Stop is valid while playing");
  require(stopDrain.boundary(true).size == 0 && stopDrain.state() == State::Draining,
          "Stop with active voices enters Draining");
  stopDrain.didPerformBlock();
  require(stopDrain.boundary(false).size == 0 && stopDrain.state() == State::Stopped &&
              stopDrain.stopCompleted(),
          "Drained Stop transitions to Stopped rather than Completed");
}

void testPositionRolloverAndPendingLoopWraps() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  require(map.has_value(), "identity tempo map should prepare");

  // Exercise position() rollover when loopStart_ + remainder rounds up to >= loopEnd_.
  {
    RuntimeScoreTransport clock(1.0, 64);
    const double loopStartBeat = static_cast<double>(0x1p40); // ULP at 0x1p40 is 1/4096
    const double loopEndBeat = loopStartBeat + 64.0 + 1.0 / 4096.0;
    require(clock.adopt(*map, loopEndBeat + 1000.0, 0), "adopt high-frame loop");
    require(clock.setLoop(RuntimeScoreTransport::Loop{loopStartBeat, loopEndBeat}),
            "set high-frame fractional loop");
    require(clock.play(loopStartBeat), "start high-frame loop");
    for (int step = 0; step < 5000; ++step) {
      const auto due = clock.boundary(false);
      for (size_t i = 0; i < due.size; ++i) {
        require(due.windows[i].begin <= due.windows[i].end,
                "wrap window must never be backwards");
        require(!due.windows[i].contains(clock.projectFrameAt(loopEndBeat)),
                "loop end must stay exclusive even under binary64 rounding");
      }
      require(clock.positionSeconds() < loopEndBeat,
              "position() must roll over strictly below loopEnd_");
      clock.didPerformBlock();
    }
  }

  // Exercise updating and disabling loops while a wrap window is pending.
  {
    RuntimeScoreTransport expand(8, 4);
    require(expand.adopt(*map, 10, 0.5), "adopt expand transport");
    require(expand.setLoop(RuntimeScoreTransport::Loop{0, 1.0}), "set initial loop");
    require(expand.play(0), "play initial loop");
    require(expand.boundary(false).size == 1, "initial start");
    expand.didPerformBlock();
    require(expand.boundary(false).size == 1, "mid-loop advance");
    expand.didPerformBlock(); // frame=8, position wrapped to {0, pass=1} while lastDispatch={4, 0}
    require(expand.setLoop(RuntimeScoreTransport::Loop{0, 2.0}),
            "update loop bounds while wrap is pending");
    const auto due = expand.boundary(false);
    require(due.size == 2 && due.windows[0].pass == 0 && due.windows[1].pass == 1 &&
                due.windows[0].contains(6) && !due.windows[0].contains(8) &&
                !due.windows[0].contains(expand.projectFrameAt(1.5)) && due.windows[1].contains(0),
            "expansion retains only the actually traversed portion of the outgoing pass");
  }

  {
    RuntimeScoreTransport shrink(8, 6);
    require(shrink.adopt(*map, 10, 0.5), "adopt shrink transport");
    require(shrink.setLoop(RuntimeScoreTransport::Loop{0, 1.5}), "set initial 12-frame loop");
    require(shrink.play(0), "play shrink loop");
    shrink.boundary(false);
    shrink.didPerformBlock(); // frame=6
    shrink.boundary(false); // lastDispatch={6, 0}
    shrink.didPerformBlock(); // frame=12 -> wrapped to {0, 1}
    require(shrink.setLoop(RuntimeScoreTransport::Loop{0, 0.75}),
            "shrink loop below lastDispatch while wrap is pending");
    const auto due = shrink.boundary(false);
    require(due.size == 2 && due.windows[0].pass == 0 && due.windows[0].contains(9) &&
                !due.windows[0].contains(12) && due.windows[1].pass == 1 && due.windows[1].contains(0),
            "shrinking a loop keeps the tail of the old pass until dispatch");
  }

  {
    RuntimeScoreTransport disable(8, 4);
    require(disable.adopt(*map, 10, 0.5), "adopt disable transport");
    require(disable.setLoop(RuntimeScoreTransport::Loop{0, 1.0}), "set loop before disable");
    require(disable.play(0), "play disable loop");
    disable.boundary(false);
    disable.didPerformBlock(); // frame=4
    disable.boundary(false); // lastDispatch={4, 0}
    disable.didPerformBlock(); // frame=8 -> wrapped to {0, 1}
    require(disable.setLoop(std::nullopt), "disable loop while wrap is pending");
    const auto due = disable.boundary(false);
    require(due.size == 2 && due.windows[0].pass == 0 && due.windows[0].contains(6) &&
                !due.windows[0].contains(8) && due.windows[1].pass == 1 && due.windows[1].contains(0),
            "disabling a loop preserves both crossed windows");
    disable.didPerformBlock();
    const auto nextDue = disable.boundary(false);
    require(nextDue.size == 1 && nextDue.windows[0].begin < nextDue.windows[0].end &&
                nextDue.windows[0].contains(disable.projectFrameAt(0.5)),
            "transport continues cleanly after disabling loop on pending wrap");
  }
}

void testSharedExplicitBoundOverridesLauncherClock() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  RuntimeScoreTransport clock(8, 2, true);
  require(clock.adopt(*map, 1, 0), "stage natural Score end");
  clock.setOpenEnded(true);
  require(clock.play(0), "start the launcher clock");
  for (; clock.frame() < 12; clock.didPerformBlock()) clock.boundary(false);
  require(clock.state() == State::Playing && clock.positionBeat() > 1,
          "the launcher's silent clock continues past the Score's natural end");
  clock.park();
  require(clock.setBoundedEnd(1.375) && clock.play(0), "start a new bounded run on the same stream");
  for (; clock.frame() < 24; clock.didPerformBlock()) {
    clock.boundary(false);
    require(clock.state() == State::Playing, "the explicit range stays open until its rounded end");
  }
  const auto terminal = clock.boundary(false);
  require(terminal.boundedEnd == 1.375 && clock.state() == State::Completed,
          "the explicit end still terminates a launcher-enabled run");
}

void testPausedBoundedEndAdoption() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  RuntimeScoreTransport clock(8, 2, true);
  require(clock.adopt(*map, 10, 0) && clock.play(1) && clock.pause(), "pause within a longer Score");
  require(clock.setBoundedEnd(0.5) && clock.adopt(*map, 8, 0) && clock.positionBeat() == 0.5,
          "a shorter bounded range clamps a paused transport to the selected end");
}

void testSharedNaturalMixerTail() {
  const auto map = RuntimeScoreTempoMap::prepare({{0, 60, false}});
  RuntimeScoreTransport shared(8, 2, true);
  require(shared.adopt(*map, 0.375, 0.375) && shared.play(0), "start the shared natural-tail fixture");
  shared.boundary(false);
  shared.didPerformBlock();
  shared.boundary(false);
  require(shared.state() == State::Playing, "a half-period end rounds to the incoming block");
  shared.didPerformBlock();
  shared.boundary(false);
  require(shared.frame() == 4 && shared.state() == State::Draining,
          "natural completion preserves the mixer even with no tracked voices");
  shared.didPerformBlock();
  shared.boundary(false);
  require(shared.frame() == 6 && shared.state() == State::Completed,
          "stock rounds the nominal score exit and mixer tail together");

  RuntimeScoreTransport legacy(8, 2);
  require(legacy.adopt(*map, 0.375, 0.375) && legacy.play(0), "start the legacy drain fixture");
  while (legacy.frame() < 4) {
    legacy.boundary(false);
    legacy.didPerformBlock();
  }
  legacy.boundary(false);
  legacy.boundary(false);
  require(legacy.state() == State::Completed, "legacy still completes when its tracked voices are gone");

  RuntimeScoreTransport stopped(8, 2, true);
  require(stopped.adopt(*map, 1, 1) && stopped.play(0) && stopped.stop(), "explicit shared stop is accepted");
  stopped.boundary(false);
  require(stopped.state() == State::Stopped, "explicit stop consumes no natural mixer tail");
}

} // namespace

int main() {
  try {
    testTempoMappingAndAdoption();
    testAuthoredRangeEdges();
    testPausedLoopEndpointEdit();
    testPausedTempoEditOnsets();
    testCrossedLoopAdoption();
    testTempoEditOnsets();
    testFractionalLoops();
    testTransitionsAndDrain();
    testPositionRolloverAndPendingLoopWraps();
    testPausedBoundedEndAdoption();
    testSharedNaturalMixerTail();
    testSharedExplicitBoundOverridesLauncherClock();
    return 0;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
