#include "csound/CsoundLoader.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"
#include "engine/ProjectPerformance.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <iostream>
#include <sstream>
#include <memory>
#include <stdexcept>
#include <string_view>

namespace {
using namespace blue;
using Disposition = ProjectPerformanceDisposition;
constexpr uint64_t session = 7;
constexpr uint64_t generation = 12;
constexpr uint64_t applied = 14;
constexpr uint64_t orchestra = 3;
constexpr uint64_t owner = 30;
constexpr uint64_t quantum = 16;
constexpr double sampleRate = 48000;

void require(bool condition, const char *message) {
  if (!condition) throw std::runtime_error(message);
}

ProjectPerformanceIdentity identity(uint64_t request) {
  return {session, generation, request};
}

ProjectInputRow row(uint64_t token, uint64_t onset = 0, double duration = -3) {
  return {token, onset, duration, 1, 1.125, {60.0}};
}

ProjectInputBatch batch(uint64_t request, std::vector<ProjectInputRow> rows, uint64_t epoch = 1) {
  return {identity(request), owner, epoch, applied, std::move(rows)};
}

size_t count(const std::vector<ProjectPerformanceReceipt> &receipts, Disposition wanted) {
  return static_cast<size_t>(std::count_if(receipts.begin(), receipts.end(),
      [wanted](const auto &item) { return item.disposition == wanted; }));
}

struct FakeVoiceHost {
  struct Voice {
    uint32_t state = 0;
    bool finite = false;
  };
  std::array<Voice, ProjectPerformance::capacity> voices{};
  uint32_t starts = 0;
  uint32_t releases = 0;
  size_t retired = 0;
  const RuntimeScorePrivateVoice *lastPrivateVoice = nullptr;
  double lastPrivateSeconds = 0, lastDispatch = 0;

  csound::ScoreVoiceApi api() {
    csound::ScoreVoiceApi result;
    result.resolveOwnedTarget = [](csound::CSOUND *, uint32_t target, double p1, const char *,
                                  csound::ScoreOwnedTarget *resolved) {
      if (target != 1) return false;
      *resolved = {p1, p1, p1};
      return true;
    };
    result.startOwned = [](csound::CSOUND *cs, const csound::ScoreOwnedStart &start,
                           csound::ScoreActivation *handle) -> int32_t {
      auto &host = *reinterpret_cast<FakeVoiceHost *>(cs);
      const auto slot = static_cast<uint32_t>(std::distance(host.voices.begin(), std::find_if(
          host.voices.begin(), host.voices.end(), [](const auto &voice) { return voice.state == 0; })));
      if (slot == host.voices.size()) return -1;
      host.voices[slot] = {1, start.audibleDuration > 0};
      ++host.starts;
      host.lastPrivateVoice = start.privateVoice;
      host.lastPrivateSeconds = start.privateSeconds;
      host.lastDispatch = start.target.dispatchP1;
      if (start.privateVoice) {
        std::istringstream line(start.scoreLine + 2);
        line.imbue(std::locale::classic());
        double target = 0;
        require((line >> target) && target == host.lastDispatch, "The private score target must round trip");
      }
      *handle = {generation, host.starts, slot, 0};
      return 0;
    };
    result.ownedTrigger = [](csound::CSOUND *cs, const csound::ScoreActivation *handle,
                             uint32_t *outcome) -> int32_t {
      *outcome = reinterpret_cast<FakeVoiceHost *>(cs)->voices[handle->slot].state;
      return 0;
    };
    result.activation = [](csound::CSOUND *cs, const csound::ScoreActivation *handle,
                           uint32_t *state) -> int32_t {
      *state = reinterpret_cast<FakeVoiceHost *>(cs)->voices[handle->slot].state;
      return 0;
    };
    result.release = [](csound::CSOUND *cs, const csound::ScoreActivation *handle,
                        uint32_t *state) -> int32_t {
      auto &host = *reinterpret_cast<FakeVoiceHost *>(cs);
      ++host.releases;
      *state = host.voices[handle->slot].state = 2;
      return 0;
    };
    result.acknowledgeOwned = [](csound::CSOUND *cs, const csound::ScoreActivation *handle) -> int32_t {
      auto &host = *reinterpret_cast<FakeVoiceHost *>(cs);
      auto &voice = host.voices[handle->slot];
      if (voice.state != 3) return -1;
      voice = {};
      ++host.retired;
      return 0;
    };
    return result;
  }

  void finishReleases() {
    for (auto &voice : voices)
      if (voice.state == 2 || voice.finite) voice.state = 3;
  }
};

void reservationAndCancellation() {
  FakeVoiceHost host;
  ProjectPerformance input(identity(0), sampleRate, quantum,
      reinterpret_cast<csound::CSOUND *>(&host), host.api());
  auto invalid = batch(1, {row(1), row(2)});
  invalid.rows[1].target = 2;
  require(input.submit(invalid, applied, orchestra).disposition == Disposition::Rejected,
          "An invalid target did not reject the whole batch");
  input.boundary(0, applied, orchestra);
  require(host.starts == 0, "A rejected batch started an earlier member");
  require(input.submit(batch(2, {row(10), row(11, 4 * quantum), row(12, 0, 0.01)}), applied, orchestra)
              .disposition == Disposition::Admitted, "Could not reserve an ordered held/delayed/finite batch");
  require(input.submit(batch(2, {row(13)}), applied, orchestra).disposition == Disposition::Rejected,
          "Duplicate request reactivated a completed input");
  require(input.release({identity(3), owner, 11}).disposition == Disposition::Admitted,
          "Could not cancel a delayed start before its first block");
  input.boundary(quantum, applied, orchestra);
  input.performed(quantum);
  auto events = input.read(identity(4));
  require(count(events, Disposition::Started) == 2 && count(events, Disposition::Cancelled) == 1,
          "Publication did not distinguish both starts from delayed cancellation");
  require(std::all_of(events.begin(), events.end(), [](const auto &event) { return event.identity.request == 2; }),
          "Receipts lost the original batch request");
  require(count(input.read({session + 1, generation, 4}), Disposition::Rejected) == 1 &&
              count(input.read(identity(4)), Disposition::Started) == 2,
          "A stale session consumed receipts or a retry could not recover the same read");
  require(input.release({identity(5), owner, 10}).disposition == Disposition::Admitted,
          "Could not release the held token");
  input.boundary(2 * quantum, applied, orchestra);
  input.performed(2 * quantum);
  require(host.releases == 1 && host.retired == 0 && count(input.read(identity(6)), Disposition::Released) == 1,
          "Release did not distinguish the tail from exact retirement");
  host.finishReleases();
  input.performed(3 * quantum);
  require(host.retired == 2 && count(input.read(identity(7)), Disposition::Finished) == 2,
          "Both finite and released activations must retire exactly once");

  require(input.submit(batch(8, {row(14), row(15)}), applied, orchestra).disposition == Disposition::Admitted,
          "Could not reserve batch for revision race");
  input.boundary(4 * quantum, applied, orchestra + 1);
  require(count(input.read(identity(9)), Disposition::Cancelled) == 2 && host.starts == 2,
          "A stale Orchestra revision did not cancel all rows before start");

  require(input.submit(batch(10, {row(16, 2 * quantum)}), applied, orchestra).disposition == Disposition::Admitted,
          "Could not reserve delayed input for the independent playback revision case");
  input.boundary(5 * quantum, applied, orchestra);
  input.boundary(6 * quantum, applied + 1, orchestra + 1, true);
  input.boundary(7 * quantum, applied + 1, orchestra + 1);
  input.performed(7 * quantum);
  require(host.starts == 3 && count(input.read(identity(11)), Disposition::Started) == 1,
          "An unrelated published revision cancelled the previously admitted input");

  const auto stale = input.submit(batch(12, {row(17), row(18)}), applied + 1, orchestra + 1);
  require(stale.disposition == Disposition::Rejected &&
              stale.diagnostic == "The installed project playback revision changed",
          "A new input batch prepared before the Score revision changed must be rejected");
  input.boundary(8 * quantum, applied + 1, orchestra + 1);
  input.performed(8 * quantum);
  require(host.starts == 3, "A stale Score batch must not start any of its notes");
}

void privateLiveTransactions() {
  FakeVoiceHost host;
  ProjectPerformance input(identity(0), sampleRate, quantum,
      reinterpret_cast<csound::CSOUND *>(&host), host.api());
  const auto stageHeader = [](uint64_t command, uint64_t candidate, uint64_t epoch = 1) {
    return SharedTransactionHeader{{session, generation}, command, epoch, candidate, 0, applied, orchestra};
  };
  using Outcome = SharedTransactionOutcome;
  using Action = SharedTransactionAction;
  std::weak_ptr<const RuntimeScorePrivateVoice> retained;
  const auto privateBindings = [&](uint64_t ordinal) {
    auto code = std::make_shared<RuntimeScorePrivateDefinition>(
        RuntimeScorePrivateDefinition{1, 100, 0, {}});
    auto voice = std::make_shared<RuntimeScorePrivateVoice>(
        std::move(code), SharedPrivateOccurrence{0, owner, 0, 0.1, {}});
    retained = voice;
    return RuntimeScorePrivateBindings{{{0, ordinal}, std::move(voice)}};
  };
  const auto decide = [&](uint64_t command, uint64_t candidate, Action action, uint64_t revision = applied) {
    return input.decidePrivate({stageHeader(command, candidate), action}, revision, orchestra, 0);
  };

  auto first = row(10, 2 * quantum, 0.02);
  first.instrument = std::nextafter(2.0, 1.0);
  const auto stagedLive = stageHeader(1, 1);
  require(input.stagePrivate(stagedLive, batch(1, {first}), privateBindings(1), "batch", "voices").outcome ==
              Outcome::Staged, "Could not stage private Live playback");
  const auto replayedStage = input.replayPrivateStage(stagedLive, "batch", "voices");
  const auto conflictingStage = input.replayPrivateStage(stagedLive, "batch", "other voices");
  require(replayedStage && replayedStage->outcome == Outcome::Staged &&
              conflictingStage && conflictingStage->reason == SharedTransactionReason::Conflict,
          "Retrying a Live Stage compares its original wire payload before preparing voices");
  input.boundary(0, applied, orchestra);
  require(host.starts == 0 && !retained.expired(), "Staging started audio or lost its bindings");
  require(input.stagePrivate(stageHeader(2, 2), batch(2, {first}), privateBindings(1)).outcome ==
              Outcome::Rejected, "An overlapping stage replaced the reserved batch");
  const auto cancelled = decide(3, 1, Action::Cancel);
  require(cancelled && cancelled->outcome == Outcome::Cancelled &&
              decide(3, 1, Action::Cancel)->outcome == Outcome::Cancelled,
          "Cancelling a staged batch was not conclusive or idempotent");

  require(input.stagePrivate(stageHeader(4, 3), batch(3, {first, row(20)}), privateBindings(1)).outcome ==
              Outcome::Staged, "Could not prepare a mixed private and public batch");
  const auto adopted = decide(5, 3, Action::Adopt);
  require(adopted && adopted->outcome == Outcome::Applied &&
              decide(5, 3, Action::Adopt)->outcome == Outcome::Applied,
          "Adoption failed or duplicated the private batch");
  auto conflictingStop = stageHeader(5, 0);
  conflictingStop.epoch += 100;
  const auto conflict = input.decidePrivate({conflictingStop, Action::Stop}, applied, orchestra, 0);
  require(conflict && conflict->outcome == Outcome::Rejected &&
              conflict->reason == SharedTransactionReason::Conflict &&
              decide(3, 1, Action::Cancel)->outcome == Outcome::Cancelled,
          "A conflicting Decide cannot fall through to shared transport and older evidence survives");
  input.boundary(quantum, applied, orchestra);
  input.performed(quantum);
  require(host.starts == 1 && host.lastPrivateVoice == nullptr, "The public row inherited private resources");
  // A sequenced revision can change after the batch entered the managed clock.
  input.boundary(3 * quantum, applied + 1, orchestra + 1);
  input.performed(3 * quantum);
  require(host.starts == 2 && host.lastPrivateVoice == retained.lock().get() &&
              host.lastDispatch == std::nextafter(101.0, 100.0) && host.lastPrivateSeconds == 2 * quantum / sampleRate,
          "A delayed private row lost its authored phase or immutable activation");
  require(input.release({identity(4), owner, 10}).disposition == Disposition::Admitted,
          "Exact release could not target the private row");
  input.boundary(4 * quantum, applied + 1, orchestra + 1);
  input.performed(4 * quantum);
  require(host.releases == 1 && !retained.expired() &&
              count(input.read(identity(5)), Disposition::Released) == 1,
          "Release touched a different voice or freed the context before its tail");
  host.finishReleases();
  input.performed(5 * quantum);
  require(count(input.read(identity(6)), Disposition::Finished) == 1 && retained.expired(),
          "The finished private voice still owns its immutable binding");

  require(input.stagePrivate(stageHeader(6, 4), batch(5, {first}), privateBindings(1)).outcome == Outcome::Staged,
          "Could not prepare a batch for a dependency race");
  const auto stale = decide(7, 4, Action::Adopt, applied + 1);
  require(stale && stale->outcome == Outcome::Stale && retained.expired(),
          "A stale dependency published the private batch or leaked its binding");
  require(input.stagePrivate(stageHeader(8, 5), batch(6, {first}), privateBindings(1)).outcome == Outcome::Staged,
          "Could not prepare a batch for a panic race");
  require(input.panic(identity(7)).disposition == Disposition::Admitted && retained.expired() &&
              !decide(9, 5, Action::Adopt),
          "Panic left a staged private batch eligible for adoption");
}

void saturationAndPanic() {
  FakeVoiceHost host;
  ProjectPerformance input(identity(0), sampleRate, quantum,
      reinterpret_cast<csound::CSOUND *>(&host), host.api());
  std::vector<ProjectInputRow> rows;
  for (size_t i = 0; i < ProjectPerformance::capacity; ++i) rows.push_back(row(100 + i, 16 * quantum));
  require(input.submit(batch(1, std::move(rows)), applied, orchestra).disposition == Disposition::Admitted &&
              input.submit(batch(2, {row(500)}), applied, orchestra).disposition == Disposition::Rejected,
          "The queue did not reserve complete batches at its bounded capacity");
  require(input.release({identity(3), owner, 100}).disposition == Disposition::Admitted,
          "Exact release needed storage from the saturated start queue");
  require(input.panic(identity(4)).disposition == Disposition::Admitted,
          "Panic needed storage from the saturated start queue");
  input.boundary(0, applied, orchestra);
  require(count(input.read(identity(4)), Disposition::Cancelled) == ProjectPerformance::capacity && host.starts == 0,
          "Panic did not cancel every pending voice");
  require(input.submit(batch(5, {row(600)}), applied, orchestra).disposition == Disposition::Rejected,
          "A superseded epoch started after panic");
  require(input.submit(batch(6, {row(601)}, 2), applied, orchestra).disposition == Disposition::Admitted,
          "An explicit next epoch could not re-use drained capacity");
  input.boundary(quantum, applied, orchestra);
  input.performed(quantum);
  input.end(2 * quantum, true);
  const auto events = input.read(identity(7));
  require(count(events, Disposition::Started) == 1 && count(events, Disposition::RuntimeFailure) == 1,
          "Host failure did not settle the outstanding voice");
}

void selfTurnoffDuringInitialization() {
  FakeVoiceHost host;
  ProjectPerformance input(identity(0), sampleRate, quantum,
      reinterpret_cast<csound::CSOUND *>(&host), host.api());
  require(input.submit(batch(1, {row(101)}), applied, orchestra).disposition == Disposition::Admitted,
          "Could not reserve the self-terminating voice");
  input.boundary(quantum, applied, orchestra);
  host.voices[0].state = 3; // Csound can finish a self-terminating activation during init.
  input.performed(quantum);
  const auto receipts = input.read(identity(2));
  require(host.retired == 1 && host.releases == 0 && receipts.size() == 1 &&
              receipts.front().token == 101 && receipts.front().frame == quantum &&
              receipts.front().disposition == Disposition::Finished,
          "A successful self-turnoff should finish without reporting a release tail or failure");
}

int privateLiveActivations() {
  using Loader = CsoundLoader;
  if (!Loader::initialize() || !Loader::scoreHostApi()) return 77;
  const auto destroy = [](csound::CSOUND *cs) {
    Loader::csoundReset(cs);
    discardScoreHost(cs);
    Loader::csoundDestroy(cs);
  };
  std::unique_ptr<csound::CSOUND, decltype(destroy)> fixture(Loader::csoundCreate(nullptr, nullptr), destroy);
  auto *cs = fixture.get();
  require(cs && Loader::csoundSetOption(cs, "-n -d -m0") == 0,
          "Could not configure private live input fixture");
  const auto source = std::string(R"(sr = 48000
ksmps = 16
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 16 17 31
instr 16
)") + std::string(OrchestraVoicePrefix) + "aTone init 0.25\noutc aTone, aTone\n" +
      std::string(OrchestraVoiceSuffix) + "endin\n";
  require(compileScoreOrchestra(cs, source) == 0, "Could not compile private live input fixture");
  auto *layout = stockOrchestraRevision(cs);
  require(layout && layout->ready() && hasProjectInputHost(cs), "Private managed input host was unavailable");
  Loader::csoundEventString(cs, "f 0 z", 0);
  const auto &host = *Loader::scoreHostApi();
  require(Loader::csoundStart(cs) == 0 && host.prepare(cs, 2) == 0,
          "Could not prepare separate Score and managed input reservations");
  const double score[]{1.125, 0, 0.2};
  require(host.dispatchWithTiming(cs, 1, score, 3, 0.2, 0, 0.2) == 0, "Could not start Score comparison");

  SharedPrivateBundle bundle;
  bundle.definitions.push_back({0, 1, "aTone = gk_blueMachineControl0\noutc aTone, aTone\n"});
  const double longest = 0.1;
  const double ramp = 8 * quantum / sampleRate;
  bundle.occurrences.push_back({0, owner, 0, longest, {{1, 0.0625, SharedPrivateCurve::Step, {}}}});
  bundle.occurrences.push_back({0, owner, 0, ramp, {{1, 0, SharedPrivateCurve::Linear, {{0, 0}, {1, 0.25}}}}});
  bundle.events = {{0, 1, 0}, {0, 2, 1}};
  auto bindings = layout->preparePrivate(cs, std::move(bundle));
  require(bindings && bindings->size() == 2, "Could not compile private input context group");
  ProjectPerformance input(identity(0), sampleRate, quantum, cs, host);
  const SharedTransactionHeader stage{{session, generation}, 1, 1, 1, 2, applied, orchestra};
  require(input.stagePrivate(stage, batch(1, {row(10, 0, 0.05), row(11, 4 * quantum, 0.05)}),
              std::move(*bindings)).outcome == SharedTransactionOutcome::Staged,
          "Could not stage private input context group");
  const auto block = [&](uint64_t frame, uint64_t revision) {
    input.boundary(frame, revision, orchestra);
    require(Loader::csoundPerformKsmps(cs) == 0, "Csound ended before the managed voices settled");
    host.performed(cs);
    input.performed(frame);
    return Loader::csoundGetSpout(cs)[0];
  };
  require(block(0, applied) == 0.25, "Staging emitted a private Live voice");
  auto decide = stage;
  decide.command = 2;
  decide.run = 3;
  const auto adoption = input.decidePrivate({decide, SharedTransactionAction::Adopt}, applied, orchestra, 0);
  require(adoption && adoption->outcome == SharedTransactionOutcome::Applied,
          "An unrelated sequenced run change invalidated the private Live batch");
  require(block(quantum, applied) == 0.3125, "The first private voice lost its local control");
  SharedPrivateBundle update;
  update.definitions.push_back({0, 1, "aTone = 2 * gk_blueMachineControl0\noutc aTone, aTone\n"});
  update.occurrences.push_back({0, owner, 0, longest, {{1, 0, SharedPrivateCurve::Linear, {}}}});
  update.events = {{0, 1, 0}};
  auto fresh = layout->preparePrivate(cs, std::move(update));
  require(fresh.has_value(), "Could not stage a replacement before the delayed Live attack");
  const auto delayedAddress = fresh->begin()->second->definition->address;
  auto replacements = layout->preparePrivateRebindings(*fresh);
  require(replacements.size() == 2, "Live rebind needs the original held and waiting occurrences");
  for (auto &binding : replacements) binding.voice->exchangeAttackDefinition(binding.definition);
  fresh.reset();
  replacements.clear();
  for (uint64_t frame = 2; frame < 5; ++frame)
    require(block(frame * quantum, applied + 1) == 0.3125, "A delayed input started early or a private voice stopped");
  // The first rendered k-cycle includes the step after the authored half-ramp.
  require(block(5 * quantum, applied + 1) == 0.625,
          "The delayed Live attack lost its accepted body, onset or local phase");
  const auto stageBody = [&](const std::string &factor) {
    SharedPrivateBundle edit;
    edit.definitions.push_back({0, 1, "aTone = " + factor + " * gk_blueMachineControl0\noutc aTone, aTone\n"});
    edit.occurrences.push_back({0, owner, 0, longest, {{1, 0, SharedPrivateCurve::Linear, {}}}});
    edit.events = {{0, 1, 0}};
    return layout->preparePrivate(cs, std::move(edit));
  };
  auto later = stageBody("3");
  require(later.has_value(), "Compile another future Live definition");
  replacements = layout->preparePrivateRebindings(*later);
  for (auto &binding : replacements) binding.voice->exchangeAttackDefinition(binding.definition);
  replacements.clear();
  later.reset();
  const auto unrelated = stageBody("4");
  require(unrelated && unrelated->begin()->second->definition->address != delayedAddress,
          "A sounding intermediate generation must lease its physical code after its context rebinds again");
  require(count(input.read(identity(2)), Disposition::Started) == 2, "Managed starts were not confirmed");
  require(input.release({identity(2), owner, 10}).disposition == Disposition::Admitted,
          "Could not release just the earlier private voice");
  for (uint64_t frame = 6; frame < 12; ++frame) block(frame * quantum, applied + 1);
  require(block(12 * quantum, applied + 1) == 0.75,
          "Releasing one private voice affected a different occurrence or the Score");
  const auto events = input.read(identity(3));
  require(count(events, Disposition::Finished) == 1 && events.back().token == 10,
          "The earlier occurrence did not retire independently");
  return 0;
}

int actualActivations() {
  using Loader = CsoundLoader;
  if (!Loader::initialize() || !Loader::scoreHostApi()) return 77;
  const auto destroy = [](csound::CSOUND *cs) {
    Loader::csoundReset(cs);
    discardScoreHost(cs);
    Loader::csoundDestroy(cs);
  };
  std::unique_ptr<csound::CSOUND, decltype(destroy)> fixture(Loader::csoundCreate(nullptr, nullptr), destroy);
  auto *cs = fixture.get();
  require(cs && Loader::csoundSetOption(cs, "-n") == 0 && Loader::csoundSetOption(cs, "-d") == 0,
          "Could not configure the project input audio fixture");
  require(compileScoreOrchestra(cs, R"(sr = 48000
ksmps = 16
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-project-performance-targets ProbeNamed
chn_k "score", 3
chn_k "clip", 3
chn_k "input", 3
chn_k "duration", 3
chn_k "pitch", 3
chn_k "p1", 3
chn_k "named", 3
chn_S "first", 3
chn_S "second", 3
instr 1
  iBlueSharedClock = p2
  iBlueSharedDuration = p3
  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration
  kTail release
  xtratim 0.001
  if p5 == 1 then
    chnset kTail + 1, "score"
  elseif p5 == 2 then
    chnset kTail + 1, "clip"
  else
    chnset kTail + 1, "input"
    chnset:i p3, "duration"
    chnset:i p1, "p1"
    chnset:i p4, "pitch"
  endif
  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration
endin
instr ProbeNamed
  iBlueSharedClock = p2
  iBlueSharedDuration = p3
  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration
  chnset:i p1, "named"
  SFirst strget p4
  SSecond strget p5
  chnset SFirst, "first"
  chnset SSecond, "second"
  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration
endin
)") == 0 && hasProjectInputHost(cs) && Loader::csoundStart(cs) == 0,
          "The managed Score/Clips input host could not start");
  const auto &host = *Loader::scoreHostApi();
  require(host.prepare(cs, 2) == 0, "Could not establish the separate voice reservations");
  const double score[]{1.125, 0, 0.2, 60, 1};
  const double clip[]{1.125, 0, 0.2, 60, 2};
  require(host.dispatchWithTiming(cs, 1, score, 5, score[2], 0, score[2]) == 0 &&
              host.dispatchWithTiming(cs, 2, clip, 5, clip[2], 0, clip[2]) == 0,
          "Could not reserve the two sequenced voices at the same pitch and p1");

  auto held = row(10);
  held.pfields.push_back(3.0);
  auto named = row(11, quantum, 0.003);
  named.instrument = std::string("ProbeNamed");
  named.target = 0;
  const std::string first = "one \"quote\"\\literal";
  const std::string second = "caf\xc3\xa9";
  named.pfields = {first, second};
  ProjectPerformance input(identity(0), sampleRate, quantum, cs, host);
  auto unsupported = named;
  unsupported.pfields.push_back(std::string(host.info.maxOwnedStringBytes, 'a'));
  require(input.submit(batch(1, {held, unsupported}), applied, 0).disposition == Disposition::Rejected,
          "An unrepresentable Csound string did not reject every member of the batch");
  require(input.submit(batch(2, {held, named}), applied, 0).disposition == Disposition::Admitted,
          "Sequenced reservations exhausted managed project input capacity");
  const auto block = [&](uint64_t frame) {
    input.boundary(frame, applied, 0);
    require(Loader::csoundPerformKsmps(cs) == 0, "Csound unexpectedly ended the fixture performance");
    host.performed(cs);
    input.performed(frame);
  };
  const auto control = [cs](const char *name) {
    int32_t error = 1;
    const auto value = Loader::csoundGetControlChannel(cs, name, &error);
    require(!error, "Could not read the managed voice observation channel");
    return value;
  };
  const auto stringControl = [cs](const char *name) {
    void *raw = nullptr;
    const auto flags = csound::CSOUND_STRING_CHANNEL | csound::CSOUND_OUTPUT_CHANNEL;
    require(Loader::csoundGetChannelPtr(cs, &raw, name, flags) == 0 && raw,
            "Could not read a managed voice string observation");
    return std::string(static_cast<csound::STRINGDAT *>(raw)->data);
  };

  block(0);
  auto events = input.read(identity(3));
  require(events.size() == 1 && events[0].token == 10 && events[0].frame == 0 &&
              events[0].disposition == Disposition::Started,
          "The first managed voice did not initialize alongside the Score and Clip voices");
  require(control("score") == 1 && control("clip") == 1 && control("input") == 1 &&
              control("duration") == -3 && control("p1") == 1.125 && control("pitch") == 60,
          "The shared input host changed audible p1/p3 or the same-pitch sequenced voices");
  block(quantum);
  events = input.read(identity(4));
  require(events.size() == 1 && events[0].token == 11 && events[0].frame == quantum &&
              events[0].disposition == Disposition::Started && control("named") > 0 &&
              stringControl("first") == first && stringControl("second") == second,
          "The named input did not preserve its delayed onset or both native string arguments");
  require(input.release({identity(5), owner, 10}).disposition == Disposition::Admitted,
          "Could not release one managed activation by its exact token");
  block(2 * quantum);
  require(control("input") == 2 && control("score") == 1 && control("clip") == 1,
          "Releasing managed input also released an overlapping Score or Clip voice");
  for (uint64_t frame = 3; frame < 20; ++frame) block(frame * quantum);
  events = input.read(identity(6));
  require(count(events, Disposition::Released) == 1 && count(events, Disposition::Finished) == 2,
          "The held tail and finite voice did not publish separate terminal activation receipts");
  csound::ScoreTriggerResult scoreActive{}, clipActive{};
  uint32_t scoreState = 0, clipState = 0;
  require(host.trigger(cs, 1, &scoreActive) == 0 && host.trigger(cs, 2, &clipActive) == 0 &&
              host.activation(cs, &scoreActive.activation, &scoreState) == 0 && scoreState == 1 &&
              host.activation(cs, &clipActive.activation, &clipState) == 0 && clipState == 1,
          "Managed activation retirement recycled a sequenced voice handle");
  return 0;
}
} // namespace

int main(int argc, char **argv) {
  try {
    const std::string_view mode = argc == 2 ? argv[1] : "";
    if (mode == "reservation") {
      reservationAndCancellation();
      selfTurnoffDuringInitialization();
      privateLiveTransactions();
    }
    else if (mode == "saturation") saturationAndPanic();
    else if (mode == "activations") return actualActivations();
    else if (mode == "private-live") return privateLiveActivations();
    else throw std::runtime_error("Specify a project input test mode");
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
