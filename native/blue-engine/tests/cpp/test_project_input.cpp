#include "csound/CsoundLoader.h"
#include "csound/RuntimeScoreHost.h"
#include "engine/ProjectPerformance.h"

#include <algorithm>
#include <array>
#include <iostream>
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
    }
    else if (mode == "saturation") saturationAndPanic();
    else if (mode == "activations") return actualActivations();
    else throw std::runtime_error("Specify a project input test mode");
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
