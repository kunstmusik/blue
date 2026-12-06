#include "engine/RuntimeScoreSession.h"

#include <array>
#include <cmath>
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

  csound::ScoreVoiceApi api() {
    csound::ScoreVoiceApi result;
    result.info.maxRecords = 32;
    result.prepare = [](csound::CSOUND *handle, uint32_t) {
      of(handle).prepareCalled = true;
      return 0;
    };
    result.dispatch = [](csound::CSOUND *handle, uint64_t id, const double *fields, uint32_t, double duration) {
      auto &host = of(handle);
      host.tags.push_back(fields[3]);
      host.actions.push_back(static_cast<int64_t>(id));
      host.lastAuthoredStart = fields[1];
      host.lastDuration = duration;
      host.states.resize(id + 1);
      host.states[id] = host.suppressNext ? 0u : 1u;
      host.suppressNext = false;
      return 0;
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
    session.didPerformBlock();
  };
  const RuntimeScoreClip first{1, 4, true, {event(1, 0, 4, 10)}, 0, 1};
  require(session.publish(clipsRevision(1, {first})).code == Code::ADMITTED, "start initial clip");
  step(); // frame 0 -> 2
  step(); // frame 2 -> 4

  require(session.publish(clipsRevision(2, {})).code == Code::ADMITTED, "publish empty desired set");
  step(); // frame 4 -> 6
  require(session.clipsStatus().activeCount == 0 && host.releases == std::vector<uint32_t>{1},
          "empty desired set releases first clip");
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
    require(fb.count == 3 &&
                fb.rows[0].instanceId == 1 && fb.rows[1].instanceId == 2 && fb.rows[2].instanceId == 5,
            "expired legato entry and stopped clip leave feedback; queued replacement becomes active");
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
