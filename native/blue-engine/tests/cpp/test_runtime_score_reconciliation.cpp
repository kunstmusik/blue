#include "engine/RuntimeScoreSession.h"
#include "engine/SharedPlaybackTransaction.h"
#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"

#include <array>
#include <cmath>
#include <chrono>
#include <thread>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace blue {
struct RuntimeScoreSessionTestAccess {
  static size_t retainedClipCount(const RuntimeScoreSession &session) {
    return session.clipStorage_.size();
  }
};
} // namespace blue

namespace {

using namespace blue;
using Code = RuntimeScoreResultCode;

void require(bool condition, const char *message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

void testRouteManifestRejectsNonFiniteControls() {
  const auto read = [](std::string_view level, std::string_view pan, std::string_view gate,
                        std::string_view sendAmount, std::string_view sendGate) {
    std::string source = ";@blue-live-mixer-v1\n"
                         ";@blue-live-mixer-site\n"
                         ";@blue-live-mixer-site " + std::to_string(MixerSendOffset) + "\n"
                         ";@blue-live-mixer-site\n"
                         ";@blue-live-mixer-site\n"
                         ";@blue-live-mixer-routing-v1 2\n"
                         ";@blue-live-mixer-route-strip 1 2 65535 1 0 0 1\n"
                         ";@blue-live-mixer-route-strip 0 0 1 1 ";
    source.append(level).append(" ").append(pan).append(" ").append(gate).append("\n");
    source += ";@blue-live-mixer-route-send " + std::to_string(MixerSendOffset) + " 1 1 1 ";
    source.append(sendAmount).append(" ").append(sendGate).append("\n");
    MixerStartup startup;
    return readMixerStartup(source, startup);
  };
  require(read("0", "0", "1", "0.5", "1") == MixerStartupResult::Valid,
          "the routing manifest fixture must be valid");
  require(read("-inf", "0", "1", "0.5", "1") == MixerStartupResult::Valid,
          "negative infinity remains the zero-gain fader position");
  for (const auto token : {"inf", "-inf", "nan"}) {
    require(read("0", token, "1", "0.5", "1") == MixerStartupResult::Invalid &&
                read("0", "0", token, "0.5", "1") == MixerStartupResult::Invalid &&
                read("0", "0", "1", token, "1") == MixerStartupResult::Invalid &&
                read("0", "0", "1", "0.5", token) == MixerStartupResult::Invalid,
            "pan, gate and Send controls must reject non-finite manifest values");
  }
  for (const auto token : {"inf", "nan"}) {
    require(read(token, "0", "1", "0.5", "1") == MixerStartupResult::Invalid,
            "fader levels must reject positive infinity and NaN");
  }
}

struct FakeHost {
  std::vector<uint32_t> states{0};
  std::vector<uint32_t> releases;
  std::vector<uint64_t> acknowledged;
  std::vector<uint32_t> activationQueries;
  std::vector<double> tags;
  std::vector<double> instruments;
  std::vector<double> audibleStarts, durations;
  std::vector<int64_t> actions;
  bool suppressNext = false;
  bool zeroTailRelease = false;
  bool prepareCalled = false;
  uint32_t forcedTriggerState = 0;
  double lastAuthoredStart = -1;
  double lastDuration = -1;
  double lastScheduledDuration = -1;
  double lastReaderOffset = -1, lastReaderTableOffset = -1, lastReaderDuration = -1;

  static FakeHost &of(csound::CSOUND *handle) { return *reinterpret_cast<FakeHost *>(handle); }

  csound::ScoreVoiceApi api() {
    csound::ScoreVoiceApi result;
    result.info.maxRecords = 32;
    result.isAutomationTarget = [](csound::CSOUND *, double p1) { return p1 == 35 || p1 == 36; };
    result.prepare = [](csound::CSOUND *handle, uint32_t) {
      of(handle).prepareCalled = true;
      return 0;
    };
    result.dispatch = [](csound::CSOUND *handle, uint64_t id, const double *fields, uint32_t count, double duration) {
      auto &host = of(handle);
      host.tags.push_back(fields[3]);
      host.instruments.push_back(fields[0]);
      host.actions.push_back(static_cast<int64_t>(id));
      host.lastAuthoredStart = fields[1];
      host.lastDuration = duration;
      host.durations.push_back(duration);
      if (count >= 12) {
        host.lastReaderOffset = fields[5];
        host.lastReaderDuration = duration;
      }
      if (count == 14) host.lastReaderTableOffset = fields[13];
      host.states.resize(id + 1);
      host.states[id] = host.suppressNext ? 0u : 1u;
      host.suppressNext = false;
      return 0;
    };
    result.dispatchWithStart = [](csound::CSOUND *handle, uint64_t id, const double *fields,
                                   uint32_t count, double duration, double audibleStart) {
      of(handle).audibleStarts.push_back(audibleStart);
      return of(handle).api().dispatch(handle, id, fields, count, duration);
    };
    result.dispatchWithTiming = [](csound::CSOUND *handle, uint64_t id, const double *fields,
                                    uint32_t count, double duration, double audibleStart, double scheduled) {
      of(handle).lastScheduledDuration = scheduled;
      return of(handle).api().dispatchWithStart(handle, id, fields, count, duration, audibleStart);
    };
    result.trigger = [](csound::CSOUND *handle, uint64_t id, csound::ScoreTriggerResult *out) {
      const auto &host = of(handle);
      const auto state = host.states[id];
      const uint32_t triggerState = host.forcedTriggerState != 0 ? host.forcedTriggerState
                                                                 : (state ? 1u : 3u);
      *out = {{11, id, static_cast<uint32_t>(id), 0}, id, triggerState, 0};
      return 0;
    };
    result.activation = [](csound::CSOUND *handle, const csound::ScoreActivation *voice,
                           uint32_t *state) {
      auto &host = of(handle);
      host.activationQueries.push_back(voice->slot);
      *state = host.states[voice->slot];
      return 0;
    };
    result.release = [](csound::CSOUND *handle, const csound::ScoreActivation *voice,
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

RuntimeScoreCandidate clipsRevision(uint64_t id, std::vector<RuntimeScoreClip> clips) {
  auto candidate = revision(id, {});
  candidate.endBeat = 0;
  candidate.tailSeconds = 0;
  candidate.clips = std::move(clips);
  return candidate;
}

void testClipSceneAdoptionAndScope() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const RuntimeScoreClip loop{5, 1, true, {event(1, 0, 0.375, 50), event(2, 0.5, 0.75, 51)}};
  const RuntimeScoreClip longShot{6, 2, false, {event(1, 0, 2, 60)}};
  const RuntimeScoreClip shortShot{7, 1, false, {event(1, 0.25, 1, 70)}};
  require(session.publish(clipsRevision(1, {longShot, loop})).code == Code::ADMITTED,
          "scene with independent instances and the same event key is eligible");
  require(session.clipsStatus().activeCount == 0 && session.boundary() == RuntimeScoreSession::Boundary::Continue &&
              host.tags == std::vector<double>{50, 60}, "scene starts both notes at adoption with no PLAY");
  auto status = session.clipsStatus();
  require(status.frame == 0 && status.appliedRevision == 1 && status.activeCount == 2 &&
              status.activeInstanceIds[0] == 5 && status.activeInstanceIds[1] == 6,
          "native status reports the actual applied scene frame and instances");

  session.didPerformBlock();
  require(session.publish(clipsRevision(2, {loop, longShot, shortShot})).code == Code::ADMITTED,
          "new instance can be added while two unrelated voices sound");
  session.boundary(); // frame 2, no onset
  require(host.tags == std::vector<double>{50, 60} && host.releases.empty(),
          "unchanged IDs preserve voices and phase");
  session.didPerformBlock();
  session.boundary(); // frame 4, loop midpoint and one-shot offset from frame 2
  require(host.tags == std::vector<double>{50, 60, 51, 70} &&
              host.releases == std::vector<uint32_t>{1},
          "only new instance gets a new origin while a retained instance advances");

  session.didPerformBlock();
  require(session.publish(clipsRevision(3, {loop, shortShot})).code == Code::ADMITTED,
          "scene removes one source");
  session.boundary();
  require(host.states[2] == 3 && host.states[4] == 1 && host.releases == std::vector<uint32_t>{1, 2, 3},
          "removal releases only its own same-target voice plus independently due note endpoints");
  session.didPerformBlock();
  session.boundary();
  require(host.tags.back() == 50, "retained loop restarts on the original frame-8 boundary");
  session.didPerformBlock();
  session.boundary(); // short one-shot finishes at its own frame 10
  require(session.clipsStatus().activeCount == 1 && session.clipsStatus().activeInstanceIds[0] == 5,
          "completed one-shot leaves the native activity set");
  session.didPerformBlock();
  require(session.publish(clipsRevision(4, {loop, shortShot})).code == Code::ADMITTED,
          "a full publication can still contain a completed instance");
  session.boundary();
  require(session.clipsStatus().activeCount == 1 && host.tags.back() == 51,
          "retaining a completed instance does not replay it");
  require(session.control({owner, 1, 4, RuntimeScoreCommandKind::STOP}).code == Code::ADMITTED,
          "global stop is queued");
  require(session.boundary() == RuntimeScoreSession::Boundary::Stopped &&
              session.clipsStatus().activeCount == 0 && host.releases.back() == 6,
          "global stop clears the launcher and releases remaining activations");
}

void testQuantizedClipSwitch() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  RuntimeScoreClip lead{1, 12, true, {event(1, 0, 12, 10)}};
  RuntimeScoreClip skipped{2, 1, true, {event(1, 0, 1, 20)}};
  const RuntimeScoreClip next{3, 1, true, {event(1, 0, 1, 30)}};
  const RuntimeScoreClip neighbor{4, 1, true, {event(1, 0.5, 0.75, 40)}};
  const auto step = [&] { session.boundary(); session.didPerformBlock(); };
  require(session.publish(clipsRevision(1, {lead, neighbor})).code == Code::ADMITTED, "start at frame zero");
  step();
  lead.stopRevision = 2;
  auto switchTo = clipsRevision(2, {lead, skipped, neighbor});
  switchTo.clipLaunchGrid = {{0, 3}, {3, 2.5}};
  require(session.publish(switchTo).code == Code::ADMITTED, "queue to a three-beat bar");
  step(); // frame 2
  auto status = session.clipsStatus();
  require(status.activeCount == 2 && status.queuedCount == 1 && status.queuedInstanceIds[0] == 2 &&
          host.tags == std::vector<double>{10} && host.releases.empty(), "old voice plays while the new clip waits");
  lead.stopRevision = skipped.stopRevision = 3;
  auto replacement = clipsRevision(3, {lead, skipped, next, neighbor});
  replacement.clipLaunchGrid = switchTo.clipLaunchGrid;
  require(session.publish(replacement).code == Code::ADMITTED, "replace the previous queued launch");
  step(); // frame 4
  status = session.clipsStatus();
  require(status.queuedCount == 1 && status.queuedInstanceIds[0] == 3 && status.activeCount == 2,
          "only the last selection waits for the downbeat");
  for (int frame = 6; frame < 24; frame += 2) step();
  require(host.tags == std::vector<double>{10,40,40,40} && host.states[1] == 1,
          "untouched lane retains its phase and the outgoing voice sustains");
  step(); // frame 24 is the next shared downbeat, independent of the 12-beat clip
  status = session.clipsStatus();
  require(status.queuedCount == 0 && status.activeCount == 2 && status.activeInstanceIds[0] == 3 &&
          host.tags.back() == 30 && host.states[1] == 3, "switch and scoped release fall on the same engine block");
  auto stopping = next;
  stopping.stopRevision = 4;
  auto sceneStop = clipsRevision(4, {stopping, neighbor});
  sceneStop.clipLaunchGrid = replacement.clipLaunchGrid;
  require(session.publish(sceneStop).code == Code::ADMITTED, "queue scene Stop using changed meter");
  for (int frame = 26; frame < 44; frame += 2) step();
  require(session.clipsStatus().activeCount == 2, "wait through the 5/8 bar");
  step(); // 3 + 2.5 beats at 8 frames per beat
  require(session.clipsStatus().activeCount == 1 && session.clipsStatus().activeInstanceIds[0] == 4,
          "scene Stop shares the new meter's downbeat");
}

void testLegatoClipAndScenePositions() {
  for (const auto mode : {ClipLaunchMode::FromStart, ClipLaunchMode::FromClip, ClipLaunchMode::FromProject}) {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    require(session.publish(clipsRevision(1, {})).code == Code::ADMITTED, "start an empty Clips clock");
    for (int frame = 0; frame < 16; frame += 2) step();
    RuntimeScoreClip source{1, 4, true, {event(1, 0, 1, 10)}, 0, 11};
    require(session.publish(clipsRevision(2, {source})).code == Code::ADMITTED, "outgoing loop starts at project beat two");
    for (int frame = 16; frame <= 40; frame += 2) step();
    source.stopRevision = 3;
    RuntimeScoreClip phrase{2, 16, true, {}, 0, 11}, silentTrack{3, 3, false, {}, 0, 22};
    for (int beat = 0; beat < 16; ++beat) phrase.events.push_back(event(beat + 1, beat, beat + 0.25, 100 + beat));
    for (int beat = 0; beat < 3; ++beat) silentTrack.events.push_back(event(beat + 1, beat, beat + 0.25, 200 + beat));
    auto queued = clipsRevision(3, {source, phrase, silentTrack});
    queued.clipLaunchGrid = {{0, 4}};
    queued.clipLaunchMode = mode;
    require(session.publish(queued).code == Code::ADMITTED, "queue the full scene");
    step(); // frame 42
    require(session.clipsStatus().queuedCount == 2, "both tracks wait for project bar three");
    // A later publication while they wait must preserve both entry references.
    queued.revision = 4;
    queued.expectedAppliedRevision = 3;
    queued.clipLaunchMode = ClipLaunchMode::FromStart;
    queued.clipLaunchGrid.clear();
    require(session.publish(queued).code == Code::ADMITTED, "carry pending scene after mode change");
    for (int frame = 44; frame < 64; frame += 2) step();
    host.tags.clear();
    step();
    const int phraseBeat = mode == ClipLaunchMode::FromProject ? 8 : mode == ClipLaunchMode::FromClip ? 2 : 0;
    const int shotBeat = mode == ClipLaunchMode::FromProject ? 2 : 0;
    require(host.tags == std::vector<double>{100.0 + phraseBeat, 200.0 + shotBeat} &&
                session.clipsStatus().queuedCount == 0, "launch notes once at their Track-specific entry beats");
    const auto wrap = 64 + (16 - phraseBeat) * 8;
    for (int frame = 66; frame <= wrap; frame += 2) step();
    require(host.tags.back() == 100 && session.clipsStatus().activeCount == 1,
            "a partial loop wraps to zero and the one-shot ends after its remaining pass");
    require(std::count(host.tags.begin(), host.tags.end(), 200.0) == (shotBeat == 0 ? 1 : 0),
            "the one-shot never wraps or replays an earlier onset");
  }
}

void testLegatoImmediateAndLostSources() {
  for (bool sourceEnds : {false, true}) {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    RuntimeScoreClip source{1, 1, !sourceEnds, {event(1, 0, 1, 10)}, 0, 5};
    RuntimeScoreClip next{2, 3, true, {event(1, 0, 0.5, 20), event(2, 0.5, 2, 21)}, 0, 5};
    require(session.publish(clipsRevision(1, {source})).code == Code::ADMITTED, "start short source");
    step(); step(); // next block is project beat 0.5
    auto handoff = clipsRevision(2, {next});
    handoff.clipLaunchMode = ClipLaunchMode::FromClip;
    if (sourceEnds) {
      source.stopRevision = 2;
      handoff.clips->push_back(source);
      handoff.clipLaunchGrid = {{0, 2}};
    }
    require(session.publish(handoff).code == Code::ADMITTED, "accept immediate or scheduled handoff");
    for (int frame = 4; frame <= (sourceEnds ? 16 : 4); frame += 2) step();
    require(host.tags == std::vector<double>{10, sourceEnds ? 20.0 : 21.0},
            "immediate handoff inherits the removed source; an ended one-shot falls back to zero");
  }
}

void testLegatoAudioAndNoteEntry() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const auto step = [&] { session.boundary(); session.didPerformBlock(); };
  require(session.publish(clipsRevision(1, {})).code == Code::ADMITTED, "start transport");
  for (int frame = 0; frame < 14; frame += 2) step();
  RuntimeScoreClip notes{1, 2, false, {event(1, 0, 2, 10), event(2, 1.75, 2, 11)}, 0, 10};
  RuntimeScoreClip audio{2, 2, false, {event(1, 0, 2, 20)}, 0, 20, true};
  auto now = clipsRevision(2, {notes, audio});
  now.clipLaunchMode = ClipLaunchMode::FromProject;
  require(session.publish(now).code == Code::ADMITTED, "enter a one-shot near its end");
  step();
  require(host.tags == std::vector<double>{11, 20} && host.lastDuration == 0.25,
          "skip earlier note attacks and dispatch a file reader with exactly its remaining seconds");
  step();
  require(session.clipsStatus().activeCount == 0, "partial one-shots finish at the original endpoint");
  now.revision = 3;
  now.expectedAppliedRevision = 2;
  now.clipLaunchGrid = {{0, 2}};
  now.clips->at(0).instanceId = 3;
  now.clips->at(1).instanceId = 4;
  require(session.publish(now).code == Code::ADMITTED, "queue at exact multiple of the cycle");
  for (int frame = 18; frame <= 32; frame += 2) step();
  require(host.tags == std::vector<double>{11, 20, 10, 20} && host.lastDuration == 2,
          "an exact phase wrap starts at zero with the full reader duration");
}

void testLegatoFilePassEndsBetweenBlocks() {
  FakeHost host;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  require(session.publish(clipsRevision(1, {})).code == Code::ADMITTED, "start transport");
  session.boundary();
  session.didPerformBlock();
  RuntimeScoreClip loop{1, 0.5, true, {event(1, 0, 0.5, 10)}, 0, 1, true};
  RuntimeScoreClip shot{2, 0.5, false, {event(1, 0, 0.5, 20)}, 0, 2, true};
  auto next = clipsRevision(2, {loop, shot});
  next.clipLaunchMode = ClipLaunchMode::FromProject;
  next.clipLaunchGrid = {{0, 0.4375}}; // Grid at frame 3.5, clip end at frame 4.
  require(session.publish(next).code == Code::ADMITTED, "admit the two file readers");
  session.boundary();
  session.didPerformBlock();
  session.boundary();
  require(host.tags == std::vector<double>{10} && host.lastDuration == 0.5 &&
              session.clipsStatus().activeCount == 1,
          "only the loop's full second pass can sound on the first available block");
}

void testLegatoReadsTheSoundingCycleAtTheSwitch() {
  for (const bool removeSource : {false, true}) {
    FakeHost host;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    require(session.publish(clipsRevision(1, {})).code == Code::ADMITTED, "start transport");
    step(); step();
    RuntimeScoreClip source{1, 2, true, {}, 0, 1};
    require(session.publish(clipsRevision(2, {source})).code == Code::ADMITTED, "start source at beat 0.5");
    step(); step();
    source.stopRevision = 3;
    RuntimeScoreClip incoming{2, 4, true, {event(1, 0, 0.25, 10), event(2, 0.25, 0.5, 20)}, 0, 1};
    auto queued = clipsRevision(3, {source, incoming});
    queued.clipLaunchGrid = {{0, 4}};
    queued.clipLaunchMode = ClipLaunchMode::FromClip;
    require(session.publish(queued).code == Code::ADMITTED, "queue switch at beat four");
    step();
    source.durationBeats = 1.25;
    auto edit = clipsRevision(4, {incoming});
    if (!removeSource) edit.clips->push_back(source);
    require(session.publish(edit).code == Code::ADMITTED, "remove or shorten the outgoing loop before handoff");
    for (int frame = 10; frame <= 32; frame += 2) step();
    require(host.tags == std::vector<double>{removeSource ? 10.0 : 20.0},
            "a removed source falls back to zero; a sounding source contributes its edited cycle phase");
  }
}

void testQuantizedChordsHaveSeparateStartBudgets() {
  FakeHost host;
  host.zeroTailRelease = true;
  auto api = host.api();
  api.info.maxRecords = 256;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  RuntimeScoreClip first{1, 8, false, {}}, second{2, 8, false, {}};
  for (uint32_t i = 1; i <= RUNTIME_SCORE_MAX_DUE_EVENTS; ++i) {
    first.events.push_back(event(i, 0, 8, 10));
    second.events.push_back(event(i, 0, 8, 20));
  }
  require(session.prepareHost() && session.publish(clipsRevision(1, {first})).code == Code::ADMITTED,
          "start a chord at the per-block limit");
  session.boundary();
  session.didPerformBlock();
  first.stopRevision = 2;
  auto next = clipsRevision(2, {first, second});
  next.clipLaunchGrid = {{0, 1}};
  require(session.publish(next).code == Code::ADMITTED, "queue another full chord for a later block");
  for (int frame = 2; frame <= 8; frame += 2) {
    session.boundary();
    session.didPerformBlock();
    const auto expected = frame < 8 ? RUNTIME_SCORE_MAX_DUE_EVENTS : 2 * RUNTIME_SCORE_MAX_DUE_EVENTS;
    require(host.tags.size() == expected, "each chord sounds once on its own boundary");
  }
}

void testCancelClipAtDownbeat() {
  for (bool afterDownbeat : {false, true}) {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    RuntimeScoreClip outgoing{1, 8, true, {event(1, 0, 8, 10)}};
    RuntimeScoreClip incoming{2, 8, true, {event(1, 0, 8, 20)}};
    require(session.prepareHost(), "prepare the pending launch");
    require(session.publish(clipsRevision(1, {outgoing})).code == Code::ADMITTED, "start first clip");
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    step();
    outgoing.stopRevision = 2;
    auto next = clipsRevision(2, {outgoing, incoming});
    next.clipLaunchGrid = {{0, 1}};
    require(session.publish(next).code == Code::ADMITTED, "queue the second clip");
    step();
    if (afterDownbeat) { step(); step(); step(); } // through frame 8
    outgoing.stopRevision = 0;
    incoming.stopRevision = 3;
    require(session.publish(clipsRevision(3, {outgoing, incoming})).code == Code::ADMITTED,
            "submit cancellation using the last displayed queue");
    for (int block = 0; block < 6; ++block) step();
    const auto status = session.clipsStatus();
    require(status.queuedCount == 0 && status.activeCount == 1 &&
                status.activeInstanceIds[0] == (afterDownbeat ? incoming.instanceId : outgoing.instanceId),
            "a clock click leaves whichever clip has sounded playing");
    require(host.tags == (afterDownbeat ? std::vector<double>{10, 20} : std::vector<double>{10}),
            "cancellation never retriggers an already sounding note");
  }
}

void testEditedLoopChangesOnlyAtItsWrap() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const RuntimeScoreClip neighbor{2, 0.75, true, {event(1, 0, 0.25, 90)}};
  RuntimeScoreClip loop{1, 1, true, {event(1, 0, 0.25, 10), event(2, 0.75, 1, 11)}};
  uint64_t revisionId = 0;
  auto publish = [&](bool includeLoop = true) {
    std::vector<RuntimeScoreClip> clips{neighbor};
    if (includeLoop) clips.push_back(loop);
    require(session.publish(clipsRevision(++revisionId, std::move(clips))).code == Code::ADMITTED,
            "edit admitted for a retained looping instance");
  };
  auto block = [&] { session.boundary(); session.didPerformBlock(); };
  publish();
  block(); // frame 0
  loop.events = {event(1, 0, 0.25, 20)};
  publish();
  block(); // frame 2
  loop.durationBeats = 0.5;
  loop.events = {event(1, 0, 0.25, 30)};
  publish();
  block(); // frame 4
  block(); // frame 6, last old note and neighbor's own wrap
  require(host.tags == std::vector<double>{10, 90, 11, 90}, "edits preserve the remainder of the original cycle");
  block(); // frame 8, new shorter cycle
  block();
  block(); // frame 12, both wrap
  require(host.tags == std::vector<double>{10, 90, 11, 90, 30, 30, 90},
          "only the latest edit plays at the old wrap, then at its new duration; neighbor keeps phase");

  loop.events.clear();
  publish();
  block();
  block(); // frame 16, silent wrap
  block(); // frame 18, neighbor
  require(session.clipsStatus().activeCount == 2 && host.tags.back() == 90 && host.tags.size() == 8,
          "deleting the last note leaves the loop active and silent");
  loop.durationBeats = 1;
  loop.events = {event(1, 0, 0.25, 40)};
  publish();
  block(); // frame 20, old silent loop wraps
  require(host.tags.back() == 40 && host.tags.size() == 9, "refilled loop resumes at the silent loop's wrap");
  loop.events = {event(1, 0, 0.25, 50)};
  publish();
  block();
  publish(false);
  for (int i = 0; i < 5; ++i) block();
  require(session.clipsStatus().activeCount == 1 && host.tags == std::vector<double>{10, 90, 11, 90, 30, 30, 90, 90, 40, 90, 90},
          "stopping before a wrap cancels its queued edit and leaves the neighbor running");
}

void testEditedLoopReusesVoiceCapacityAcrossPasses() {
  FakeHost host;
  host.zeroTailRelease = true;
  auto api = host.api();
  api.info.maxRecords = 2;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  RuntimeScoreClip clip{1, 2, true, {event(1, 0, 0.25, 10), event(2, 0, 0.25, 11)}};
  require(session.publish(clipsRevision(1, {clip})).code == Code::ADMITTED, "initial chord fits its two voice records");
  session.boundary();
  session.didPerformBlock();
  clip.events.front() = event(1, 0, 0.25, 20);
  require(session.publish(clipsRevision(2, {clip})).code == Code::ADMITTED, "edit fits within the same capacity");
  for (int i = 0; i < 8; ++i) {
    session.boundary();
    session.didPerformBlock();
  }
  require(session.clipsStatus().appliedRevision == 2 && host.tags == std::vector<double>{10, 11, 20, 11},
          "a chord released before the wrap does not reserve two sets of voices");
}

void testClipSceneRejectionIsAtomic() {
  FakeHost host;
  auto api = host.api();
  api.info.maxRecords = 2;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const RuntimeScoreClip before{1, 2, false, {event(1, 0, 2, 1)}};
  require(session.publish(clipsRevision(1, {before})).code == Code::ADMITTED, "first clip admitted");
  session.boundary();
  session.didPerformBlock();
  const RuntimeScoreClip left{2, 2, false, {event(1, 0, 2, 2)}};
  const RuntimeScoreClip right{3, 2, false, {event(1, 0, 2, 3)}};
  const auto overloaded = clipsRevision(2, {left, right});
  require(session.publish(overloaded).code == Code::ADMITTED, "stage scene for boundary capacity check");
  session.boundary();
  const auto rejected = session.publish(overloaded);
  require(rejected.code == Code::REJECTED && rejected.rejection.kind == RuntimeScoreRejectionKind::VOICE_RECORDS &&
              rejected.rejection.limit == 2 && host.actions == std::vector<int64_t>{1} &&
              session.clipsStatus().appliedRevision == 1 && session.clipsStatus().activeInstanceIds[0] == 1,
          "full scene rejects without releasing the old source or launching either new one");

  auto changed = before;
  changed.events[0] = event(1, 0, 2, 2);
  auto invalid = clipsRevision(3, {changed});
  invalid.expectedAppliedRevision = 1;
  require(session.publish(invalid).rejection.kind == RuntimeScoreRejectionKind::INVALID_SCORE,
          "an unchanged identity cannot replace playback content");
  auto dense = clipsRevision(4, {{4, 3, false, {}}, {5, 3, false, {}}});
  dense.expectedAppliedRevision = 1;
  for (uint64_t key = 1; key <= 33; ++key) {
    dense.clips->front().events.push_back(event(key, 0, 1, 3));
    dense.clips->back().events.push_back(event(key, 0, 1, 4));
  }
  require(session.publish(dense).rejection.kind == RuntimeScoreRejectionKind::STARTS_PER_BLOCK,
          "aggregate scene density is validated before adoption");
  auto ordinary = revision(5, {event(1, 0, 1, 99)});
  ordinary.expectedAppliedRevision = 1;
  require(session.publish(ordinary).rejection.kind == RuntimeScoreRejectionKind::INVALID_SCORE,
          "a launcher owner cannot admit ordinary Score events");
}

void testClipDispatchFailureClosesActivity() {
  FakeHost host;
  host.forcedTriggerState = 2;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  require(session.publish(clipsRevision(1, {{1, 2, false, {event(1, 0, 2, 1)}}})).code == Code::ADMITTED,
          "valid clip can stage before Csound initializes its voice");
  require(session.boundary() == RuntimeScoreSession::Boundary::Failed,
          "a host initialization error terminates the launcher");
  session.finish();
  require(session.status({owner, 0}).failedDispatchCount == 1 && session.clipsStatus().activeCount == 0,
          "terminal failure keeps the dispatch diagnosis and clears launcher activity");
}

void testScopedAndGroupedStops() {
  // 1. Individual Track Stop, grouped multi-Track Stop, and repeated Stop preserving boundary.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    RuntimeScoreClip t1{1, 4, true, {event(1, 0, 4, 10)}, 0, 1};
    RuntimeScoreClip t2{2, 16, true, {event(1, 0, 16, 20)}, 0, 2};
    RuntimeScoreClip t3{3, 8, true, {event(1, 0, 8, 30)}, 0, 3};
    RuntimeScoreClip t4{4, 8, true, {event(1, 0, 8, 40)}, 0, 4};
    require(session.publish(clipsRevision(1, {t1, t2, t3, t4})).code == Code::ADMITTED, "start four tracks");
    step(); // frame 0 -> 2
    step(); // frame 2 -> 4

    t1.stopRevision = 2;
    auto rev2 = clipsRevision(2, {t1, t2, t3, t4});
    rev2.clipLaunchGrid = {{0, 4}}; // Bar boundary at frame 32
    require(session.publish(rev2).code == Code::ADMITTED, "schedule individual stop for t1 at frame 32");
    step(); // frame 4 -> 6

    // Repeated stop keeps t1.stopRevision == 2 even if the launch grid changes to 8 beats (frame 64).
    auto rev3 = clipsRevision(3, {t1, t2, t3, t4});
    rev3.clipLaunchGrid = {{0, 8}};
    require(session.publish(rev3).code == Code::ADMITTED, "repeated stop preserves original boundary");
    for (int frame = 6; frame < 32; frame += 2) step();
    require(session.clipsStatus().activeCount == 4, "all four tracks sound before frame 32");
    step(); // frame 32 -> 34
    auto status = session.clipsStatus();
    require(status.activeCount == 3 &&
                status.activeInstanceIds[0] == 2 &&
                status.activeInstanceIds[1] == 3 &&
                status.activeInstanceIds[2] == 4,
            "t1 stops at its preserved frame 32 boundary while t2/t3/t4 continue");

    // Grouped stop for t2 and t3 together while t4 remains unstopped.
    t2.stopRevision = 4;
    t3.stopRevision = 4;
    auto rev4 = clipsRevision(4, {t2, t3, t4});
    rev4.clipLaunchGrid = {{0, 4}}; // Next 4-beat boundary at frame 64
    require(session.publish(rev4).code == Code::ADMITTED, "schedule grouped stop for t2 and t3");
    for (int frame = 34; frame < 64; frame += 2) step();
    require(session.clipsStatus().activeCount == 3, "grouped targets keep sounding until frame 64");
    step(); // frame 64 -> 66
    status = session.clipsStatus();
    require(status.activeCount == 1 && status.activeInstanceIds[0] == 4,
            "grouped stop releases both targets at frame 64 and leaves t4 running");
  }

  // 2. Changed grid before Stop All supersedes an individual stop boundary (both earlier and later).
  for (const bool moveEarlier : {true, false}) {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    RuntimeScoreClip t1{1, 16, true, {event(1, 0, 16, 10)}, 0, 1};
    RuntimeScoreClip t2{2, 16, true, {event(1, 0, 16, 20)}, 0, 2};
    require(session.publish(clipsRevision(1, {t1, t2})).code == Code::ADMITTED, "start two tracks");
    step(); // frame 0 -> 2

    t1.stopRevision = 2;
    auto rev2 = clipsRevision(2, {t1, t2});
    rev2.clipLaunchGrid = {{0, moveEarlier ? 8.0 : 4.0}}; // frame 64 or 32
    require(session.publish(rev2).code == Code::ADMITTED, "schedule individual stop");
    step(); // frame 2 -> 4

    t1.stopRevision = 3;
    t2.stopRevision = 3;
    auto stopAll = clipsRevision(3, {t1, t2});
    const double newInterval = moveEarlier ? 2.0 : 8.0; // frame 16 or 64
    const int expectedStopFrame = moveEarlier ? 16 : 64;
    stopAll.clipLaunchGrid = {{0, newInterval}};
    require(session.publish(stopAll).code == Code::ADMITTED, "Stop All with changed grid");
    for (int frame = 4; frame < expectedStopFrame; frame += 2) {
      step();
      require(session.clipsStatus().activeCount == 2,
              "Stop All supersedes individual boundary so neither stops prematurely");
    }
    step(); // at expectedStopFrame
    require(session.clipsStatus().activeCount == 0 && host.states[1] == 3 && host.states[2] == 3,
            "Stop All stops both tracks together at the superseded boundary");
  }
}

void testStopCancelBeforeAndAfterBoundary() {
  // 1. Cancel pending stop before vs after boundary (after boundary stays stopped, never revives).
  for (const bool cancelAfterBoundary : {false, true}) {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    RuntimeScoreClip t1{1, 4, true, {event(1, 0, 4, 10)}, 0, 1};
    RuntimeScoreClip t2{2, 16, true, {event(1, 0, 16, 20)}, 0, 2};
    require(session.publish(clipsRevision(1, {t1, t2})).code == Code::ADMITTED, "start two tracks");
    step(); // frame 0 -> 2

    t1.stopRevision = 2;
    auto rev2 = clipsRevision(2, {t1, t2});
    rev2.clipLaunchGrid = {{0, 4}}; // stop boundary at frame 32
    require(session.publish(rev2).code == Code::ADMITTED, "schedule stop for t1");
    for (int frame = 2; frame < (cancelAfterBoundary ? 34 : 16); frame += 2) step();

    t1.stopRevision = 0;
    require(session.publish(clipsRevision(3, {t1, t2})).code == Code::ADMITTED, "cancel stop");
    for (int block = 0; block < 20; ++block) step();
    const auto status = session.clipsStatus();
    if (cancelAfterBoundary) {
      require(status.activeCount == 1 && status.activeInstanceIds[0] == 2 &&
                  host.tags == std::vector<double>{10, 20},
              "late cancel after stop boundary keeps t1 stopped and never revives it");
    } else {
      require(status.activeCount == 2 && host.tags == std::vector<double>{10, 20, 10},
              "pre-boundary cancel keeps t1 active and wrapping normally");
    }
  }

  // 2. Conditional queue cancellation (gridless and with-grid) and already-completed one-shot + Stop All.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };
    RuntimeScoreClip outgoing{1, 16, true, {event(1, 0, 16, 10)}, 0, 1};
    RuntimeScoreClip queuedGridless{2, 4, true, {event(1, 0, 4, 20)}, 0, 1};
    RuntimeScoreClip queuedWithGrid{3, 4, true, {event(1, 0, 4, 30)}, 0, 2};
    RuntimeScoreClip completedShot{4, 1, false, {event(1, 0, 1, 40)}, 0, 3};
    require(session.publish(clipsRevision(1, {outgoing, completedShot})).code == Code::ADMITTED,
            "start outgoing loop and short one-shot");
    for (int frame = 0; frame < 12; frame += 2) step(); // completedShot finished at frame 8
    require(session.clipsStatus().activeCount == 1 && session.clipsStatus().activeInstanceIds[0] == 1,
            "one-shot has already completed");

    outgoing.stopRevision = 2;
    auto queueRev = clipsRevision(2, {outgoing, queuedGridless, queuedWithGrid, completedShot});
    queueRev.clipLaunchGrid = {{0, 4}}; // launch boundary at frame 32
    require(session.publish(queueRev).code == Code::ADMITTED, "queue replacements");
    step(); // frame 12 -> 14
    require(session.clipsStatus().queuedCount == 2, "both replacements queued");

    // Conditional gridless queue cancellation for queuedGridless + Stop All on completedShot.
    outgoing.stopRevision = 0;
    queuedGridless.stopRevision = 3;
    completedShot.stopRevision = 3;
    auto cancelGridless = clipsRevision(3, {outgoing, queuedGridless, queuedWithGrid, completedShot});
    require(session.publish(cancelGridless).code == Code::ADMITTED,
            "gridless conditional cancellation targets queuedGridless");
    step(); // frame 14 -> 16
    require(session.clipsStatus().queuedCount == 1 && session.clipsStatus().queuedInstanceIds[0] == 3,
            "gridless cancel drops queuedGridless without affecting queuedWithGrid or outgoing");

    // Cancel queuedWithGrid while still queued using a grid, plus late clear of stopRevision.
    queuedWithGrid.stopRevision = 4;
    auto cancelWithGrid = clipsRevision(4, {outgoing, queuedGridless, queuedWithGrid, completedShot});
    cancelWithGrid.clipLaunchGrid = {{0, 4}};
    require(session.publish(cancelWithGrid).code == Code::ADMITTED, "cancel queuedWithGrid with grid");
    step(); // frame 16 -> 18
    require(session.clipsStatus().queuedCount == 0 && session.clipsStatus().activeCount == 1,
            "cancelled queued clip clears queuedCount immediately");

    // Omit queuedGridless (whose trackKey=1 is held by outgoing) and clear stopRevision on track 2/3.
    queuedWithGrid.stopRevision = 0;
    completedShot.stopRevision = 0;
    require(session.publish(clipsRevision(5, {outgoing, queuedWithGrid, completedShot})).code ==
                Code::ADMITTED,
            "clearing stopRevision later never revives cancelled-while-queued or completed clips");
    for (int frame = 18; frame <= 40; frame += 2) step();
    require(session.clipsStatus().activeCount == 1 && session.clipsStatus().activeInstanceIds[0] == 1 &&
                host.tags == std::vector<double>{10, 40},
            "cancelled queued clips and completed one-shot never play past the downbeat");
  }
}

void testCommonInstrumentScopedRelease() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const auto step = [&] { session.boundary(); session.didPerformBlock(); };
  // Both clips target instrument 1 (pfields[0] == 1) with multi-voice chords.
  RuntimeScoreClip clip1{1, 8, true, {event(1, 0, 8, 10), event(2, 0, 8, 11)}, 0, 1};
  RuntimeScoreClip clip2{2, 8, true, {event(1, 0, 8, 20), event(2, 0, 8, 21)}, 0, 2};
  require(session.publish(clipsRevision(1, {clip1, clip2})).code == Code::ADMITTED, "start common-instrument clips");
  step(); // frame 0 -> 2: voices 1,2 = clip1; voices 3,4 = clip2
  require(host.states[1] == 1 && host.states[2] == 1 && host.states[3] == 1 && host.states[4] == 1,
          "all four voices on shared instrument 1 are active");

  clip1.stopRevision = 2;
  auto stopClip1 = clipsRevision(2, {clip1, clip2});
  stopClip1.clipLaunchGrid = {{0, 4}}; // frame 32
  require(session.publish(stopClip1).code == Code::ADMITTED, "schedule stop of clip1 only");
  for (int frame = 2; frame < 32; frame += 2) step();
  require(host.releases.empty(), "no release before frame 32");
  step(); // frame 32 -> 34
  require(host.releases == std::vector<uint32_t>{1, 2} &&
              host.states[1] == 3 && host.states[2] == 3 &&
              host.states[3] == 1 && host.states[4] == 1,
          "only clip1's voices release on the shared instrument; clip2 voices keep sounding");
  for (int frame = 34; frame <= 64; frame += 2) step();
  require(session.clipsStatus().activeCount == 1 && session.clipsStatus().activeInstanceIds[0] == 2 &&
              host.tags == std::vector<double>{10, 11, 20, 21, 20, 21},
          "clip2 wraps and restarts on its own cycle without interruption");
}

void testSilentClockRelaunchAfterEmptySet() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const auto step = [&] {
    const auto b = session.boundary();
    require(b == RuntimeScoreSession::Boundary::Continue, "silent clock keeps running");
    require(session.mixerAutomationBeat() == session.clipsStatus().frame / 8.0,
            "Mixer automation follows the exact standalone launch grid at every boundary");
    session.didPerformBlock();
  };
  const RuntimeScoreClip first{1, 4, true, {event(1, 0, 4, 10)}, 0, 1};
  require(session.publish(clipsRevision(1, {first})).code == Code::ADMITTED, "start initial clip");
  step(); // frame 0 -> 2
  step(); // frame 2 -> 4
  require(RuntimeScoreSessionTestAccess::retainedClipCount(session) == 1,
          "the control thread retains the active clip cycle");

  require(session.publish(clipsRevision(2, {})).code == Code::ADMITTED, "publish empty desired set");
  step(); // frame 4 -> 6
  require(session.clipsStatus().activeCount == 0 && host.releases == std::vector<uint32_t>{1},
          "empty desired set releases first clip");
  require(RuntimeScoreSessionTestAccess::retainedClipCount(session) == 0,
          "status polling reclaims the retired clip without a prepared reader or another publish");
  // Wait two full silent bars (bars 1 and 2 -> past frame 64) on the running clock.
  for (int frame = 6; frame < 70; frame += 2) step();
  require(session.clipsStatus().activeCount == 0 && session.clipsStatus().queuedCount == 0 &&
              session.clipsStatus().frame == 68 && host.tags == std::vector<double>{10},
          "two silent bars advance the clock with no audio");

  const RuntimeScoreClip relaunch{2, 4, true, {event(1, 0, 4, 20)}, 0, 1};
  auto rev3 = clipsRevision(3, {relaunch});
  rev3.clipLaunchGrid = {{0, 4}}; // Next bar on the original running clock is frame 96
  require(session.publish(rev3).code == Code::ADMITTED, "relaunch quantized to running clock");
  for (int frame = 70; frame < 96; frame += 2) {
    step();
    require(session.clipsStatus().queuedCount == 1 && session.clipsStatus().activeCount == 0 &&
                host.tags == std::vector<double>{10},
            "relaunched clip waits for the next bar on the silent running clock");
  }
  step(); // frame 96 -> 98
  require(session.clipsStatus().queuedCount == 0 && session.clipsStatus().activeCount == 1 &&
              session.clipsStatus().activeInstanceIds[0] == 2 &&
              host.tags == std::vector<double>{10, 20},
          "relaunched clip attacks at frame 96 aligned to the original running clock");

  FakeHost freshHost;
  const auto freshApi = freshHost.api();
  const RuntimeScoreOwner freshOwner{owner.sessionId + 1, owner.generation + 1};
  RuntimeScoreSession fresh(freshOwner, 8, 2, reinterpret_cast<csound::CSOUND *>(&freshHost),
                           freshApi, {}, {}, true);
  auto nextPerformance = clipsRevision(1, {first});
  nextPerformance.owner = freshOwner;
  nextPerformance.tempo = {{0, 120, false}};
  require(fresh.publish(std::move(nextPerformance)).code == Code::ADMITTED &&
              fresh.boundary() == RuntimeScoreSession::Boundary::Continue &&
              fresh.mixerAutomationBeat() == 0,
          "a new standalone performance starts its own grid at beat zero");
  fresh.didPerformBlock();
  require(fresh.boundary() == RuntimeScoreSession::Boundary::Continue &&
              fresh.mixerAutomationBeat() == 0.5,
          "standalone automation uses the selected performance tempo");
}

void testClipsFeedbackAudibleRevisionPhaseAndWrap() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const auto step = [&] { session.boundary(); session.didPerformBlock(); };

  RuntimeScoreClip oneBar{1, 4, true, {event(1, 0, 1, 10)}, 0, 1};
  RuntimeScoreClip fourBar{2, 16, true, {event(1, 0, 1, 20)}, 0, 2};
  require(session.publish(clipsRevision(1, {oneBar, fourBar})).code == Code::ADMITTED, "start unequal loops");
  step(); // frame 0 -> 2
  auto fb = session.clipsFeedback();
  require(fb.readiness == RuntimeScoreReadiness::READY && fb.appliedRevision == 1 &&
              fb.frame == 0 && fb.count == 2,
          "initial clipsFeedback captures both active rows at frame 0");
  require(fb.rows[0].instanceId == 1 && fb.rows[0].state == RuntimeScoreClipFeedbackState::ACTIVE &&
              fb.rows[0].audibleRevision == 1 && fb.rows[0].phaseFrames == 0 && fb.rows[0].cycleFrames == 32 &&
              fb.rows[0].stopRevision == 0 && fb.rows[0].stopFrame == 0,
          "1-bar row reports rev 1, phase 0, cycle 32");
  require(fb.rows[1].instanceId == 2 && fb.rows[1].state == RuntimeScoreClipFeedbackState::ACTIVE &&
              fb.rows[1].audibleRevision == 1 && fb.rows[1].phaseFrames == 0 && fb.rows[1].cycleFrames == 128 &&
              fb.rows[1].stopRevision == 0 && fb.rows[1].stopFrame == 0,
          "4-bar row reports rev 1, phase 0, cycle 128");

  // Edit 1-bar loop to 2 bars? No, shorten to 2 beats (16 frames) while 4-bar loop is reused.
  oneBar.durationBeats = 2;
  oneBar.events = {event(1, 0, 1, 11)};
  require(session.publish(clipsRevision(2, {oneBar, fourBar})).code == Code::ADMITTED, "publish mid-loop edit");
  for (uint64_t expectedFrame = 2; expectedFrame < 32; expectedFrame += 2) {
    step();
    fb = session.clipsFeedback();
    require(fb.appliedRevision == 2 && fb.frame == expectedFrame && fb.count == 2,
            "appliedRevision updates immediately while old pass plays to wrap");
    require(fb.rows[0].audibleRevision == 1 && fb.rows[0].cycleFrames == 32 &&
                fb.rows[0].phaseFrames == expectedFrame,
            "before wrap, 1-bar row retains outgoing audibleRevision=1 and cycleFrames=32");
    require(fb.rows[1].audibleRevision == 1 && fb.rows[1].cycleFrames == 128 &&
                fb.rows[1].phaseFrames == expectedFrame,
            "4-bar row advances phase monotonically");
  }

  // At frame 32, 1-bar wraps to the replacement revision while 4-bar stays on rev 1.
  step(); // frame 32 -> 34
  fb = session.clipsFeedback();
  require(fb.frame == 32 && fb.count == 2, "wrap block observed at frame 32");
  require(fb.rows[0].audibleRevision == 2 && fb.rows[0].cycleFrames == 16 && fb.rows[0].phaseFrames == 0,
          "on wrap block, 1-bar row switches to replacement audibleRevision=2 with phase=0");
  require(fb.rows[1].audibleRevision == 1 && fb.rows[1].cycleFrames == 128 && fb.rows[1].phaseFrames == 32,
          "unequal 4-bar loop stays on audibleRevision=1 at phase 32");

  // Unrelated rev 3 reuses both cycles -> audibleRevisions stay 2 and 1.
  require(session.publish(clipsRevision(3, {oneBar, fourBar})).code == Code::ADMITTED, "reuse both cycles");
  step(); // frame 34 -> 36
  fb = session.clipsFeedback();
  require(fb.appliedRevision == 3 && fb.rows[0].audibleRevision == 2 && fb.rows[1].audibleRevision == 1,
          "reused clip content retains its original audibleRevision");
}

void testClipsFeedbackStatesLegatoEmptyAndLateCancel() {
  // 1. Empty loop stays active, one-shot ends, expired legato entry disappears,
  //    queued/stop/cancel/late gridless cancel lockstep, and fractional wrap phase clamp.
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const auto step = [&] { session.boundary(); session.didPerformBlock(); };

    RuntimeScoreClip emptyLoop{1, 4, true, {}, 0, 1};
    RuntimeScoreClip oneShot{2, 1, false, {event(1, 0, 1, 20)}, 0, 2};
    RuntimeScoreClip activeLoop{4, 8, true, {event(1, 0, 8, 40)}, 0, 4};
    require(session.publish(clipsRevision(1, {emptyLoop, oneShot, activeLoop})).code == Code::ADMITTED,
            "start empty loop, one-shot, and active loop");
    step(); // frame 0 -> 2

    // Queue an audio-reader one-shot whose grid is 3.5 frames and duration is 4 frames (expires by block 4).
    RuntimeScoreClip expiredLegato{3, 0.5, false, {event(1, 0, 0.5, 30)}, 0, 3, true};
    RuntimeScoreClip queuedLoop{5, 4, true, {event(1, 0, 4, 50)}, 0, 4};
    activeLoop.stopRevision = 2;
    auto rev2 = clipsRevision(2, {emptyLoop, oneShot, expiredLegato, activeLoop, queuedLoop});
    rev2.clipLaunchMode = ClipLaunchMode::FromProject;
    rev2.clipLaunchGrid = {{0, 0.4375}}; // frame 3.5
    require(session.publish(rev2).code == Code::ADMITTED, "queue legato and stop/replacement");
    step(); // frame 2 -> 4

    auto fb = session.clipsFeedback();
    require(fb.frame == 2 && fb.count == 5, "all five clips present before frame 3.5");
    require(fb.rows[2].instanceId == 3 && fb.rows[2].state == RuntimeScoreClipFeedbackState::QUEUED &&
                fb.rows[2].audibleRevision == 0 && fb.rows[2].phaseFrames == 0 &&
                fb.rows[2].cycleFrames == 0 && fb.rows[2].stopRevision == 0 && fb.rows[2].stopFrame == 0,
            "queued row zeroes all five timing/stop fields");
    require(fb.rows[3].instanceId == 4 && fb.rows[3].state == RuntimeScoreClipFeedbackState::ACTIVE &&
                fb.rows[3].stopRevision == 2 && fb.rows[3].stopFrame == 4,
            "active stopping row reports stopRevision=2 and rounded stopFrame=4");

    // Step through frame 4 (expiredLegato expires, activeLoop stops, queuedLoop starts) and frame 8 (oneShot ends).
    step(); // frame 4 -> 6
    fb = session.clipsFeedback();
    require(fb.frame == 4 && fb.count == 3 &&
                fb.rows[0].instanceId == 1 && fb.rows[1].instanceId == 2 && fb.rows[2].instanceId == 5,
            "on the stop block the stopped clip leaves feedback and its replacement becomes active");
    step(); // frame 6 -> 8
    step(); // frame 8 -> 10 (oneShot completes at frame 8)
    fb = session.clipsFeedback();
    require(fb.count == 2 && fb.rows[0].instanceId == 1 && fb.rows[1].instanceId == 5,
            "completed one-shot leaves feedback while empty loop remains active");

    // Schedule quantized stop on queuedLoop (id=5), cancel it, then send late gridless cancel after start.
    queuedLoop.stopRevision = 3;
    auto rev3 = clipsRevision(3, {emptyLoop, queuedLoop});
    rev3.clipLaunchGrid = {{0, 4}}; // frame 32
    require(session.publish(rev3).code == Code::ADMITTED, "schedule quantized stop on id=5");
    step(); // frame 10 -> 12
    fb = session.clipsFeedback();
    require(fb.rows[1].stopRevision == 3 && fb.rows[1].stopFrame == 32,
            "pending quantized stop reports stopRevision=3, stopFrame=32");

    queuedLoop.stopRevision = 0;
    require(session.publish(clipsRevision(4, {emptyLoop, queuedLoop})).code == Code::ADMITTED,
            "cancel pending stop");
    step(); // frame 12 -> 14
    fb = session.clipsFeedback();
    require(fb.rows[1].stopRevision == 0 && fb.rows[1].stopFrame == 0,
            "cancelled stop clears both stopRevision and stopFrame");

    // Late gridless conditional queue cancel on already-started id=5: must NOT set stopRevision!
    queuedLoop.stopRevision = 5;
    require(session.publish(clipsRevision(5, {emptyLoop, queuedLoop})).code == Code::ADMITTED,
            "late gridless conditional queue cancel on started clip");
    step(); // frame 14 -> 16
    fb = session.clipsFeedback();
    require(fb.count == 2 && fb.rows[1].instanceId == 5 &&
                fb.rows[1].state == RuntimeScoreClipFeedbackState::ACTIVE &&
                fb.rows[1].stopRevision == 0 && fb.rows[1].stopFrame == 0,
            "late gridless conditional cancel keeps started clip active with stopRevision=0 and stopFrame=0");
  }

  // 2. Fractional wrap clamping (negative elapsed right after wrap never underflows uint64).
  {
    FakeHost host;
    host.zeroTailRelease = true;
    const auto api = host.api();
    RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
    const RuntimeScoreClip frac{1, 7.25 / 8.0, true, {event(1, 0, 0.25, 1)}};
    require(session.publish(clipsRevision(1, {frac})).code == Code::ADMITTED, "start fractional loop");
    for (int block = 0; block < 200; ++block) {
      session.boundary();
      session.didPerformBlock();
      const auto fb = session.clipsFeedback();
      require(fb.count == 1 && fb.rows[0].cycleFrames == 7 &&
                  fb.rows[0].phaseFrames < fb.rows[0].cycleFrames,
              "fractional loop phase stays strictly within [0, cycleFrames)");
    }
  }
}

void testClipsFeedbackBounded128Instances() {
  FakeHost host;
  host.zeroTailRelease = true;
  auto api = host.api();
  api.info.maxRecords = 256;
  RuntimeScoreSession session(owner, 8, 2, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  std::vector<RuntimeScoreClip> clips;
  clips.reserve(RUNTIME_SCORE_MAX_CLIPS);
  for (uint64_t id = 1; id <= RUNTIME_SCORE_MAX_CLIPS; ++id) {
    // 64 sounding clips (at block start budget) + 64 silent active loops = 128 active instances.
    std::vector<RuntimeScoreEvent> events;
    if (id <= RUNTIME_SCORE_MAX_DUE_EVENTS) events.push_back(event(1, 0, 8, static_cast<double>(id)));
    clips.push_back({id, 8, true, std::move(events), 0, static_cast<uint32_t>(id)});
  }
  require(session.publish(clipsRevision(1, std::move(clips))).code == Code::ADMITTED,
          "128 instances admitted within bounded budget");
  session.boundary();
  session.didPerformBlock();
  const auto fb = session.clipsFeedback();
  require(fb.count == RUNTIME_SCORE_MAX_CLIPS && fb.appliedRevision == 1,
          "clipsFeedback captures all 128 active instances without truncation or allocation");
  for (uint16_t i = 0; i < fb.count; ++i) {
    require(fb.rows[i].instanceId == i + 1 &&
                fb.rows[i].state == RuntimeScoreClipFeedbackState::ACTIVE &&
                fb.rows[i].audibleRevision == 1 &&
                fb.rows[i].phaseFrames == 0 && fb.rows[i].cycleFrames == 64,
            "every one of 128 rows reports valid active feedback");
  }
}

void testClipLoopUsesAbsoluteClock() {
  FakeHost host;
  host.zeroTailRelease = true;
  const auto api = host.api();
  constexpr double rate = 8;
  constexpr uint64_t quantum = 2;
  constexpr double durationFrames = 7.25;
  RuntimeScoreSession session(owner, rate, quantum, reinterpret_cast<csound::CSOUND *>(&host), api, {}, {}, true);
  const RuntimeScoreClip clip{1, durationFrames / rate, true, {event(1, 0, 0.25, 1)}};
  require(session.publish(clipsRevision(1, {clip})).code == Code::ADMITTED, "fractional loop period admitted");
  for (uint64_t frame = 0; frame < 75000; frame += quantum) {
    const auto before = host.tags.size();
    session.boundary();
    const auto due = static_cast<size_t>(std::floor(frame / durationFrames)) + 1;
    require(host.tags.size() == due && host.tags.size() - before <= 1,
            "each pass starts at the first engine block after its absolute onset");
    session.didPerformBlock();
  }
  require(host.tags.size() > 10000 && session.status({owner, 0}).failedDispatchCount == 0,
          "elapsed loops do not accumulate rounding drift or exhaust voice records");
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
              session.mixerAutomationBeat() == 4 &&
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

struct SharedHarness {
  using Kind = RuntimeScoreSharedKind;
  using Result = RuntimeScoreSharedResultCode;
  using Source = RuntimeScoreSharedSourceKind;

  FakeHost host;
  csound::ScoreVoiceApi api = host.api();
  RuntimeScoreSession session;
  uint64_t now = 0;
  const uint32_t quantum;

  SharedHarness(double rate, uint32_t block, uint32_t capacity = 32, bool stockScore = false,
                AutomationManager::ChannelResolver channels = {},
                AutomationManager::BindingGenerationProvider generation = {})
      : session(owner, rate, block, reinterpret_cast<csound::CSOUND *>(&host),
                [&]() -> const auto & { api.info.maxRecords = capacity; return api; }(),
                std::move(channels), std::move(generation), false, true, stockScore),
        quantum(block) {}

  RuntimeScoreSharedSnapshot view() { return session.sharedSnapshot({owner, 0}); }

  void step() {
    require(session.boundary(0, {session.orchestraScoreFence(), 0}, now) == RuntimeScoreSession::Boundary::Continue, "shared boundary remains running");
    session.didPerformBlock();
    now += quantum;
  }

  void before(uint64_t frame) {
    while (now < frame) step();
    require(now == frame, "target is an aligned stream frame");
  }

  RuntimeScoreSharedControl command(uint64_t id, Kind kind) {
    const auto status = view();
    return {owner, id, status.appliedRevision, status.runToken, kind};
  }

  RuntimeScoreSharedControl reserve(uint64_t id, double beat, std::vector<RuntimeScoreSharedChange> changes) {
    auto request = command(id, Kind::RESERVE);
    request.crossing = RuntimeScoreSharedBeat{beat, view().pass};
    request.changes = std::move(changes);
    require(session.controlShared(request).code == Result::RESERVED, "source reservation reaches the audio queue");
    return request;
  }

  void ready(uint64_t id, uint64_t target) {
    auto request = command(id, Kind::READY);
    request.targetCommandId = target;
    require(session.controlShared(request).code == Result::READY, "prepared source reaches the audio queue");
  }

  static RuntimeScoreSharedCandidate candidate(std::vector<RuntimeScoreEvent> events, std::vector<uint32_t> keys,
                                              std::vector<RuntimeScoreClip> clips, double bpm = 60) {
    RuntimeScoreSharedCandidate result;
    result.score = revision(1, std::move(events), bpm);
    result.score.clips = std::move(clips);
    result.trackKeys = {7, 8};
    result.scoreTrackKeys = std::move(keys);
    for (uint32_t i = 0; i < result.score.events.size(); ++i) result.scoreOrder.push_back(i);
    return result;
  }
};

SharedTransactionStage audition(SharedHarness &run, uint64_t command, uint64_t id, uint64_t epoch,
                                std::vector<RuntimeScoreEvent> events) {
  const auto view = run.session.sharedTransactionSnapshot({owner});
  SharedTransactionStage stage;
  stage.header = {owner, command, epoch, id, view.run, view.project};
  stage.startBeat = 2;
  stage.endBeat = 4;
  stage.score = SharedHarness::candidate(std::move(events), {7}, {});
  stage.score.score.revision = id;
  stage.score.score.endBeat = 4;
  stage.score.score.tailSeconds = 0;
  stage.score.score.tempo = {{0, 60, true}, {4, 120, false}};
  return stage;
}

void testSharedLauncherAutomationOptIn() {
  using Result = SharedHarness::Result;
  for (bool opted : {false, true}) {
    double gain = -99;
    SharedHarness run(32, 2, 32, false,
                      [&](const std::string &name) { return name == "gain" ? &gain : nullptr; },
                      [] { return uint64_t{1}; });
    RuntimeScoreClip clip{9, 4, true, {event(10, 0, 2, 9)}};
    clip.trackKey = 8;
    auto score = SharedHarness::candidate({event(1, 0, 5, 1)}, {7}, {clip});
    score.score.automations.push_back({"gain", AutomationCurve::LINEAR, {{0, 2}, {1, 10}, {1.5, 10}, {2.5, 26}}, true, "0"});
    score.score.launcherAutomation = opted;
    require(run.session.publishShared(std::move(score)).code == Result::READY, "Stage automated project");
    std::string diagnostic;
    require(run.session.bindInitialChannels(diagnostic), "Bind automated project control");
    run.step();
    require(gain == (opted ? 2. : -99.), "Only opted-in automation writes before the first launch");
    auto start = run.command(1, SharedHarness::Kind::RESERVE);
    start.prepared = true;
    start.changes = {{8, {SharedHarness::Source::CLIP, 9}}};
    require(run.session.controlShared(start).code == Result::RESERVED, "Queue Clip before Score");
    run.before(50);
    require(gain == (opted ? 10. : -99.), "Only opted-in automation advances with Clips alone");
    require(run.session.controlShared(run.command(2, SharedHarness::Kind::JOIN_SCORE)).code == Result::READY,
            "Join Score to Clips");
    run.step();
    require(gain == 10., "Both automation modes follow Score");
    require(run.session.controlShared(run.command(3, SharedHarness::Kind::STOP)).code == Result::READY,
            "Park on the rising segment");
    run.step();
    const double parked = run.session.mixerAutomationBeat();
    require(parked > 1.5 && parked < 2.5, "Park retains a distinct Mixer beat");
    const double expected = opted ? 10. + (parked - 1.5) * 16. : 10.;
    require(gain == expected, "Only opted-in automation follows the Park boundary");
    run.step();
    require(gain == expected, "Parked gain holds the captured Mixer beat");
  }
}

void testSharedAuditionTakeoverAndProjectRestore() {
  using Outcome = SharedTransactionOutcome;
  using Mode = SharedTransactionMode;

  SharedHarness run(32, 2);
  RuntimeScoreClip clip{9, 4, true, {event(10, 0, 2, 9)}};
  clip.trackKey = 8;
  auto score = SharedHarness::candidate({event(1, 0, 5, 1), event(2, 1, 5, 2)}, {7, 7}, {clip});
  require(run.session.publishShared(std::move(score)).code == SharedHarness::Result::READY,
          "Stage original project");
  run.step();
  require(run.session.controlShared(run.command(1, SharedHarness::Kind::PLAY)).code == SharedHarness::Result::READY,
          "Play project");
  run.step();
  run.reserve(2, 1, {{8, {SharedHarness::Source::CLIP, 9}}});
  run.ready(3, 2);
  run.before(34);

  auto stage = audition(run, 1, 20, 1, {event(1, 2, 3, 20)});
  auto header = stage.header;
  require(run.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged &&
              run.host.actions == std::vector<int64_t>{1},
          "Stage is silent and leaves the old note active");
  auto wrongOwner = header;
  wrongOwner.owner.generation++;
  require(run.session.decideSharedTransaction({wrongOwner}).outcome == Outcome::Stale,
          "A stale generation cannot claim a staged audition");
  header.command++;
  require(run.session.decideSharedTransaction({header}).outcome == Outcome::Queued,
          "Queue audition before the due Score and Clip crossing");
  run.step();
  const auto playing = run.session.sharedTransactionSnapshot({owner});
  require(playing.mode == Mode::Audition && playing.run == header.run + 1 &&
              playing.receipts.back().outcome == Outcome::Applied && playing.receipts.back().frame == 34,
          "Confirm exact audition boundary and fresh run");
  require(run.host.tags == std::vector<double>{1, 20} &&
              run.host.actions == std::vector<int64_t>{1, -1, 2},
          "Exact release precedes audition attack and prevents old Score and Clip starts");
  require(std::abs(run.host.lastDuration - 0.6875) < 1e-10,
          "Audition duration follows the absolute tempo ramp");

  auto edit = SharedHarness::candidate({event(3, 1, 5, 30)}, {7}, {});
  edit.score.revision = 2;
  edit.score.expectedAppliedRevision = 1;
  require(run.session.publishShared(std::move(edit)).code == SharedHarness::Result::READY,
          "Stage a newer return project during preview");
  run.step();
  require(run.session.sharedTransactionSnapshot({owner}).project == 2 &&
              run.host.actions == std::vector<int64_t>{1, -1, 2},
          "Project edit is installed without replacing the preview");

  header = {owner, 3, 1, 0, playing.run, 2};
  require(run.session.decideSharedTransaction({header, SharedTransactionAction::Return, 1}).outcome ==
              Outcome::Queued, "Return to the current project anchor");
  run.step();
  auto restored = run.session.sharedTransactionSnapshot({owner});
  require(restored.mode == Mode::Project && restored.run == playing.run + 1 &&
              run.host.tags == std::vector<double>{1, 20, 30} &&
              run.host.actions == std::vector<int64_t>{1, -1, 2, -2, 3},
          "Return uses the latest revision and releases only the exact old preview");
  require(restored.receipts.back().outcome == Outcome::Applied,
          "Audition lease survives while its voice is releasing");
  run.host.states[2] = 3;
  run.step();
  restored = run.session.sharedTransactionSnapshot({owner});
  require(restored.receipts.back().outcome == Outcome::Retired &&
              restored.receipts.back().candidate == 20,
          "Audition is retired only after its exact release completes");
}

void testSharedAuditionCancelStopAndPark() {
  using Outcome = SharedTransactionOutcome;
  using Mode = SharedTransactionMode;

  SharedHarness run(32, 2);
  auto project = SharedHarness::candidate({event(1, 0, 3, 1)}, {7}, {});
  require(run.session.publishShared(std::move(project)).code == SharedHarness::Result::READY,
          "Stage original project");
  run.step();
  auto stage = audition(run, 1, 20, 1, {event(1, 2, 3, 20)});
  auto header = stage.header;
  require(run.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged, "Stage audition");
  header.command++;
  require(run.session.decideSharedTransaction({header}).outcome == Outcome::Queued, "Queue adoption");
  auto replacement = audition(run, 3, 21, 2, {event(1, 2, 3, 21)});
  require(run.session.stageSharedTransaction(replacement).outcome == Outcome::Staged,
          "A replacement can stage while the first adoption is queued");
  header.command = 4;
  require(run.session.decideSharedTransaction({header, SharedTransactionAction::Cancel}).outcome ==
              Outcome::Queued, "Cancel a specific queued candidate before claim and preserve the newer Stage");
  run.step();
  auto snapshot = run.session.sharedTransactionSnapshot({owner});
  require(run.host.actions.empty() && snapshot.run == 0 && snapshot.receipts.back().outcome == Outcome::Retired,
          "Cancelled candidate has no audible or transport effect");

  header = replacement.header;
  header.command = 5;
  require(run.session.decideSharedTransaction({header}).outcome == Outcome::Queued, "Queue replacement");
  run.step();
  run.host.states.back() = 3;
  run.before(64);
  snapshot = run.session.sharedTransactionSnapshot({owner});
  require(snapshot.mode == Mode::Parked && snapshot.beat == 4 &&
              snapshot.receipts[snapshot.receipts.size() - 2].outcome == Outcome::Ended &&
              snapshot.receipts.back().outcome == Outcome::Retired,
          "The preview ends at its range, parks and retires with the same running audio session");

  stage = audition(run, 6, 22, 3, {event(1, 2, 3, 22)});
  header = stage.header;
  require(run.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged, "Stage after parking");
  header.command++;
  require(run.session.decideSharedTransaction({header}).outcome == Outcome::Queued, "Queue after parking");
  auto stop = header;
  stop.command++;
  stop.candidate = 0;
  require(run.session.decideSharedTransaction({stop, SharedTransactionAction::Stop}).outcome ==
              Outcome::Queued, "Queue a same-frame Stop");
  run.step();
  snapshot = run.session.sharedTransactionSnapshot({owner});
  require(snapshot.mode == Mode::Project && run.host.tags == std::vector<double>{21},
          "Stop wins over queued preview adoption without an intervening attack");
}

void testSharedAuditionBeforeProjectAndDeferredChannels(bool invalidateBindings) {
  using Outcome = SharedTransactionOutcome;
  using Action = SharedTransactionAction;
  using Mode = SharedTransactionMode;
  double level = 0;
  uint64_t generation = 1;
  SharedHarness run(32, 2, 32, false, [&](const auto &name) -> double * {
    return name == "level" ? &level : nullptr;
  }, [&] { return generation; });
  auto stage = audition(run, 1, 20, 1, {event(1, 2, 3, 20)});
  const SharedTransactionDecision adopt{{owner, 2, 1, 20}};
  require(run.session.stageSharedTransaction(stage).outcome == Outcome::Staged &&
              run.session.decideSharedTransaction(adopt).outcome == Outcome::Queued,
          "Queue the first audition without publishing a Project");
  require(run.session.checkSharedStage(stage)->outcome == Outcome::Staged,
          "An identical queued Stage retry must be found before preparation");
  stage.privateWire = "changed";
  require(run.session.checkSharedStage(stage)->reason == SharedTransactionReason::Conflict,
          "A conflicting Stage retry must be rejected before preparation");
  const SharedTransactionDecision stop{{owner, 3, 1}, Action::Stop};
  require(run.session.decideSharedTransaction(stop).outcome == Outcome::Queued,
          "Queue a no-op preview Stop with the first adoption");
  auto next = audition(run, 4, 21, 2, {event(1, 2, 3, 21)});
  require(run.session.stageSharedTransaction(std::move(next)).outcome == Outcome::Staged,
          "A new Stage can prepare while a prior adoption is queued");
  run.step();
  const auto preview = run.session.sharedTransactionSnapshot({owner});
  require(preview.mode == Mode::Audition && preview.project == 0 && preview.run == 1 &&
              run.host.tags == std::vector<double>{20},
          "A replacement Stage and a no-op Stop must leave a queued adoption eligible");

  // A reservation's immediate receipt samples the published clock. The
  // performer later rejects this project-only request while preview owns it.
  RuntimeScoreSharedControl reserve{owner, 1, 1, preview.run, SharedHarness::Kind::RESERVE};
  reserve.crossing = RuntimeScoreSharedBeat{3, 0};
  reserve.changes = {{7, {SharedHarness::Source::STOPPED}}};
  const auto crossing = run.session.controlShared(reserve);
  require(crossing.code == SharedHarness::Result::RESERVED && crossing.crossing &&
              crossing.crossing->position.beat == 3,
          "The first audition publishes its tempo and clock without a Project");

  auto project = SharedHarness::candidate({}, {}, {});
  project.score.fixedChannels.emplace_back("level", .75);
  require(run.session.publishShared(std::move(project)).code == SharedHarness::Result::READY,
          "Publish a Project while audition owns the transport");
  std::string diagnostic;
  require(run.session.bindInitialChannels(diagnostic), "Bind the deferred Project controls");
  run.step();
  require(level == 0 && run.session.sharedTransactionSnapshot({owner}).project == 1,
          "Project fixed controls remain deferred during audition");
  if (invalidateBindings) ++generation;
  require(run.session.decideSharedTransaction({{owner, 5, 2, 0, preview.run, 1}, Action::Stop}).outcome ==
              Outcome::Queued, "Queue Stop while audition owns the transport");
  run.step();
  require(run.session.sharedTransactionSnapshot({owner}).mode == Mode::Project,
          "Stop returns the transport to Project");
  require(level == (invalidateBindings ? 0 : .75),
          "Stop restores only the current fixed Project bindings");
}

void testSharedDecisionRetryAfterReceiptExpiry() {
  using Outcome = SharedTransactionOutcome;
  using Action = SharedTransactionAction;
  SharedHarness run(32, 2);
  SharedTransactionDecision first;
  uint64_t command = 1;
  for (uint64_t id = 1; id <= SharedTransactionReceiptCount; ++id) {
    auto stage = audition(run, command++, id, 1, {event(1, 2, 3, 20)});
    auto header = stage.header;
    require(run.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged,
            "Stage a silent candidate to populate the receipt ring");
    // Keep the first submitted command's cache slot intact while its boundary
    // receipt ages out independently.
    if (id > 1 && command % SharedTransactionReceiptCount == 2) ++command;
    header.command = command++;
    const SharedTransactionDecision decision{header, Action::Cancel};
    require(run.session.decideSharedTransaction(decision).outcome == Outcome::Queued &&
                run.session.decideSharedTransaction(decision).outcome == Outcome::Queued,
            "A duplicate remains queued until the performer observes cancellation");
    run.step();
    if (id == 1) first = decision;
    require(run.session.decideSharedTransaction(decision).outcome == Outcome::Cancelled,
            "A duplicate returns the boundary decision while its receipt is retained");
  }
  const auto expired = run.session.sharedTransactionSnapshot({owner});
  require(expired.run == 0 && expired.outcome == Outcome::Expired &&
              run.session.decideSharedTransaction(first).outcome == Outcome::Expired,
          "An evicted decision must expire even if its run did not change");
}

void testSharedAuditionCapacityAndReceiptExpiry() {
  using Outcome = SharedTransactionOutcome;
  using Mode = SharedTransactionMode;

  SharedHarness run(32, 2, 1);
  auto project = SharedHarness::candidate({event(1, 0, 8, 1)}, {7}, {});
  require(run.session.publishShared(std::move(project)).code == SharedHarness::Result::READY, "Stage capacity fixture");
  run.step();
  require(run.session.controlShared(run.command(1, SharedHarness::Kind::PLAY)).code == SharedHarness::Result::READY,
          "Play project using the only voice slot");
  run.step();
  auto stage = audition(run, 1, 20, 1, {event(1, 2, 3, 20)});
  auto header = stage.header;
  require(run.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged, "Stage preview off thread");
  header.command++;
  require(run.session.decideSharedTransaction({header}).outcome == Outcome::Queued, "Queue capacity check");
  run.step();
  const auto rejected = run.session.sharedTransactionSnapshot({owner});
  require(rejected.mode == Mode::Project && rejected.receipts[0].outcome == Outcome::Rejected &&
              rejected.receipts[0].reason == SharedTransactionReason::Capacity &&
              run.host.actions == std::vector<int64_t>{1},
          "A full voice ledger rejects the audition before releasing the active note");

  SharedHarness replacements(32, 2);
  replacements.host.zeroTailRelease = true;
  project = SharedHarness::candidate({}, {}, {});
  require(replacements.session.publishShared(std::move(project)).code == SharedHarness::Result::READY,
          "Stage an empty return project");
  replacements.step();
  for (uint64_t i = 1; i <= 100; ++i) {
    stage = audition(replacements, 2 * i - 1, i, i, {event(1, 2, 3, double(i))});
    header = stage.header;
    require(replacements.session.stageSharedTransaction(std::move(stage)).outcome == Outcome::Staged,
            "A retiring candidate does not exhaust staging slots");
    header.command++;
    require(replacements.session.decideSharedTransaction({header}).outcome == Outcome::Queued, "Queue replacement");
    replacements.step();
  }
  header.command++;
  header.candidate = 0;
  header.run++;
  require(replacements.session.decideSharedTransaction({header, SharedTransactionAction::Stop}).outcome ==
              Outcome::Queued, "Stop the last of 100 auditions");
  replacements.step();
  const auto final = replacements.session.sharedTransactionSnapshot({owner, 0});
  require(final.outcome == Outcome::Expired && final.mode == Mode::Project &&
              final.voiceCount == 0 && final.pendingCount == 0 && final.receipts.size() == 64 &&
              final.receipts.back().outcome == Outcome::Retired && final.receipts.back().candidate == 100 &&
              replacements.host.tags.size() == 100,
          "Expiry reports a current snapshot and the retained suffix after every lease retires");
  for (size_t i = 1; i < final.receipts.size(); ++i)
    require(final.receipts[i - 1].sequence + 1 == final.receipts[i].sequence, "Receipt order is contiguous");
}

void testNativePrivateMachineTableLifetime() {
  const RuntimeScorePrivateDefinition definition{0, 32766, 0, {}};
  const double p1 = std::nextafter(2.0, 1.0);
  require(definition.dispatchP1(p1) < 32767 && definition.dispatchP1(p1) > 32766 &&
              definition.dispatchP1(-p1) == definition.dispatchP1(p1),
          "A near-unit fractional p1 stays on the exact private instrument");
  using Loader = CsoundLoader;
  if (!Loader::load() || !Loader::initialize() || !Loader::scoreHostApi() ||
      !Loader::scoreHostApi()->dispatchPrivate) return;
  const std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-helper 2 80
giStartup ftgen 23, 0, 16, -7, 0, 16, 1
instr 80
iStartup ftexists giStartup
iPrivate ftexists p4
aLeft = iStartup
aRight = iPrivate
outs aLeft, aRight
endin
instr 64
)" + std::string(OrchestraVoicePrefix) +
      "aVoice = 0\nouts aVoice, aVoice\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0 && Loader::csoundStart(cs.get()) == 0,
          "Initialize the Machine table lifetime fixture");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "The table fixture needs an ordered stock layout");
  SharedPrivateBundle bundle;
  bundle.definitions.push_back({1, 0,
      "iLocal ftgentmp 0, 0, 16, -24, giStartup, 0, 1\n"
      "tableiw 0.5, 0, iLocal\n"
      "kValue table 0, iLocal\n"
      "aLeft = kValue\naRight = iLocal\nouts aLeft, aRight\n"});
  bundle.occurrences = {{0, 11, 0, 1, {}}};
  bundle.events = {{0, 21, 0}};
  auto bindings = layout->preparePrivate(cs.get(), std::move(bundle));
  require(bindings && bindings->size() == 1, "Prepare the private table voice");

  const auto &host = *Loader::scoreHostApi();
  require(host.prepare(cs.get(), 32) == 0, "Prepare exact voice records");
  const double note[] = {1, 0, 0.25};
  require(host.dispatchPrivate(cs.get(), 1, note, 3, note[2], 0, note[2],
                               bindings->begin()->second.get(), 0) == 0,
          "Attack the private table voice");
  const auto block = [&] {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Perform the shared Csound instance");
    host.performed(cs.get());
  };
  block();
  block();
  const auto *pcm = Loader::csoundGetSpout(cs.get());
  const double tableNumber = pcm[33];
  require(pcm[32] == 0.5 && tableNumber > 0 && tableNumber != 23,
          "The attack writes to a fresh table and reads back its own sample");

  csound::ScoreTriggerResult attack;
  uint32_t state = 0;
  require(host.trigger(cs.get(), 1, &attack) == 0 &&
              host.release(cs.get(), &attack.activation, &state) == 0,
          "Release the exact private voice through the shared host");
  for (int i = 0; i < 6; ++i) block();
  require(host.acknowledge(cs.get(), 1) == 0, "The private voice retired");
  const double probe[] = {80, 0, 0.25, tableNumber};
  Loader::csoundEvent(cs.get(), 0, probe, 4, 0);
  block();
  block();
  require(pcm[32] == 1 && pcm[33] == 0,
          "The stock deinit callback deletes the temporary table and preserves the startup table");
}

void testPrivateMachineBanks() {
  using Loader = CsoundLoader;
  if (!Loader::load() || !Loader::initialize() || !Loader::scoreHostApi() ||
      !Loader::scoreHostApi()->dispatchPrivate) return;
  std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-source 2 80 81 95
;@blue-live-orchestra-route 1 ga_bluemix_0_0 ga_bluemix_0_1
;@blue-live-orchestra-route 2 ga_bluemix_1_0 ga_bluemix_1_1
;@blue-live-orchestra-mixer 96
ga_bluemix_0_0 init 0
ga_bluemix_0_1 init 0
ga_bluemix_1_0 init 0
ga_bluemix_1_1 init 0
instr 96
outc ga_bluemix_0_0 + ga_bluemix_1_0, ga_bluemix_0_1 + ga_bluemix_1_1
clear ga_bluemix_0_0, ga_bluemix_0_1, ga_bluemix_1_0, ga_bluemix_1_1
endin
)";
  for (int track = 0; track < 2; ++track) {
    const auto bus = "ga_bluemix_" + std::to_string(track);
    orc += "instr " + std::to_string(64 + 16 * track) + "\n" + std::string(OrchestraVoicePrefix) +
        "aVoice = 0\n" + bus + "_0 += aVoice\n" + bus + "_1 += aVoice\n" +
        std::string(OrchestraVoiceSuffix) + "endin\n";
  }
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0 && Loader::csoundStart(cs.get()) == 0,
          "Initialize two Track banks");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "The bank fixture needs two editable Tracks");
  SharedPrivateBundle scoped;
  scoped.definitions.push_back({1, 0, "aVoice = 0\nblueMixerOut \"Master\", aVoice, aVoice\n"});
  scoped.occurrences = {{0, 11, 0, 1, {}}};
  scoped.events = {{0, 21, 0}};
  require(!layout->preparePrivate(cs.get(), std::move(scoped)), "Never route explicit Master to a Track");
  SharedPrivateBundle unscoped;
  for (uint16_t i = 0; i < 16; ++i) {
    unscoped.definitions.push_back({0, 0, "aVoice = 0.001 * " + std::to_string(i) + "\nouts aVoice, aVoice\n"});
    const uint64_t id = i + 1;
    unscoped.occurrences.push_back({i, id, 0, 1, {}});
    unscoped.events.push_back({0, id, i});
  }
  const auto bindings = layout->preparePrivate(cs.get(), std::move(unscoped));
  require(bindings && bindings->size() == 16 &&
              bindings->rbegin()->second->definition->routeTarget == 2 &&
              bindings->rbegin()->second->definition->requestedRoute == 0 &&
              bindings->rbegin()->second->definition->mixerRoute.empty(),
          "A sixteenth unscoped definition borrows the next bank without inheriting its Track");
}

void testNativePrivateMachineGroup(bool routedBank) {
  using Loader = CsoundLoader;
  using Outcome = SharedTransactionOutcome;
  if (!Loader::load() || !Loader::initialize() || !Loader::scoreHostApi() || !Loader::scoreHostApi()->dispatchPrivate)
    return;
  std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
)";
  if (routedBank) {
    orc += ";@blue-live-orchestra-route 1 ga_bluesub_Master_0 ga_bluesub_Master_1\n"
           ";@blue-live-orchestra-mixer 80\n"
           "ga_bluesub_Master_0 init 0\n"
           "ga_bluesub_Master_1 init 0\n";
  }
  orc += "giMachineSource ftgen 0, 0, 16, -7, 0, 16, 1\n";
  orc += "instr 64\n" + std::string(OrchestraVoicePrefix) +
      (routedBank ? "ga_bluesub_Master_0 += 0.01\nga_bluesub_Master_1 += 0.01\n" :
                    "aVoice = 0.01\noutc aVoice, aVoice\n") +
      std::string(OrchestraVoiceSuffix) + "endin\n";
  if (routedBank)
    orc += "instr 80\noutc ga_bluesub_Master_0, ga_bluesub_Master_1\n"
           "clear ga_bluesub_Master_0, ga_bluesub_Master_1\nendin\n";
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0 &&
              Loader::csoundStart(cs.get()) == 0,
          "Initialize the Csound Machine group fixture");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "The Machine fixture needs an ordered stock layout");

  const auto bundle = [routedBank] {
    SharedPrivateBundle group;
    group.definitions.push_back({routedBank ? 0u : 1u, 1,
        "iPan ftgentmp 0, 0, 16, -24, giMachineSource, 0, 1\n"
        "tableiw p1, 0, iPan\n"
        "iReadOnlyAlias = iPan\n"
        "kNote table 0, iReadOnlyAlias\n"
        "aVoice = gk_blueMachineControl0\naRight = aVoice + kNote * 0.001\nouts aVoice, aRight\n"});
    group.occurrences = {{0, 11, 0, 1, {{17, 0.125, SharedPrivateCurve::Linear, {}}}},
                         {0, 12, 0, 1, {{17, 0.375, SharedPrivateCurve::Linear, {}}}}};
    group.events = {{0, 21, 0}, {0, 22, 1}};
    return group;
  };
  auto invalid = bundle();
  invalid.definitions.push_back({routedBank ? 0u : 1u, 0, "aVoice unknownUniqueOpcode\nouts aVoice, aVoice\n"});
  invalid.occurrences[1].definition = 1;
  require(!layout->preparePrivate(cs.get(), std::move(invalid)) && layout->dispatchP1(1) == 64,
          "A later compiler failure leaves the public Score binding intact");
  for (const auto &operations : {
      "iPan ftgentmp 100, 0, 16, -2, 0\n",
      "iPan ftgentmp 0, 0, 2097152, -2, 0\n",
      "iPan ftgentmp 0, 0, 16, -12, 0\n",
      "tableiw 0.25, 0, giMachineSource\n",
      "iPan ftgentmp 0, 0, 16, -2, 0\niPan = giMachineSource\ntableiw 0.25, 0, iPan\n",
      "iPan ftgentmp 0, 0, 16, -2, 0\niAlias = iPan\ntableiw 0.25, 0, iAlias\n",
      "igoto skip\niPan ftgentmp 0, 0, 16, -2, 0\nskip:\ntableiw 0.25, 0, iPan\n",
      "iPan ftgentmp 0, 0, 16, -2, 0\ntableiw 0.25, 64, iPan\n",
      "iPan ftgentmp 0, 0, 16, -2, 0\ntableiw 0.25, 0.5, iPan\n",
      "iPan ftgentmp 0, 0, 16, -2, 0\ntableiw 0.25, 0, iPan, 1\n",
  }) {
    auto unowned = bundle();
    unowned.definitions.front().body = std::string(operations) + "aVoice = 0\nouts aVoice, aVoice\n";
    require(!layout->preparePrivate(cs.get(), std::move(unowned)),
            "Reject table creation or writes without a bounded, owned table");
  }
  auto conditional = bundle();
  conditional.definitions.front().body =
      "iPan ftgentmp 0, 0, 16, -2, 0\ntableiw 0.25, 0, iPan\n"
      "aVoice = 0\nif p1 > 0 then\naVoice = gk_blueMachineControl0\nendif\nouts aVoice, aVoice\n";
  require(layout->preparePrivate(cs.get(), std::move(conditional)).has_value(),
          "Allow conditional synthesis after unconditional private table setup");
  auto repeated = bundle();
  repeated.definitions.front().body =
      "again:\niPan ftgentmp 0, 0, 16, -2, 0\nif p1 < 0 igoto again\naVoice = 0\nouts aVoice, aVoice\n";
  require(!layout->preparePrivate(cs.get(), std::move(repeated)), "Reject jumps back across table setup");
  auto expressions = bundle();
  expressions.definitions.front().body =
      "aVoice = gk_blueMachineControl0\nblueMixerOut (aVoice * 0.5), (aVoice * 0.5)\n";
  require(layout->preparePrivate(cs.get(), std::move(expressions)).has_value(),
          "Preserve independent parentheses on private output arguments");
  auto alias = bundle();
  alias.definitions.front().body = "kMachineValue0 = 0\naVoice = gk_blueMachineControl0\nouts aVoice, aVoice\n";
  require(!layout->preparePrivate(cs.get(), std::move(alias)), "Reject aliases of generated controls");
  auto first = layout->preparePrivate(cs.get(), bundle());
  require(first.has_value(), "Compile the valid group after the failed speculative compile");
  first.reset();
  OrchestraRevisionReceipt beforeReuse;
  layout->reportBudget(beforeReuse);
  first = layout->preparePrivate(cs.get(), bundle());
  OrchestraRevisionReceipt afterReuse;
  layout->reportBudget(afterReuse);
  require(afterReuse.programs == beforeReuse.programs,
          "Reusing an immutable program after its final lease does not consume a compile attempt");
  require(first && first->size() == 2 && first->begin()->second->definition == first->rbegin()->second->definition,
          "A validated group shares immutable code with independent occurrence controls");
  auto again = layout->preparePrivate(cs.get(), bundle());
  require(again && again->begin()->second->definition == first->begin()->second->definition,
          "An installed immutable code slot is reused while earlier occurrences retain leases");

  RuntimeScoreSession session(owner, 48000, 64, cs.get(), *Loader::scoreHostApi(), {}, {}, false, true);
  session.bindOrchestraLayout(layout);
  require(session.prepareHost(), "Prepare Csound sequenced exact voice records");
  auto initial = SharedHarness::candidate({}, {}, {});
  require(session.publishShared(std::move(initial)).code == SharedHarness::Result::READY, "Stage empty project");
  std::string diagnostic;
  require(session.bindInitialChannels(diagnostic), "Bind the initial project");
  const auto block = [&] {
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue &&
                Loader::csoundPerformKsmps(cs.get()) == 0,
            "Csound Machine rendering should sustain the shared device");
    session.didPerformBlock();
  };
  block();
  SharedTransactionStage stage;
  stage.purpose = SharedTransactionPurpose::Project;
  stage.header = {owner, 1, 1, 11, 0, 1};
  stage.score = SharedHarness::candidate({event(21, 0, .5, 0), event(22, 0, .5, 0)}, {7, 7}, {});
  stage.score.score.events[0].pfields[0] = 9.125;
  stage.score.score.events[1].pfields[0] = 9.375;
  stage.score.score.revision = 2;
  stage.score.score.expectedAppliedRevision = 1;
  require(session.stageSharedTransaction(std::move(stage), std::move(*first)).outcome == Outcome::Staged,
          "Stage a private project revision");
  SharedTransactionDecision apply{{owner, 2, 1, 11, 0, 1}, SharedTransactionAction::Adopt};
  require(session.decideSharedTransaction(apply).outcome == Outcome::Queued, "Queue the private project revision");
  require(session.refreshChannelsWhileParked(diagnostic),
          "Refresh pending Project channels after publication takes the candidate");
  block();
  const auto state = session.sharedTransactionSnapshot({owner});
  require(state.project == 2 && state.receipts.back().outcome == Outcome::Applied,
          "The entire private project applies before its first notes");
  require(session.controlShared({owner, 1, 2, 0, SharedHarness::Kind::PLAY}).code == SharedHarness::Result::READY,
          "Use the existing Play entry point for a private project");
  block();
  block();
  const auto *sample = Loader::csoundGetSpout(cs.get());
  require(sample && std::abs(sample[32] - 0.5) < 1e-9 && std::abs(sample[33] - 0.5185) < 1e-9,
          "Private occurrences keep authored fractional p1 and independent controls in one Csound instance");
  auto changed = bundle();
  changed.definitions.front().body = "aVoice = 2 * gk_blueMachineControl0\nouts aVoice,aVoice\n";
  changed.occurrences.front().controls.front().value = 0.25;
  changed.occurrences.push_back({0, 23, 0, 1, {{17, 0.3, SharedPrivateCurve::Step, {}}}});
  changed.events.push_back({7, 31, 2});
  auto changedBindings = layout->preparePrivate(cs.get(), std::move(changed));
  require(changedBindings.has_value(), "Prepare compatible controls and inactive Clip resources");
  auto changedWrites = layout->preparePrivateControlWrites(*changedBindings);
  require(changedWrites && !changedWrites->empty(), "Prepare old physical control fan-out");
  SharedTransactionStage edit;
  edit.purpose = SharedTransactionPurpose::Project;
  edit.header = {owner, 3, 2, 12, 1, 2};
  auto clip = RuntimeScoreClip{7, 4, true, {event(31, 0, 3, 0)}};
  clip.trackKey = 7;
  clip.events.front().pfields[0] = 9.5;
  edit.score = SharedHarness::candidate({event(21, 0, .5, 0), event(22, 0, .5, 0)}, {7, 7}, {clip});
  edit.score.score.events[0].pfields[0] = 9.125;
  edit.score.score.events[1].pfields[0] = 9.375;
  edit.score.score.revision = 3;
  edit.score.score.expectedAppliedRevision = 2;
  require(session.stageSharedTransaction(std::move(edit), std::move(*changedBindings),
                                         std::move(*changedWrites)).outcome == Outcome::Staged,
          "Stage a change without touching the sounding instances");
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - 0.5) < 1e-9, "Stage preserves active controls");
  require(session.decideSharedTransaction({{owner, 4, 2, 12, 1, 2}}).outcome == Outcome::Queued,
          "Queue private Apply");
  block();
  require(session.sharedTransactionSnapshot({owner}).voiceCount == 2 &&
              std::abs(Loader::csoundGetSpout(cs.get())[32] - 0.625) < 1e-9,
          "Apply writes compatible controls to older code and keeps its exact voices sounding");
  RuntimeScoreSharedControl launch{owner, 2, 3, 1, SharedHarness::Kind::RESERVE};
  launch.prepared = true;
  launch.changes = {{7, {SharedHarness::Source::CLIP, 7}}};
  require(session.controlShared(launch).code == SharedHarness::Result::RESERVED,
          "Reserve the private Clip through the existing launcher");
  block();
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - 0.6) < 1e-9,
          "The accepted Clip crossing uses the accepted body and releases the outgoing exact Score voices");

  auto phrase = bundle();
  phrase.occurrences.resize(1);
  phrase.events[1].occurrence = 0;
  auto phraseBindings = layout->preparePrivate(cs.get(), std::move(phrase));
  require(phraseBindings.has_value(), "Prepare two preview attacks on the same occurrence");
  const auto project = session.sharedTransactionSnapshot({owner});
  SharedTransactionStage preview;
  preview.header = {owner, 5, 3, 13, project.run, project.project};
  preview.startBeat = 0;
  preview.endBeat = .5;
  preview.score = SharedHarness::candidate({event(21, 0, .5, 0), event(22, .02, .5, 0)}, {7, 7}, {});
  preview.score.score.revision = 13;
  preview.score.score.expectedAppliedRevision = 0;
  require(session.stageSharedTransaction(std::move(preview), std::move(*phraseBindings)).outcome ==
              Outcome::Staged, "Stage isolated preview");
  require(session.decideSharedTransaction({{owner, 6, 3, 13, project.run, project.project}}).outcome ==
              Outcome::Queued, "Queue the private preview");
  block();
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - .125) < 1e-9,
          "Only the first preview attack is sounding");
  const auto sounding = session.sharedTransactionSnapshot({owner});
  auto replacement = bundle();
  replacement.definitions.front().body = "aVoice = 3 * gk_blueMachineControl0\nouts aVoice, aVoice\n";
  replacement.occurrences.resize(1);
  replacement.events.resize(1);
  auto replacementBindings = layout->preparePrivate(cs.get(), std::move(replacement));
  require(replacementBindings.has_value(), "Prepare the new sound without changing the active preview");
  auto rebindings = layout->preparePrivateRebindings(*replacementBindings);
  require(!rebindings.empty(), "Match the held and pending occurrence's owner, route and control schema");
  SharedTransactionStage definition;
  definition.purpose = SharedTransactionPurpose::Apply;
  definition.header = {owner, 7, 4, 14, sounding.run, sounding.project};
  definition.score = SharedHarness::candidate({event(21, 0, 1, 0)}, {7}, {});
  definition.score.score.revision = sounding.project + 1;
  definition.score.score.expectedAppliedRevision = sounding.project;
  require(session.stageSharedTransaction(std::move(definition), std::move(*replacementBindings),
              {}, std::move(rebindings)).outcome == Outcome::Staged, "Stage definition-only Apply");
  require(session.decideSharedTransaction({{owner, 8, 4, 14, sounding.run, sounding.project}}).outcome ==
              Outcome::Queued, "Queue definition-only Apply");
  block();
  const auto edited = session.sharedTransactionSnapshot({owner});
  require(edited.run == sounding.run && edited.project == sounding.project &&
              edited.mode == SharedTransactionMode::Audition && edited.voiceCount == 1 &&
              std::abs(Loader::csoundGetSpout(cs.get())[32] - .125) < 1e-9,
          "Apply preserves the audition clock and first exact activation");
  for (unsigned i = 0; i < 20; ++i) block();
  require(session.sharedTransactionSnapshot({owner}).voiceCount == 2 &&
              std::abs(Loader::csoundGetSpout(cs.get())[32] - .5) < 1e-9,
          "The second preview attack uses the new code with the same occurrence and old held voice");

  const auto stageControl = [&](uint64_t command, uint64_t epoch, SharedPrivateValue value) {
    const auto state = session.sharedTransactionSnapshot({owner});
    SharedTransactionStage controls;
    controls.purpose = SharedTransactionPurpose::Apply;
    controls.header = {owner, command, epoch, 100 + command, state.run, state.project};
    const auto transaction = controls.header;
    controls.score = SharedHarness::candidate({}, {}, {});
    controls.score.score.revision = state.project + 1;
    controls.score.score.expectedAppliedRevision = state.project;
    controls.privateValues.push_back(std::move(value));
    auto writes = layout->preparePrivateControlWrites({}, controls.privateValues);
    require(writes && !writes->empty(), "Prepare explicit writes for the two sounding preview attacks");
    require(session.stageSharedTransaction(std::move(controls), {}, std::move(*writes)).outcome ==
                Outcome::Staged, "Stage a private control edit");
    return transaction;
  };
  const auto enact = [&](SharedTransactionHeader transaction, SharedTransactionAction action) {
    ++transaction.command;
    const auto changed = session.decideSharedTransaction({transaction, action});
    require(changed.outcome == Outcome::Queued ||
                (action == SharedTransactionAction::Cancel && changed.outcome == Outcome::Cancelled),
            "Decide the private control transaction");
    block();
  };
  const auto replacementCurve = SharedPrivateControl{
      17, 0.2, SharedPrivateCurve::Linear, {{0, 0.2}, {1, 0.7}}};
  const auto cancelled = stageControl(9, 5, {11, 17, 0.2, replacementCurve});
  enact(cancelled, SharedTransactionAction::Cancel);
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - .5) < 1e-9,
          "Cancelling the control edit leaves both sounding values intact");

  auto automation = stageControl(11, 6, {11, 17, 0.2, replacementCurve});
  enact(automation, SharedTransactionAction::Adopt);
  const auto beforeManual = Loader::csoundGetSpout(cs.get())[32];
  require(session.sharedTransactionSnapshot({owner}).run == sounding.run &&
              session.sharedTransactionSnapshot({owner}).voiceCount == 2 &&
              beforeManual > .84 && beforeManual < .88,
          "Both attacks read the accepted curve at their current occurrence phase without restarting");
  enact(stageControl(13, 7, {11, 17, .45, std::nullopt}), SharedTransactionAction::Adopt);
  const auto afterManual = Loader::csoundGetSpout(cs.get())[32];
  require(afterManual > beforeManual && afterManual < .9,
          "The enabled curve takes precedence over a manual scalar update");

  enact(stageControl(15, 8, {11, 17, .1, SharedPrivateControl{
      17, .1, SharedPrivateCurve::Linear, {}}}), SharedTransactionAction::Adopt);
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - .4) < 1e-9,
          "Disabling the curve updates both held voices");
  enact(stageControl(17, 9, {11, 17, .15, std::nullopt}), SharedTransactionAction::Adopt);
  require(std::abs(Loader::csoundGetSpout(cs.get())[32] - .6) < 1e-9,
          "A scalar update becomes audible again once automation is disabled");
  session.finish();
}

void testSharedOrchestraOwnersAndTrackOverlay(bool validOriginal) {
  using Loader = CsoundLoader;
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  if (!Loader::load() || !Loader::initialize() || !Loader::scoreHostApi())
    return;
  std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2 3
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-cold 2 80 81 95
;@blue-live-orchestra-source 3 96 97 111
)";
  const auto addSource = [&](uint32_t address, const char *level) {
    orc += "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix) +
        "aVoice = " + level + "\noutc aVoice, aVoice\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  };
  addSource(64, "0.125");
  addSource(80, "0");
  addSource(96, "0.25");
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0,
          "Could not start the stock Orchestra layout for the shared owner probe");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "The shared owner probe did not qualify the running layout");

  SharedHarness run(48000, 64);
  run.host.zeroTailRelease = true;
  OrchestraRevisionPublication publication(owner.sessionId, owner.generation, [&](const auto &intent) {
    return layout->prepare(cs.get(), intent);
  }, [&](uint32_t address) { layout->releaseReservation(address, false); });
  run.session.bindOrchestraLayout(layout);
  run.session.bindOrchestraPublication(&publication);
  uint64_t requestId = 0;
  const auto edit = [&](std::vector<OrchestraRevisionOperation> operations) {
    OrchestraRevisionRequest intent;
    intent.sessionId = owner.sessionId;
    intent.generation = owner.generation;
    intent.requestId = ++requestId;
    const OrchestraFences fence{run.session.orchestraScoreFence(), 0};
    intent.scoreRevision = fence.score;
    intent.baseRevision = publication.status(fence).appliedRevision;
    intent.desiredRevision = intent.baseRevision + 1;
    intent.operations = std::move(operations);
    require(publication.prepare(intent, fence).outcome == OrchestraOutcome::Pending,
            "A structural edit did not enter private preparation");
    auto result = publication.inspect(intent, fence);
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
    while (result.outcome == OrchestraOutcome::Pending && std::chrono::steady_clock::now() < deadline) {
      std::this_thread::yield();
      result = publication.inspect(intent, fence);
    }
    require(result.outcome == OrchestraOutcome::Ready &&
                publication.submit(intent, fence).outcome == OrchestraOutcome::Submitted,
            "A structural edit could not reach the next control block");
    return intent;
  };
  const auto receipt = [&](const OrchestraRevisionRequest &intent) {
    publication.completeBlock(true);
    return publication.inspect(intent, {run.session.orchestraScoreFence(), 0});
  };
  const auto step = 64.0 / 48000;
  auto assigned = event(1, 0, step / 2, 10);
  assigned.pfields[0] = 1.25;
  assigned.trackTarget = RuntimeScoreTrackTarget{1.25, true};
  auto later = assigned;
  later.key = 2;
  later.startBeat = 2 * step;
  later.endBeat = 2.5 * step;
  later.pfields[1] = later.startBeat;
  if (!validOriginal) later.trackTarget->originalP1 = 0;
  auto fixed = event(3, 2 * step, 2.5 * step, 20);
  fixed.pfields[0] = 3;
  auto another = event(4, 0, step / 2, 30);
  another.pfields[0] = 3;
  auto score = SharedHarness::candidate({}, {},
      {{20, 4 * step, true, {assigned, later, fixed}, 0, 7}, {21, 4 * step, true, {another}, 0, 8}});
  score.trackInstrumentTargets = {{7, 2}};
  require(run.session.publishShared(score).code == Result::READY, "Stage the original Track bindings");
  run.step();
  const auto body = "aVoice = 0.5\noutc aVoice, aVoice";
  std::optional<OrchestraRevisionRequest> initial;
  if (!validOriginal)
    initial = edit({{OrchestraOperationKind::Install, 2, 2, 0, 1, 2, body}});
  auto start = run.command(1, Kind::RESERVE);
  start.prepared = true;
  start.changes = {{7, {Source::CLIP, 20}}};
  require(run.session.controlShared(start).code == Result::RESERVED, "Queue the first clip");
  run.step();
  if (initial)
    require(receipt(*initial).outcome == OrchestraOutcome::Applied, "The initial Track instrument did not install");
  const auto firstTarget = validOriginal ? 1.25 : 2.25;
  require(run.host.instruments == std::vector<double>{firstTarget}, "The first attack must use its available binding");
  run.step();
  const auto add = edit({{OrchestraOperationKind::Install, 2, 2, initial ? 2u : 0u, 2, 2, body}});
  run.step();
  require(receipt(add).outcome == OrchestraOutcome::Applied &&
              run.host.instruments == std::vector<double>{firstTarget, 2.25, 3},
          "The next note in the same Clip cycle uses the new Track instrument, preserving explicit p1");
  run.step();
  const auto clear = edit({{OrchestraOperationKind::Withdraw, 2, 2}});
  run.step();
  const auto cleared = receipt(clear);
  if (validOriginal) {
    require(cleared.outcome == OrchestraOutcome::Applied && run.host.instruments.back() == 1.25,
            "Clear at wrap returns directly to the original fractional p1");
  } else {
    require(cleared.outcome == OrchestraOutcome::Unsupported &&
                cleared.detail.find("unresolved original instrument") != std::string::npos &&
                run.host.instruments.back() == 2.25,
            "An unsafe Clear must retain the Track instrument and explain its unresolved target");
  }
  auto changing = run.command(2, Kind::RESERVE);
  changing.prepared = true;
  changing.changes = {{7, {Source::STOPPED, 0}}, {8, {Source::CLIP, 21}}};
  require(run.session.controlShared(changing).code == Result::RESERVED, "Queue a Clip with a retiring target");
  const auto withdraw = edit({{OrchestraOperationKind::Withdraw, 3, 3}});
  run.step();
  require(receipt(withdraw).outcome == OrchestraOutcome::Applied &&
              run.session.controlShared(changing).code == Result::REJECTED &&
              run.view().tracks.front().source.kind == Source::CLIP,
          "A retiring target refuses a whole queued launch and preserves an unrelated Clip");
  // Model the retiring owner's last sounding note at the top of the bank.
  // Do not poll or submit a second edit in the gap after it releases.
  const auto last = layout->binding(3)->last;
  layout->hold(3, last);
  const auto replacement = edit({{OrchestraOperationKind::Install, 3, 40001, 0, 1, 3, body}});
  for (unsigned block = 0; block < 7; ++block) {
    run.step();
    require(!publication.changingBlock() && publication.completeBlock(true) == 0 &&
                !layout->acceptsOwner(3, 40001),
            "The occupied higher address must postpone the new owner without changing the block");
  }
  layout->retire(3, last);
  const auto releasedFrame = run.now;
  run.step();
  const auto installed = receipt(replacement);
  require(installed.outcome == OrchestraOutcome::Applied && installed.frame == releasedFrame &&
              installed.requestId == replacement.requestId && layout->acceptsOwner(3, 40001),
          "The prepared owner must take the first ordered block after release");
  changing = run.command(3, Kind::RESERVE);
  changing.prepared = true;
  changing.changes = {{8, {Source::CLIP, 21}}};
  require(run.session.controlShared(changing).code == Result::RESERVED,
          "Requeue the previous owner's Clip following reuse of its number");
  run.step();
  require(run.session.controlShared(changing).code == Result::REJECTED,
          "Numeric reuse must not redirect an already prepared Clip to a new owner");
  run.session.finish();
  discardScoreHost(cs.get());
}

void testSharedRetriesScoreAfterOrchestraBindingChange() {
  FakeHost host;
  const auto api = host.api();
  std::unique_ptr<StockOrchestraRevision> layout;
  std::string orc = ";@blue-live-orchestra-v1\n;@blue-live-orchestra-source 1 64 65 79\ninstr 64\n";
  orc += std::string(OrchestraVoicePrefix) + "aTone = 0.125\noutc aTone, aTone\n" +
      std::string(OrchestraVoiceSuffix) + "endin\n";
  require(StockOrchestraRevision::readStartup(orc, layout) == StockOrchestraRevision::Declaration::Valid,
          "Could not load the owner map for the revision retry");
  double level = 1;
  bool changeOwner = false;
  RuntimeScoreSession session(owner, 48000, 64, reinterpret_cast<csound::CSOUND *>(&host), api,
      [&](const std::string &) {
        if (changeOwner) {
          changeOwner = false;
          require(layout->adoptOwnerChange({0, 0, 1, 1, 0}, 0),
                  "Could not withdraw the owner during candidate preparation");
        }
        return &level;
      }, {}, false, true);
  session.bindOrchestraLayout(layout.get());
  require(session.prepareHost(), "Could not prepare the fake shared event host");
  auto score = SharedHarness::candidate({}, {}, {});
  require(session.publishShared(score).code == SharedHarness::Result::READY,
          "Could not publish the initial Score");
  require(session.boundary() == RuntimeScoreSession::Boundary::Continue,
          "Could not install the initial Score");
  session.didPerformBlock();
  score.score.revision = 2;
  score.score.expectedAppliedRevision = 1;
  score.score.fixedChannels.emplace_back("level", .5);
  changeOwner = true;
  const auto stale = session.publishShared(score);
  require(stale.code == SharedHarness::Result::STALE &&
              stale.reason == RuntimeScoreSharedReason::STALE_REVISION && level == 1,
          "A concurrent owner change must leave the candidate retryable and uninstalled");
  require(session.publishShared(score).code == SharedHarness::Result::READY,
          "The identical Score must be retryable after a binding change");
  require(session.boundary() == RuntimeScoreSession::Boundary::Continue && level == .5,
          "The retried Score must install its original control update");
}

enum class StartupFailure { LaterVoice, FirstVoice, Helper };

void testSharedDistinguishesInitializationFailures(StartupFailure failure) {
  using Loader = CsoundLoader;
  if (!Loader::load() || !Loader::initialize() || !Loader::scoreHostApi())
    return;

  std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-source 2 80 81 95
;@blue-live-orchestra-helper 3 96
)";
  orc += "instr 96\n";
  if (failure == StartupFailure::Helper)
    orc += "aTone vco2 0.125, 220, 2\noutc aTone, aTone\n";
  orc += "endin\n";
  for (const auto address : {64, 80})
    orc += "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix) +
        "aTone = p5\noutc aTone, aTone\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0,
          "Could not start the stock Orchestra for an initialization failure");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "The initialization test needs a qualified startup program");
  Loader::csoundEventString(cs.get(), "f 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start Csound performance");
  auto *api = Loader::scoreHostApi();
  OrchestraRevisionPublication publication(owner.sessionId, owner.generation, [&](const auto &intent) {
    return layout->prepare(cs.get(), intent);
  }, [&](uint32_t address) { layout->releaseReservation(address, false); });
  RuntimeScoreSession session(owner, 48000, 64, cs.get(), *api, {}, {}, false, true);
  session.bindOrchestraLayout(layout);
  session.bindOrchestraPublication(&publication);
  require(session.prepareHost(), "Could not prepare the stock event host");
  const auto beat = 64.0 / 48000;
  auto synth = [&](uint64_t key, double p1, double start, double end, double amplitude, double mode) {
    return RuntimeScoreEvent{key, start, end, {p1, start, end - start, 220, amplitude, mode}};
  };
  const auto badBeat = failure == StartupFailure::FirstVoice ? 0.0 : 3 * beat;
  auto score = SharedHarness::candidate({
    synth(1, 1.25, 0, 12 * beat, .125, 0),
    synth(2, 2.25, badBeat, badBeat + beat, .25, 2),
    synth(3, 2.5, badBeat, badBeat + beat, .25, 2),
    synth(4, 2.25, 5 * beat, 6 * beat, .25, 0),
    synth(5, 2.25, 8 * beat, 9 * beat, .25, 0),
  }, {0, 0, 0, 0, 0}, {});
  require(session.publishShared(score).code == SharedHarness::Result::READY, "Could not stage the initialization test");
  uint64_t frame = 0;
  const auto step = [&](bool expectFault = false) {
    require(session.boundary(0, {session.orchestraScoreFence(), 0}, frame) == RuntimeScoreSession::Boundary::Continue,
            "A failed private initialization stopped the shared transport");
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Csound stopped at the private initialization error");
    session.didPerformBlock();
    require(session.hasHostFault() == expectFault,
            "A voice initialization failure and a helper startup failure must be distinguished");
    publication.completeBlock(true);
    frame += 64;
    return Loader::csoundGetSpout(cs.get())[0];
  };
  step();
  const OrchestraFences fence{1, 0};
  const auto edit = [&](uint64_t request, uint64_t base, std::string body) {
    OrchestraRevisionRequest intent;
    intent.sessionId = owner.sessionId;
    intent.generation = owner.generation;
    intent.requestId = request;
    intent.desiredRevision = base + 1;
    intent.baseRevision = base;
    intent.scoreRevision = fence.score;
    intent.ownerKey = intent.route = intent.target = 2;
    intent.definition = request;
    intent.source = std::move(body);
    require(publication.prepare(intent, fence).outcome == OrchestraOutcome::Pending, "Prepare a private edit");
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
    auto status = publication.inspect(intent, fence);
    while (status.outcome == OrchestraOutcome::Pending && std::chrono::steady_clock::now() < deadline) {
      std::this_thread::yield();
      status = publication.inspect(intent, fence);
    }
    require(status.outcome == OrchestraOutcome::Ready &&
                publication.submit(intent, fence).outcome == OrchestraOutcome::Submitted,
            "The private edit must compile and reach the shared boundary");
    return intent;
  };
  const auto badBody = "aTone vco2 p5, p4, p6\noutc aTone, aTone";
  if (failure == StartupFailure::FirstVoice) {
    const auto bad = edit(1, 0, badBody);
    require(step() == 0 && publication.inspect(bad, fence).outcome == OrchestraOutcome::Applied,
            "An idle block before Play must publish the valid compiled body");
  }
  RuntimeScoreSharedControl play{owner, 1, 1, session.sharedSnapshot({owner, 0}).runToken,
                                RuntimeScoreSharedKind::PLAY};
  require(session.controlShared(play).code == SharedHarness::Result::READY, "Could not queue Play");
  const auto startingFrame = frame;
  require(step(failure == StartupFailure::Helper) == .125, "Could not start the unrelated source");
  if (failure == StartupFailure::Helper) {
    session.finish();
    discardScoreHost(cs.get());
    return;
  }
  const auto playing = session.sharedSnapshot({owner, 0}).runToken;
  auto failedFrame = startingFrame;
  if (failure == StartupFailure::LaterVoice) {
    const auto bad = edit(1, 0, badBody);
    require(step() == .125 && publication.inspect(bad, fence).outcome == OrchestraOutcome::Applied,
            "A block without a new onset must publish the valid compiled body");
    require(step() == .125, "An unrelated block changed before the later failure");
    failedFrame = frame;
    require(step() == .125, "A pair of bad onsets must leave unrelated PCM intact");
  }
  const auto observed = publication.status(fence, 0);
  require(observed.appliedRevision == 2 && observed.initializationFailure &&
              observed.initializationFailure->sequence == 1 &&
              observed.initializationFailure->requestId == 1 &&
              observed.initializationFailure->target == 2 &&
              observed.initializationFailure->frame == failedFrame &&
              !publication.status(fence, 1).initializationFailure &&
              session.sharedSnapshot({owner, 0}).runToken == playing,
          "One exact failure report must accompany the local rollback without a transport restart");
  while (frame < startingFrame + 5 * 64)
    require(step() == .125, "A missed attack must not replay before the next scheduled note");
  require(step() == .375, "The next attack must sound the restored previous body");
  const auto fixed = edit(2, 2, "aTone = 0.5\noutc aTone, aTone");
  require(step() == .125 && publication.inspect(fixed, fence).outcome == OrchestraOutcome::Applied &&
              step() == .125 && step() == .625,
          "A corrected body can still be applied in the same run");
  session.finish();
  discardScoreHost(cs.get());
}

void testSharedRoundedHandoffAndReturn() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(44100, 64);
  auto score = SharedHarness::candidate({
      event(1, 0, 9, 10), event(2, 0, 9, 20), event(3, 0, 9, 30),
      event(4, 3.9999, 5, 40), event(5, 4, 5, 41), event(6, 4.0001, 5, 42),
      event(7, 4, 5, 45), event(8, 7.9999, 9, 80), event(9, 8, 9, 81), event(10, 8.0001, 9, 82),
    }, {7, 8, 0, 7, 7, 7, 8, 7, 7, 7},
    {{2, 5, true, {event(1, 0, 5, 60), event(2, 4, 5, 61)}, 0, 7}}, 120);
  score.score.events[0].pfields[0] = 1.75;
  score.score.events[1].pfields[0] = 1.75;
  score.score.events[2].pfields[0] = 1.25;
  // Order Score rows by their nominal onset, preserving authored ordinals.
  std::swap(score.score.events[5], score.score.events[6]);
  std::swap(score.scoreTrackKeys[5], score.scoreTrackKeys[6]);
  std::swap(score.scoreOrder[5], score.scoreOrder[6]);
  score.wireBytes = "initial validated payload";
  require(run.session.publishShared(score).code == Result::READY &&
          run.session.publishShared(score).code == Result::READY, "byte-identical publication retry returns admission");
  score.wireBytes = "different validated payload";
  require(run.session.publishShared(std::move(score)).reason == RuntimeScoreSharedReason::CONFLICT,
          "a reused revision cannot replace the accepted candidate");
  run.step();
  require(run.view().appliedRevision == 1 && run.host.tags.empty() &&
              run.session.mixerAutomationBeat() == 0,
          "prepared Shared host keeps the Mixer clock parked while audio frames advance");
  auto play = run.command(1, Kind::PLAY);
  require(run.session.controlShared(play).code == Result::READY, "Score starts from a parked token");
  run.step(); // The warm stream has already advanced one block.
  const auto token = run.view().runToken;
  require(token != 0 && run.view().scoreParticipating &&
          run.host.tags == std::vector<double>{10, 20, 30} &&
          run.host.instruments == std::vector<double>{1.75, 1.75, 1.25},
          "the numerical tie follows authored order with exact p1 and one warm origin");

  auto launch = run.reserve(2, 4, {{7, {Source::CLIP, 2}}});
  run.step();
  auto pending = run.view();
  require(pending.tracks[0].source.kind == Source::SCORE && pending.tracks[0].pending &&
          pending.tracks[0].pending->crossing->frame == 88192 + 64, "44.1 kHz bar rounds down on admission");
  require(run.session.controlShared(launch).crossing->frame == 88192 + 64, "identical retry returns captured crossing");
  launch.changes[0].source.instanceId = 3;
  require(run.session.controlShared(launch).reason == RuntimeScoreSharedReason::CONFLICT, "conflicting reuse is rejected");
  run.ready(3, 2);
  run.before(88192 + 64);
  require(run.host.releases.empty() && run.host.tags.size() == 3, "nothing changes before its rounded block");
  require(run.session.boundary() == RuntimeScoreSession::Boundary::Continue, "commit one shared block");
  require(run.view().tracks[0].source.kind == Source::SCORE, "unperformed change is not visible as effective");
  run.session.didPerformBlock();
  run.now += 64;
  const auto handoff = run.view();
  require(handoff.tracks[0].source.kind == Source::CLIP && handoff.tracks[1].source.kind == Source::SCORE,
          "one Track changes only after the block performs");
  require(run.host.releases == std::vector<uint32_t>{1} && run.host.states[2] == 1 && run.host.states[3] == 1,
          "same-instrument sibling and unscoped voices stay live while outgoing voice releases");
  require(run.host.tags.size() == 5 &&
      std::find(run.host.tags.begin(), run.host.tags.end(), 45) != run.host.tags.end() &&
      std::find(run.host.tags.begin(), run.host.tags.end(), 60) != run.host.tags.end(),
      "both sides of the rounded edge suppress the outgoing Track and preserve the incoming Clip and Score row");
  require(handoff.records.back().releases.size() == 1 && handoff.records.back().result.effective->frame == 88192 + 64,
          "post-perform evidence names the targeted release and effective frame");

  run.reserve(4, 8, {{7, {Source::SCORE, 0}}});
  run.ready(5, 4);
  run.before(176384 + 64);
  run.step();
  const auto returned = run.view();
  require(returned.runToken == token && returned.tracks[0].source.kind == Source::SCORE,
          "Return preserves the same musical run");
  require(std::find(run.host.tags.begin(), run.host.tags.end(), 61) == run.host.tags.end() &&
          std::count(run.host.tags.begin(), run.host.tags.end(), 80) == 1 &&
          std::count(run.host.tags.begin(), run.host.tags.end(), 81) == 1 &&
          std::count(run.host.tags.begin(), run.host.tags.end(), 82) == 1,
          "Return suppresses the rounded outgoing Clip onset and admits each adjacent Score onset once");
}

void testSharedFromStartResetsOnlyTheRequestedResidentClips() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({event(1, 0, 8, 1)}, {0},
      {{3, 4, true, {event(1, 0, 4, 3)}, 0, 7}, {4, 4, true, {event(1, 0, 4, 4)}, 0, 8}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage two resident Clips");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  run.reserve(2, 1, {{7, {Source::CLIP, 3}}});
  run.ready(3, 2);
  run.before(12);
  require(run.host.tags == std::vector<double>{1, 3}, "first Clip launches against Score");
  const auto scene = run.reserve(4, 2, {{7, {Source::CLIP, 3}}, {8, {Source::CLIP, 4}}});
  run.ready(5, 4);
  run.before(20);
  require(run.host.tags == std::vector<double>{1, 3, 3, 4} &&
          run.host.releases == std::vector<uint32_t>{2},
          "scene restarts the resident Clip on the new Track's boundary without touching Score");
  require(run.session.controlShared(scene).code == Result::APPLIED,
          "duplicate command returns the previously applied result");
  run.step();
  require(run.host.tags.size() == 4 && run.host.releases.size() == 1,
          "observing the same command does not start the scene again");
  run.reserve(6, 3, {{7, {Source::CLIP, 3}}, {8, {Source::CLIP, 4}}});
  run.ready(7, 6);
  run.before(28);
  require(run.host.tags == std::vector<double>{1, 3, 3, 4, 3, 4} && run.host.releases.size() == 3,
          "a fresh command retriggers the whole playing scene once");
}

void testSharedLegatoIncludesRoundedEntryBlock() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  for (const auto mode : {ClipLaunchMode::FromProject, ClipLaunchMode::FromClip}) {
    SharedHarness run(8, 2);
    const auto step = mode == ClipLaunchMode::FromClip ? 1.0 : 2.0;
    auto score = SharedHarness::candidate({event(1, 0, 8, 10)}, {8},
        {{3, 4, true, {event(1, 0, 4, 30)}, 0, 7},
         {4, 4, true, {event(1, step - 0.126, 3, 40), event(2, step - 0.125, 3, 41),
                       event(3, step, 3, 42), event(4, step + 0.124, 3, 43),
                       event(5, step + 0.125, 3, 44)}, 0, 7}});
    require(run.session.publishShared(std::move(score)).code == Result::READY, "stage legato neighbors");
    run.step();
    run.session.controlShared(run.command(1, Kind::PLAY));
    run.step();
    run.reserve(2, 1, {{7, {Source::CLIP, 3}}});
    run.ready(3, 2);
    run.before(12);
    run.reserve(4, 2, {{7, {Source::CLIP, 4}, mode}});
    run.ready(5, 4);
    run.before(18);
    run.step();
    require(run.host.tags == std::vector<double>{10, 30, 41, 42, 43},
            "both legato modes admit the complete nearest entry block exactly once");
    const auto phase = run.view().tracks.front().clipPhase;
    require(phase && phase->phaseFrames == step * 8 + 2 && phase->cycleFrames == 32,
            "post-perform phase includes the legato entry and the first rendered block");
    run.step();
    require(run.host.tags == std::vector<double>{10, 30, 41, 42, 43, 44},
            "the upper half-period tie belongs to the next block");
  }
}

void testSharedPendingFenceAtConsumption() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  for (bool direct : {false, true}) {
    for (bool late : {false, true}) {
      SharedHarness run(8, 2);
      auto score = SharedHarness::candidate({event(1, 0, 8, 10)}, {8},
          {{3, 8, true, {event(1, 0, 8, 30)}, 0, 7}});
      require(run.session.publishShared(std::move(score)).code == Result::READY, "stage guarded Stop");
      run.step();
      run.session.controlShared(run.command(1, Kind::PLAY));
      run.step();
      run.reserve(2, 1, {{7, {Source::CLIP, 3}}});
      run.ready(3, 2);
      run.before(12);
      run.reserve(4, 3, {{7, {Source::CLIP, 3}}});
      run.ready(5, 4);
      run.step();
      auto wrong = run.command(6, Kind::RESERVE);
      wrong.prepared = true;
      wrong.changes = {{8, {Source::STOPPED, 0}}};
      wrong.changes[0].expectedPending = 4;
      run.session.controlShared(wrong);
      run.step();
      require(run.session.controlShared(wrong).reason == RuntimeScoreSharedReason::STALE_SOURCE &&
              run.view().tracks[1].source.kind == Source::SCORE, "another Track cannot borrow a live pending ID");
      auto stop = run.command(7, direct ? Kind::STOP_CLIP : Kind::RESERVE);
      if (direct) {
        stop.expectedTrackKey = 7;
        stop.expectedClipInstance = 3;
        stop.expectedPending = 4;
      } else {
        stop.prepared = true;
        stop.changes = {{8, {Source::STOPPED, 0}}, {7, {Source::SCORE, 0}}};
        stop.changes.back().expectedPending = 4;
      }
      require(run.view().tracks[0].pending->commandId == 4, "observed retrigger awaiting crossing");
      if (late) run.before(28);
      const auto releases = run.host.releases.size();
      run.session.controlShared(stop);
      run.step();
      const auto reply = run.session.controlShared(stop);
      const auto view = run.view();
      if (late) {
        require(reply.code == Result::STALE && reply.reason == RuntimeScoreSharedReason::STALE_SOURCE &&
                view.tracks[0].source.instanceId == 3 && view.tracks[1].source.kind == Source::SCORE &&
                run.host.releases.size() == releases, "late Stop cannot silence a retrigger or another scene member");
      } else {
        require(reply.code == Result::APPLIED &&
                view.tracks[0].source.kind == (direct ? Source::STOPPED : Source::SCORE),
                "a current guarded Stop takes effect without waiting for the future crossing");
      }
      if (direct) stop.expectedPending = 0;
      else stop.changes.back().expectedPending = 0;
      require(run.session.controlShared(stop).reason == RuntimeScoreSharedReason::CONFLICT,
              "a retry cannot drop its precondition");
    }
  }
}

void testSharedStopAllClipsAndExpectedSource() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({event(1, 0, 8, 10), event(2, 0, 8, 20)}, {8, 9},
      {{3, 8, true, {event(1, 0, 8, 30)}, 0, 7},
       {4, 8, true, {event(1, 0, 8, 40)}, 0, 8},
       {5, 8, true, {event(1, 0, 8, 50)}, 0, 10}});
  score.trackKeys = {7, 8, 9, 10};
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage Stop All candidates");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  run.reserve(2, 1, {{7, {Source::CLIP, 3}}, {10, {Source::CLIP, 5}}});
  run.ready(3, 2);
  run.before(12);
  auto later = run.reserve(4, 4, {{7, {Source::SCORE, 0}}, {8, {Source::CLIP, 4}}, {9, {Source::STOPPED, 0}}});
  run.ready(5, 4);
  run.step();
  auto stopAll = run.command(6, Kind::STOP_ALL_CLIPS);
  stopAll.grid = RuntimeScoreSharedGrid::BEAT;
  require(run.session.controlShared(stopAll).code == Result::READY, "accept one scoped Stop All");
  run.step();
  const auto scheduled = run.view();
  require(scheduled.tracks[0].source.kind == Source::CLIP && scheduled.tracks[0].pending->commandId == 6 &&
          scheduled.tracks[1].source.kind == Source::SCORE && !scheduled.tracks[1].pending &&
          scheduled.tracks[2].pending->commandId == 4 && scheduled.tracks[3].pending->commandId == 6,
          "Stop All stages sounding Tracks and cancels only its scope through a mixed pending group");
  require(run.host.releases.empty(), "quantized Stop All waits for its common boundary");
  run.before(18);
  run.step();
  const auto stopped = run.view();
  require(stopped.tracks[0].source.kind == Source::STOPPED && stopped.tracks[1].source.kind == Source::SCORE &&
          stopped.tracks[3].source.kind == Source::STOPPED && stopped.scoreParticipating &&
          stopped.transport == RuntimeScoreWireTransport::PLAYING && stopped.runToken == scheduled.runToken,
          "Stop All leaves Follow Score and the launcher clock intact");
  require(stopped.records.back().result.identity == 6 && stopped.records.back().result.effective->frame == 18 &&
          stopped.records.back().result.members.size() == 2 &&
          run.host.releases == std::vector<uint32_t>{3, 4},
          "one applied Stop All record confirms both scoped releases at the same frame");
  run.before(36);
  require(run.session.controlShared(later).members.size() == 1 && run.view().tracks[2].source.kind == Source::STOPPED &&
          run.host.tags == std::vector<double>{10, 20, 30, 50}, "the mixed group's unrelated member still applies");

  auto stale = run.command(7, Kind::STOP_CLIP);
  stale.expectedTrackKey = 8;
  stale.expectedClipInstance = 4;
  run.session.controlShared(stale);
  run.step();
  require(run.session.controlShared(stale).reason == RuntimeScoreSharedReason::STALE_SOURCE &&
          run.host.states[1] == 1, "direct Clip Stop preserves an applied Score follower");
  auto launch = run.command(8, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{8, {Source::CLIP, 4}}};
  run.session.controlShared(launch);
  run.step();
  auto direct = run.command(9, Kind::STOP_CLIP);
  direct.expectedTrackKey = 8;
  direct.expectedClipInstance = 4;
  run.session.controlShared(direct);
  run.step();
  require(run.session.controlShared(direct).code == Result::APPLIED &&
          run.view().tracks[1].source.kind == Source::STOPPED && run.host.releases.back() == 5,
          "direct Clip Stop releases the exact applied Clip source");
}

void testSharedClipRetirementIsBoundedIndependently() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({}, {}, {{3, 8, true, {event(1, 0, 8, 30)}, 0, 7}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage synth-only ownership");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  require(run.view().retirement && run.view().retirement->throughCommandId == 0,
          "admission is separate from the retirement fence");
  run.step();
  const auto pending = run.view();
  require(pending.retirement->throughCommandId == 1 && pending.retirement->clips.size() == 1 &&
          pending.retirement->clips[0].instanceId == 3 && pending.retirement->clips[0].mediaRevision == 0,
          "pending synth-only bindings remain retained");
  run.ready(2, 1);
  run.step();
  require(run.view().retirement->clips.size() == 1, "one active synth-only binding is retained");
  run.session.controlShared(run.command(3, Kind::STOP));
  run.step();
  require(run.view().retirement->clips.size() == 1 && run.host.states[1] == 2,
          "warm Stop keeps the binding through its actual voice release");
  for (uint64_t id = 4; id < 44; ++id) {
    run.session.controlShared(run.command(id, Kind::STOP));
    run.step();
  }
  const auto overflow = run.view();
  require(overflow.overflow && overflow.retirement->clips.size() == 1 &&
          overflow.retirement->throughCommandId == 43, "evidence overflow does not retire a live release");
  run.host.states[1] = 3;
  run.step();
  require(run.view().retirement->clips.empty(), "actual deinit retires a binding even without a transport change");

  run.host.zeroTailRelease = true;
  uint64_t commandId = 44;
  for (uint64_t revision = 2; revision <= 46; ++revision) {
    const auto clipId = revision + 100;
    auto latest = SharedHarness::candidate({}, {}, {{clipId, 8, true, {event(1, 0, 8, 30)}, 0, 7}});
    latest.score.revision = revision;
    latest.score.expectedAppliedRevision = revision - 1;
    require(run.session.publishShared(std::move(latest)).code == Result::READY, "stage a fresh synth instance");
    run.step();
    auto fresh = run.command(commandId++, Kind::RESERVE);
    fresh.prepared = true;
    fresh.changes = {{7, {Source::CLIP, clipId}}};
    run.session.controlShared(fresh);
    run.step();
    const auto active = run.view();
    require(active.retirement->clips.size() == 1 && active.retirement->clips[0].instanceId == clipId,
            "many synth-only launches retain only the current instance");
    run.session.controlShared(run.command(commandId++, Kind::STOP));
    run.step();
    require(run.view().retirement->clips.empty(), "each fully released warm run retires all synth bindings");
  }
}

void testSharedClipRetainsTwoMediaRevisionsThroughWrap() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto reader = event(1, 0, 2, 0);
  reader.pfields.resize(12, 0);
  auto score = SharedHarness::candidate({}, {}, {{3, 2, true, {reader}, 0, 7, true}});
  score.readerEntries = {{3, 1, 5, 77, 0, 16, 0}};
  require(run.session.publishShared(score).code == Result::READY, "stage first media revision");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.step();
  require(run.view().retirement->clips.at(0).mediaRevision == 77, "record original reader revision");
  score.score.revision = 2;
  score.score.expectedAppliedRevision = 1;
  score.readerEntries[0].mediaRevision = 78;
  score.readerEntries[0].renderedEnd = 24;
  auto &edited = score.score.clips->front();
  edited.durationBeats = 3;
  edited.events.front().endBeat = 3;
  edited.events.front().pfields[2] = 3;
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage next loop's media revision");
  run.step();
  const auto published = run.view();
  const auto &held = published.retirement->clips;
  require(held.size() == 2 && held[0].mediaRevision == 77 && held[1].mediaRevision == 78,
          "one instance pins both the playing and next loop media");
  const auto oldPhase = published.tracks.front().clipPhase;
  require(published.appliedRevision == 2 && oldPhase && oldPhase->phaseFrames == 4 && oldPhase->cycleFrames == 16,
          "the phase keeps the sounding cycle length after publishing a duration edit");
  run.before(18);
  run.step();
  const auto newPhase = run.view().tracks.front().clipPhase;
  require(newPhase && newPhase->phaseFrames == 2 && newPhase->cycleFrames == 24,
          "the edited duration appears when the new cycle actually performs");
  require(run.host.states[1] == 2 && run.host.states[2] == 1 && run.view().retirement->clips.size() == 2,
          "after wrap, separate old releasing and new playing revisions remain pinned");
  run.host.states[1] = 3;
  run.step();
  const auto remaining = run.view().retirement->clips;
  require(remaining.size() == 1 && remaining[0].mediaRevision == 78,
          "acknowledging the old reader retires its revision alone");
}

void testSharedMissAndStaleParkedRun() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  const auto media = RuntimeScoreClip{9, 4, true, {event(1, 0, 4, 9)}, 0, 7};
  auto score = SharedHarness::candidate({event(1, 0, 8, 1)}, {7}, {media});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage shared candidate");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  const auto oldRun = run.view().runToken;
  const auto reserve = run.reserve(2, 1, {{7, {Source::CLIP, 9}}});
  run.before(12);
  require(run.session.controlShared(reserve).code == Result::MISSED &&
          run.host.tags == std::vector<double>{1} && run.host.releases.empty(),
          "a missed prep has visible result and keeps original Score voice untouched");
  auto late = run.command(3, Kind::READY);
  late.targetCommandId = 2;
  run.session.controlShared(run.command(4, Kind::STOP));
  run.step();
  require(run.view().runToken != oldRun && run.view().transport == RuntimeScoreWireTransport::STOPPED,
          "transport Stop retires the old token without closing the host");
  const auto parkedBeat = run.session.mixerAutomationBeat();
  const auto parkedFrame = run.view().frame;
  run.step();
  require(run.view().frame > parkedFrame && run.session.mixerAutomationBeat() == parkedBeat,
          "Shared transport Stop holds the Mixer position across continuing audio blocks");
  run.session.controlShared(run.command(5, Kind::PLAY));
  run.step();
  late.commandId = 6;
  run.session.controlShared(late);
  run.step();
  require(run.session.controlShared(late).reason == RuntimeScoreSharedReason::STALE_RUN,
          "a delayed ready is stale across warm Stop and Play with the same revision");
}

void testSharedRejectsVariableTempo() {
  SharedHarness run(8, 2);
  auto candidate = SharedHarness::candidate({}, {}, {});
  candidate.score.tempo.push_back({4, 75, false});
  require(run.session.publishShared(std::move(candidate)).code == SharedHarness::Result::REJECTED,
          "fixed-tempo Shared playback rejects variable-tempo native publications");
}

void testSharedWrapBudgetsOnlyIncomingStarts() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  constexpr auto starts = RUNTIME_SCORE_MAX_DUE_EVENTS;
  SharedHarness run(8, 2, 2 * starts);
  run.host.zeroTailRelease = true;
  std::vector<RuntimeScoreEvent> events;
  for (uint64_t i = 1; i <= starts; ++i) events.push_back(event(i, 0, 0.125, 1));
  for (uint64_t i = 1; i <= starts; ++i) events.push_back(event(starts + i, 1.9375, 2.0625, 2));
  auto candidate = SharedHarness::candidate(std::move(events), std::vector<uint32_t>(2 * starts, 7), {});
  candidate.score.loop = RuntimeScoreLoop{true, 0, 2.0625};
  require(run.session.publishShared(std::move(candidate)).code == Result::READY, "stage dense loop edges");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.before(18);
  require(run.host.tags.size() == starts, "only the first pass's head has scheduled");
  run.step();
  require(run.host.tags.size() == 2 * starts && std::count(run.host.tags.begin(), run.host.tags.end(), 2) == 0,
          "the discarded outgoing window leaves room for the incoming Score onsets at the wrap");
}

void testSharedUnscopedScoreLoopKeepsReleases() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  SharedHarness run(48000, 16);
  auto candidate = SharedHarness::candidate({event(1, 0, .02, 1)}, {0}, {});
  candidate.trackKeys.clear();
  candidate.score.loop = RuntimeScoreLoop{true, 0, .002};
  require(run.session.publishShared(std::move(candidate)).code == Result::READY,
          "Stage an unscoped Score without Tracks at the 16-sample profile");
  run.step();
  require(run.session.controlShared(run.command(1, Kind::PLAY)).code == Result::READY,
          "Start the unscoped Score in one native instance");
  run.before(112);
  require(run.host.actions == std::vector<int64_t>{1}, "The first loop onset occurs only once");
  run.step();
  require(run.host.actions == std::vector<int64_t>{1, -1, 2} &&
              run.host.states[1] == 2 && run.host.states[2] == 1,
          "Only the outgoing pass enters its release before the next pass attacks");
  run.before(208);
  run.step();
  require(run.host.actions == std::vector<int64_t>{1, -1, 2, -2, 3} &&
              run.host.states[1] == 2 && run.host.states[2] == 2 && run.host.states[3] == 1,
          "Repeated wraps preserve both old release tails and the new activation");
  require(run.session.controlShared(run.command(2, Kind::STOP)).code == Result::READY,
          "Stop the loop without replacing the performance");
  run.step();
  require(run.host.actions.back() == -3 && run.host.releases == std::vector<uint32_t>{1, 2, 3},
          "Stop releases the current activation once and leaves existing releases alone");
}

void testSharedLoopHalfBlockRelease() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  SharedHarness run(44100, 16);
  auto note = event(1, 1.12, 1.20, 1);
  note.pfields[2] = 0.08;
  auto score = SharedHarness::candidate({note}, {0}, {});
  score.trackKeys.clear();
  score.score.loop = RuntimeScoreLoop{true, 0, 4};
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage four-second loop");
  constexpr uint64_t origin = 2560;
  run.before(origin);
  require(run.session.controlShared(run.command(1, Kind::PLAY)).code == Result::READY, "play after warmup");
  // On pass three the disk reference maps frame 402192 to 9.12 seconds.
  // Its 9.2-second endpoint falls just below the half-block rounding threshold.
  run.before(origin + 402192);
  run.step();
  require(run.host.audibleStarts.size() == 3 && run.host.audibleStarts.back() == 9.12 &&
              run.host.lastScheduledDuration == 3520.0 / 44100,
          "the looped note must end at stream frame 408272 on every platform");
}

void testSharedEditedClipWrapBudget() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  constexpr auto maxStarts = RUNTIME_SCORE_MAX_DUE_EVENTS;

  const auto check = [](uint32_t outgoingSize, uint32_t incomingSize, uint32_t capacity, bool accept) {
    SharedHarness run(48000, 64, capacity);
    run.host.zeroTailRelease = true;
    constexpr uint64_t wrap = 24064; // Clip launches at frame 64 and lasts 24,000 frames.
    const double lastOnset = 23984.0 / 24000.0;
    RuntimeScoreClip clip{3, 1, true, {}, 0, 7};
    for (uint32_t i = 0; i < outgoingSize; ++i)
      clip.events.push_back(event(i + 1, lastOnset, 1, 1));
    auto score = SharedHarness::candidate({}, {}, {clip}, 120);
    require(run.session.publishShared(score).code == Result::READY, "stage old Clip with late onsets");
    run.step();
    auto launch = run.command(1, Kind::RESERVE);
    launch.prepared = true;
    launch.changes = {{7, {Source::CLIP, 3}}};
    require(run.session.controlShared(launch).code == Result::RESERVED, "launch the old Clip");
    run.step();

    auto &edited = score.score.clips->front();
    edited.events.clear();
    for (uint32_t i = 0; i < incomingSize; ++i)
      edited.events.push_back(event(i + 1, 0, 0.25, 2));
    score.score.revision = 2;
    score.score.expectedAppliedRevision = 1;
    require(run.session.publishShared(score).code == Result::READY, "stage the loop transition");
    run.step();
    if (!accept) {
      const auto rejected = run.session.publishShared(score);
      require(rejected.code == Result::REJECTED && rejected.reason == RuntimeScoreSharedReason::CAPACITY,
              "reject excess old and new starts or held voices before changing the audible revision");
    }
    require(run.view().appliedRevision == (accept ? 2u : 1u), "the rejected edit never replaces the old revision");
    run.before(wrap);
    require(run.host.tags.empty(), "the old late onsets round into the transition block");
    run.step();
    std::vector<double> expected(outgoingSize, 1);
    if (accept) expected.insert(expected.end(), incomingSize, 2);
    require(run.host.tags == expected,
            "the loop continues, with the edited head sounding only when its transition fits");
    if (!accept) {
      run.before(wrap + 24000);
      run.step();
      require(run.host.tags == std::vector<double>(2 * outgoingSize, 1), "the original Clip keeps looping");
    }
  };
  check(40, 40, 256, false);
  check(maxStarts / 2, maxStarts / 2, 256, true);
  check(4, 4, 6, false); // Both cycles fit alone. Old voice records still count at the wrap.
}

void testSharedStockScoreClock() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Boundary = RuntimeScoreSession::Boundary;
  for (const bool bounded : {false, true}) {
    SharedHarness run(48000, 64, 32, true);
    auto score = SharedHarness::candidate({}, {}, {}, 120);
    score.trackKeys.clear();
    score.score.endBeat = bounded ? 3 : 2;
    require(run.session.publishShared(std::move(score)).code == Result::READY, "stage an intact stock Score");
    require(run.session.boundary() == Boundary::WaitForScore, "a parked stock Score waits for Play");
    auto play = run.command(1, Kind::PLAY);
    play.positionBeat = 2;
    require(run.session.controlShared(play).code == Result::READY, "play at a nonzero stock Score beat");
    run.before(24000);
    require(run.view().beat == 3, "the cursor tracks the open-ended or bounded stock Score");

    require(run.session.controlShared(run.command(2, Kind::PAUSE)).code == Result::READY &&
                run.session.boundary() == Boundary::WaitForScore &&
                run.view().transport == RuntimeScoreWireTransport::PAUSED &&
                run.view().beat == 3 && run.view().frame == 24000,
            "Pause leaves Csound and the cursor at the same position");
    require(run.session.controlShared(run.command(3, Kind::RESUME)).code == Result::READY,
            "resume the stock Score");
    run.before(48000);
    require(run.view().beat == (bounded ? 3 : 4) && run.view().transport == RuntimeScoreWireTransport::PLAYING,
            "Resume advances an open-ended cursor while Csound owns natural completion");
  }
}

void testSharedFinishResolvesQueuedControls() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  SharedHarness run(8, 2);
  require(run.session.publishShared(SharedHarness::candidate({}, {}, {})).code == Result::READY,
          "stage the candidate before host teardown");
  run.step();
  auto play = run.command(1, Kind::PLAY);
  require(run.session.controlShared(play).code == Result::READY, "queue a control before host teardown");
  run.session.finish(true);
  const auto terminal = run.view();
  require(terminal.readiness == RuntimeScoreSharedReadiness::HOST_FAULT && terminal.results.size() == 1 &&
          terminal.results.front().identity == play.commandId && terminal.results.front().code == Result::STALE &&
          run.session.controlShared(play).reason == RuntimeScoreSharedReason::STALE_OWNER,
          "a shutdown before the next block resolves controls that never took effect");
}

void testSharedSourcePublicationLosesToStopAndScheduleChange() {
  using Result = SharedHarness::Result;
  using Kind = SharedHarness::Kind;
  using Outcome = OrchestraOutcome;
  SharedHarness run(8, 2);
  require(run.session.publishShared(SharedHarness::candidate({}, {}, {})).code == Result::READY,
          "Stage the shared Score before preparing a source revision");
  run.step();
  require(run.session.controlShared(run.command(1, Kind::PLAY)).code == Result::READY,
          "Queue the shared Score before attempting a same-block Stop");
  run.step();
  unsigned retired = 0;
  OrchestraRevisionPublication source(owner.sessionId, owner.generation,
      [](const auto &) { return OrchestraPreparation{Outcome::Ready, 65, {}}; },
      [&](uint32_t address) {
        require(address == 65, "The prior source reservation retired the wrong address");
        ++retired;
      });
  run.session.bindOrchestraPublication(&source);
  const OrchestraFences fence{1, 0};
  OrchestraRevisionRequest intent;
  intent.sessionId = owner.sessionId;
  intent.generation = owner.generation;
  intent.requestId = intent.desiredRevision = intent.definition = 1;
  intent.scoreRevision = 1;
  intent.ownerKey = intent.route = intent.target = 1;
  intent.source = "aSignal = p4\noutc aSignal, aSignal";
  const auto prepare = [&] {
    require(source.prepare(intent, fence).outcome == Outcome::Pending, "Amend the private definition");
    source.joinCompiler();
    require(source.submit(intent, fence).outcome == Outcome::Submitted, "Queue the prepared definition");
  };
  prepare();
  require(run.session.controlShared(run.command(2, Kind::STOP)).code == Result::READY,
          "Queue Stop in the same block as the prepared body");
  run.step();
  require(source.inspect(intent, fence).outcome == Outcome::Cancelled &&
              source.completeBlock(true) == 0 && retired == 1,
          "Stop cancels a private source before a coincident claim");

  ++intent.requestId;
  prepare();
  auto next = SharedHarness::candidate({}, {}, {});
  next.score.revision = 2;
  next.score.expectedAppliedRevision = 1;
  require(run.session.publishShared(std::move(next)).code == Result::READY,
          "Queue a conflicting Score revision in the same block");
  run.step();
  require(source.inspect(intent, {2, 0}).outcome == Outcome::Stale &&
              source.completeBlock(true) == 0 && retired == 2,
          "A competing Score publication invalidates the prior private body fence");
}

void testSharedPauseResumesClipAtFrozenPhase() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  run.host.zeroTailRelease = true;
  auto reader = event(1, 0, 2, 7);
  reader.pfields.resize(12, 0);
  auto candidate = SharedHarness::candidate({}, {}, {{3, 2, true, {reader}, 0, 7, true}});
  candidate.readerEntries = {{3, 1, 5, 77, 0, 16, 0}};
  require(run.session.publishShared(std::move(candidate)).code == Result::READY, "stage a Clips-only loop");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.before(6);
  const auto playing = run.view().tracks.front().clipPhase;
  require(playing && playing->phaseFrames == 4 && playing->cycleFrames == 16,
          "the loop reports elapsed frames from its launch after Csound performs");
  run.session.controlShared(run.command(2, Kind::PAUSE));
  run.step();
  const auto paused = run.view();
  require(paused.transport == RuntimeScoreWireTransport::PAUSED && paused.tracks.front().source.instanceId == 3 &&
          run.host.releases == std::vector<uint32_t>{1}, "Pause releases the voice and retains the Clip source");
  const auto pausedPhase = paused.tracks.front().clipPhase;
  require(pausedPhase && pausedPhase->phaseFrames == playing->phaseFrames && pausedPhase->cycleFrames == 16,
          "Pause keeps the current cycle phase");
  run.before(24);
  const auto held = run.view();
  require(held.beat == paused.beat && run.host.tags == std::vector<double>{7},
          "the paused reader schedules nothing while the mixer keeps running");
  require(held.tracks.front().clipPhase && held.tracks.front().clipPhase->phaseFrames == pausedPhase->phaseFrames,
          "post-perform snapshots keep the phase frozen as device frames advance");
  run.session.controlShared(run.command(3, Kind::RESUME));
  run.step();
  require(run.host.tags == std::vector<double>{7, 7} && run.host.lastReaderOffset == 0.5 &&
          run.host.lastReaderDuration == 1.5, "Resume restarts the reader at the exact frozen offset");
  const auto resumed = run.view().tracks.front().clipPhase;
  require(resumed && resumed->phaseFrames == 6 && resumed->cycleFrames == 16,
          "Resume advances by the newly performed block");
  run.before(36);
  require(run.host.tags.size() == 2, "the loop's next wrap is shifted by the paused duration");
  run.step();
  require(run.host.tags.size() == 3 && run.host.lastReaderOffset == 0,
          "the next captured cycle returns to the start of the recording");
  const auto wrapped = run.view().tracks.front().clipPhase;
  require(wrapped && wrapped->phaseFrames == 2 && wrapped->cycleFrames == 16,
          "the performed wrap resets the phase before counting the new block");
  run.session.controlShared(run.command(4, Kind::STOP));
  run.step();
  require(!run.view().tracks.front().clipPhase, "Stop clears the phase");
}

void testSharedResumeAtRoundedClipWrap() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2, 2);
  auto reader = event(1, 0, 2.0625, 7);
  reader.pfields.resize(12, 0);
  auto candidate = SharedHarness::candidate({}, {}, {{3, 2.0625, true, {reader}, 0, 7, true}});
  candidate.readerEntries = {{3, 1, 5, 77, 0, 17, 0}};
  require(run.session.publishShared(std::move(candidate)).code == Result::READY, "stage a fractional Clip wrap");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.before(18);
  run.session.controlShared(run.command(2, Kind::PAUSE));
  run.step();
  require(run.host.releases == std::vector<uint32_t>{1} && run.host.states[1] == 2,
          "the outgoing activation remains held for release");
  run.before(24);
  const auto resume = run.command(3, Kind::RESUME);
  run.session.controlShared(resume);
  run.step();
  require(run.session.controlShared(resume).code == Result::APPLIED &&
          run.host.tags == std::vector<double>{7, 7} && run.host.lastReaderOffset == 0,
          "a wrap sharing the resume block starts only the incoming Clip and fits capacity");
}

void testSharedWholeGroupPreflightAndTerminalFault() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2, 2);
  auto score = SharedHarness::candidate({event(1, 0, 8, 1)}, {7},
      {{3, 4, true, {event(1, 0, 4, 3)}, 0, 7}, {4, 4, true, {event(1, 0, 4, 4)}, 0, 8}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage a shared candidate");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  auto scene = run.reserve(2, 1, {{7, {Source::CLIP, 3}}, {8, {Source::CLIP, 4}}});
  run.ready(3, 2);
  run.before(12);
  require(run.session.controlShared(scene).reason == RuntimeScoreSharedReason::CAPACITY &&
          run.host.tags == std::vector<double>{1} && run.host.releases.empty(),
          "whole-group capacity counts an outgoing activation that will still occupy a release slot");
  run.reserve(4, 2, {{7, {Source::CLIP, 3}}});
  run.ready(5, 4);
  run.before(18);
  run.host.forcedTriggerState = 2;
  require(run.session.boundary() == RuntimeScoreSession::Boundary::Failed, "post-commit init fault ends the old performance");
  run.session.finish();
  require(run.view().records.back().result.reason == RuntimeScoreSharedReason::HOST_FAULT,
          "terminal evidence retains the failed frame separately from a preflight rejection");
}

void testSharedClipsFirstJoinSeekAndPartialCancel() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate(
      {event(1, 0, 1, 100), event(2, 1, 3, 101), event(3, 3.75, 4, 102)},
      {0, 0, 0},
      {{3, 5, true, {event(1, 0, 5, 3), event(2, 2.25, 4, 30)}, 0, 7},
       {4, 5, true, {event(1, 0, 5, 4)}, 0, 8}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage two same-target Clips");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.changes = {{7, {Source::CLIP, 3}}, {8, {Source::CLIP, 4}}};
  launch.prepared = true;
  require(run.session.controlShared(launch).code == Result::RESERVED, "reserve a prepared scene from rest");
  run.step();
  require(!run.view().scoreParticipating && run.host.tags == std::vector<double>{3, 4} &&
          run.view().records.back().result.members.size() == 2,
          "Clips start on one block with no Score participation");
  run.session.controlShared(run.command(2, Kind::JOIN_SCORE));
  run.step();
  require(run.view().scoreParticipating && run.host.tags == std::vector<double>{3, 4},
          "joining Score does not restart running Clips or replay old Score onsets");

  auto scene = run.reserve(3, 1, {{7, {Source::SCORE, 0}}, {8, {Source::SCORE, 0}}});
  auto partialCancel = run.command(4, Kind::CANCEL);
  partialCancel.targetCommandId = 3;
  partialCancel.trackKeys = {7};
  run.session.controlShared(partialCancel);
  run.ready(5, 3);
  run.before(10);
  run.step();
  const auto sceneResult = run.session.controlShared(scene);
  require(sceneResult.code == Result::APPLIED && sceneResult.members.size() == 1 &&
          sceneResult.members.front().trackKey == 8 && run.view().tracks[0].source.kind == Source::CLIP,
          "partial cancel keeps the other member's exact frame while one Clip keeps its phase");

  auto loop = run.command(6, Kind::SET_LOOP);
  loop.loop = RuntimeScoreLoop{true, 0, 4};
  run.session.controlShared(loop);
  auto seek = run.command(7, Kind::SEEK);
  seek.positionBeat = 3;
  run.session.controlShared(seek);
  run.step();
  run.before(20);
  run.step();
  require(run.view().pass > 1 && std::count(run.host.tags.begin(), run.host.tags.end(), 30) == 1 &&
          run.host.states[1] == 1 && std::count(run.host.releases.begin(), run.host.releases.end(), 1) == 0,
          "Score seek and mapped loop leave the still-playing Clip and its independent clock intact");
}

void testSharedAudibleTimeSurvivesWarmPrefixAndSeek() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(1'000, 10);
  auto note = event(2, 15, 15.3, 15);
  note.pfields[2] = 0.3;
  auto score = SharedHarness::candidate(
      {event(1, 14, 14.25, 14), note}, {8, 8},
      {{3, 5, true, {event(1, 0.125, 0.375, 16)}, 0, 7}}, 120);
  score.score.endBeat = 20;
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage shared audible timing fixture");
  run.before(50);
  auto play = run.command(1, Kind::PLAY);
  play.positionBeat = 14;
  run.session.controlShared(play);
  run.step();
  run.reserve(2, 16, {{7, {Source::CLIP, 3}}});
  run.ready(3, 2);
  run.before(1110);
  run.step();
  require(run.host.tags == std::vector<double>{14, 15, 16} &&
          run.host.audibleStarts == std::vector<double>{0, 0.5, 1.0625} &&
          run.host.durations[1] == (1.0 + 0.3) * 0.5 - 0.5,
          "the warm prefix and block rounding do not shift stock p2 or p3");

  auto loop = run.command(4, Kind::SET_LOOP);
  loop.loop = RuntimeScoreLoop{true, 14, 16};
  run.session.controlShared(loop);
  auto seek = run.command(5, Kind::SEEK);
  seek.positionBeat = 15;
  run.session.controlShared(seek);
  run.step();
  require(run.host.tags.back() == 15 && run.host.audibleStarts.back() == 1.07,
          "seek rebases the score range without restarting the performed time axis");
  run.before(1620);
  run.step();
  require(run.host.tags.back() == 14 && run.host.audibleStarts.back() == 1.57,
          "loop wraps keep the performed time axis and map the incoming nominal onset");
}

void testSharedAutomationReentersAtJoinSeekAndWrap() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto ramp = event(1, 0, 4, 0);
  ramp.pfields[0] = 35;
  ramp.pfields.push_back(8);
  auto firstStep = event(2, 0, 0.125, 10);
  firstStep.pfields[0] = 36;
  auto laterStep = event(3, 2, 2.125, 20);
  laterStep.pfields[0] = 36;
  auto score = SharedHarness::candidate({ramp, firstStep, laterStep}, {0, 0, 0},
      {{3, 8, true, {event(1, 0, 8, 50)}, 0, 7}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage stepped and linear automation");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.step();
  run.before(12);
  require(run.host.tags == std::vector<double>{50}, "Clips-first does not start Score automation");
  run.session.controlShared(run.command(2, Kind::JOIN_SCORE));
  run.step();
  require(run.host.tags == std::vector<double>{50, 2.5, 10} && run.host.durations[1] == 2.75,
          "join restores both values at the current beat and continues the remaining ramp");
  auto seek = run.command(3, Kind::SEEK);
  seek.positionBeat = 2.5;
  run.session.controlShared(seek);
  run.step();
  require(run.host.tags == std::vector<double>{50, 2.5, 10, 5, 20} && run.host.durations[3] == 1.5,
          "seek restores automation after a jump over completed step notes");
  auto loop = run.command(4, Kind::SET_LOOP);
  loop.loop = RuntimeScoreLoop{true, 1, 3};
  run.session.controlShared(loop);
  run.step();
  run.step();
  require(run.host.tags == std::vector<double>{50, 2.5, 10, 5, 20, 2, 10} &&
          run.host.states[1] == 1 && std::count(run.host.releases.begin(), run.host.releases.end(), 1) == 0,
          "normal wrap restores the incoming automation phase without touching the independent Clip");

  seek = run.command(5, Kind::SEEK);
  seek.positionBeat = 2;
  run.session.controlShared(seek);
  run.step();
  require(run.host.tags == std::vector<double>{50, 2.5, 10, 5, 20, 2, 10, 4, 20},
          "the exact authored step supplies its own value once when seeking to its onset");

  run.session.controlShared(run.command(6, Kind::PAUSE));
  run.step();
  run.step();
  run.session.controlShared(run.command(7, Kind::RESUME));
  run.step();
  require(run.host.tags == std::vector<double>{50, 2.5, 10, 5, 20, 2, 10, 4, 20, 4.5, 20},
          "resume continues the ramp from the paused beat even after more device blocks");
}

void testSharedFinalAutomationAtBoundedEnd() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto wet = event(2, 0, 2, 30);
  wet.pfields[0] = 35;
  auto finalWet = event(4, 1.125, 1.25, 31);
  finalWet.pfields[0] = 35;
  auto score = SharedHarness::candidate(
      {event(1, 0, 2, 1), wet, event(3, 1.125, 2, 2), finalWet}, {7, 0, 7, 0},
      {{3, 4, true, {event(1, 0, 4, 3)}, 0, 7}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage the terminal automation fixture");
  run.step();
  auto play = run.command(1, Kind::PLAY);
  play.boundedEndBeat = 1.125;
  run.session.controlShared(play);
  run.step();
  run.reserve(2, 0.625, {{7, {Source::CLIP, 3}}});
  run.ready(3, 2);
  run.before(12);
  require(run.host.tags == std::vector<double>{1, 30, 3} && run.host.states[2] == 1,
          "handoff preserves already sounding global automation and never runs the final anchor early");
  run.step();
  require(run.host.tags == std::vector<double>{1, 30, 3, 31} && run.host.states[2] == 1,
          "a half-period terminal boundary includes its marked helper but excludes the ordinary note");
}

void testSharedPreparedImmediateUsesConsumingBoundary() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({event(1, 0, 8, 1)}, {7},
      {{3, 4, true, {event(1, 0, 4, 3)}, 0, 7}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage prepared immediate fixture");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  auto switchNow = run.command(2, Kind::RESERVE);
  switchNow.prepared = true;
  switchNow.changes = {{7, {Source::CLIP, 3}}};
  require(run.session.boundary() == RuntimeScoreSession::Boundary::Continue, "the current period has begun");
  const auto admission = run.session.controlShared(switchNow);
  require(admission.code == Result::RESERVED && !admission.crossing,
          "a prepared immediate request does not fence itself to a control-thread frame");
  run.session.didPerformBlock();
  run.now += 2;
  require(run.host.tags == std::vector<double>{1}, "the closed period keeps the previous source");
  run.step();
  const auto applied = run.session.controlShared(switchNow);
  require(applied.code == Result::APPLIED && applied.effective->frame == 6 &&
          applied.crossing->frame == 6 && run.host.tags == std::vector<double>{1, 3},
          "the consumer selects the next unprocessed period and confirms it after perform");
}

void testSharedReturnWaitsForCoveringRevision() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  const auto clip = RuntimeScoreClip{9, 8, true, {event(1, 0, 8, 9)}, 0, 7};
  auto score = SharedHarness::candidate({event(1, 0, 8, 1), event(2, 3, 4, 3)}, {7, 7}, {clip});
  require(run.session.publishShared(score).code == Result::READY, "mixed candidate staged");
  run.step();
  run.session.controlShared(run.command(1, Kind::PLAY));
  run.step();
  run.reserve(2, 1, {{7, {Source::CLIP, 9}}});
  run.ready(3, 2);
  run.before(10);
  run.step();
  require(run.view().tracks[0].source.kind == Source::CLIP, "override Track before the project edit");
  auto firstReturn = run.reserve(4, 2, {{7, {Source::SCORE, 0}}});
  run.ready(5, 4);
  score.score.revision = 2;
  score.score.expectedAppliedRevision = 1;
  score.score.events.back().pfields[3] = 33;
  require(run.session.publishShared(std::move(score), 10).code == Result::READY, "covering edit staged");
  run.before(18);
  run.step();
  require(run.session.controlShared(firstReturn).reason == RuntimeScoreSharedReason::UNREADY &&
          run.view().tracks[0].source.kind == Source::CLIP,
          "Return cannot revert to the old Score when the covering revision misses its reserved frame");
  require(run.session.boundary(10) == RuntimeScoreSession::Boundary::Continue, "the new revision binds later");
  run.session.didPerformBlock();
  run.now += 2;
  auto secondReturn = run.reserve(6, 3, {{7, {Source::SCORE, 0}}});
  run.ready(7, 6);
  run.before(26);
  run.step();
  require(run.session.controlShared(secondReturn).revision == 2 && run.host.tags.back() == 33,
          "next Return resolves stable Track ownership against the latest content");
}

void testSharedClipReaderLateEntryAndOwnership() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  for (const bool exclusiveEnd : {false, true}) {
    SharedHarness run(8, 2);
    auto media = event(1, 0, 4, 3);
    media.pfields.resize(17, 0);
    media.pfields[5] = 0.125;
    media.pfields[6] = 4;
    auto score = SharedHarness::candidate({event(1, 0, 8, 1), event(2, 0, 8, 2)}, {7, 8},
        {{3, 4, true, {media}, 0, 7, true}});
    const RuntimeScoreSharedReaderEntry reader{3, 1, 5, 1, 10, exclusiveEnd ? 22u : 42u, 12};
    score.readerEntries = {reader};
    require(run.session.publishShared(std::move(score)).code == Result::READY, "stage the shared Clip reader");
    run.step();
    run.session.controlShared(run.command(1, Kind::PLAY));
    run.step();
    auto unknown = run.reserve(2, 1, {{7, {Source::CLIP, 404}}});
    run.ready(3, 2);
    run.before(10);
    run.step();
    require(run.session.controlShared(unknown).reason == RuntimeScoreSharedReason::MISSING_BINDING &&
            run.host.releases.empty(), "unknown prepared media leaves both existing voices untouched");

    auto launch = run.command(4, Kind::RESERVE);
    launch.prepared = true;
    launch.changes = {{7, {Source::CLIP, 3}, ClipLaunchMode::FromProject}};
    const auto block = run.now;
    run.session.controlShared(launch);
    run.step();
    require(run.session.controlShared(launch).effective->frame == block &&
            run.host.releases == std::vector<uint32_t>{1} && run.host.states[2] == 1,
            "only the outgoing Track's real handle is released at the reader handoff");
    if (exclusiveEnd) {
      require(run.host.tags == std::vector<double>{1, 2}, "a phase at the rendered exclusive end starts no reader");
      continue;
    }
    require(run.host.tags == std::vector<double>{1, 2, 3} &&
            run.host.lastReaderOffset == 1.375 && run.host.lastDuration == 2.5,
            "shared p6 advances by the admitted entry while p3 independently fits the rendered remainder");

    auto loop = run.command(5, Kind::SET_LOOP);
    loop.loop = RuntimeScoreLoop{true, 0, 2};
    run.session.controlShared(loop);
    auto seek = run.command(6, Kind::SEEK);
    seek.positionBeat = 1.5;
    run.session.controlShared(seek);
    run.step();
    run.before(20);
    require(run.host.states[3] == 1 && std::count(run.host.releases.begin(), run.host.releases.end(), 3) == 0,
            "Score seek and wrap leave the Clip reader in its own phase");
    run.before(34);
    run.step();
    require(std::count(run.host.tags.begin(), run.host.tags.end(), 3) == 2 &&
            run.host.lastReaderOffset == 0.125 && run.host.lastReaderDuration == 3.75,
            "the Clip reader's next local cycle starts at the prepared lower bound");
  }

  for (const bool unknownMedia : {false, true}) {
    SharedHarness run(8, 2);
    auto media = event(1, 0, 4, 0);
    media.pfields.resize(12, 0);
    auto score = SharedHarness::candidate({}, {}, {{3, 4, true, {media}, 0, 7, true}});
    score.readerEntries = {{3, 1, unknownMedia ? 0u : 5u, 1, 10, 42, unknownMedia ? 10u : 9u}};
    require(run.session.publishShared(std::move(score)).code == Result::REJECTED,
            "an invalid media identity or entry below the lower bound rejects the publication");
  }
}

void testSharedPlayBoundedWhileClipsAreRolling() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({event(1, 0, 8, 1), event(2, 0.75, 8, 2)}, {8, 8},
      {{3, 4, true, {event(1, 0, 4, 3)}, 0, 7}});
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage a bounded Clips-first run");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.step();
  auto pastEnd = run.command(2, Kind::PLAY);
  pastEnd.positionBeat = 0.25;
  pastEnd.boundedEndBeat = 0.125;
  run.session.controlShared(pastEnd);
  run.step();
  require(run.session.controlShared(pastEnd).reason == RuntimeScoreSharedReason::INVALID_TRANSPORT &&
          !run.view().scoreParticipating, "a bound behind the playhead cannot join Score or rewind Clips");
  const auto pending = run.reserve(3, 0.75, {{7, {Source::SCORE, 0}}});
  auto play = run.command(4, Kind::PLAY);
  play.positionBeat = 0.75;
  play.boundedEndBeat = 1;
  run.session.controlShared(play);
  run.step();
  require(run.session.controlShared(play).code == Result::APPLIED && run.view().scoreParticipating &&
              run.host.tags == std::vector<double>{3, 2} && run.host.releases.empty() &&
              run.session.controlShared(pending).code == Result::CANCELLED,
          "positioned Play starts Score at the requested beat, cancels crossings and preserves the active Clip");
  run.before(10);
  run.step();
  require(run.view().transport == RuntimeScoreWireTransport::DRAINING && run.view().beat == 1 &&
              run.host.releases == std::vector<uint32_t>{1},
          "the explicit end still retires the Clip while the Score tail drains");
}

void testSharedSeekCanClearRenderEnd() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  for (bool clear : {false, true}) {
    SharedHarness run(8, 2);
    auto score = SharedHarness::candidate({event(1, 4, 6, 1)}, {7}, {});
    score.score.endBeat = 8;
    require(run.session.publishShared(std::move(score)).code == Result::READY, "stage Score beyond selection");
    run.step();
    auto play = run.command(1, Kind::PLAY);
    play.boundedEndBeat = 2;
    run.session.controlShared(play);
    run.step();
    auto seek = run.command(2, Kind::SEEK);
    seek.positionBeat = 4;
    seek.clearBoundedEnd = clear;
    run.session.controlShared(seek);
    run.step();
    require(run.session.controlShared(seek).code == Result::APPLIED, "seek applies in current run");
    require(clear ? run.host.tags == std::vector<double>{1} && run.view().beat >= 4
                  : run.host.tags.empty() && run.view().beat == 2,
            "only a seek clearing the selection can play past its former end");
    seek.clearBoundedEnd = !clear;
    require(run.session.controlShared(seek).reason == RuntimeScoreSharedReason::CONFLICT,
            "changing range policy cannot replay a retained seek");
  }
}

void testSharedBoundedEndReleasesScoreReaderThroughTail() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  SharedHarness run(8, 2);
  auto reader = event(1, 0, 8, 1);
  reader.pfields.resize(12, 0);
  auto wet = event(3, 0, 8, 3);
  wet.pfields[0] = 35;
  auto score = SharedHarness::candidate({reader, event(2, 0, 8, 2), wet}, {7, 8, 0}, {});
  score.readerEntries = {{0, 1, 42, 1, 0, 64, 0}};
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage reader and unrelated voices");
  run.step();
  auto play = run.command(1, Kind::PLAY);
  play.boundedEndBeat = 1;
  run.session.controlShared(play);
  run.step();
  run.before(10);
  require(run.host.releases.empty() && run.host.states[1] == 1, "reader plays up to the selected end");
  run.step();
  require(run.host.releases == std::vector<uint32_t>{1} && run.host.states[1] == 2 &&
          run.host.states[2] == 1 && run.host.states[3] == 1 &&
          run.view().transport == RuntimeScoreWireTransport::DRAINING,
          "the end retires the reader before the tail and preserves synth and automation");
  run.before(18);
  require(run.host.releases == std::vector<uint32_t>{1} && run.host.states[2] == 1 && run.host.states[3] == 1,
          "later mixer-tail blocks do not release unrelated voices or repeat the reader release");
}

void testSharedMeterSeekAndSameBlockGroups() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  using Source = SharedHarness::Source;
  SharedHarness run(8, 2);
  auto score = SharedHarness::candidate({}, {},
      {{3, 8, true, {event(1, 0, 8, 3)}, 0, 7},
       {4, 8, true, {event(1, 0, 8, 4)}, 0, 7},
       {5, 8, true, {event(1, 0, 8, 5)}, 0, 8}});
  score.score.endBeat = 3;
  score.score.clipLaunchGrid = {{0, 4}, {2, 3}};
  require(run.session.publishShared(std::move(score)).code == Result::READY, "stage two meter segments");
  run.step();
  auto launch = run.command(1, Kind::RESERVE);
  launch.prepared = true;
  launch.changes = {{7, {Source::CLIP, 3}}};
  run.session.controlShared(launch);
  run.step();
  run.session.controlShared(run.command(2, Kind::JOIN_SCORE));
  run.step();

  const auto queued = [&](uint64_t id, uint32_t track, uint64_t clip, uint64_t frame) {
    auto command = run.command(id, Kind::RESERVE);
    command.prepared = true;
    command.grid = RuntimeScoreSharedGrid::BAR;
    command.changes = {{track, {Source::CLIP, clip}}};
    const auto result = run.session.controlShared(command);
    require(result.crossing && result.crossing->position.beat == 2 && result.crossing->frame == frame,
            "fixed-tempo bar quantization finds the next meter segment's downbeat");
    return command;
  };
  const auto firstA = queued(3, 7, 4, 18);
  const auto firstB = queued(4, 8, 5, 18);
  run.before(18);
  auto seek = run.command(5, Kind::SEEK);
  seek.positionBeat = 0;
  run.session.controlShared(seek);
  run.step();
  require(run.session.controlShared(firstA).code == Result::CANCELLED &&
          run.session.controlShared(firstB).code == Result::CANCELLED &&
          run.host.tags == std::vector<double>{3} && run.host.releases.empty(),
          "explicit seek cancels all source changes at the competing boundary");

  const auto nextA = queued(6, 7, 4, 34);
  const auto nextB = queued(7, 8, 5, 34);
  run.before(34);
  run.step();
  require(run.session.controlShared(nextA).effective->frame == 34 &&
          run.session.controlShared(nextB).effective->frame == 34 &&
          run.host.tags == std::vector<double>{3, 4, 5} && run.host.releases == std::vector<uint32_t>{1},
          "disjoint surviving changes share one meter boundary and dispatch in authored order");

  auto stopAll = run.command(8, Kind::RESERVE);
  stopAll.prepared = true;
  stopAll.changes = {{7, {Source::STOPPED, 0}}, {8, {Source::STOPPED, 0}}};
  run.session.controlShared(stopAll);
  run.step();
  run.before(50);
  const auto snapshot = run.view();
  require(snapshot.transport == RuntimeScoreWireTransport::PLAYING && snapshot.scoreParticipating &&
          snapshot.beat > 3 && snapshot.tracks[0].source.kind == Source::STOPPED &&
          snapshot.tracks[1].source.kind == Source::STOPPED,
          "Stop All clears the Tracks while the launcher clock continues silently past natural Score end");
}

void testSharedScoreReaderEntryUsesHalfOpenRenderedFrames() {
  using Kind = SharedHarness::Kind;
  using Result = SharedHarness::Result;
  for (const bool numericFilename : {false, true}) {
    for (const bool atEnd : {false, true}) {
      SharedHarness run(8, 2);
      auto reader = event(1, 0, 4, numericFilename ? 3 : 0);
      reader.pfields.resize(numericFilename ? 17 : 14, 0);
      reader.pfields[5] = 0.125;
      reader.pfields[13] = numericFilename ? 66 : 0.25;
      auto score = SharedHarness::candidate({reader}, {7}, {});
      score.readerEntries.push_back({0, 1, 3, 1, 2, atEnd ? 10u : 26u, 2});
      require(run.session.publishShared(std::move(score)).code == Result::READY, "prebound Score reader staged");
      run.step();
      auto play = run.command(1, Kind::PLAY);
      play.positionBeat = 1;
      run.session.controlShared(play);
      run.step();
      if (atEnd) {
        require(run.host.tags.empty(), "exclusive rendered end starts no reader");
      } else {
        require(run.host.tags.size() == 1 && run.host.lastReaderOffset == 1.125 && run.host.lastDuration == 2 &&
                (numericFilename || run.host.lastReaderTableOffset == 1.25),
                "reader starts at exact offset with rendered span truncation and stored fade phase");
      }
    }
  }
}

} // namespace

int main() {
  try {
    testSharedLauncherAutomationOptIn();
    testSharedAuditionTakeoverAndProjectRestore();
    testSharedAuditionCancelStopAndPark();
    testSharedAuditionCapacityAndReceiptExpiry();
    testSharedAuditionBeforeProjectAndDeferredChannels(false);
    testSharedAuditionBeforeProjectAndDeferredChannels(true);
    testSharedDecisionRetryAfterReceiptExpiry();
    testNativePrivateMachineTableLifetime();
    testPrivateMachineBanks();
    testNativePrivateMachineGroup(false);
    testNativePrivateMachineGroup(true);
    testSharedOrchestraOwnersAndTrackOverlay(true);
    testSharedOrchestraOwnersAndTrackOverlay(false);
    testSharedRetriesScoreAfterOrchestraBindingChange();
    testSharedDistinguishesInitializationFailures(StartupFailure::LaterVoice);
    testSharedDistinguishesInitializationFailures(StartupFailure::FirstVoice);
    testSharedDistinguishesInitializationFailures(StartupFailure::Helper);
    testSharedRoundedHandoffAndReturn();
    testSharedFromStartResetsOnlyTheRequestedResidentClips();
    testSharedLegatoIncludesRoundedEntryBlock();
    testSharedPendingFenceAtConsumption();
    testSharedStopAllClipsAndExpectedSource();
    testSharedClipRetirementIsBoundedIndependently();
    testSharedClipRetainsTwoMediaRevisionsThroughWrap();
    testSharedMissAndStaleParkedRun();
    testSharedRejectsVariableTempo();
    testSharedWrapBudgetsOnlyIncomingStarts();
    testSharedUnscopedScoreLoopKeepsReleases();
    testSharedLoopHalfBlockRelease();
    testSharedEditedClipWrapBudget();
    testSharedStockScoreClock();
    testSharedFinishResolvesQueuedControls();
    testSharedSourcePublicationLosesToStopAndScheduleChange();
    testSharedPauseResumesClipAtFrozenPhase();
    testSharedResumeAtRoundedClipWrap();
    testSharedWholeGroupPreflightAndTerminalFault();
    testSharedClipsFirstJoinSeekAndPartialCancel();
    testSharedScoreReaderEntryUsesHalfOpenRenderedFrames();
    testSharedReturnWaitsForCoveringRevision();
    testSharedAudibleTimeSurvivesWarmPrefixAndSeek();
    testSharedPreparedImmediateUsesConsumingBoundary();
    testSharedFinalAutomationAtBoundedEnd();
    testSharedAutomationReentersAtJoinSeekAndWrap();
    testSharedClipReaderLateEntryAndOwnership();
    testSharedPlayBoundedWhileClipsAreRolling();
    testSharedSeekCanClearRenderEnd();
    testSharedBoundedEndReleasesScoreReaderThroughTail();
    testSharedMeterSeekAndSameBlockGroups();
    testCancelledSeekCannotArriveAfterCoveringEdit();
    testSourceReconciliation();
    testClipSceneAdoptionAndScope();
    testQuantizedClipSwitch();
    testLegatoClipAndScenePositions();
    testLegatoImmediateAndLostSources();
    testLegatoAudioAndNoteEntry();
    testLegatoFilePassEndsBetweenBlocks();
    testLegatoReadsTheSoundingCycleAtTheSwitch();
    testCancelClipAtDownbeat();
    testQuantizedChordsHaveSeparateStartBudgets();
    testClipSceneRejectionIsAtomic();
    testEditedLoopChangesOnlyAtItsWrap();
    testEditedLoopReusesVoiceCapacityAcrossPasses();
    testClipLoopUsesAbsoluteClock();
    testClipDispatchFailureClosesActivity();
    testScopedAndGroupedStops();
    testStopCancelBeforeAndAfterBoundary();
    testCommonInstrumentScopedRelease();
    testSilentClockRelaunchAfterEmptySet();
    testClipsFeedbackAudibleRevisionPhaseAndWrap();
    testRouteManifestRejectsNonFiniteControls();
    testClipsFeedbackStatesLegatoEmptyAndLateCancel();
    testClipsFeedbackBounded128Instances();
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
