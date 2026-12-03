#include "engine/RuntimeScoreSession.h"

#include <array>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace {

using namespace blue;
using Code = RuntimeScoreResultCode;

void require(bool condition, const char *message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

struct FakeHost {
  std::vector<uint32_t> states{0};
  std::vector<uint32_t> releases;
  std::vector<uint64_t> acknowledged;
  std::vector<uint32_t> activationQueries;
  std::vector<double> tags;
  std::vector<int64_t> actions;
  bool suppressNext = false;
  bool zeroTailRelease = false;
  bool prepareCalled = false;
  uint32_t forcedTriggerState = 0;
  double lastAuthoredStart = -1;
  double lastDuration = -1;

  static FakeHost &of(csound::CSOUND *handle) { return *reinterpret_cast<FakeHost *>(handle); }

  csound::TrackedEventApi api() {
    csound::TrackedEventApi result;
    result.info.maxRecords = 32;
    result.info.maxPfields = 64;
    result.prepare = [](csound::CSOUND *handle, uint32_t) {
      of(handle).prepareCalled = true;
      return 0;
    };
    result.dispatch = [](csound::CSOUND *handle, uint64_t id, const double *fields, uint32_t) {
      auto &host = of(handle);
      host.tags.push_back(fields[3]);
      host.actions.push_back(static_cast<int64_t>(id));
      host.lastAuthoredStart = fields[1];
      host.lastDuration = fields[2];
      host.states.resize(id + 1);
      host.states[id] = host.suppressNext ? 0u : 1u;
      host.suppressNext = false;
      return 0;
    };
    result.trigger = [](csound::CSOUND *handle, uint64_t id, csound::TrackedTriggerResult *out) {
      const auto &host = of(handle);
      const auto state = host.states[id];
      const uint32_t triggerState = host.forcedTriggerState != 0 ? host.forcedTriggerState
                                                                 : (state ? 1u : 3u);
      *out = {{11, id, static_cast<uint32_t>(id), 0}, id, triggerState, 0};
      return 0;
    };
    result.activation = [](csound::CSOUND *handle, const csound::TrackedActivation *voice,
                           uint32_t *state) {
      auto &host = of(handle);
      host.activationQueries.push_back(voice->slot);
      *state = host.states[voice->slot];
      return 0;
    };
    result.release = [](csound::CSOUND *handle, const csound::TrackedActivation *voice,
                       uint32_t *state) {
      auto &host = of(handle);
      host.releases.push_back(voice->slot);
      host.actions.push_back(-static_cast<int64_t>(voice->slot));
      const uint32_t nextState = host.zeroTailRelease ? 3u : 2u;
      *state = host.states[voice->slot] = nextState;
      return 0;
    };
    result.acknowledge = [](csound::CSOUND *handle, uint64_t id) {
      of(handle).acknowledged.push_back(id);
      return 0;
    };
    return result;
  }
};

const RuntimeScoreOwner owner{17, 11};

RuntimeScoreEvent event(uint64_t identity, double start, double end, double tag) {
  return {identity, start, end, {1, start, end - start, tag}};
}

RuntimeScoreCandidate revision(uint64_t id, std::vector<RuntimeScoreEvent> events,
                               double bpm = 60) {
  return {owner, id, id - 1, 10, 1, {{0, bpm, false}}, std::move(events), {}};
}

void testSourceReconciliation() {
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  require(session.prepareHost(), "prepare fake tracked host");
  require(session.publish(revision(1, {event(1, 0, 4, 100), event(2, 0, 4, 200),
                                       event(3, 0, 4, 300)})).code == Code::ADMITTED,
          "complete initial revision admitted");
  const RuntimeScoreControl play{owner, 1, 1, RuntimeScoreCommandKind::PLAY};
  require(session.control(play).code == Code::ADMITTED, "play can queue before first adoption");
  require(session.boundary() == RuntimeScoreSession::Boundary::Continue, "begin score");
  require(host.tags == std::vector<double>{100, 200, 300}, "same-onset stable authored order");
  require(session.control(play).code == Code::APPLIED, "retry returns retained application result");
  require(session.status({owner, 1}).appliedRevision == 1, "first revision is authoritative");
  session.didPerformBlock();

  require(session.publish(revision(2, {event(1, 0, 4, 100), event(3, 0, 4, 301),
                                       event(4, 0.5, 1, 400)})).code == Code::ADMITTED,
          "remove middle source, change timbre of third, add a future event");
  session.boundary();
  require(host.releases == std::vector<uint32_t>{2, 3}, "only invalidated activations release");
  require(host.tags == std::vector<double>{100, 200, 300, 301},
          "pfield replacement starts while its earlier activation releases");
  require(host.lastAuthoredStart == 0 && host.lastDuration == 3.75,
          "replacement keeps authored onset and uses remaining mapped duration");
  require(host.states[1] == 1, "other same-target voices keep sounding");

  host.states[3] = 3;
  session.didPerformBlock();
  session.boundary();
  require(host.acknowledged == std::vector<uint64_t>{3}, "acknowledge on actual terminal observation");
  require(host.states[4] == 1 && host.tags.back() == 400,
          "a late terminal state leaves the replacement sounding and a future note can start");

  session.didPerformBlock();
  require(session.publish(revision(3, {event(3, 0, 4, 301), event(4, 0.5, 1, 400),
                                       event(1, 1, 4, 100)})).code == Code::ADMITTED,
          "move sounding source to a future onset");
  session.boundary();
  require(host.releases.back() == 1 && host.tags.back() == 400,
          "movement releases the old activation and schedules the new onset normally");
  host.suppressNext = true;
  session.didPerformBlock();
  session.boundary();
  require(host.tags.back() == 100 && host.acknowledged.back() == 6,
          "terminal no-voice outcome is acknowledged synchronously");

  require(session.control({{17, 10}, 2, 3, RuntimeScoreCommandKind::STOP}).code ==
              Code::STALE_OWNER,
          "late commands from a prior generation cannot touch any voices");
}

void testOffGridReleaseDeadlines() {
  // The note starts on the host at frame 64, after its logical onset at frame 1.
  auto releases = [](int endFrame, int changedEnd, double changedTempo, bool undo) {
    FakeHost host;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 48000, 64, reinterpret_cast<csound::CSOUND *>(&host),
                                api, {}, {});
    auto candidate = [](int id, int end, double bpm) {
      return revision(id, {event(1, 1.0 / 48000, end / 48000.0, 100)}, bpm);
    };
    require(session.prepareHost(), "prepare off-grid fixture");
    session.publish(candidate(1, endFrame, 60));
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    std::vector<int> frames;
    for (int frame = 0; frame <= 512; frame += 64) {
      if (frame == 128) {
        auto edit = candidate(2, changedEnd, changedTempo);
        edit.events.push_back(event(2, 1, 2, 10));
        require(session.publish(std::move(edit)).code == Code::ADMITTED, "admit live edit");
      }
      if (undo && frame == 192)
        require(session.publish(candidate(3, endFrame, 60)).code == Code::ADMITTED, "admit undo");
      const auto count = host.releases.size();
      session.boundary();
      if (host.releases.size() != count) frames.push_back(frame);
      session.didPerformBlock();
    }
    require(host.tags == std::vector<double>{100}, "one off-grid activation");
    return frames;
  };
  require(releases(192, 192, 60, false).empty(), "unrelated edit must preserve natural release");
  require(releases(448, 256, 60, false) == std::vector<int>{256}, "shortening must release early");
  require(releases(448, 448, 120, false) == std::vector<int>{320}, "faster tempo releases early");
  require(releases(448, 256, 60, true).empty(), "undo must restore the natural off-grid release");
}

void testDurationAndUndo() {
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  require(session.prepareHost(), "prepare exact voice calculations");
  session.publish(revision(1, {event(1, 0, 4, 100)}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  session.publish(revision(2, {event(1, 0, 1, 100)}));
  session.boundary();
  session.didPerformBlock();
  session.publish(revision(3, {event(1, 0, 4, 100)}));
  session.boundary();
  session.didPerformBlock();
  session.boundary();
  session.didPerformBlock();
  session.boundary();
  require(host.releases.empty(), "undo before the obsolete deadline prevents early release");

  session.publish(revision(4, {event(1, 0, 4, 100)}, 240));
  session.boundary();
  for (int i = 0; i < 3; ++i) {
    session.didPerformBlock();
    session.boundary();
  }
  require(host.releases == std::vector<uint32_t>{1},
          "faster tempo moves the end earlier without stretching the native activation");
}

void testZeroTailSynchronousEviction() {
  // 1. reconcile() synchronously acknowledges & evicts zero-tail voices before replacement dispatch.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    auto api = host.api();
    api.info.maxRecords = 2;
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare zero-tail host with a spare slot");
    require(session.publish(revision(1, {event(1, 0, 4, 100)})).code == Code::ADMITTED,
            "publish initial zero-tail note");
    require(session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY}).code == Code::ADMITTED,
            "queue play");
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue, "start first note");
    session.didPerformBlock();

    require(session.publish(revision(2, {event(1, 0, 4, 200)})).code == Code::ADMITTED,
            "publish replacement note");
    host.activationQueries.clear();
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue,
            "reconcile evicts finished voice synchronously");
    require(host.acknowledged == std::vector<uint64_t>{1},
            "zero-tail voice acknowledged synchronously during reconcile");
    require(session.status({owner, 1}).failedDispatchCount == 0,
            "zero-tail replacement dispatch succeeds");
    session.didPerformBlock();
    host.activationQueries.clear();
    session.boundary();
    require(host.activationQueries == std::vector<uint32_t>{2},
            "evicted handle 1 must not be queried on subsequent blocks");
  }

  // 2. releaseAll() via STOP synchronously acknowledges & evicts zero-tail voices.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare host for zero-tail stop");
    require(session.publish(revision(1, {event(1, 0, 4, 100)})).code == Code::ADMITTED,
            "publish note before stop");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue, "start note");
    session.didPerformBlock();

    session.control({owner, 2, 1, RuntimeScoreCommandKind::STOP});
    const auto afterStop = session.boundary();
    require(afterStop == RuntimeScoreSession::Boundary::Stopped,
            "STOP with zero-tail voices must transition to Stopped synchronously");
    require(host.acknowledged == std::vector<uint64_t>{1},
            "STOP synchronously acknowledges zero-tail voice");
    const auto status = session.status({owner, 2});
    require(status.transport == RuntimeScoreWireTransport::STOPPED &&
                status.result.code == Code::APPLIED,
            "STOP reports STOPPED wire transport and APPLIED result");
  }

  // 3. Early-release deadline synchronously acknowledges & evicts zero-tail voices.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare host for early-release zero-tail");
    require(session.publish(revision(1, {event(1, 0, 4, 100)})).code == Code::ADMITTED,
            "publish initial long note");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue, "start note at frame 0");
    session.didPerformBlock(); // frame = 2

    require(session.publish(revision(2, {event(1, 0, 0.25, 100)})).code == Code::ADMITTED,
            "shorten note to current frame");
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue,
            "early-release loop triggers at frame 2");
    require(host.acknowledged == std::vector<uint64_t>{1},
            "early-release synchronously acknowledges zero-tail voice");
    session.didPerformBlock();
    host.activationQueries.clear();
    session.boundary();
    require(host.activationQueries.empty(),
            "evicted early-release handle must not be queried next block");
  }
}

void testAtomicVoiceReservation() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 160;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  std::vector<RuntimeScoreEvent> notes;
  for (uint64_t i = 0; i < 80; ++i) {
    notes.push_back(event(i + 1, i < 40 ? 0 : 0.25, 4, i));
  }
  session.publish(revision(1, notes));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  session.boundary();
  require(host.tags.size() == 80, "both blocks started 40 voices");
  for (auto &note : notes) note.pfields[3] += 100;
  require(session.publish(revision(2, notes)).code == Code::ADMITTED, "stage 80 replacements");
  session.didPerformBlock();
  session.boundary();
  require(session.publish(revision(2, notes)).code == Code::REJECTED &&
              session.status({owner, 0}).appliedRevision == 1 && host.releases.empty() &&
              host.tags.size() == 80, "per-block budget rejection preserves every sounding voice");

  // One new onset plus 64 replacements must also be refused.
  for (size_t i = 64; i < notes.size(); ++i) notes[i].pfields[3] -= 100;
  notes.push_back(event(81, 0.75, 4, 300));
  auto burst = revision(3, notes);
  burst.expectedAppliedRevision = 1;
  session.publish(burst);
  session.didPerformBlock();
  session.boundary();
  require(session.publish(burst).code == Code::REJECTED && host.releases.empty() &&
              host.tags.size() == 80, "due starts and replacements share one block budget");

  FakeHost tails;
  auto smallApi = tails.api();
  smallApi.info.maxRecords = 2;
  RuntimeScoreSession small(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&tails), smallApi, {}, {});
  small.publish(revision(1, {event(1, 0, 4, 1)}));
  small.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  small.boundary();
  small.didPerformBlock();
  small.publish(revision(2, {event(1, 0, 4, 2)}));
  small.boundary();
  require(tails.states[1] == 2 && tails.states[2] == 1, "replacement and release tail fill table");
  small.didPerformBlock();
  auto third = revision(3, {event(1, 0, 4, 3)});
  small.publish(third);
  small.boundary();
  require(small.publish(third).code == Code::REJECTED && tails.states[2] == 1 &&
              tails.releases.size() == 1 && tails.tags.size() == 2,
          "full tail table rejects before releasing the audible predecessor");
}

void testDependentSeekReservation() {
  // Fill in 64-onset blocks; ringing releases continue to occupy their records.
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 4096;
  RuntimeScoreSession session(owner, 4096, 64, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  std::vector<RuntimeScoreEvent> notes;
  for (uint64_t i = 0; i < 4095; ++i) {
    notes.push_back(event(i + 1, static_cast<double>(i / 64) / 64, 8, 1));
  }
  notes.push_back(event(4096, 4, 8, 2));
  require(session.publish(revision(1, notes)).code == Code::ADMITTED, "stage 4095 sounding voices");
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  for (int block = 0; block < 64; ++block) {
    session.boundary();
    session.didPerformBlock();
  }
  require(host.tags.size() == 4095, "one free voice record before the edit");
  notes.push_back(event(4097, 4, 8, 3));
  require(session.publish(revision(2, notes)).code == Code::ADMITTED, "add second chord tone");
  const RuntimeScoreControl seek{owner, 2, 2, RuntimeScoreCommandKind::SEEK, 4};
  require(session.control(seek).code == Code::ADMITTED, "seek awaits edited revision");
  session.boundary();
  const auto rejected = session.status({owner, 2});
  require(rejected.appliedRevision == 2 && rejected.result.code == Code::CAPACITY &&
              rejected.result.effectiveFrame == 0 && session.control(seek).code == Code::CAPACITY,
          "retain the seek capacity result for the original command");
  require(rejected.positionBeat == 1 && rejected.failedDispatchCount == 0 &&
              host.releases.empty() && host.tags.size() == 4095,
          "reject before releasing voices, moving the cursor or dispatching half a chord");

  host.states[1] = 3;
  session.didPerformBlock();
  const RuntimeScoreControl retry{owner, 3, 2, RuntimeScoreCommandKind::SEEK, 4};
  require(session.control(retry).code == Code::ADMITTED, "fresh seek with two records available");
  session.boundary();
  const auto applied = session.status({owner, 3});
  require(applied.result.code == Code::APPLIED && applied.positionBeat == 4 &&
              applied.failedDispatchCount == 0 && host.releases.size() == 4094 &&
              host.tags.size() == 4097 && host.tags[4095] == 2 && host.tags[4096] == 3,
          "successful seek releases old voices and starts both target onsets");
}

void testQueuedResumeReservation() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 3;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  const auto first = event(1, 0, 8, 1);
  const auto second = event(2, 0, 8, 2);
  const auto third = event(3, 4, 8, 3);
  const auto fourth = event(4, 4, 8, 4);
  using Kind = RuntimeScoreCommandKind;
  require(session.publish(revision(1, {first, second, third})).code == Code::ADMITTED,
          "stage the opening chord and seek target");
  session.control({owner, 1, 1, Kind::PLAY});
  session.boundary();
  session.didPerformBlock();
  require(session.publish(revision(2, {first, second, third, fourth})).code == Code::ADMITTED,
          "add one note to the seek target");
  const RuntimeScoreControl resume{owner, 4, 2, Kind::RESUME};
  require(session.control({owner, 2, 2, Kind::PAUSE}).code == Code::ADMITTED &&
              session.control({owner, 3, 2, Kind::SEEK, 4}).code == Code::ADMITTED &&
              session.control(resume).code == Code::ADMITTED, "queue all three controls together");
  session.boundary();
  const auto paused = session.status({owner, 4});
  require(session.status({owner, 2}).result.effectiveFrame == 2 &&
              session.status({owner, 3}).result.effectiveFrame == 2 &&
              paused.transport == RuntimeScoreWireTransport::PAUSED && paused.positionBeat == 4 &&
              paused.result.code == Code::CAPACITY && session.control(resume).code == Code::CAPACITY &&
              paused.failedDispatchCount == 0, "only Resume is rejected while both release tails remain");
  require(host.releases == std::vector<uint32_t>{1, 2} && host.tags == std::vector<double>{1, 2},
          "Pause releases each original voice once and no partial chord starts");
  host.states[1] = 3;
  session.didPerformBlock();
  session.control({owner, 5, 2, Kind::RESUME});
  session.boundary();
  const auto resumed = session.status({owner, 5});
  require(resumed.result.code == Code::APPLIED && resumed.result.effectiveFrame == 4 &&
              resumed.positionBeat == 4 && resumed.transport == RuntimeScoreWireTransport::PLAYING &&
              resumed.failedDispatchCount == 0 && host.tags == std::vector<double>{1, 2, 3, 4},
          "fresh Resume starts the full chord at the still-inclusive paused seek target");
}

void testPlayReservation() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 1;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  session.publish(revision(1, {event(1, 0, 8, 1), event(2, 0, 8, 2), event(3, 4, 8, 3)}));
  const RuntimeScoreControl play{owner, 1, 1, RuntimeScoreCommandKind::PLAY};
  session.control(play);
  session.control({owner, 2, 1, RuntimeScoreCommandKind::PLAY, 4});
  session.boundary();
  const auto playing = session.status({owner, 2});
  require(session.control(play).code == Code::CAPACITY && playing.result.code == Code::APPLIED &&
              playing.positionBeat == 4 && playing.failedDispatchCount == 0 &&
              host.tags == std::vector<double>{3},
          "refuse an oversized opening chord before allowing a queued Play at a valid target");
}

void testLoopDensity() {
  for (int count : {32, 40}) {
    FakeHost host;
    host.zeroTailRelease = true;
    auto api = host.api();
    api.info.maxRecords = 256;
    RuntimeScoreSession session(owner, 1, 8, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    std::vector<RuntimeScoreEvent> notes;
    for (int i = 0; i < count; ++i) notes.push_back(event(i + 1, 0, 1, 0));
    for (int i = 0; i < count; ++i) notes.push_back(event(count + i + 1, 19, 20, 19));
    auto score = revision(1, notes);
    score.endBeat = 40;
    session.publish(score);
    session.control({owner, 1, 1, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0, 20});
    session.control({owner, 2, 1, RuntimeScoreCommandKind::PLAY});
    session.boundary();
    if (count == 40) {
      require(session.status({owner, 1}).result.code == Code::REJECTED,
              "40 starts on each side of a wrap exceed the 64-start budget");
      continue;
    }
    require(session.status({owner, 1}).result.code == Code::APPLIED, "exact-limit loop admitted");
    for (int block = 0; block < 250; ++block) {
      session.didPerformBlock();
      session.boundary();
    }
    require(host.tags.size() == 100 * 64 + 32 &&
                session.status({owner, 1}).failedDispatchCount == 0,
            "100 wraps dispatch every onset at the declared limit");
    auto changed = score;
    changed.revision = 2;
    changed.expectedAppliedRevision = 1;
    changed.events.push_back(event(100, 19, 20, 19));
    session.publish(changed);
    session.boundary();
    require(session.publish(changed).code == Code::REJECTED,
            "live edit cannot make an applied loop exceed its density budget");
  }
}

void testTempoEditChangingLoopDensity() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 256;
  RuntimeScoreSession session(owner, 1, 8, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  std::vector<RuntimeScoreEvent> notes;
  for (int i = 0; i < 40; ++i) notes.push_back(event(i + 1, 0, 1, 0));
  for (int i = 0; i < 40; ++i) notes.push_back(event(41 + i, 12, 13, 12));
  auto score = revision(1, notes);
  score.endBeat = 20;
  score.loop = RuntimeScoreLoop{true, 0, 20};
  session.publish(score);
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  require(host.tags.size() == 40, "density exactly at eight-frame wrap spacing is eligible");
  auto fast = score;
  fast.revision = 2;
  fast.expectedAppliedRevision = 1;
  fast.tempo[0].bpm = 80;
  require(session.publish(fast).code == Code::ADMITTED, "nine-frame linear spacing passes preparation");
  session.didPerformBlock();
  session.boundary();
  require(session.publish(fast).code == Code::REJECTED &&
              session.status({owner, 1}).positionBeat == 8,
          "six-frame wrap spacing rejects tempo edit and retains the original clock");
}

void testWrapOrdering() {
  FakeHost host;
  auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  session.publish(revision(1, {event(1, 0, 4, 10), event(2, 0.875, 4, 20)}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0, 1});
  session.control({owner, 2, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  for (int block = 0; block < 4; ++block) {
    session.didPerformBlock();
    session.boundary();
  }
  require(host.actions == std::vector<int64_t>{1, 2, -1, -2, 3},
          "wrap dispatches outgoing final onset, releases both outgoing voices and starts incoming onset");
}

void testForcedLoopWrap() {
  constexpr double rate = 48000;
  for (bool publish : {false, true}) {
    for (uint32_t capacity : {2u, 3u}) {
      FakeHost host;
      auto api = host.api();
      api.info.maxRecords = capacity;
      RuntimeScoreSession session(owner, rate, 64, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
      auto score = revision(1, {event(1, 0, 1, 0), event(2, 80 / rate, 1, 80)});
      score.loop = RuntimeScoreLoop{true, 0, 256 / rate};
      session.publish(score);
      session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
      for (int i = 0; i < 2; ++i) {
        session.boundary();
        session.didPerformBlock();
      }
      score.revision = 2;
      score.expectedAppliedRevision = 1;
      score.loop->endBeat = 112 / rate;
      const RuntimeScoreControl setLoop{owner, 2, 1, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0,
                                        112 / rate};
      require((publish ? session.publish(score) : session.control(setLoop)).code == Code::ADMITTED,
              "stage forced wrap at frame 128");
      session.boundary();
      const auto status = session.status({owner, publish ? 1u : 2u});
      require(status.frame == 128 && status.failedDispatchCount == 0, "no partial dispatch at wrap");
      if (capacity == 2) {
        const auto outcome = publish ? session.publish(score) : session.control(setLoop);
        require(publish ? (outcome.code == Code::REJECTED &&
                           outcome.rejection.kind == RuntimeScoreRejectionKind::VOICE_RECORDS)
                        : outcome.code == Code::CAPACITY, "retain the forced-wrap capacity result");
        require(status.appliedRevision == 1 && status.pass == 0 && status.positionBeat == 128 / rate &&
                    host.actions == std::vector<int64_t>{1, 2},
                "one free record preserves the old range, outgoing voices and due onset");
      } else {
        require(status.appliedRevision == (publish ? 2u : 1u) && status.pass == 1 &&
                    status.result.code == Code::APPLIED && host.tags == std::vector<double>{0, 80, 0} &&
                    host.actions == std::vector<int64_t>{1, 2, -1, -2, 3},
                "stage frame 80, release both outgoing notes, then start the next pass");
      }
    }
  }

  // Doubling the elapsed project frames at adoption would cross this 64-frame
  // range more than once. Preserve the audible clock and dispatch its due note.
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, rate, 64, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  auto original = revision(1, {event(1, 0, 1, 0), event(2, 80 / rate, 1, 80)});
  original.loop = RuntimeScoreLoop{true, 0, 256 / rate};
  session.publish(original);
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  for (int i = 0; i < 2; ++i) {
    session.boundary();
    session.didPerformBlock();
  }
  auto slower = revision(2, original.events, 30);
  slower.loop = RuntimeScoreLoop{true, 32 / rate, 64 / rate};
  require(session.publish(slower).code == Code::ADMITTED, "stage longer elapsed project window");
  session.boundary();
  const auto rejected = session.publish(slower);
  require(rejected.code == Code::REJECTED &&
              rejected.rejection.kind == RuntimeScoreRejectionKind::INVALID_TRANSPORT &&
              session.status({owner, 0}).appliedRevision == 1 && host.actions == std::vector<int64_t>{1, 2},
          "reject a second forced wrap before changing the audible revision or its voices");
}

void testLoopEditAfterCrossing() {
  constexpr double rate = 48000;
  for (const bool extend : {true, false}) {
    FakeHost host;
    const auto api = host.api();
    RuntimeScoreSession session(owner, rate, 64, reinterpret_cast<csound::CSOUND *>(&host),
                                api, {}, {});
    auto score = revision(1, {event(1, 0, 1, 0), event(2, 80 / rate, 1, 80),
                              event(3, 96 / rate, 1, 96)});
    score.loop = RuntimeScoreLoop{true, 0, 96 / rate};
    require(session.publish(score).code == Code::ADMITTED, "stage 96-frame loop");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    session.boundary();
    session.didPerformBlock();
    // Its shortened release and the outgoing frame-80 onset fall in the same
    // block. Keep the head sounding through that onset, then release both.
    score.events[0] = event(1, 0, 90 / rate, 0);
    score.expectedAppliedRevision = 1;
    score.revision = 2;
    require(session.publish(score).code == Code::ADMITTED, "shorten the outgoing note");
    session.boundary();
    session.didPerformBlock();
    if (extend) {
      score.expectedAppliedRevision = 2;
      score.revision = 3;
      score.loop->endBeat = 192 / rate;
      require(session.publish(score).code == Code::ADMITTED, "stage longer loop at frame 128");
    } else {
      require(session.control({owner, 2, 2, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0,
                               96 / rate}).code == Code::ADMITTED, "queue unchanged loop at frame 128");
    }
    session.boundary();
    const auto status = session.status({owner, extend ? 1u : 2u});
    require(status.frame == 128 && status.pass == 1 && status.positionBeat == 32 / rate &&
                status.appliedRevision == (extend ? 3u : 2u) && status.result.code == Code::APPLIED,
            "adopt the loop update at the residual project frame");
    require(host.tags == std::vector<double>{0, 80, 0} &&
                host.actions == std::vector<int64_t>{1, 2, -1, -2, 3},
            "preserve outgoing frame 80, exclude 96, release outgoing voices before incoming zero");
    session.didPerformBlock();
    session.boundary();
    require(host.tags == (extend ? std::vector<double>{0, 80, 0, 80, 96}
                                 : std::vector<double>{0, 80, 0, 80, 0}),
            "subsequent onsets obey the applied loop range");
  }
}

void testLoopEditTransitionCapacity() {
  constexpr double rate = 48000;
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 256;
  RuntimeScoreSession session(owner, rate, 64, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  auto score = revision(1, {event(1, 0, 1, 0), event(2, 80 / rate, 1, 80)});
  score.loop = RuntimeScoreLoop{true, 0, 96 / rate};
  session.publish(score);
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  for (int i = 0; i < 2; ++i) {
    session.boundary();
    session.didPerformBlock();
  }
  score.revision = 2;
  score.expectedAppliedRevision = 1;
  score.loop->endBeat = 192 / rate;
  score.events.clear();
  for (uint64_t i = 0; i < 65; ++i) {
    const auto onset = i < 40 ? 0 : 80 / rate;
    score.events.push_back(event(i + 1, onset, 1, 2));
  }
  require(session.publish(score).code == Code::ADMITTED, "new steady-state loop fits");
  session.boundary();
  const auto outcome = session.publish(score);
  require(outcome.code == Code::REJECTED &&
              outcome.rejection.kind == RuntimeScoreRejectionKind::STARTS_PER_BLOCK &&
              session.status({owner, 0}).appliedRevision == 1 &&
              host.tags == std::vector<double>{0, 80, 0},
          "reserve both transition windows before replacing the audible loop");
}

void testBoundaryResultFrames() {
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  session.publish(revision(1, {}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  auto bad = revision(2, {});
  bad.loop = RuntimeScoreLoop{true, 0, 0.1};
  require(session.publish(bad).code == Code::ADMITTED, "stage a dependency rejected at nonzero frame");
  const RuntimeScoreControl dependent{owner, 2, 2, RuntimeScoreCommandKind::PAUSE};
  const RuntimeScoreControl badLoop{owner, 3, 1, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0, 0.1};
  const RuntimeScoreControl pause{owner, 4, 1, RuntimeScoreCommandKind::PAUSE};
  for (const auto &request : {dependent, badLoop, pause}) {
    require(session.control(request).code == Code::ADMITTED, "stage boundary commands");
  }
  session.boundary();
  for (const auto &request : {dependent, badLoop, pause}) {
    const auto status = session.status({owner, request.commandId});
    const auto replay = session.control(request);
    const auto code = request.commandId == 2 ? Code::DEPENDENCY :
                      request.commandId == 3 ? Code::REJECTED : Code::APPLIED;
    require(status.frame == 2 && status.result.code == code && replay.code == code &&
                status.result.effectiveFrame == (code == Code::APPLIED ? 2u : 0u) &&
                replay.effectiveFrame == status.result.effectiveFrame,
            "result effective frame is only set for applied commands and agrees on replay");
  }
  const auto rejected = session.publish(bad);
  require(rejected.code == Code::REJECTED && rejected.effectiveFrame == 0,
          "boundary-rejected revision replay has no effective frame");
}

void testPassOwnership() {
  FakeHost host;
  auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  session.publish(revision(1, {event(1, 0, 4, 10)}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::SET_LOOP, 0, true, 0, 1});
  session.control({owner, 2, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  require(host.lastDuration == 4, "first loop onset keeps authored duration");
  session.didPerformBlock();
  session.boundary();
  session.didPerformBlock();
  session.publish(revision(2, {event(1, 0, 4, 11)}));
  session.boundary();
  require(host.lastDuration == 3.5 && host.releases == std::vector<uint32_t>{1},
          "edit halfway through first pass replaces its current voice");
  session.didPerformBlock();
  session.boundary();
  session.didPerformBlock();
  session.publish(revision(3, {event(1, 0, 4, 12)}));
  session.boundary();
  require(host.tags == std::vector<double>{10, 11, 12} && host.lastDuration == 4 &&
              host.releases == std::vector<uint32_t>{1, 2},
          "edit at wrap releases outgoing voice and starts incoming fields exactly once");
  host.states[2] = 3;
  session.didPerformBlock();
  session.publish(revision(4, {event(1, 0, 4, 13)}));
  session.boundary();
  require(host.lastDuration == 3.75 && host.states[4] == 1 &&
              host.releases == std::vector<uint32_t>{1, 2, 3} &&
              host.acknowledged == std::vector<uint64_t>{2},
          "second pass replacement uses its own onset and survives late completion");
}

void testAtomicStartRevision() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 2;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  auto original = revision(1, {event(1, 0, 9, 10), event(2, 4, 9, 20)});
  session.publish(original);
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();

  auto edited = revision(2, {event(1, 0, 9, 11), event(2, 4, 9, 21), event(3, 4, 9, 22)});
  edited.reanchorBeat = 4;
  require(session.publish(edited).code == Code::ADMITTED, "stage changed notes and start");
  session.boundary(); // Two starts at beat four cannot fit alongside the audible predecessor.
  auto status = session.status({owner, 0});
  require(status.appliedRevision == 1 && status.positionBeat == 0.25 &&
              host.tags == std::vector<double>{10} && host.releases.empty(),
          "failed reanchor leaks neither revised notes nor a cursor move");

  edited.revision = 3;
  edited.expectedAppliedRevision = 1;
  edited.events.pop_back();
  session.publish(edited);
  session.boundary();
  status = session.status({owner, 0});
  require(status.appliedRevision == 3 && status.positionBeat == 4 &&
              host.tags == std::vector<double>{10, 21} && host.releases == std::vector<uint32_t>{1},
          "covering adoption seeks directly to one revised onset and retires the old pass");
  host.states[1] = 3;
  session.didPerformBlock();
  auto unrelated = edited;
  unrelated.revision = 4;
  unrelated.expectedAppliedRevision = 3;
  unrelated.reanchorBeat.reset();
  session.publish(unrelated);
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 4.25 && host.tags.size() == 2,
          "unchanged start preserves the advancing playhead");

  original.revision = 5;
  original.expectedAppliedRevision = 4;
  original.reanchorBeat = 0;
  session.publish(original);
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 0 && host.tags == std::vector<double>{10, 21, 10},
          "undo returns to the original onset once");
  host.states[2] = 3;
  edited.revision = 6;
  edited.expectedAppliedRevision = 5;
  session.publish(edited);
  session.boundary();
  session.didPerformBlock();
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 4.25 && host.tags == std::vector<double>{10, 21, 10, 21},
          "redo reanchors and plays the edited onset once");
}

void testAtomicLoopRevision() {
  FakeHost host;
  auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  auto score = revision(1, {event(1, 0, 4, 1), event(2, 6, 9, 2)});
  session.publish(score);
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY, 6});
  session.boundary();
  session.didPerformBlock();
  auto edited = score;
  edited.revision = 2;
  edited.expectedAppliedRevision = 1;
  edited.endBeat = 4;
  edited.loop = RuntimeScoreLoop{true, 0, 4};
  session.publish(edited);
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 0 && host.states[1] == 2 &&
              host.tags == std::vector<double>{2, 1}, "range and loop wrap and release at adoption");
  score.revision = 3;
  score.expectedAppliedRevision = 2;
  score.loop = RuntimeScoreLoop{false, 0, 0};
  session.publish(score);
  session.boundary();
  session.control({owner, 2, 3, RuntimeScoreCommandKind::SEEK, 6});
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 6, "undo restores both range and loop");
  edited.revision = 4;
  edited.expectedAppliedRevision = 3;
  session.publish(edited);
  session.boundary();
  require(session.status({owner, 0}).positionBeat == 0 && host.tags.back() == 1,
          "redo restores the range and wraps once more");
}

void testMixedGateScoreAdoption() {
  FakeHost host;
  const auto api = host.api();
  double gate = 1;
  double token = 0;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api,
      [&](const std::string &name) { return name == "bank" ? &gate : &token; }, {});
  session.publish(revision(1, {event(1, 0, 4, 100)}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  auto mixed = revision(2, {event(1, 0, 4, 200)});
  mixed.fixedChannels = {{"bank", 0}, {"commit", 1}};
  mixed.loop = RuntimeScoreLoop{true, 0, 0.01};
  require(session.publish(mixed).code == Code::ADMITTED, "mixed revision admitted for boundary validation");
  session.boundary();
  require(session.status({}).appliedRevision == 1 && gate == 1 && token == 0 &&
          host.releases.empty(), "failed mixed revision retains the previous bank and voice");
  mixed.revision = 3;
  mixed.loop.reset();
  require(session.publish(mixed).code == Code::ADMITTED && gate == 1 && token == 0,
          "admission keeps the audible bank");
  session.boundary();
  require(session.status({}).appliedRevision == 3 && gate == 0 && token == 1 &&
          host.tags == std::vector<double>{100, 200}, "replacement and bank become effective at one boundary");
}

void testCancelledSeekCannotArriveAfterCoveringEdit() {
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
  const auto later = event(1, 4, 5, 104);
  require(session.publish(revision(1, {later})).code == Code::ADMITTED, "stage beat four");
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  const RuntimeScoreControl delayed{owner, 2, 0, RuntimeScoreCommandKind::SEEK, 4};
  const RuntimeScoreStatusQuery cancel{owner, delayed.commandId, 0, true};
  const auto abandoned = session.status(cancel);
  require(abandoned.result.code == Code::NOT_SEEN && abandoned.lastCommandId == 2,
          "cancel unseen seek 2 and confirm its fence");
  require(session.publish(revision(2, {event(2, 1, 2, 101), later})).code == Code::ADMITTED,
          "stage unrelated covering note edit");
  session.boundary();
  session.didPerformBlock();
  require(session.control(delayed).code == Code::REJECTED,
          "delayed delivery cannot enqueue a fenced identity");
  session.boundary();
  require(session.status({}).positionBeat == 0.5 && host.tags.empty(),
          "delayed seek 2 cannot jump to beat four after the cancelled ruler was restored");
  for (int block = 3; block <= 16; ++block) {
    session.didPerformBlock();
    session.boundary();
    if (block < 16) {
      require(host.tags.size() == (block < 4 ? 0u : 1u), "beat four waits for its scheduled time");
    }
  }
  require(host.tags == std::vector<double>{101, 104},
          "normal playback starts each authored note once");
  require(session.status(cancel).result.code == Code::NOT_SEEN,
          "lost cancellation reply is repeatable");

  const RuntimeScoreControl current{owner, 3, 0, RuntimeScoreCommandKind::SEEK, 4};
  const RuntimeScoreOwner foreign{owner.sessionId, owner.generation + 1};
  require(session.status({foreign, current.commandId, 0, true}).result.code == Code::STALE_OWNER,
          "wrong generation cannot abandon a current seek");
  require(session.status({owner, current.commandId}).result.code == Code::NOT_SEEN,
          "observational lookup preserves current seek retry");
  require(session.control(current).code == Code::ADMITTED, "current seek retries under its original ID");
  require(session.status({owner, current.commandId, 0, true}).result.code == Code::ADMITTED,
          "an already admitted seek keeps its own identity and must reach its boundary");
  session.didPerformBlock();
  session.boundary();
  require(session.control(current).code == Code::APPLIED && host.tags.size() == 3,
          "repeated current identity returns its result without retriggering");
}

void testResolveOrAbandonRevision() {
  FakeHost host;
  const auto api = host.api();
  double gate = 1;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api,
      [&](const std::string &name) { return name == "gate" ? &gate : nullptr; }, {});
  auto lookup = [&](uint64_t id) { return session.status({owner, 0, id}).result; };
  auto baseline = revision(1, {event(1, 0, 4, 2)});
  require(session.publish(baseline).code == Code::ADMITTED && lookup(1).code == Code::ADMITTED,
          "resolving a staged revision must preserve admission");
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  session.didPerformBlock();
  for (const RuntimeScoreOwner foreign : {RuntimeScoreOwner{}, RuntimeScoreOwner{17, 12}}) {
    const auto result = session.status({foreign, 0, 10}).result;
    require(result.code == Code::STALE_OWNER && result.identity == 10,
            "unowned or foreign query cannot fence this session");
  }
  auto late = revision(2, {event(1, 0, 4, 3)});
  late.fixedChannels.emplace_back("gate", 0);
  const auto abandoned = lookup(2);
  require(abandoned.code == Code::NOT_SEEN && abandoned.identity == 2 &&
              lookup(2).code == Code::NOT_SEEN, "retry resolves lost abandon reply");
  require(session.publish(late).code == Code::DEPENDENCY && lookup(2).code == Code::NOT_SEEN,
          "late publication cannot undo a confirmed abandonment");
  session.boundary();
  require(session.status({}).appliedRevision == 1 && gate == 1 && host.releases.empty(),
          "late delivery leaves the audible predecessor and gate intact");

  auto bad = late;
  bad.revision = 3;
  bad.loop = RuntimeScoreLoop{true, 0, 0.01};
  require(session.publish(bad).code == Code::ADMITTED && lookup(3).code == Code::ADMITTED,
          "owned revision 3 can still stage after foreign fence attempt");
  session.boundary();
  require(lookup(3).code == Code::REJECTED && lookup(3).effectiveFrame == 0 && gate == 1,
          "boundary rejection has a stable exact outcome");
  auto valid = late;
  valid.revision = 4;
  require(session.publish(valid).code == Code::ADMITTED, "covering revision admitted");
  session.boundary();
  const auto applied = lookup(4);
  require(applied.code == Code::APPLIED && applied.effectiveFrame == 2 && gate == 0,
          "resolve returns the actual revision application frame");
  require(lookup(1).code == Code::EXPIRED && lookup(3).code == Code::REJECTED,
          "superseded result expires and most recent rejection stays observable");

  auto missing = revision(5, {});
  missing.fixedChannels.emplace_back("missing", 1);
  require(session.publish(missing).code == Code::REJECTED && lookup(5).code == Code::REJECTED,
          "preparation rejection is retained for exact recovery");
}

void testAutomationBindingGenerationAtAdoption() {
  FakeHost host;
  const auto api = host.api();
  double gain = 1;
  uint64_t bindingGeneration = 1;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api,
      [&](const std::string &name) { return name == "gain" ? &gain : nullptr; },
      [&] { return bindingGeneration; });
  session.publish(revision(1, {event(1, 0, 4, 1)}));
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
  session.boundary();
  auto incoming = revision(2, {event(1, 0, 4, 2)});
  incoming.automations.push_back({"gain", AutomationCurve::STEP, {{0, 9}, {1, 4}}, true, "0"});
  require(session.publish(incoming).code == Code::ADMITTED, "live envelope binding prepared");
  ++bindingGeneration;
  session.didPerformBlock();
  session.boundary();
  require(session.publish(incoming).code == Code::REJECTED &&
              session.status({}).appliedRevision == 1 && gain == 1 && host.releases.empty() &&
              host.tags == std::vector<double>{1},
          "an envelope bound to an obsolete generation cannot partially adopt");
}

void testFixedChannelAdoption() {
  FakeHost host;
  const auto api = host.api();
  double gain = -1;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api,
                              [&](const std::string &name) { return name == "gain" ? &gain : nullptr; }, {});
  auto envelope = revision(1, {});
  envelope.automations.push_back({"gain", AutomationCurve::LINEAR, {{0, 0}, {1, 10}}, true, "0"});
  session.publish(envelope);
  std::string error;
  require(session.bindInitialChannels(error), "failed to bind the initial automation channel");
  session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY, 0.5});
  session.boundary();
  require(gain == 5, "running envelope supplies five");
  auto fixed = revision(2, {});
  fixed.fixedChannels.emplace_back("gain", 0);
  session.publish(fixed);
  session.boundary();
  require(gain == 0 && !session.isChannelAutomated("gain"), "reduced envelope writes fixed zero");
  envelope.revision = 3;
  envelope.expectedAppliedRevision = 2;
  session.publish(envelope);
  session.boundary();
  require(gain == 5, "undo adopts the live envelope at current beat");
  fixed.revision = 4;
  fixed.expectedAppliedRevision = 3;
  session.publish(fixed);
  session.boundary();
  require(gain == 0, "redo adopts the fixed value");
  gain = 7;
  session.didPerformBlock();
  session.boundary();
  require(gain == 7, "manual writes to a fixed channel survive later blocks");
  fixed.revision = 5;
  fixed.expectedAppliedRevision = 4;
  fixed.fixedChannels.emplace_back("missing", 0);
  require(session.publish(fixed).code == Code::REJECTED && gain == 7,
          "missing fixed binding rejects without partial writes");
}

void testValidationAndControlEdgeCases() {
  // 1. maxRecords guard (0 and > 4096).
  {
    FakeHost host;
    auto api = host.api();
    api.info.maxRecords = 4097;
    RuntimeScoreSession tooLarge(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(!tooLarge.prepareHost() && !host.prepareCalled,
            "prepareHost must reject maxRecords > 4096 without calling host.prepare");

    api.info.maxRecords = 0;
    RuntimeScoreSession zeroCap(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(!zeroCap.prepareHost() && !host.prepareCalled,
            "prepareHost must reject maxRecords == 0 without calling host.prepare");
  }

  // 2. Unknown trigger outcome state triggers tracking fault.
  {
    FakeHost host;
    host.forcedTriggerState = 99;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare host for unknown trigger state");
    require(session.publish(revision(1, {event(1, 0, 4, 100)})).code == Code::ADMITTED,
            "publish note for unknown trigger state");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    require(session.boundary() == RuntimeScoreSession::Boundary::Failed,
            "unknown trigger outcome state must fault session");
    const auto status = session.status({owner, 1});
    require(status.failedDispatchCount == 1 && status.lastFailedTrigger == 1 &&
                status.lastDispatchError == -7,
            "unknown trigger outcome state records tracking fault -7");
  }

  // 3. Authored p2 comparison in sameFields.
  {
    FakeHost host;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare host for p2 comparison");
    require(session.publish(revision(1, {{1, 0, 4, {1, 0, 4, 100}}})).code == Code::ADMITTED,
            "publish initial p2=0");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    session.boundary();
    session.didPerformBlock();
    require(session.publish(revision(2, {{1, 0, 4, {1, 0.25, 4, 100}}})).code == Code::ADMITTED,
            "publish edited authored p2=0.25 with identical startBeat");
    session.boundary();
    require(host.releases == std::vector<uint32_t>{1} && host.lastAuthoredStart == 0.25,
            "authored p2 change must release old activation and dispatch replacement");
  }

  // 4. Boundary-rejected retry preserves REJECTED instead of DEPENDENCY.
  {
    FakeHost host;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {});
    require(session.prepareHost(), "prepare host for boundary-rejected retry");
    require(session.publish(revision(1, {event(1, 0, 4, 100)})).code == Code::ADMITTED,
            "publish rev 1");
    session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY});
    session.boundary();
    session.didPerformBlock();
    session.control({owner, 2, 1, RuntimeScoreCommandKind::STOP});
    session.boundary(); // Now in Draining because host.zeroTailRelease is false
    const auto rejectedCandidate = revision(2, {event(1, 0, 4, 200)});
    require(session.publish(rejectedCandidate).code == Code::ADMITTED,
            "rev 2 admitted before draining rejection");
    session.boundary(); // transport_.adopt fails while Draining -> publication rejects rev 2
    require(session.status({owner, 2}).appliedRevision == 1,
            "boundary rejection preserves rev 1 as applied");
    require(session.publish(rejectedCandidate).code == Code::REJECTED,
            "retrying boundary-rejected revision must preserve Code::REJECTED");
  }

  // 5. Control queue saturation (DEFERRED) and expired lookup (> 32 results).
  {
    FakeHost host;
    const auto api = host.api();
    double automated = 0;
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api,
        [&](const std::string &name) { return name == "auto-on" ? &automated : nullptr; }, {});
    require(session.prepareHost(), "prepare host for control queue saturation and expiry");
    auto rev1 = revision(1, {event(1, 0, 10, 100)});
    rev1.automations.push_back({"auto-on", AutomationCurve::LINEAR, {{0, 0}, {1, 1}}, true, "0.1"});
    rev1.automations.push_back({"auto-off", AutomationCurve::LINEAR, {{0, 0}, {1, 1}}, false, "0.1"});
    require(session.publish(std::move(rev1)).code == Code::ADMITTED, "publish rev 1");
    std::string error;
    require(session.bindInitialChannels(error), "failed to bind the initial automation channel");
    require(session.isChannelAutomated("auto-on") && !session.isChannelAutomated("auto-off"),
            "initial prepared revision exposes enabled automated channels");

    for (uint64_t cmd = 1; cmd <= RUNTIME_SCORE_MAX_PENDING_CONTROLS; ++cmd) {
      const auto kind = cmd == 1 ? RuntimeScoreCommandKind::PLAY : RuntimeScoreCommandKind::SEEK;
      require(session.control({owner, cmd, 1, kind, 0}).code == Code::ADMITTED,
              "pending control up to queue capacity admitted");
    }
    require(session.control({owner, 17, 1, RuntimeScoreCommandKind::SEEK, 0}).code == Code::DEFERRED,
            "17th control while queue is full must return DEFERRED");

    session.boundary();
    require(session.isChannelAutomated("auto-on") && !session.isChannelAutomated("auto-off"),
            "adopted revision exposes enabled automated channels");
    require(session.control({owner, 17, 1, RuntimeScoreCommandKind::SEEK, 0}).code == Code::ADMITTED,
            "deferred commandId remains unconsumed and succeeds after drain");

    for (uint64_t cmd = 18; cmd <= 34; ++cmd) {
      require(session.control({owner, cmd, 1, RuntimeScoreCommandKind::SEEK, 0}).code ==
                  Code::ADMITTED,
              "subsequent controls admitted");
      if (cmd % 8 == 0) {
        session.boundary();
      }
    }
    session.boundary();
    require(session.status({owner, 1}).result.code == Code::EXPIRED,
            "evicted result (>32) must report EXPIRED via status");
    require(session.control({owner, 1, 1, RuntimeScoreCommandKind::PLAY, 0}).code == Code::EXPIRED,
            "evicted result (>32) must report EXPIRED via control retry");
    require(session.status({owner, 34}).result.code == Code::APPLIED,
            "recent command result remains retained");

    session.finish();
    require(!session.isChannelAutomated("auto-on"),
            "closed session reports no automated channels");
  }
}

} // namespace

int main() {
  try {
    testCancelledSeekCannotArriveAfterCoveringEdit();
    testSourceReconciliation();
    testDurationAndUndo();
    testOffGridReleaseDeadlines();
    testZeroTailSynchronousEviction();
    testValidationAndControlEdgeCases();
    testAtomicVoiceReservation();
    testDependentSeekReservation();
    testQueuedResumeReservation();
    testPlayReservation();
    testLoopDensity();
    testPassOwnership();
    testWrapOrdering();
    testForcedLoopWrap();
    testLoopEditAfterCrossing();
    testLoopEditTransitionCapacity();
    testTempoEditChangingLoopDensity();
    testBoundaryResultFrames();
    testAtomicLoopRevision();
    testAtomicStartRevision();
    testFixedChannelAdoption();
    testAutomationBindingGenerationAtAdoption();
    testResolveOrAbandonRevision();
    testMixedGateScoreAdoption();
    return 0;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
