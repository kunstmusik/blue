#include "automation/AutomationStore.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"
#include "csound/RuntimeScorePreparedReader.h"
#include "csound/CsoundLoader.h"
#include "csound/CsoundRuntimeServices.h"
#include "engine/CsoundEngine.h"
#include "engine/RuntimeScoreSession.h"
#include "ipc/SharedMemory.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <initializer_list>
#include <iostream>
#include <limits>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>

namespace {
constexpr int kCtestSkipReturnCode = 77;
using Loader = blue::CsoundLoader;

void require(bool condition, const std::string &message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

void checkQualifiedOrdinaryStartup() {
  using namespace blue;
  for (const int count : {256, 257, 0}) {
    CsoundEngine engine;
    engine.setThreadPriorityElevationEnabled(false);
    require(engine.create() && engine.setOption("-+rtaudio=null -n -d -m0"), engine.getLastError());
    std::string orc = "sr=48000\nksmps=32\nnchnls=2\n0dbfs=1\n"
                      "gkManual chnexport \"manual\", 3\ngkManual init 0\n";
    std::string body = "instr 1\nkSum = 0\n";
    std::vector<std::pair<std::string, double>> controls{{"manual", .125}};
    for (int i = 0; i < count; ++i) {
      const auto id = "gkExport" + std::to_string(i);
      orc += id + " chnexport \"" + id + "\", 3\n" + id + " init 0\n";
      body += "kSum += " + id + "\n";
      controls.emplace_back(id, 0.);
      require(engine.getAutomationStore()->createAutomation(
                  id, AutomationCurve::LINEAR, {{0., .5}, {1., .5}}, true, "-1") ==
                  AutomationPrepareError::Ok, "Could not prepare a qualified startup curve");
    }
    body += "aLeft = kSum / 256\naRight = gkManual\nout aLeft, aRight\nendin\n";
    require(engine.compileOrc(orc + body) && engine.readScore("i1 0 .05") &&
                engine.observeMaster(4096), engine.getLastError());
    if (!count) controls.emplace_back("absent", .25);
    if (count != 256) {
      require(!engine.start(&controls) && !engine.isRunning() &&
                  engine.readMaster(0, 0).samples.empty() &&
                  engine.getLastError().find(count ? "Too many active" : "absent") != std::string::npos,
              "Invalid channel set reached the performer or failed for the wrong reason");
      require(engine.create() && engine.setOption("-n -d -m0") &&
                  engine.compileOrc(orc + body) && engine.readScore("i1 0 .05"),
              "Could not create a new owned session after rejection");
      // The rejected 257 definitions must not participate in this pass.
      const std::vector<std::pair<std::string, double>> fixed{{"manual", .25}};
      require(engine.start(&fixed), "A rejected pass left stale automation on the server");
      engine.stop();
    } else {
      require(engine.start(&controls), engine.getLastError());
      const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(5);
      while (engine.isRunning() && std::chrono::steady_clock::now() < deadline)
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
      const auto master = engine.readMaster(0, 0);
      require(!engine.isRunning() && master.closed && !master.overflow &&
                  master.samples.size() >= 2 && master.samples[0] == .5 && master.samples[1] == .125,
              "Expected all 256 curves and the fixed control on the first block");
    }
    engine.destroy();
  }
}

void checkQualifiedErrorCount() {
  using namespace blue;
  if (!CsoundLoader::csoundErrCnt) return;
  CsoundEngine engine;
  engine.setThreadPriorityElevationEnabled(false);
  const std::vector<std::pair<std::string, double>> controls;
  require(engine.create() && engine.setOption("-+rtaudio=null -n -d -m0") &&
              engine.compileOrc("sr=48000\nksmps=32\nnchnls=2\n0dbfs=1\n"
                                "instr 1\niInvalid table 0, 9999\nendin\n") &&
              engine.readScore("i1 0 .05\nf0 .1") && engine.start(&controls),
          "Could not start the deleted-note fixture");
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(5);
  while (engine.isRunning() && std::chrono::steady_clock::now() < deadline)
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  const auto failed = engine.getStateSnapshot();
  require(failed.stopReason == EngineStopReason::FAILED && failed.passId != 0 &&
              failed.failureReason == EngineFailureReason::CSOUND_ERRORS && failed.csoundErrors == 1,
          "A deleted note must report one counted failure on the active pass");
  engine.destroy();
  const auto empty = engine.getStateSnapshot();
  require(empty.failureReason == EngineFailureReason::OTHER && !empty.csoundErrors && !empty.passId,
          "Destroyed engine retained the failed pass");
}

void checkStockScoreWakesWhenParked() {
  using namespace blue;
  using Kind = RuntimeScoreSharedKind;
  using Result = RuntimeScoreSharedResultCode;
  using Transport = RuntimeScoreWireTransport;
  CsoundEngine engine;
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -d -m0") &&
              engine.compileOrc(R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets
;@blue-score-shared-v1
;@blue-score-shared-stock-v1
chn_k "parked-level", 3
instr 1
  kLevel chnget "parked-level"
  aLevel upsamp kLevel
  outs aLevel, aLevel
endin
)") && engine.readScore("i 1 0 -1\nf 0 z"),
          "Could not compile the stock Score fixture: " + engine.getLastError());
  const auto readiness = engine.runtimeScoreSharedSnapshot({});
  require(readiness.readiness == RuntimeScoreSharedReadiness::READY, "Stock Score is unavailable");
  const RuntimeScoreOwner owner{4, readiness.owner.generation};
  RuntimeScoreSharedCandidate candidate;
  candidate.score = {owner, 1, 0, 0, 0, {{0, 60, false}}, {}, {}};
  require(engine.publishRuntimeScoreShared(std::move(candidate)).code == Result::READY && engine.start(),
          "Could not park the stock Score fixture: " + engine.getLastError());

  const auto snapshot = [&] { return engine.runtimeScoreSharedSnapshot({owner, 0}); };
  const auto waitFor = [&](auto predicate, const char *message) {
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
    while (!predicate()) {
      require(std::chrono::steady_clock::now() < deadline, message);
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
  };
  waitFor([&] { return snapshot().appliedRevision == 1; }, "The initial stock revision did not apply");
  const auto submit = [&](uint64_t id, Kind kind) {
    const auto observed = snapshot();
    require(engine.controlRuntimeScoreShared({owner, id, observed.appliedRevision, observed.runToken, kind}).code ==
                Result::READY,
            "Stock transport control was not queued");
  };
  submit(1, Kind::PLAY);
  waitFor([&] { return snapshot().frame > 0; }, "A parked stock Score did not wake for Play");
  submit(2, Kind::PAUSE);
  waitFor([&] { return snapshot().transport == Transport::PAUSED; }, "The stock Score did not pause");
  const auto paused = snapshot().frame;
  CsoundEngine::ChannelWriteReceipt write;
  require(engine.setChannels({{"parked-level", 0.25}}, &write), "Could not queue the paused control write");
  waitFor([&] { return engine.channelWriteProgress().drained.position == write.position; },
          "The paused stock Score did not consume a channel write");
  require(snapshot().frame == paused, "A paused control write consumed an audio block");
  submit(3, Kind::RESUME);
  waitFor([&] { return snapshot().frame > paused; }, "The paused stock Score did not wake on Resume");
  submit(4, Kind::PAUSE);
  waitFor([&] { return snapshot().transport == Transport::PAUSED; }, "The resumed stock Score did not pause again");
  engine.stop();
  require(!engine.isRunning(), "Stopping a paused stock Score did not terminate its performance");
}

void checkWideRoutingMeterUsesNativeValues() {
  blue::CsoundEngine engine;
  require(engine.create() && engine.setOption("-n -d -m0") && engine.compileOrc(R"(sr = 48000
ksmps = 16
nchnls = 256
0dbfs = 1
;@blue-live-mixer-v1
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-routing-v1 256
;@blue-live-mixer-route-strip 0 0 1 1 0 0 1
;@blue-live-mixer-route-strip 1 2 65535 1 0 0 1
;@blue-live-mixer-route-strip 2 1 1 1 0 0 1
instr 1
  iRegistered blueMixerBind
  kChanged blueMixerRouteBegin
  aSignal = 0.25
  blueMixerRouteMeter 2, 255, aSignal, 1
  kCompleted blueMixerEnd
endin
)") && engine.readScore("i 1 0 -1\nf 0 z") && engine.start(),
          "Could not start the wide routing mixer: " + engine.getLastError());
  const auto channels = engine.getChannelBindings();
  require(channels && std::none_of(channels->controlChannels.begin(), channels->controlChannels.end(),
              [](const auto &entry) { return entry.first.rfind("bm_meter_", 0) == 0; }),
          "Native route metering registered Csound control channels");
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
  auto snapshot = engine.getMeterValuesSnapshot();
  while (!snapshot && std::chrono::steady_clock::now() < deadline) {
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
    snapshot = engine.getMeterValuesSnapshot();
  }
  require(snapshot && snapshot->nchnls == 256 && snapshot->channels.size() == 1,
          "The wide meter snapshot did not expose exactly the active return");
  const auto &meter = snapshot->channels.front();
  require(meter.csdKey == "route_2_1" && meter.rms.size() == 256 && meter.rms[255] == 0.25 &&
              meter.peak[255] == 0.25 && meter.rms[254] == 0,
          "Native wide meter telemetry lost its route or lane");
  engine.stop();
}

void checkSharedPlaybackOriginalHost() {
  const std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>
      instance(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  auto *csound = instance.get();
  require(csound != nullptr, "Could not create the original-orchestra fixture");
  require(Loader::csoundSetOption(csound, "-n -d -m0") == 0, "Could not select null output");
  require(blue::compileScoreOrchestra(csound, R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
instr 1
  iBlueSharedClock = p2
  iBlueSharedDuration = p3
  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration
  Sp1 sprintf "original-p1-%d", p4
  Sp2 sprintf "original-p2-%d", p4
  Sp3 sprintf "original-p3-%d", p4
  chnset p1, Sp1
  chnset p2, Sp2
  chnset p3, Sp3
  a0 linsegr 1, 0.010, 0
  if p4 == 1 then
    outs a0 * p2, a0 * 0
  else
    outs a0 * 0, a0 * p2
  endif
  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration
endin
)") == 0 && blue::hasSharedPlaybackHost(csound), "Could not compile the shared declarations");
  require(Loader::csoundStart(csound) == 0, "Could not start original-orchestra fixture");
  const auto &host = *Loader::scoreHostApi();
  require(host.prepare(csound, 8) == 0, "Could not prepare the shared original targets");
  const auto block = [&] {
    require(Loader::csoundPerformKsmps(csound) == 0, "Original orchestra stopped");
    host.performed(csound);
    return Loader::csoundGetSpout(csound);
  };
  for (int i = 0; i < 6; ++i) block();
  constexpr double left[]{1.125, 17, 2, 1};
  constexpr double right[]{1.125, 17, 2, 2};
  blue::csound::ScoreTriggerResult first{}, second{};
  require(host.dispatchWithStart(csound, 1, left, 4, 2, .125) == 0 &&
              host.trigger(csound, 1, &first) == 0 &&
              host.dispatchWithStart(csound, 2, right, 4, 2, .250) == 0 &&
              host.trigger(csound, 2, &second) == 0,
          "Could not reserve original fractional targets");
  const auto *audio = block();
  require(audio && audio[0] == .125 && audio[1] == .250, "Warm output used the absolute stream clock for audible p2");
  require(host.trigger(csound, 1, &first) == 0 && first.state == 1 &&
              host.trigger(csound, 2, &second) == 0 && second.state == 1 &&
              first.activation.slot != second.activation.slot,
          "The same authored p1 did not produce two distinct receipts");
  int error = 0;
  require(Loader::csoundGetControlChannel(csound, "original-p1-1", &error) == 1.125 && error == 0 &&
              Loader::csoundGetControlChannel(csound, "original-p2-1", &error) == .125 && error == 0 &&
              Loader::csoundGetControlChannel(csound, "original-p3-1", &error) == 2 && error == 0,
          "Shared init modified the authored Score fields");
  uint32_t state = 0;
  require(host.release(csound, &first.activation, &state) == 0 && state == 2,
          "Could not release the chosen activation");
  audio = block();
  require(audio[0] > 0 && audio[1] == .250, "Outgoing tail or peer voice stopped at the switch");
  for (int i = 0; i < 10; ++i) audio = block();
  require(audio[0] == 0 && audio[1] == .250, "Scoped release affected the peer or failed to finish");
  blue::discardScoreHost(csound);
}

void checkSharedOrchestraHelperClock() {
  using namespace blue;
  using Boundary = RuntimeScoreSession::Boundary;
  using Control = RuntimeScoreSharedKind;
  using Result = RuntimeScoreSharedResultCode;
  constexpr uint32_t quantum = 16;
  constexpr uint32_t rate = 44100;
  const auto create = [] {
    std::unique_ptr<csound::CSOUND, csound::csoundDestroy_t> cs{
        Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
    require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0, "Could not create the helper fixture");
    return cs;
  };
  const std::string globals = "sr = 44100\nksmps = 16\nnchnls = 2\n0dbfs = 1\n";
  const auto helper = [](const char *number, const char *clock) {
    return std::string("opcode clockFixture, a, 0\nsetksmps 1\nkPeriod = ") + clock +
        "\naPeriod upsamp kPeriod * 0.000125\nxout aPeriod\nendop\ninstr " + number + R"(
  aPhase phasor 49
  aClock clockFixture
  outs aPhase * 0.125, aClock
endin
)";
  };
  auto reference = create();
  require(Loader::csoundCompileOrc(reference.get(), (globals + helper("2", "timek:k()")).c_str(), 0) == 0,
          "Could not compile the stock helper and local k-rate clock");
  Loader::csoundEventString(reference.get(), "i 2 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(reference.get()) == 0, "Could not start the stock reference");

  auto hosted = create();
  const std::string orchestra = globals + R"(;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-pinned 1
;@blue-live-orchestra-helper 2 64
instr 1
iBlueSharedClock = p2
iBlueSharedDuration = p3
p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration
p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration
endin
)" + helper("64", "blueOrchestraClock:k()");
  require(compileScoreOrchestra(hosted.get(), orchestra) == 0, "Could not compile the parked helper layout");
  Loader::csoundEventString(hosted.get(), "f 0 z", 0);
  require(Loader::csoundStart(hosted.get()) == 0, "Could not open the parked host");
  constexpr RuntimeScoreOwner owner{2, 1};
  RuntimeScoreSession session(owner, rate, quantum, hosted.get(), *Loader::scoreHostApi(), {}, {}, false, true);
  session.bindOrchestraLayout(stockOrchestraRevision(hosted.get()));
  require(session.orchestraLayout() && session.orchestraLayout()->ready(), "The helper layout was not ready");
  RuntimeScoreSharedCandidate candidate;
  candidate.score = {owner, 1, 0, 1, 0, {{0, 60, false}}, {{1, 0, .01, {1, 0, .01}}}, {}};
  candidate.score.loop = RuntimeScoreLoop{true, 0, .002};
  candidate.scoreTrackKeys = {0};
  candidate.scoreOrder = {0};
  std::string error;
  require(session.publishShared(std::move(candidate)).code == Result::READY &&
              session.prepareHost() && session.bindInitialChannels(error), "Could not prepare the shared Score");
  const auto step = [&] {
    require(session.boundary() == Boundary::Continue && Loader::csoundPerformKsmps(hosted.get()) == 0,
            "The helper fixture failed a shared playback block");
    session.didPerformBlock();
    return Loader::csoundGetSpout(hosted.get());
  };
  for (unsigned block = 0; block < 31; ++block) {
    const auto *samples = step();
    require(std::all_of(samples, samples + quantum * 2, [](double value) { return value == 0; }),
            "The project helper started before the first musical run");
  }
  const auto control = [&](uint64_t identity, Control kind) {
    const auto observed = session.sharedSnapshot({owner, 0});
    require(session.controlShared({owner, identity, 1, observed.runToken, kind}).code == Result::READY,
            "Could not control the shared helper run");
  };
  control(1, Control::PLAY);
  for (unsigned block = 0; block < 40; ++block) {
    if (block == 18) {
      require(session.sharedSnapshot({owner, 0}).pass >= 2, "The helper fixture did not wrap the Score");
      control(2, Control::STOP);
    }
    if (block == 24) control(3, Control::PLAY);
    const auto *played = step();
    require(Loader::csoundPerformKsmps(reference.get()) == 0, "The stock helper reference ended early");
    const auto *expected = Loader::csoundGetSpout(reference.get());
    require(std::equal(expected, expected + quantum * 2, played),
            "The helper phase or transport-relative local clock differs from the stock reference");
  }
  session.finish();
  discardScoreHost(hosted.get());
}

void checkSharedAllocationSuppression() {
  using Boundary = blue::RuntimeScoreSession::Boundary;
  using Result = blue::RuntimeScoreSharedResultCode;
  using Instance = std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>;
  const auto instance = [] {
    Instance cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0,
            "Could not create the allocation fixture");
    return cs;
  };
  const std::string globals = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
)";
  const std::string signal = R"(  aSignal = p4
  outs aSignal, aSignal
)";
  const auto note = [](uint64_t id, int start, int end, int target, double amplitude) {
    // Choose exact control boundaries for onset and duration.
    constexpr double period = 64.0 / 48000.0;
    return blue::RuntimeScoreEvent{id, start * period, end * period,
                                   {double(target), start * period, (end - start) * period, amplitude}};
  };
  const std::vector notes{note(1, 0, 16, 1, .25), note(2, 8, 32, 1, .125), note(3, 36, 44, 1, .5)};
  std::ostringstream score;
  score << std::setprecision(17);
  for (const auto &row : notes)
    score << "i 1 " << row.pfields[1] << ' ' << row.pfields[2] << ' ' << row.pfields[3] << '\n';
  for (const char *limit : {"maxalloc 1, 1\n", "cpuprc 1, 60\n"}) {
    auto stock = instance();
    const std::string stockCsd = "<CsoundSynthesizer>\n<CsInstruments>\n" + globals + limit +
        "instr 1\n" + signal + "endin\n</CsInstruments>\n<CsScore>\n" + score.str() +
        "f 0 1\n</CsScore>\n</CsoundSynthesizer>\n";
    require(Loader::csoundCompileCSD(stock.get(), stockCsd.c_str(), 1, 0) == 0 &&
                Loader::csoundStart(stock.get()) == 0, "Could not start the stock allocation fixture");

    auto shared = instance();
    const std::string wrap = R"(  iStart = p2
  iDuration = p3
  p2, p3 blueSharedVoice p1, iStart, iDuration
)";
    const std::string end = "  p2, p3 blueSharedTime iStart, iDuration\nendin\n";
    const std::string sharedOrchestra = globals + limit +
        ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets 1 2\n;@blue-score-shared-v1\n" +
        "instr 1\n" + wrap + signal + end + "instr 2\n" + wrap +
        "  iInvalid table 0, 9999\n" + end;
    require(blue::compileScoreOrchestra(shared.get(), sharedOrchestra) == 0 &&
                Loader::csoundStart(shared.get()) == 0, "Could not start the shared allocation fixture");
    const blue::RuntimeScoreOwner owner{1, 1};
    blue::RuntimeScoreSession session(owner, 48000, 64, shared.get(), *Loader::scoreHostApi(), {}, {}, false, true);
    blue::RuntimeScoreSharedCandidate candidate;
    candidate.score = {owner, 1, 0, 1, 0, {{0, 60, false}}, notes, {}};
    candidate.score.events.push_back(note(4, 48, 56, 2, 0));
    candidate.trackKeys = {1};
    candidate.scoreTrackKeys = {1, 1, 1, 1};
    candidate.scoreOrder = {0, 1, 2, 3};
    std::string error;
    require(session.publishShared(std::move(candidate)).code == Result::READY &&
                session.prepareHost() && session.bindInitialChannels(error) &&
                session.boundary() == Boundary::Continue, "Could not prepare the shared allocation fixture");
    require(session.controlShared({owner, 1, 1, 0, blue::RuntimeScoreSharedKind::PLAY}).code == Result::READY,
            "Could not play the shared allocation fixture");
    for (int i = 0; i < 48; ++i) {
      require(session.boundary() == Boundary::Continue && Loader::csoundPerformKsmps(shared.get()) == 0 &&
                  Loader::csoundPerformKsmps(stock.get()) == 0, "A suppressed voice stopped shared playback");
      session.didPerformBlock();
      const auto *reference = Loader::csoundGetSpout(stock.get());
      require(reference && std::equal(reference, reference + 128, Loader::csoundGetSpout(shared.get())),
              "Shared output differs from stock at an allocation limit");
      if (i == 8) require(reference[0] == .25, "The first note must sound alone at the rejected onset");
      if (i == 36) require(reference[0] == .5, "A later allocation must succeed");
    }
    require(session.boundary() == Boundary::Continue && Loader::csoundPerformKsmps(shared.get()) == 0,
            "Could not execute the genuine initialization error");
    session.didPerformBlock();
    require(session.boundary() == Boundary::Failed &&
                session.sharedSnapshot({owner, 0}).readiness == blue::RuntimeScoreSharedReadiness::HOST_FAULT,
            "A real initialization error must still close shared playback");
    session.finish();
    blue::discardScoreHost(shared.get());
  }
}

void checkSharedPlaybackAudibleFieldTime() {
  using blue::RuntimeScoreSharedKind;
  using blue::RuntimeScoreSharedResultCode;
  using blue::RuntimeScoreSharedSourceKind;
  using Instance = std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>;
  const auto instance = [] {
    Instance csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    require(csound && Loader::csoundSetOption(csound.get(), "-n -d -m0") == 0, "Could not create the p-field fixture");
    return csound;
  };
  const std::string globals = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
)";
  const std::string observe = R"(
  SStart sprintf "start-%d", p4
  SDuration sprintf "duration-%d", p4
  chnset p2, SStart
  chnset p3, SDuration
  aOn init 1
  aOff init 0
  if p4 == 1 then
    outs aOn, aOff
  else
    outs aOff, aOn
  endif
)";
  const std::string wet = R"(
  chnset p4, "terminal-wet"
  aWet = p4
  aDry init 0
  outs aDry, aWet
)";
  const std::string reader = R"(
  aSample = p4
  aSilent init 0
  outs aSample, aSilent
)";
  auto stock = instance();
  const auto stockCsd = "<CsoundSynthesizer>\n<CsInstruments>\n" + globals + "instr 1\n" + observe +
      "endin\ninstr 35\n" + wet + "endin\ninstr 36\n" + reader +
      "endin\n</CsInstruments>\n<CsScore>\nt 0 120\ni 1.125 1 0.3 1\ni 1.125 2.125 0.2495 2\n"
      "i 36 2 0.4 0.125 0 0 1 0 0 0 0 0\ni 35 2.4 0.03 0.75\nf 0 6\n"
      "</CsScore>\n</CsoundSynthesizer>\n";
  require(Loader::csoundCompileCSD(stock.get(), stockCsd.c_str(), 1, 0) == 0 &&
          Loader::csoundStart(stock.get()) == 0, "Could not start the stock performed Score");

  const auto wrap = [](const std::string &body) {
    return "  iBlueSharedClock = p2\n"
           "  iBlueSharedDuration = p3\n"
           "  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n" + body +
           "  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\n";
  };
  auto shared = instance();
  const auto sharedOrchestra = globals +
      ";@blue-score-host-v1\r\n;@blue-score-clips-v2\r\n;@blue-clip-targets 1 35 36\r\n;@blue-score-shared-v1\r\n"
      ";@blue-shared-automation-targets 35\r\n"
      "instr 1\n" +
      wrap(observe) + "endin\ninstr 35\n" + wrap(wet) + "endin\ninstr 36\n" + wrap(reader) + "endin\n";
  {
    auto unbound = instance();
    auto invalid = sharedOrchestra;
    const auto marker = invalid.find(";@blue-shared-automation-targets 35");
    invalid.replace(marker, sizeof(";@blue-shared-automation-targets 35") - 1,
                    ";@blue-shared-automation-targets 37");
    require(blue::compileScoreOrchestra(unbound.get(), invalid) == -1, "Automation targets must be compiled originals");
  }
  require(blue::compileScoreOrchestra(shared.get(), sharedOrchestra) == 0 &&
          Loader::csoundStart(shared.get()) == 0, "Could not start the shared performed Score");
  const blue::RuntimeScoreOwner owner{1, 1};
  blue::RuntimeScoreSession session(owner, 48000, 64, shared.get(), *Loader::scoreHostApi(), {}, {}, false, true);
  blue::RuntimeScoreSharedCandidate candidate;
  candidate.score = {owner, 1, 0, 20, 0.25, {{0, 120, false}},
                     {{1, 15, 15.3, {1.125, 15, 0.3, 1}},
                      {5, 16, 18, {36, 16, 2, 0.125, 0, 0, 1, 0, 0, 0, 0, 0}},
                      {3, 16.4, 16.45, {1.125, 16.4, 0.05, 9}},
                      {4, 16.4, 16.43, {35, 16.4, 0.03, 0.75}}}, {}};
  candidate.score.clips = std::vector<blue::RuntimeScoreClip>{
      {4, 4, false, {{2, 0.125, 0.3745, {1.125, 0.125, 0.2495, 2}}}, 0, 5}};
  candidate.trackKeys = {5, 6, 10};
  candidate.scoreTrackKeys = {6, 10, 6, 0};
  candidate.scoreOrder = {0, 1, 2, 3};
  candidate.readerEntries = {{0, 5, 6, 1, 0, 48000, 0}};
  std::string error;
  require(session.publishShared(std::move(candidate)).code == RuntimeScoreSharedResultCode::READY &&
          session.prepareHost() && session.bindInitialChannels(error), "Could not prepare the native shared session");
  const auto step = [&] {
    require(session.boundary() == blue::RuntimeScoreSession::Boundary::Continue &&
            Loader::csoundPerformKsmps(shared.get()) == 0, "Shared native performance stopped early");
    session.didPerformBlock();
  };
  for (int i = 0; i < 6; ++i) step();
  auto play = blue::RuntimeScoreSharedControl{owner, 1, 1, 0, RuntimeScoreSharedKind::PLAY};
  play.positionBeat = 14;
  play.boundedEndBeat = 16.4;
  require(session.controlShared(play).code == RuntimeScoreSharedResultCode::READY, "Could not play selected range");
  step();
  const auto active = session.sharedSnapshot({owner, 0});
  auto overlay = blue::RuntimeScoreSharedControl{owner, 2, 1, active.runToken, RuntimeScoreSharedKind::RESERVE};
  overlay.crossing = blue::RuntimeScoreSharedBeat{16, 0};
  overlay.prepared = true;
  overlay.changes = {{5, {RuntimeScoreSharedSourceKind::CLIP, 4}}};
  require(session.controlShared(overlay).code == RuntimeScoreSharedResultCode::RESERVED, "Could not schedule the Clip overlay");
  int firstDifference = -1;
  for (int i = 0; i < 920; ++i) {
    require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock p-field performance stopped early");
    const auto *stockBlock = Loader::csoundGetSpout(stock.get());
    const auto *sharedBlock = Loader::csoundGetSpout(shared.get());
    if (firstDifference < 0 && !std::equal(stockBlock, stockBlock + 128, sharedBlock)) firstDifference = i * 64;
    step();
  }
  for (auto *name : {"start-1", "duration-1", "start-2", "duration-2", "terminal-wet"}) {
    int stockError = -1, sharedError = -1;
    const auto expected = Loader::csoundGetControlChannel(stock.get(), name, &stockError);
    const auto actual = Loader::csoundGetControlChannel(shared.get(), name, &sharedError);
    require(stockError == 0 && sharedError == 0 && expected > 0 && actual == expected,
            std::string("Warm selected Score/Clip p-field differs from stock: ") + name);
  }
  require(firstDifference < 0, "Stock playback with a bounded reader and terminal automation differs at frame " + std::to_string(firstDifference));
  session.finish();
  blue::discardScoreHost(shared.get());
}

void checkSharedLegatoEntryAgainstStock() {
  using blue::ClipLaunchMode;
  using blue::RuntimeScoreSharedKind;
  using blue::RuntimeScoreSharedResultCode;
  using blue::RuntimeScoreSharedSourceKind;
  using Instance = std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>;
  const auto instance = [] {
    Instance csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    require(csound && Loader::csoundSetOption(csound.get(), "-n -d -m0") == 0, "Could not create Legato fixture");
    return csound;
  };
  for (const double rate : {32000, 44100, 48000, 88200, 96000, 192000}) {
    const std::string globals = "sr = " + std::to_string(rate) + "\nksmps = 64\nnchnls = 2\n0dbfs = 1\n";
    const std::string body = "  aSample = p4\n  outs aSample, aSample\n";
    const auto sharedOrchestra = globals +
        ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets 1\n;@blue-score-shared-v1\n"
        "instr 1\n"
        "  iBlueSharedClock = p2\n"
        "  iBlueSharedDuration = p3\n"
        "  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n" + body +
        "  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\nendin\n";
    for (const auto mode : {ClipLaunchMode::FromProject, ClipLaunchMode::FromClip}) {
      const double phase = mode == ClipLaunchMode::FromProject ? 128 : 64;
      std::ostringstream stockRows;
      stockRows << std::setprecision(17);
      std::vector<blue::RuntimeScoreEvent> notes;
      const int offsets[] = {-33, -31, 0, 31, 33};
      for (size_t i = 0; i < std::size(offsets); ++i) {
        const auto onset = (phase + offsets[i]) / rate;
        const auto tag = (1u << i) / 64.0;
        notes.push_back({i + 1, onset, onset + 0.5, {1, onset, 0.5, tag}});
        if (offsets[i] >= -32) stockRows << "i 1 " << (128 + offsets[i]) / rate << " 0.5 " << tag << '\n';
      }
      auto stock = instance();
      const auto stockCsd = "<CsoundSynthesizer>\n<CsInstruments>\n" + globals + "instr 1\n" + body +
          "endin\n</CsInstruments>\n<CsScore>\n" + stockRows.str() + "f 0 1\n</CsScore>\n</CsoundSynthesizer>\n";
      require(Loader::csoundCompileCSD(stock.get(), stockCsd.c_str(), 1, 0) == 0 &&
                  Loader::csoundStart(stock.get()) == 0, "Could not start stock Legato reference");

      auto shared = instance();
      require(blue::compileScoreOrchestra(shared.get(), sharedOrchestra) == 0 &&
                  Loader::csoundStart(shared.get()) == 0, "Could not start shared Legato fixture");
      const blue::RuntimeScoreOwner owner{1, 1};
      blue::RuntimeScoreSession session(owner, rate, 64, shared.get(), *Loader::scoreHostApi(), {}, {}, false, true);
      blue::RuntimeScoreSharedCandidate candidate;
      candidate.score = {owner, 1, 0, 1, 0.25, {{0, 60, false}}, {}, {}};
      candidate.trackKeys = {7};
      candidate.score.clips = std::vector<blue::RuntimeScoreClip>{
          {3, 1, true, {{1, 0, 0.5, {1, 0, 0.5, 0}}}, 0, 7},
          {4, 1, true, std::move(notes), 0, 7}};
      std::string error;
      require(session.publishShared(std::move(candidate)).code == RuntimeScoreSharedResultCode::READY &&
                  session.prepareHost() && session.bindInitialChannels(error), "Could not prepare Legato");
      const auto step = [&] {
        require(session.boundary() == blue::RuntimeScoreSession::Boundary::Continue &&
                    Loader::csoundPerformKsmps(shared.get()) == 0, "Shared Legato stopped early");
        session.didPerformBlock();
      };
      step();
      require(session.controlShared({owner, 1, 1, 0, RuntimeScoreSharedKind::PLAY}).code ==
                  RuntimeScoreSharedResultCode::READY, "Could not start musical transport");
      const auto launch = [&](uint64_t command, uint64_t clip, double beat, ClipLaunchMode entry) {
        const auto status = session.sharedSnapshot({owner, 0});
        auto request = blue::RuntimeScoreSharedControl{owner, command, 1, status.runToken, RuntimeScoreSharedKind::RESERVE};
        request.prepared = true;
        request.crossing = blue::RuntimeScoreSharedBeat{beat, 0};
        request.changes = {{7, {RuntimeScoreSharedSourceKind::CLIP, clip}, entry}};
        require(session.controlShared(request).code == RuntimeScoreSharedResultCode::RESERVED,
                "Could not stage Legato crossing");
      };
      for (int block = 0; block < 6; ++block) {
        if (block == 1) launch(2, 3, 64 / rate, ClipLaunchMode::FromStart);
        if (block == 2) launch(3, 4, 128 / rate, mode);
        step();
        require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock Legato reference stopped early");
        const auto *reference = Loader::csoundGetSpout(stock.get());
        const auto *actual = Loader::csoundGetSpout(shared.get());
        require(std::equal(reference, reference + 128, actual),
                "Stock Legato samples differ at rate " + std::to_string(rate) + " block " + std::to_string(block));
      }
      session.finish();
      blue::discardScoreHost(shared.get());
    }
  }
}

void checkSharedAutomationAtSeek() {
  using Instance = std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>;
  const auto instance = [] {
    Instance csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    require(csound && Loader::csoundSetOption(csound.get(), "-n -d -m0") == 0, "Could not create the automation fixture");
    return csound;
  };
  const std::string header = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
gkWet init 0.125
instr 99
  aWet = gkWet
  outs aWet, aWet
endin
alwayson 99
)";
  auto stock = instance();
  const auto csd = "<CsoundSynthesizer>\n<CsInstruments>\n" + header +
      "instr 35\ngkWet line p4, p3, p5\nendin\n</CsInstruments>\n"
      "<CsScore>\nt 0 120\ni 35 0 2 0.5 1\nf 0 2\n</CsScore>\n</CsoundSynthesizer>\n";
  require(Loader::csoundCompileCSD(stock.get(), csd.c_str(), 1, 0) == 0 &&
          Loader::csoundStart(stock.get()) == 0, "Could not compile the cropped stock ramp");
  auto shared = instance();
  const auto orchestra = header +
      ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets 35\n;@blue-score-shared-v1\n"
      ";@blue-shared-automation-targets 35\n"
      "instr 35\niBlueSharedClock = p2\niBlueSharedDuration = p3\n"
      "p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n"
      "gkWet line p4, p3, p5\n"
      "p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\nendin\n";
  require(blue::compileScoreOrchestra(shared.get(), orchestra) == 0 &&
          Loader::csoundStart(shared.get()) == 0, "Could not compile the live automation ramp");

  using Kind = blue::RuntimeScoreSharedKind;
  using Result = blue::RuntimeScoreSharedResultCode;
  const blue::RuntimeScoreOwner owner{3, 1};
  blue::RuntimeScoreSession session(owner, 48000, 64, shared.get(), *Loader::scoreHostApi(), {}, {}, false, true);
  blue::RuntimeScoreSharedCandidate candidate;
  candidate.score = {owner, 1, 0, 4, 0, {{0, 120, false}}, {{1, 0, 4, {35, 0, 4, 0, 1}}}, {}};
  candidate.scoreTrackKeys = {0};
  candidate.scoreOrder = {0};
  std::string error;
  require(session.publishShared(std::move(candidate)).code == Result::READY &&
          session.prepareHost() && session.bindInitialChannels(error), "Could not prepare shared automation");
  const auto step = [&] {
    require(session.boundary() == blue::RuntimeScoreSession::Boundary::Continue &&
            Loader::csoundPerformKsmps(shared.get()) == 0, "Live automation stopped early");
    session.didPerformBlock();
  };
  step();
  require(session.controlShared({owner, 1, 1, 0, Kind::PLAY}).code == Result::READY, "Could not start the full ramp");
  step();
  const auto token = session.sharedSnapshot({owner, 0}).runToken;
  auto seek = blue::RuntimeScoreSharedControl{owner, 2, 1, token, Kind::SEEK};
  seek.positionBeat = 2;
  require(session.controlShared(seek).code == Result::READY, "Could not seek into the ramp");
  for (int block = 0; block < 32; ++block) {
    require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock ramp stopped early");
    step();
    const auto *expected = Loader::csoundGetSpout(stock.get());
    const auto *actual = Loader::csoundGetSpout(shared.get());
    require(expected[0] > 0.4 && std::equal(expected, expected + 128, actual),
            "Live automation after seek differs from the cropped stock ramp in block " + std::to_string(block));
  }
  session.finish();
  blue::discardScoreHost(shared.get());
}

void checkLegacyFiniteVoiceRelease() {
  const std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>
      instance(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  auto *csound = instance.get();
  require(csound != nullptr, "Failed to create legacy overlap fixture");
  require(Loader::csoundSetOption(csound, "-n") == 0, "Failed to select null audio");
  require(Loader::csoundSetOption(csound, "-d") == 0, "Failed to disable displays");
  require(Loader::csoundCompileOrc(csound, R"(
sr = 48000
ksmps = 48
nchnls = 1
0dbfs = 1
instr 1
  Sp1 sprintf "p1-%d", p4
  Sp2 sprintf "p2-%d", p4
  Sp3 sprintf "p3-%d", p4
  Sblocks sprintf "blocks-%d", p4
  Srelease sprintf "release-%d", p4
  chnset p1, Sp1
  chnset p2, Sp2
  chnset p3, Sp3
  xtratim 0.025
  kblocks timeinstk
  krelease release
  chnset kblocks, Sblocks
  chnset krelease, Srelease
  asig init 0
  out asig
endin
)", 0) == 0, "Failed to compile legacy overlap fixture");
  require(Loader::csoundStart(csound) == 0, "Failed to start legacy overlap fixture");
  const auto perform = [csound](int blocks) {
    for (int block = 0; block < blocks; ++block) {
      require(Loader::csoundPerformKsmps(csound) == 0,
              "Legacy overlap performance stopped unexpectedly");
    }
  };
  const auto read = [csound](const char *field, int voice) {
    const std::string name = std::string(field) + '-' + std::to_string(voice);
    int error = 0;
    const double value = Loader::csoundGetControlChannel(csound, name.c_str(), &error);
    require(error == 0, "Could not read overlap channel " + name);
    return value;
  };

  perform(1000);
  Loader::csoundEventString(csound, "i 1 0 0.4 1\ni 1 0 0.4 2\ni 1 0 0.4 3", 0);
  perform(1);
  for (int voice = 1; voice <= 3; ++voice) {
    require(read("blocks", voice) == 1 && read("p1", voice) == 1 &&
                read("p2", voice) == 1 && read("p3", voice) == 0.4,
            "Legacy overlap did not start identically at the requested block");
  }
  Loader::csoundEventString(csound, "i -1 0 0", 0);
  perform(20);
  for (int voice = 1; voice <= 3; ++voice) {
    require(read("blocks", voice) == 21 && read("release", voice) == 0,
            "Negative p1 affected a legacy finite voice");
  }
  perform(398);
  std::array<double, 3> tailBlocks{};
  for (int voice = 1; voice <= 3; ++voice) {
    require(read("release", voice) == 1,
            "Legacy finite voice skipped its natural release tail");
    tailBlocks[voice - 1] = read("blocks", voice);
  }
  perform(28);
  for (int voice = 1; voice <= 3; ++voice) {
    const auto finished = read("blocks", voice);
    require(finished > tailBlocks[voice - 1] && finished == read("blocks", 1) &&
                finished >= 424 && finished <= 426,
            "Legacy finite voices did not finish together after their tails");
  }
  std::cout << "Legacy overlap fixture: three voices at p2=1, negative p1 did "
               "not release a finite voice, all finished at voice block "
            << read("blocks", 1) << '\n';
}
constexpr double kRuntimeSampleRate = 48000;
constexpr uint32_t kRuntimeBlock = 64;
constexpr blue::RuntimeScoreOwner kFixtureOwner{42, 17};
using Code = blue::RuntimeScoreResultCode;
using Command = blue::RuntimeScoreCommandKind;
using Transport = blue::RuntimeScoreWireTransport;

const char *runtimeOrchestra = R"(
;@blue-score-host-v1
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
gkGain chnexport "runtime-gain", 3
gkFixed chnexport "runtime-fixed", 3
gkFixed init 1
instr 1
;@blue-score-voice 1
  xtratim 0.020
  chnset p1, "runtime-p1"
  chnset p3, "runtime-p3"
  krelease release
  asig = p4 * (1 - krelease / 2)
  out asig
  chnmix asig, "runtime-mix"
;@blue-score-end
endin
instr 2
;@blue-score-voice 2
  istarts chnget "runtime-note-starts"
  chnset istarts + 1, "runtime-note-starts"
  chnset p4, "runtime-last-onset-amplitude"
  asig = p4
  out asig
  chnmix asig, "runtime-mix"
;@blue-score-end
endin
instr 3
;@blue-score-voice 3
  kage timeinstk
  asignal = p4 * kage
  chnmix asignal, "runtime-track"
;@blue-score-end
endin
instr 99
  atrack chnget "runtime-track"
  ktarget chnget "runtime-track-gate"
  kgate init 1
  kstep = ksmps / (0.005 * sr)
  kgate += limit(ktarget - kgate, -kstep, kstep)
  atrack *= kgate
  out atrack
  chnclear "runtime-track"
  amix chnget "runtime-mix"
  amix += atrack
  kmix downsamp amix
  kgain chnget "runtime-gain"
  chnset active:k(1), "runtime-original-active"
  chnset kmix, "runtime-rendered"
  chnset kgain, "runtime-observed-gain"
  chnclear "runtime-mix"
endin
alwayson 99
)";

blue::RuntimeScoreEvent event(uint64_t key, double start, double end,
                              double instrument, double amplitude) {
  return {key, start, end, {instrument, start, end - start, amplitude}};
}

blue::RuntimeScoreCandidate score(uint64_t revision, double end,
                                  std::vector<blue::RuntimeScoreEvent> events) {
  return {kFixtureOwner, revision, revision - 1, end, 0.04,
          {{0, 60, false}}, std::move(events), {}};
}

struct RuntimeBlock {
  blue::RuntimeScoreStatus status;
  double samples;
  double gain;
};

class RuntimeFixture {
public:
  explicit RuntimeFixture(const blue::csound::ScoreVoiceApi &api = *Loader::scoreHostApi(),
                          bool clips = false, const char *options = "-n -d -m0",
                          std::string customOrchestra = {}, double sampleRate = kRuntimeSampleRate)
      : csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy) {
    require(csound != nullptr, "Failed to create Runtime Score audio fixture");
    require(Loader::csoundSetOption(csound.get(), options) == 0,
            "Failed to configure Runtime Score test audio");
    std::string orchestra = customOrchestra.empty() ? runtimeOrchestra : customOrchestra;
    if (clips && customOrchestra.empty()) {
      orchestra.insert(orchestra.find("sr ="), ";@blue-score-clips-v2\n;@blue-clip-targets 1 2 3 4\n");
      orchestra += R"(
instr 4
  blueClipVoice p1
  setksmps 16
  ilast pindex 32767
  chnset ilast, "clip-last-field"
  chnset pcount(), "clip-field-count"
endin
)";
      for (const auto id : {1, 2, 3}) {
        const auto mark = ";@blue-score-voice " + std::to_string(id);
        orchestra.replace(orchestra.find(mark), mark.size(), "blueClipVoice p1");
      }
    }
    require(blue::compileScoreOrchestra(csound.get(), orchestra) == 0,
            "Failed to compile Runtime Score tap orchestra");
    require(Loader::csoundStart(csound.get()) == 0, "Failed to start Runtime Score fixture");
    void *gain = nullptr;
    require(Loader::csoundGetChannelPtr(csound.get(), &gain, "runtime-gain",
                                       blue::csound::CSOUND_CONTROL_CHANNEL |
                                           blue::csound::CSOUND_INPUT_CHANNEL) == 0 &&
                gain != nullptr,
            "Failed to bind Runtime Score automation channel");
    void *fixed = nullptr;
    require(Loader::csoundGetChannelPtr(csound.get(), &fixed, "runtime-fixed",
                                       blue::csound::CSOUND_CONTROL_CHANNEL |
                                           blue::csound::CSOUND_INPUT_CHANNEL) == 0 && fixed,
            "Failed to bind Runtime Score fixed channel");
    session = std::make_unique<blue::RuntimeScoreSession>(
        kFixtureOwner, sampleRate, kRuntimeBlock, csound.get(), api,
        [gain, fixed](const std::string &name) {
          if (name == "runtime-gain") return static_cast<double *>(gain);
          return name == "runtime-fixed" ? static_cast<double *>(fixed) : nullptr;
        },
        [] { return uint64_t{1}; }, clips);
    require(session->prepareHost(), "Selected Csound rejected Runtime Score test profile");
  }

  ~RuntimeFixture() { blue::discardScoreHost(csound.get()); }

  void publish(blue::RuntimeScoreCandidate candidate) {
    const bool initial = candidate.expectedAppliedRevision == 0;
    require(session->publish(std::move(candidate)).code == Code::ADMITTED,
            "Runtime Score fixture candidate was not admitted");
    if (initial) {
      std::string error;
      require(session->bindInitialChannels(error), error);
    }
  }

  Code tryPublish(blue::RuntimeScoreCandidate candidate) {
    return session->publish(std::move(candidate)).code;
  }

  void control(Command action, uint64_t revision, double beat = 0) {
    require(session->control({kFixtureOwner, nextCommand++, revision, action, beat}).code ==
                Code::ADMITTED,
            "Runtime Score fixture command was not admitted");
  }

  void loop(double start, double end) {
    const auto result = session->control(
        {kFixtureOwner, nextCommand++, 1, Command::SET_LOOP, 0, true, start, end});
    require(result.code == Code::ADMITTED, "Runtime Score fixture loop was not admitted");
  }

  RuntimeBlock step() {
    const auto boundary = session->boundary();
    require(boundary != blue::RuntimeScoreSession::Boundary::Failed,
            "Runtime Score fixture failed at a control boundary");
    const auto status = session->status({kFixtureOwner, nextCommand - 1});
    require(status.failedDispatchCount == 0, "Runtime Score fixture lost a due event");
    if (boundary == blue::RuntimeScoreSession::Boundary::Complete ||
        boundary == blue::RuntimeScoreSession::Boundary::Stopped) {
      return {status, 0, 0};
    }
    const double samples = renderHostBlock();
    session->didPerformBlock();
    return {status, samples, channel("runtime-observed-gain")};
  }

  blue::RuntimeScoreClipsStatus clipsStatus() { return session->clipsStatus(); }
  blue::RuntimeScoreClipsFeedback clipsFeedback() { return session->clipsFeedback(); }

  double renderHostBlock() {
    require(Loader::csoundPerformKsmps(csound.get()) == 0,
            "Csound stopped before the Runtime Score fixture");
    return channel("runtime-rendered");
  }

  double channel(const char *name) const {
    int error = 0;
    const double value = Loader::csoundGetControlChannel(csound.get(), name, &error);
    require(error == 0, std::string("Could not read Runtime Score test channel ") + name);
    return value;
  }

  void trackGate(double value) {
    Loader::csoundSetControlChannel(csound.get(), "runtime-track-gate", value);
  }

  blue::csound::ScoreActivation activation(uint64_t triggerId) const {
    blue::csound::ScoreTriggerResult result{};
    require(Loader::scoreHostApi()->trigger(csound.get(), triggerId, &result) == 0 && result.state == 1,
            "Cannot resolve sounding Track note");
    return result.activation;
  }

  void requireSounding(const blue::csound::ScoreActivation &activation) const {
    uint32_t state = 0;
    require(Loader::scoreHostApi()->activation(csound.get(), &activation, &state) == 0 && state == 1,
            "Mute or unmute replaced or released a Track note");
  }

  void unrelatedLiveInput() {
    Loader::csoundEventString(csound.get(), "i 1.125 0 3 0.5", 0);
  }

private:
  std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t> csound;
  std::unique_ptr<blue::RuntimeScoreSession> session;
  uint64_t nextCommand = 1;
};

struct ClipsOutputLayout {
  int rate;
  int channels = 2;
  int quantum = 64;
};

void checkRuntimeScoreClipsEngine(const char *options, std::initializer_list<ClipsOutputLayout> profiles) {
  for (const auto [rate, channels, quantum] : profiles) {
    blue::CsoundEngine engine;
    engine.setThreadPriorityElevationEnabled(false);
    require(engine.create() && engine.setOption(options), engine.getLastError());
    require(engine.compileOrc(runtimeOrchestra), engine.getLastError());
    require(engine.runtimeScoreClipsStatus({}).readiness != blue::RuntimeScoreReadiness::READY,
            "ordinary Runtime Score orchestra must refuse a launcher owner");
    // A fresh performance is needed to switch orchestra modes.
    engine.destroy();
    require(engine.create() && engine.setOption(options), engine.getLastError());
    std::string orchestra = R"(
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
sr = )" + std::to_string(rate) + R"(
ksmps = )" + std::to_string(quantum) + R"(
nchnls = )" + std::to_string(channels) + R"(
0dbfs = 1
instr 1
blueClipVoice p1
  asig oscili p4, 440
  outc asig
endin
)";
    require(engine.compileOrc(orchestra) && engine.readScore("f 0 z"), engine.getLastError());
    const auto ready = engine.runtimeScoreClipsStatus({});
    require(ready.readiness == blue::RuntimeScoreReadiness::READY && ready.owner.generation != 0,
            "stock Csound is ready for Clips at " + std::to_string(rate) + " Hz, ksmps " +
                std::to_string(quantum) + ", channels " + std::to_string(channels));
    const blue::RuntimeScoreOwner owner{1, ready.owner.generation};
    auto candidate = score(1, 0, {});
    candidate.owner = owner;
    candidate.tailSeconds = 0;
    require(engine.publishRuntimeScore(candidate).code == Code::UNAVAILABLE,
            "launcher orchestra must refuse an ordinary Runtime Score ownership claim");
    candidate.clips = {{{11, 0.1, true, {event(1, 0, 0.1, 1, 0.001)}}}};
    require(engine.publishRuntimeScore(std::move(candidate)).code == Code::ADMITTED && engine.start(),
            engine.getLastError());
    require(!engine.readScore("i 1 0 0.01 0.001"), "launcher owns all active score input");
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
    while (engine.runtimeScoreClipsStatus(owner).frame < 0.15 * rate &&
           std::chrono::steady_clock::now() < deadline) std::this_thread::sleep_for(std::chrono::milliseconds(1));
    const auto status = engine.runtimeScoreClipsStatus(owner);
    const auto playback = engine.runtimeScoreStatus({});
    require(status.frame >= 0.15 * rate && status.frame % quantum == 0 &&
                playback.ksmps == uint32_t(quantum) && playback.failedDispatchCount == 0 &&
                status.appliedRevision == 1 && status.activeCount == 1 && status.activeInstanceIds[0] == 11,
            "stock Csound runs the launcher clock and dispatches a second pass");
    const auto feedback = engine.runtimeScoreClipsFeedback(owner);
    require(feedback.readiness == blue::RuntimeScoreReadiness::READY && feedback.owner == owner &&
                feedback.appliedRevision == 1 && feedback.count == 1 &&
                feedback.rows[0].instanceId == 11 &&
                feedback.rows[0].state == blue::RuntimeScoreClipFeedbackState::ACTIVE &&
                feedback.rows[0].audibleRevision == 1 &&
                feedback.rows[0].cycleFrames > 0 &&
                feedback.rows[0].phaseFrames < feedback.rows[0].cycleFrames &&
                feedback.rows[0].stopRevision == 0 && feedback.rows[0].stopFrame == 0,
            "stock Csound clipsFeedback reports active row timing and owner");
    const blue::RuntimeScoreOwner stale{1, ready.owner.generation + 1};
    require(engine.runtimeScoreClipsStatus(stale).activeCount == 0,
            "a stale generation cannot observe current clip activations");
    const auto staleFeedback = engine.runtimeScoreClipsFeedback(stale);
    require(staleFeedback.readiness == blue::RuntimeScoreReadiness::UNSUPPORTED_SESSION &&
                staleFeedback.count == 0,
            "a stale generation cannot observe clips feedback");
    engine.stop();
    require(engine.runtimeScoreClipsStatus(owner).activeCount == 0, "engine stop clears all clip activations");
    engine.destroy();
  }
}

void checkRuntimeScoreClipsAudio(const char *options) {
  RuntimeFixture fixture(*Loader::scoreHostApi(), true, options);
  const blue::RuntimeScoreClip loop{1, 0.08, true, {event(1, 0, 0.08, 1.125, 0.25)}};
  const blue::RuntimeScoreClip shot{2, 0.15, false, {event(1, 0, 0.15, 1.125, 0.5)}};
  auto candidate = score(1, 0, {});
  candidate.tailSeconds = 0;
  candidate.clips = {{loop, shot}};
  candidate.fixedChannels.emplace_back("runtime-fixed", 0.5);
  fixture.publish(candidate);

  const auto started = fixture.step();
  require(started.status.frame == 0 && started.status.appliedRevision == 1 && started.samples == 0.75 &&
              fixture.clipsStatus().activeCount == 2 && fixture.channel("runtime-fixed") == 0.5,
          "stock Csound renders both members of the scene at the adoption boundary");
  require(fixture.channel("runtime-original-active") == 2 && fixture.channel("runtime-p1") == 1.125 &&
              fixture.channel("runtime-p3") == 0.15,
          "both activations run on the authored numeric definition with the supplied fractional p1 and duration");

  candidate.revision = 2;
  candidate.expectedAppliedRevision = 1;
  candidate.clips = {{loop}};
  fixture.publish(candidate);
  auto block = fixture.step();
  require(block.status.frame == kRuntimeBlock && block.samples == 0.5 &&
              fixture.clipsStatus().activeCount == 1 && fixture.clipsStatus().activeInstanceIds[0] == 1,
          "release the one-shot into its Csound tail while the loop stays sounding");
  while (block.status.frame < 20 * kRuntimeBlock) block = fixture.step();
  require(block.samples == 0.25, "removed one-shot tail clears independently");

  while (block.status.frame < 3840) block = fixture.step();
  require(block.status.frame == 3840 && block.samples == 0.375,
          "unchanged clip retriggers on its own loop boundary with the outgoing tail");

  candidate.revision = 3;
  candidate.expectedAppliedRevision = 2;
  candidate.clips->clear();
  fixture.publish(candidate);
  block = fixture.step();
  while (block.status.frame < 3840 + 20 * kRuntimeBlock) block = fixture.step();
  require(block.samples == 0 && fixture.clipsStatus().activeCount == 0 &&
              block.status.transport == Transport::PLAYING,
          "an empty launcher stays ready with no audio after release");
  fixture.unrelatedLiveInput();
  fixture.step();
  require(fixture.channel("runtime-original-active") == 1, "ordinary input plays the same compiled definition");
  candidate.revision = 4;
  candidate.expectedAppliedRevision = 3;
  candidate.clips = {{loop}};
  fixture.publish(candidate);
  require(fixture.step().samples == 0.75, "an ordinary and a clip note can sound with identical p1");
  candidate.revision = 5;
  candidate.expectedAppliedRevision = 4;
  candidate.clips->clear();
  fixture.publish(candidate);
  for (int i = 0; i < 20; ++i) block = fixture.step();
  require(block.samples == 0.5 && fixture.channel("runtime-original-active") == 1,
          "clip stop leaves an ordinary Csound voice on the same instrument sounding");
  auto wide = event(1, 0, 1, 4, 0.25);
  wide.pfields.resize(32767);
  wide.pfields.back() = 123.75;
  candidate.revision = 6;
  candidate.expectedAppliedRevision = 5;
  candidate.clips = {{{3, 1, false, {std::move(wide)}}}};
  fixture.publish(candidate);
  fixture.step();
  require(fixture.channel("clip-field-count") == 32767 && fixture.channel("clip-last-field") == 123.75,
          "compiled instruments with local ksmps receive the full stock numeric field count");
  fixture.control(Command::STOP, 6);
  require(fixture.step().status.transport == Transport::STOPPED,
          "global stop closes the launcher");
}

void checkQuantizedClipAudio(const char *options) {
  RuntimeFixture fixture(*Loader::scoreHostApi(), true, options);
  blue::RuntimeScoreClip outgoing{1, 8, true, {event(1, 0, 8, 2, 0.25)}};
  const blue::RuntimeScoreClip incoming{2, 8, true, {event(1, 0, 8, 2, 0.5)}};
  auto candidate = score(1, 0, {});
  candidate.tempo.front().bpm = 123;
  candidate.tailSeconds = 0;
  candidate.clips = {{outgoing}};
  fixture.publish(candidate);
  require(fixture.step().samples == 0.25, "a stopped launcher starts at beat zero");

  candidate.revision = outgoing.stopRevision = 2;
  candidate.expectedAppliedRevision = 1;
  candidate.clipLaunchGrid = {{0, 4}};
  candidate.clips = {{outgoing, incoming}};
  fixture.publish(candidate);
  const double downbeat = 4 * 60 * kRuntimeSampleRate / 123;
  auto block = fixture.step();
  while (block.status.frame < downbeat) {
    require(block.samples == 0.25 && fixture.clipsStatus().queuedCount == 1,
            "only the outgoing clip sounds before the bar line");
    block = fixture.step();
  }
  require(block.status.frame - downbeat < kRuntimeBlock && block.samples == 0.5 &&
              fixture.clipsStatus().queuedCount == 0 && fixture.clipsStatus().activeInstanceIds[0] == 2,
          "stock Csound switches the rendered signal on the first block at the shared downbeat");
}

void checkLegatoClipAudio(const char *options) {
  constexpr uint64_t framesPerBeat = 6400; // 450 BPM at 48 kHz.
  for (const auto mode : {blue::ClipLaunchMode::FromStart, blue::ClipLaunchMode::FromClip,
                          blue::ClipLaunchMode::FromProject}) {
    RuntimeFixture fixture(*Loader::scoreHostApi(), true, options);
    auto candidate = score(1, 0, {});
    candidate.tempo.front().bpm = 450;
    candidate.tailSeconds = 0;
    candidate.clips.emplace();
    fixture.publish(candidate);
    for (uint64_t frame = 0; frame < 2 * framesPerBeat; frame += kRuntimeBlock) fixture.step();

    blue::RuntimeScoreClip source{1, 4, true, {}, 0, 1};
    candidate.revision = 2;
    candidate.expectedAppliedRevision = 1;
    candidate.clips = {{source}};
    fixture.publish(candidate);
    for (uint64_t frame = 2 * framesPerBeat; frame < 5 * framesPerBeat; frame += kRuntimeBlock) fixture.step();

    source.stopRevision = 3;
    const blue::RuntimeScoreClip phrase{2, 16, true,
        {event(1, 0, 1, 2, 0.125), event(2, 2, 3, 2, 0.375), event(3, 8, 9, 2, 0.625)}, 0, 1};
    candidate.revision = 3;
    candidate.expectedAppliedRevision = 2;
    candidate.clipLaunchGrid = {{0, 4}};
    candidate.clipLaunchMode = mode;
    candidate.clips = {{source, phrase}};
    fixture.publish(candidate);
    for (uint64_t frame = 5 * framesPerBeat; frame < 8 * framesPerBeat; frame += kRuntimeBlock)
      require(fixture.step().samples == 0, "no incoming phrase audio before bar three");
    const double expected = mode == blue::ClipLaunchMode::FromStart ? 0.125 :
                            mode == blue::ClipLaunchMode::FromClip ? 0.375 : 0.625;
    require(fixture.step().samples == expected && fixture.channel("runtime-note-starts") == 1,
            "stock Csound renders only the attack at the selected entry beat on the downbeat");
  }
}

void checkTwoTrackSharedInstrumentStopAndRelaunch(const char *options) {
  const std::string sharedOrchestra = R"(
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
gkGain chnexport "runtime-gain", 3
gkFixed chnexport "runtime-fixed", 3
gkFixed init 1

instr 1
  blueClipVoice p1
  xtratim 0.020
  krel release
  kage timeinstk
  asig = p4 * (1 - krel * 0.5)
  aosc oscili asig, p5
  outs aosc, aosc
  if p5 > 220 then
    iStarts1 chnget "track1-starts"
    chnset iStarts1 + 1, "track1-starts"
  else
    iStarts2 chnget "track2-starts"
    chnset iStarts2 + 1, "track2-starts"
  endif
  if p5 > 220 then
    chnmix asig, "track1-mix"
  else
    chnmix asig, "track2-mix"
    chnset kage, "track2-age"
  endif
  chnmix asig, "runtime-mix"
endin

instr 99
  amix chnget "runtime-mix"
  at1 chnget "track1-mix"
  at2 chnget "track2-mix"
  kmix downsamp amix
  kt1 downsamp at1
  kt2 downsamp at2
  kgain chnget "runtime-gain"
  chnset active:k(1), "active-voices"
  chnset kmix, "runtime-rendered"
  chnset kt1, "track1-rendered"
  chnset kt2, "track2-rendered"
  chnset kgain, "runtime-observed-gain"
  chnclear "runtime-mix", "track1-mix", "track2-mix"
endin
alwayson 99
)";
  RuntimeFixture fixture(*Loader::scoreHostApi(), true, options, sharedOrchestra, kRuntimeSampleRate);
  const auto clipEvent = [](uint64_t key, double start, double end, double amplitude, double pitchHz) {
    auto ev = event(key, start, end, 1, amplitude);
    ev.pfields.push_back(pitchHz);
    return ev;
  };
  // 1500 BPM at 48 kHz: 1 beat = 1920 frames (30 blocks), 1 bar (4 beats) = 7680 frames (120 blocks).
  constexpr uint64_t kBarFrames = 7680;
  blue::RuntimeScoreClip track1{1, 4, true, {clipEvent(1, 0, 4, 0.25, 440)}, 0, 1};
  blue::RuntimeScoreClip track2{2, 16, true, {clipEvent(1, 0, 16, 0.5, 110)}, 0, 2};
  auto candidate = score(1, 0, {});
  candidate.tempo.front().bpm = 1500;
  candidate.tailSeconds = 0;
  candidate.clips = {{track1, track2}};
  fixture.publish(candidate);

  auto block = fixture.step();
  require(block.status.frame == 0 && block.samples == 0.75 &&
              fixture.channel("track1-rendered") == 0.25 &&
              fixture.channel("track2-rendered") == 0.5 &&
              fixture.channel("track1-starts") == 1 &&
              fixture.channel("track2-starts") == 1 &&
              fixture.channel("track2-age") == 1 &&
              fixture.channel("active-voices") == 2,
          "both Tracks start simultaneously on shared instrument 1 with distinct pitches");

  while (block.status.frame + kRuntimeBlock < 3840) {
    block = fixture.step();
    require(fixture.channel("track2-age") == static_cast<double>(block.status.frame / kRuntimeBlock + 1),
            "Track 2 phase advances continuously before Track 1 stop");
  }

  track1.stopRevision = 2;
  candidate.revision = 2;
  candidate.expectedAppliedRevision = 1;
  candidate.clipLaunchGrid = {{0, 4}};
  candidate.clips = {{track1, track2}};
  fixture.publish(candidate);

  while (block.status.frame + kRuntimeBlock < kBarFrames) {
    block = fixture.step();
    require(fixture.channel("track1-rendered") == 0.25 &&
                fixture.channel("track2-rendered") == 0.5 &&
                fixture.clipsStatus().activeCount == 2,
            "Track 1 keeps sounding until the bar-1 stop boundary");
  }

  block = fixture.step(); // frame == kBarFrames (7680)
  require(block.status.frame == kBarFrames &&
              fixture.channel("track1-rendered") == 0.125 &&
              fixture.channel("track2-rendered") == 0.5 &&
              fixture.clipsStatus().activeCount == 1 &&
              fixture.clipsStatus().activeInstanceIds[0] == 2,
          "scoped Track 1 stop releases only Track 1 at bar 1 while Track 2 keeps sounding");

  for (int i = 0; i < 20; ++i) {
    block = fixture.step();
    require(fixture.channel("track2-rendered") == 0.5 &&
                fixture.channel("track2-starts") == 1 &&
                fixture.channel("track2-age") == static_cast<double>(block.status.frame / kRuntimeBlock + 1),
            "Track 2 phase remains uninterrupted while Track 1 tail finishes");
  }
  require(fixture.channel("track1-rendered") == 0.0 && fixture.channel("active-voices") == 1,
          "Track 1 tail clears completely while Track 2 remains active on shared instrument 1");

  while (block.status.frame + kRuntimeBlock < 4 * kBarFrames) {
    block = fixture.step();
    require(fixture.channel("track1-rendered") == 0.0 &&
                fixture.channel("track2-rendered") == 0.5 &&
                fixture.channel("track2-starts") == 1 &&
                fixture.channel("track2-age") == static_cast<double>(block.status.frame / kRuntimeBlock + 1),
            "4-bar Track 2 bass maintains continuous phase without restart across bars 2-4");
  }

  block = fixture.step(); // frame == 4 * kBarFrames (30720), Track 2 wraps to pass 2
  require(block.status.frame == 4 * kBarFrames &&
              fixture.channel("track2-starts") == 2 &&
              fixture.channel("track2-rendered") == 0.75,
          "Track 2 wraps at its 4-bar boundary with outgoing release tail");

  for (int i = 0; i < 20; ++i) block = fixture.step();
  require(fixture.channel("track2-rendered") == 0.5 && fixture.channel("active-voices") == 1,
          "Track 2 wrap release tail clears cleanly leaving only pass 2 active");

  while (block.status.frame + kRuntimeBlock < 4 * kBarFrames + 1920) block = fixture.step();

  track2.stopRevision = 3;
  candidate.revision = 3;
  candidate.expectedAppliedRevision = 2;
  candidate.clipLaunchGrid = {{0, 4}};
  candidate.clips = {{track2}};
  fixture.publish(candidate);

  while (block.status.frame + kRuntimeBlock < 5 * kBarFrames) {
    block = fixture.step();
    require(fixture.channel("track2-rendered") == 0.5 && fixture.clipsStatus().activeCount == 1,
            "Stop All waits for the bar-5 boundary");
  }
  block = fixture.step(); // frame == 5 * kBarFrames (38400)
  require(block.status.frame == 5 * kBarFrames &&
              fixture.channel("track2-rendered") == 0.25 &&
              fixture.clipsStatus().activeCount == 0,
          "Stop All releases Track 2 at bar 5");

  // Wait two full silent bars (bars 5 and 6 -> up to 7 * kBarFrames).
  while (block.status.frame + kRuntimeBlock < 7 * kBarFrames) {
    block = fixture.step();
    if (block.status.frame >= 5 * kBarFrames + 20 * kRuntimeBlock) {
      require(block.samples == 0.0 &&
                  fixture.channel("track1-rendered") == 0.0 &&
                  fixture.channel("track2-rendered") == 0.0 &&
                  fixture.channel("active-voices") == 0 &&
                  fixture.clipsStatus().activeCount == 0 &&
                  fixture.clipsStatus().queuedCount == 0,
              "two silent bars after Stop All produce zero audio and keep the running clock");
    }
  }

  while (block.status.frame + kRuntimeBlock < 7 * kBarFrames + 1920) block = fixture.step();
  const blue::RuntimeScoreClip relaunch{3, 4, true, {clipEvent(1, 0, 4, 0.25, 440)}, 0, 1};
  candidate.revision = 4;
  candidate.expectedAppliedRevision = 3;
  candidate.clipLaunchGrid = {{0, 4}};
  candidate.clips = {{relaunch}};
  fixture.publish(candidate);

  while (block.status.frame + kRuntimeBlock < 8 * kBarFrames) {
    block = fixture.step();
    require(fixture.clipsStatus().queuedCount == 1 &&
                fixture.clipsStatus().activeCount == 0 &&
                block.samples == 0.0 &&
                fixture.channel("track1-starts") == 1,
            "relaunch queues until the next bar boundary on the running clock");
  }
  block = fixture.step(); // frame == 8 * kBarFrames (61440)
  require(block.status.frame == 8 * kBarFrames &&
              fixture.clipsStatus().queuedCount == 0 &&
              fixture.clipsStatus().activeCount == 1 &&
              fixture.clipsStatus().activeInstanceIds[0] == 3 &&
              fixture.channel("track1-rendered") == 0.25 &&
              fixture.channel("track1-starts") == 2 &&
              fixture.channel("active-voices") == 1,
          "next quantized attack aligns to bar 8 of the running clock");
}

void checkClipsFeedbackAcousticAgreement(const char *options) {
  const auto markerOrchestra = [](int rate) {
    return std::string("sr = ") + std::to_string(rate) + R"(
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
gkGain chnexport "runtime-gain", 3
gkFixed chnexport "runtime-fixed", 3
gkFixed init 1

instr 1
  blueClipVoice p1
  kage timeinstk
  asig = kage == 1 ? p4 : 0
  chnmix asig, "track1-marker"
  chnmix asig, "runtime-mix"
  outs asig, asig
endin

instr 2
  blueClipVoice p1
  kage timeinstk
  asig = kage == 1 ? p4 : 0
  chnmix asig, "track2-marker"
  chnmix asig, "runtime-mix"
  outs asig, asig
endin

instr 99
  amix chnget "runtime-mix"
  at1 chnget "track1-marker"
  at2 chnget "track2-marker"
  kmix downsamp amix
  kt1 downsamp at1
  kt2 downsamp at2
  kgain chnget "runtime-gain"
  chnset kmix, "runtime-rendered"
  chnset kt1, "track1-marker-out"
  chnset kt2, "track2-marker-out"
  chnset kgain, "runtime-observed-gain"
  chnclear "runtime-mix", "track1-marker", "track2-marker"
endin
alwayson 99
)";
  };

  for (const int rate : {44100, 48000}) {
    // 600 BPM -> 1 beat = rate / 10 frames (4410 at 44.1 kHz, 4800 at 48 kHz).
    const double framesPerBeat = rate / 10.0;
    const auto withinOneBlock = [](uint64_t actual, uint64_t expected) {
      return actual >= expected ? actual - expected <= kRuntimeBlock : expected - actual <= kRuntimeBlock;
    };

    // 1. Mid-loop edit + unequal 1-bar & 4-bar loops: verify audibleRevision, cycleFrames, and phaseFrames
    //    agree with rendered marker impulses within 1 control block (64 frames).
    {
      RuntimeFixture fixture(*Loader::scoreHostApi(), true, options, markerOrchestra(rate), rate);
      auto makeMarkers = [](double instrument, int beats, double baseMarker) {
        std::vector<blue::RuntimeScoreEvent> evs;
        for (int b = 0; b < beats; ++b) {
          evs.push_back(event(static_cast<uint64_t>(b + 1), b, b + 0.25, instrument, baseMarker + b));
        }
        return evs;
      };
      blue::RuntimeScoreClip oneBar{1, 4, true, makeMarkers(1, 4, 100), 0, 1};
      blue::RuntimeScoreClip fourBar{2, 16, true, makeMarkers(2, 16, 200), 0, 2};
      auto candidate = score(1, 0, {});
      candidate.tempo.front().bpm = 600;
      candidate.tailSeconds = 0;
      candidate.clips = {{oneBar, fourBar}};
      fixture.publish(candidate);

      const uint64_t firstBarFrames = static_cast<uint64_t>(std::llround(4 * framesPerBeat));
      const uint64_t fourBarFrames = static_cast<uint64_t>(std::llround(16 * framesPerBeat));
      int t1Markers = 0;
      int t2Markers = 0;
      bool edited = false;
      bool sawWrappedEdit = false;
      uint64_t wrapBaseFrame = 0;
      for (int blockIdx = 0; blockIdx < 400; ++blockIdx) {
        const auto block = fixture.step();
        const auto fb = fixture.clipsFeedback();
        require(fb.frame == block.status.frame && fb.count == 2,
                "clipsFeedback observation frame matches rendered block");
        if (!edited && block.status.frame >= static_cast<uint64_t>(std::llround(1.5 * framesPerBeat))) {
          edited = true;
          oneBar.events = makeMarkers(1, 4, 300);
          candidate.revision = 2;
          candidate.expectedAppliedRevision = 1;
          candidate.clips = {{oneBar, fourBar}};
          fixture.publish(candidate);
        }
        const double m1 = fixture.channel("track1-marker-out");
        if (m1 > 0) {
          const int rev = m1 >= 300 ? 2 : 1;
          const int beatInCycle = static_cast<int>(std::llround(m1)) - (rev == 2 ? 300 : 100);
          const uint64_t expectedPhase = static_cast<uint64_t>(std::llround(beatInCycle * framesPerBeat));
          require(fb.rows[0].audibleRevision == static_cast<uint64_t>(rev) &&
                      fb.rows[0].cycleFrames == firstBarFrames &&
                      withinOneBlock(fb.rows[0].phaseFrames, expectedPhase),
                  "Track 1 feedback matches rendered audible marker and revision within 64 frames");
          if (rev == 2 && beatInCycle == 0) {
            sawWrappedEdit = true;
            wrapBaseFrame = fb.frame;
            require(fb.rows[0].phaseFrames <= kRuntimeBlock,
                    "wrapped edit restarts phase within one block of zero");
          }
          ++t1Markers;
        }
        const double m2 = fixture.channel("track2-marker-out");
        if (m2 > 0) {
          const int beatInCycle = static_cast<int>(std::llround(m2)) - 200;
          const uint64_t expectedPhase = static_cast<uint64_t>(std::llround(beatInCycle * framesPerBeat));
          require(fb.rows[1].audibleRevision == 1 &&
                      fb.rows[1].cycleFrames == fourBarFrames &&
                      withinOneBlock(fb.rows[1].phaseFrames, expectedPhase),
                  "Track 2 4-bar feedback matches rendered audible marker within 64 frames");
          ++t2Markers;
        }
      }
      require(t1Markers >= 5 && t2Markers >= 5 && sawWrappedEdit && wrapBaseFrame >= firstBarFrames,
              "observed pre-edit, wrapped post-edit, and 4-bar markers at sample rate");
    }

    // 2. All 3 launch modes (FromStart, FromClip, FromProject): quantized handoff to a 4-bar clip
    //    alongside a 1-bar running source; verify entry marker & reported phase agree within 64 frames.
    for (const auto mode : {blue::ClipLaunchMode::FromStart, blue::ClipLaunchMode::FromClip,
                            blue::ClipLaunchMode::FromProject}) {
      RuntimeFixture fixture(*Loader::scoreHostApi(), true, options, markerOrchestra(rate), rate);
      auto candidate = score(1, 0, {});
      candidate.tempo.front().bpm = 600;
      candidate.tailSeconds = 0;
      candidate.clips.emplace();
      fixture.publish(candidate);

      // Advance 2 beats before starting Track 1's 4-beat source, so project=6 beats != clip=4 beats at bar 2.
      const uint64_t twoBeats = static_cast<uint64_t>(std::llround(2 * framesPerBeat));
      while (fixture.clipsFeedback().frame + kRuntimeBlock < twoBeats) fixture.step();
      blue::RuntimeScoreClip source{1, 4, true, {}, 0, 1};
      candidate.revision = 2;
      candidate.expectedAppliedRevision = 1;
      candidate.clips = {{source}};
      fixture.publish(candidate);

      const uint64_t fiveBeats = static_cast<uint64_t>(std::llround(5 * framesPerBeat));
      while (fixture.clipsFeedback().frame + kRuntimeBlock < fiveBeats) fixture.step();

      // Queue 16-beat incoming clip with markers at beat 0, 2, and 8 on the 8-beat (2-bar) boundary.
      source.stopRevision = 3;
      const blue::RuntimeScoreClip incoming{2, 16, true,
          {event(1, 0, 0.25, 1, 100), event(2, 2, 2.25, 1, 102), event(3, 8, 8.25, 1, 108)}, 0, 1};
      candidate.revision = 3;
      candidate.expectedAppliedRevision = 2;
      candidate.clipLaunchGrid = {{0, 4}};
      candidate.clipLaunchMode = mode;
      candidate.clips = {{source, incoming}};
      fixture.publish(candidate);

      const uint64_t eightBeats = static_cast<uint64_t>(std::llround(8 * framesPerBeat));
      while (fixture.clipsFeedback().frame + kRuntimeBlock < eightBeats) {
        const auto block = fixture.step();
        const auto fb = fixture.clipsFeedback();
        require(block.samples == 0 && fb.count == 2 &&
                    fb.rows[1].instanceId == 2 &&
                    fb.rows[1].state == blue::RuntimeScoreClipFeedbackState::QUEUED,
                "incoming clip remains queued before bar 2");
      }

      const auto handoff = fixture.step();
      const auto fb = fixture.clipsFeedback();
      const double expectedMarker = mode == blue::ClipLaunchMode::FromStart ? 100.0 :
                                    mode == blue::ClipLaunchMode::FromClip ? 102.0 : 108.0;
      const double expectedEntryBeat = mode == blue::ClipLaunchMode::FromStart ? 0.0 :
                                       mode == blue::ClipLaunchMode::FromClip ? 2.0 : 8.0;
      const uint64_t expectedPhase = static_cast<uint64_t>(std::llround(expectedEntryBeat * framesPerBeat));
      const uint64_t expectedCycle = static_cast<uint64_t>(std::llround(16 * framesPerBeat));
      require(handoff.samples == expectedMarker && fb.count == 1 &&
                  fb.rows[0].instanceId == 2 &&
                  fb.rows[0].state == blue::RuntimeScoreClipFeedbackState::ACTIVE &&
                  fb.rows[0].audibleRevision == 3 &&
                  fb.rows[0].cycleFrames == expectedCycle &&
                  withinOneBlock(fb.rows[0].phaseFrames, expectedPhase),
              "handoff audible marker and clipsFeedback phase agree within 64 frames across all launch modes");
    }
  }
}

struct AudioClipCaptureDirectory {
  const std::filesystem::path path = std::filesystem::temp_directory_path() /
      ("blue-clip-audio-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  AudioClipCaptureDirectory() {
    require(std::filesystem::create_directory(path), "Could not create the clip audio fixture directory");
  }
  ~AudioClipCaptureDirectory() {
    if (std::getenv("BLUE_KEEP_CLIP_AUDIO_FIXTURES")) {
      std::cout << "Retained native clip audio fixtures in " << path.u8string() << '\n';
    } else {
      std::error_code error;
      std::filesystem::remove_all(path, error);
    }
  }
};

void writeDryStereoClip(const std::filesystem::path &path, int rate, uint32_t frames, bool differentTrack) {
  std::ofstream out(path, std::ios::binary);
  require(out.good(), "Could not write the precomputed clip PCM fixture");
  const auto littleEndian = [&](uint32_t value, int width) {
    for (int byte = 0; byte < width; ++byte) out.put(static_cast<char>((value >> (8 * byte)) & 255));
  };
  out.write("RIFF", 4);
  littleEndian(36 + 4 * frames, 4);
  out.write("WAVEfmt ", 8);
  littleEndian(16, 4);
  littleEndian(1, 2);
  littleEndian(2, 2);
  littleEndian(rate, 4);
  littleEndian(4 * rate, 4);
  littleEndian(4, 2);
  littleEndian(16, 2);
  out.write("data", 4);
  littleEndian(4 * frames, 4);
  for (uint32_t frame = 0; frame < frames; ++frame) {
    const double phase = 2 * std::acos(-1.) * frame / rate;
    // Model the production dry file's in-budget edge guard without requiring Node in native CI.
    const double ramp = std::clamp((static_cast<double>(frames - frame) - kRuntimeBlock) /
                                      (0.001 * rate), 0., 1.);
    const double edge = ramp * ramp * (3 - 2 * ramp);
    const double left = 0.30 * edge * std::sin(phase * (differentTrack ? 560 : 440));
    const double right = -0.13 * edge * std::sin(phase * (differentTrack ? 880 : 660));
    littleEndian(static_cast<uint16_t>(std::lround(left * 32767)), 2);
    littleEndian(static_cast<uint16_t>(std::lround(right * 32767)), 2);
  }
  require(out.good(), "Could not finish the precomputed clip PCM fixture");
}

std::string clipPathLiteral(const std::filesystem::path &path) {
  std::string quoted = "\"";
  for (const auto character : path.generic_u8string()) {
    if (character == '"' || character == '\\') quoted += '\\';
    quoted += character;
  }
  return quoted + '"';
}

enum class ReaderFixtureSamples { Finite, NonFinite, Sparse };

void writePreparedSharedReaderFixture(const std::filesystem::path &file, int rate, uint32_t frames,
                                      ReaderFixtureSamples format = ReaderFixtureSamples::Finite,
                                      int channels = 2) {
  std::ofstream out(file, std::ios::binary);
  const auto frameBytes = channels * sizeof(double);
  const auto write = [&](uint64_t value, int bytes) {
    for (int i = 0; i < bytes; ++i) out.put(static_cast<char>((value >> (8 * i)) & 255u));
  };
  out.write("RIFF", 4);
  write(36 + frames * frameBytes, 4);
  out.write("WAVEfmt ", 8);
  write(16, 4);
  write(3, 2);
  write(channels, 2);
  write(rate, 4);
  write(rate * frameBytes, 4);
  write(frameBytes, 2);
  write(64, 2);
  out.write("data", 4);
  write(frames * frameBytes, 4);
  if (format == ReaderFixtureSamples::Sparse) {
    out.seekp(static_cast<std::streamoff>(frames * frameBytes - 1), std::ios::cur);
    out.put(0);
    require(out.good(), "Could not write oversized sparse reader fixture");
    return;
  }
  for (uint32_t i = 0; i < frames; ++i) {
    const auto left = static_cast<int32_t>((i * i * 71 + i * 37) % 337) - 168;
    const auto right = static_cast<int32_t>((i * i * 17 + i * 91) % 307) - 153;
    const double first = format == ReaderFixtureSamples::NonFinite && i == 0
        ? std::numeric_limits<double>::quiet_NaN() : left * 0x1.000000000001p-11;
    for (int channel = 0; channel < channels; ++channel) {
      const double sample = channel == 0 ? first : right * 0x1.000000000003p-11;
      uint64_t bits = 0;
      std::memcpy(&bits, &sample, sizeof(bits));
      write(bits, 8);
    }
  }
  require(out.good(), "Could not write float64 reader fixture");
}

void checkPreparedSharedReaderAgainstStock() {
  const AudioClipCaptureDirectory workspace;
  using Instance = std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>;
  const auto instance = [] {
    Instance csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    require(csound && Loader::csoundSetOption(csound.get(), "-n -d -m0") == 0, "Could not create prepared-file fixture");
    return csound;
  };
  {
    auto csound = instance();
    const auto rejected = blue::prepareRuntimeScoreReader(
        csound.get(), nullptr, 48000, 1024, blue::RuntimeScoreReaderMath::IntegerOnly);
    require(!rejected.reader && rejected.issue == blue::RuntimeScoreReaderIssue::INVALID_BINDING,
            "The prepared reader must reject a missing filename binding");
  }
  struct Profile {
    int rate, sourceRate;
    double wrapStart, finiteStart;
  };
  const Profile profiles[] = {{6000, 6000, 137, 29}, {32000, 32000, 137, 29}, {44100, 44100, 137, 29},
                              {48000, 48000, 137, 29}, {88200, 88200, 137, 29},
                              {96000, 96000, 137, 29}, {192000, 192000, 137, 29},
                              {768000, 768000, 137, 29},
                              {48000, 6000, 137.375, 29.75}, {768000, 48000, 137.375, 29.75},
                              {48000, 48000, 137.125, 29.25}, {44100, 48000, 137.375, 29.75},
                              {48000, 44100, 137.375, 29.75}, {48000, 32000, 137.375, -.375}};
  for (const auto &[rate, sourceRate, wrapStart, finiteStart] : profiles) {
    constexpr size_t blockSamples = 128, blocks = 6;
    const auto file = workspace.path / ("shared-" + std::to_string(rate) + "-from-" + std::to_string(sourceRate) + ".wav");
    writePreparedSharedReaderFixture(file, sourceRate, 193);
    const auto globals = "sr = " + std::to_string(rate) + "\nksmps = 64\nnchnls = 2\n0dbfs = 2\n";
    const std::string route = "  aZero init 0\n  aTail linsegr 1, 0.04, 0\n  if p1 == 1.125 then\n"
                              "    outs aL * aTail, aZero\n  else\n    outs aZero, aR * aTail\n  endif\n";
    const auto offsets = std::array<double, 2>{wrapStart / sourceRate, finiteStart / sourceRate};
    std::array<double, blockSamples * blocks> reference{};
    {
      auto stock = instance();
      std::ostringstream orc;
      orc << std::setprecision(17) << globals << "instr 1\n  aL, aR diskin2 "
          << clipPathLiteral(file) << ", 1, p5, p6\n" << route << "endin\n";
      require(Loader::csoundCompileOrc(stock.get(), orc.str().c_str(), 0) == 0 &&
                  Loader::csoundStart(stock.get()) == 0, "Could not open stock PCM reader");
      const double left[]{1.125, 0, 1, 1, offsets[0], 1};
      const double right[]{1.25, 0, 1, 2, offsets[1], 0};
      Loader::csoundEvent(stock.get(), 0, left, 6, 0);
      Loader::csoundEvent(stock.get(), 0, right, 6, 0);
      for (size_t block = 0; block < blocks; ++block) {
        require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock PCM reader stopped early");
        std::copy_n(Loader::csoundGetSpout(stock.get()), blockSamples, reference.begin() + block * blockSamples);
      }
    }

    auto common = instance();
    const auto cs = common.get();
    const auto orchestra = globals +
        ";@blue-score-host-v1\r\n;@blue-score-clips-v2\r\n;@blue-clip-targets 1\r\n;@blue-score-shared-v1\r\n"
        ";@blue-shared-prepared-readers 1\r\n"
        "instr 1\n"
        "  iBlueSharedClock = p2\n"
        "  iBlueSharedDuration = p3\n"
        "  p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n"
        "  iChannels blueSharedReaderInfo p5 + p6, p12\n"
        "  aL, aR blueSharedReader p5 + p6, p12\n" + route +
        "  p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\nendin\n";
    require(blue::compileScoreOrchestra(cs, orchestra) == 0 && Loader::csoundStart(cs) == 0,
            "Could not open Blue's prepared PCM opcodes");
    const auto &host = *Loader::scoreHostApi();
    const auto path = file.generic_u8string();
    require(!host.prepareReader(cs, path.c_str(), rate, 193 * 2 - 1).reader,
            "Unsupported capacity stays out of the prepared route");
    const auto rateMatched = blue::prepareRuntimeScoreReader(
        cs, path.c_str(), sourceRate, 193 * 2, blue::RuntimeScoreReaderMath::IntegerOnly);
    require(rateMatched.reader && rateMatched.reader->entry(0, sourceRate),
            "Rate-matched PCM must load regardless of its recording sample rate");
    require(!rateMatched.reader->entry(0, std::numeric_limits<double>::infinity()) &&
                !rateMatched.reader->entry(0, std::numeric_limits<double>::min()),
            "Invalid or unrepresentable reader increments must be refused");
    bool resident = false;
    {
      const auto probe = host.prepareReader(cs, path.c_str(), rate, 193 * 2);
      require(probe.issue != blue::RuntimeScoreReaderIssue::UNREADABLE, "Could not read the generated stock reader fixture");
      resident = probe.reader && probe.reader->arithmetic != blue::RuntimeScoreReaderMath::IntegerOnly &&
          probe.reader->entry(offsets[0], rate) && probe.reader->entry(offsets[1], rate);
    }
    std::cout << "Stock reader " << sourceRate << " -> " << rate << " phase " << wrapStart << ", " << finiteStart
              << (resident ? " prepared\n" : " rejected unqualified source\n");
    using blue::RuntimeScoreSharedKind;
    using blue::RuntimeScoreSharedResultCode;
    using blue::RuntimeScoreSharedSourceKind;
    const blue::RuntimeScoreOwner owner{1, 1};
    blue::RuntimeScoreSession session(owner, rate, 64, cs, host, {}, {}, false, true);
    const auto row = [](std::string_view filename, double instrument, double offset, bool wrap) {
      std::vector<double> fields{instrument, 0, 1, static_cast<double>(filename.size()), offset, 0,
                                 1, 0, 0, 0, 0, wrap ? 1.0 : 0.0};
      for (const unsigned char byte : filename) fields.push_back(byte);
      fields.insert(fields.end(), {0, 1});
      return blue::RuntimeScoreEvent{1, 0, 1, std::move(fields)};
    };
    blue::RuntimeScoreSharedCandidate candidate;
    candidate.score = {owner, 1, 0, 1, .1, {{0, 60, false}}, {}, {}};
    candidate.trackKeys = {7, 8};
    candidate.score.clips = std::vector<blue::RuntimeScoreClip>{
        {3, 1, false, {row(path, 1.125, offsets[0], true)}, 0, 7, true},
        {4, 1, false, {row(path, 1.25, offsets[1], false)}, 0, 8, true}};
    candidate.readerEntries = {{3, 1, 5, 1, 0, 48000, 0}, {4, 1, 5, 1, 0, 48000, 0}};
    std::string error;
    const auto admission = session.publishShared(std::move(candidate));
    if (!resident) {
      require(admission.code == RuntimeScoreSharedResultCode::REJECTED &&
                  admission.reason == blue::RuntimeScoreSharedReason::MISSING_BINDING,
              "An unqualified stock arithmetic profile cannot stream inside shared playback");
      blue::discardScoreHost(cs);
      continue;
    }
    require(admission.code == RuntimeScoreSharedResultCode::READY &&
                session.prepareHost() && session.bindInitialChannels(error), "Could not stage native shared readers");
    require(std::filesystem::remove(file) && host.prepareReader(cs, path.c_str(), rate, 193 * 2).issue == blue::RuntimeScoreReaderIssue::UNREADABLE,
            "The native revision is staged before its original media file disappears");
    const auto step = [&] {
      require(session.boundary() == blue::RuntimeScoreSession::Boundary::Continue &&
                  Loader::csoundPerformKsmps(cs) == 0, "Prepared native PCM reader stopped early");
      session.didPerformBlock();
    };
    step();
    auto launch = blue::RuntimeScoreSharedControl{owner, 1, 1, 0, RuntimeScoreSharedKind::RESERVE};
    launch.prepared = true;
    launch.changes = {{7, {RuntimeScoreSharedSourceKind::CLIP, 3}}, {8, {RuntimeScoreSharedSourceKind::CLIP, 4}}};
    require(session.controlShared(launch).code == RuntimeScoreSharedResultCode::RESERVED,
            "Could not queue independent cursors sharing a prepared asset");
    for (size_t block = 0; block < blocks; ++block) {
      step();
      const auto actual = Loader::csoundGetSpout(cs);
      const auto difference = std::mismatch(reference.begin() + block * blockSamples,
                                            reference.begin() + (block + 1) * blockSamples, actual);
      if (difference.first != reference.begin() + (block + 1) * blockSamples) {
        std::ostringstream diagnostic;
        diagnostic << "Stock and prepared PCM differ from " << sourceRate << " to " << rate
                   << " at interleaved sample " << difference.first - reference.begin()
                   << std::hexfloat << ": stock " << *difference.first << " prepared " << *difference.second;
        throw std::runtime_error(diagnostic.str());
      }
    }
    auto status = session.sharedSnapshot({owner, 0});
    blue::RuntimeScoreSharedCandidate missing;
    missing.score = {owner, 2, 1, 1, .1, {{0, 60, false}}, {}, {}};
    missing.trackKeys = {7, 8};
    missing.score.clips = std::vector<blue::RuntimeScoreClip>{
        {3, 1, false, {row(path, 1.125, offsets[0], true)}, 0, 7, true}};
    missing.readerEntries = {{3, 1, 5, 2, 0, 48000, 0}};
    const auto rejected = session.publishShared(std::move(missing));
    require(rejected.code == RuntimeScoreSharedResultCode::REJECTED &&
                rejected.reason == blue::RuntimeScoreSharedReason::MISSING_BINDING &&
                rejected.readerDiagnostic &&
                rejected.readerDiagnostic->issue == blue::RuntimeScoreReaderIssue::UNREADABLE &&
                session.sharedSnapshot({owner, 0}).appliedRevision == 1,
            "A new media revision that cannot open is rejected while the old readers remain sounding");
    uint64_t nextRevision = 3;
    if (rate == 44100 && sourceRate == 44100) {
      constexpr uint32_t overBudgetFrames = (256u * 1024u * 1024u) / 16u + 1u;
      const auto unsupported = workspace.path / "unsupported-channels.wav";
      const auto nonfinite = workspace.path / "nonfinite.wav";
      const auto oversized = workspace.path / "over-budget.wav";
      writePreparedSharedReaderFixture(unsupported, rate, 193, ReaderFixtureSamples::Finite, 3);
      writePreparedSharedReaderFixture(nonfinite, rate, 193, ReaderFixtureSamples::NonFinite);
      writePreparedSharedReaderFixture(oversized, rate, overBudgetFrames, ReaderFixtureSamples::Sparse);
      using Issue = blue::RuntimeScoreReaderIssue;
      const auto invalidReaders = std::array{
          std::pair{unsupported, Issue::UNSUPPORTED}, std::pair{nonfinite, Issue::NON_FINITE},
          std::pair{oversized, Issue::CAPACITY},
      };
      for (const auto &[invalid, expectedIssue] : invalidReaders) {
        const auto invalidPath = invalid.generic_u8string();
        blue::RuntimeScoreSharedCandidate replacement;
        replacement.score = {owner, nextRevision++, 1, 1, .1, {{0, 60, false}}, {}, {}};
        replacement.trackKeys = {7, 8};
        replacement.score.clips = std::vector<blue::RuntimeScoreClip>{
            {5, 1, false, {row(invalidPath, 1.125, 0, false)}, 0, 7, true}};
        replacement.readerEntries = {{5, 1, 5, nextRevision, 0, 48000, 0}};
        const auto denied = session.publishShared(std::move(replacement));
        require(denied.code == RuntimeScoreSharedResultCode::REJECTED &&
                    denied.reason == blue::RuntimeScoreSharedReason::MISSING_BINDING &&
                    denied.readerDiagnostic && denied.readerDiagnostic->issue == expectedIssue &&
                    denied.readerDiagnostic->trackKey == 7 && denied.readerDiagnostic->clipInstanceId == 5 &&
                    denied.readerDiagnostic->eventKey == 1,
                "Identify unusable media before activation: " + invalid.filename().u8string());
      }
      blue::RuntimeScoreSharedCandidate invalidCursor;
      invalidCursor.score = {owner, nextRevision++, 1, 1, .1, {{0, 60, false}}, {}, {}};
      invalidCursor.trackKeys = {7, 8};
      invalidCursor.score.clips = std::vector<blue::RuntimeScoreClip>{
          {5, 1, false, {row(path, 1.125, 0, false)}, 0, 7, true}};
      // Match the valid resident asset while requesting an unsupported future phase.
      invalidCursor.readerEntries = {{5, 1, 5, 1, 0, UINT64_MAX, 0}};
      const auto denied = session.publishShared(std::move(invalidCursor));
      require(denied.code == RuntimeScoreSharedResultCode::REJECTED &&
                  denied.reason == blue::RuntimeScoreSharedReason::MISSING_BINDING &&
                  denied.readerDiagnostic && denied.readerDiagnostic->issue == Issue::INVALID_ENTRY,
              "Reject unrepresentable future cursors even when the PCM is already prepared");
      step();
      const auto unchanged = session.sharedSnapshot({owner, 0});
      require(unchanged.appliedRevision == 1 && unchanged.tracks[0].source.instanceId == 3 &&
                  unchanged.tracks[1].source.instanceId == 4,
              "Denied media leaves both applied readers sounding");
    }
    require(status.tracks[0].source.instanceId == 3 && status.tracks[1].source.instanceId == 4,
            "Prepared readers initialized independently");
    auto stop = blue::RuntimeScoreSharedControl{owner, 2, 1, status.runToken, RuntimeScoreSharedKind::STOP_CLIP};
    stop.expectedTrackKey = 7;
    stop.expectedClipInstance = 3;
    require(session.controlShared(stop).code == RuntimeScoreSharedResultCode::READY, "Could not queue scoped reader release");
    step();
    status = session.sharedSnapshot({owner, 0});
    require(status.tracks[0].source.kind == RuntimeScoreSharedSourceKind::STOPPED &&
                status.tracks[1].source.instanceId == 4 && status.records.back().releases.size() == 1,
            "Releasing a prepared reader leaves a peer sharing its samples alive");

    blue::RuntimeScoreSharedCandidate empty;
    empty.score = {owner, nextRevision, 1, 1, .1, {{0, 60, false}}, {}, {}};
    empty.trackKeys = {7, 8};
    require(session.publishShared(std::move(empty)).code == RuntimeScoreSharedResultCode::READY,
            "Publish a revision with neither Clip while the first still releases");
    step();
    status = session.sharedSnapshot({owner, 0}); // Reclaim the former candidate on the control thread.
    require(status.appliedRevision == nextRevision && status.retirement->clips.size() == 2,
            "Replacing the revision retains both actual release-owned readers");
    step();
    const auto *tail = Loader::csoundGetSpout(cs);
    require(std::any_of(tail, tail + blockSamples, [](double sample) { return sample != 0; }),
            "The releasing reader continues to render after its candidate was reclaimed");
    // The authored release lasts 40 ms at every rate.
    const int tailBlocks = static_cast<int>(std::ceil(0.05 * rate / kRuntimeBlock));
    for (int block = 0; block < tailBlocks; ++block) step();
    require(session.sharedSnapshot({owner, 0}).retirement->clips.empty(),
            "Reader ownership ends after the host acknowledges both releases");
    if (rate == 44100 && sourceRate == 44100) {
      constexpr uint64_t scoreMedia = uint64_t{1} << 63;
      writePreparedSharedReaderFixture(file, rate, 193);
      blue::RuntimeScoreSharedCandidate scoreReader;
      scoreReader.score = {owner, nextRevision + 1, nextRevision, 1, .1, {{0, 60, false}},
                           {row(path, 1.125, 0, true)}, {}};
      scoreReader.trackKeys = {7, 8};
      scoreReader.scoreTrackKeys = {7};
      scoreReader.scoreOrder = {0};
      scoreReader.readerEntries = {{0, 1, scoreMedia, 3, 0, 48000, 0}};
      require(session.publishShared(std::move(scoreReader)).code == RuntimeScoreSharedResultCode::READY,
              "Stage a new Score reader on the current graph");
      const auto expectScoreReader = [&] {
        const auto current = session.sharedSnapshot({owner, 0});
        require(current.retirement->scoreReaders && current.retirement->scoreReaders->size() == 1 &&
                    current.retirement->scoreReaders->front().mediaId == scoreMedia &&
                    current.retirement->scoreReaders->front().mediaRevision == 3,
                "The Score reader's actual PCM lease remains visible");
      };
      expectScoreReader();
      step();
      const auto current = session.sharedSnapshot({owner, 0});
      const auto stopTransport = blue::RuntimeScoreSharedControl{
          owner, 3, nextRevision + 1, current.runToken, RuntimeScoreSharedKind::STOP};
      require(session.controlShared(stopTransport).code == RuntimeScoreSharedResultCode::READY,
              "Reset the warm transport and its scoped Track Stops");
      step();
      const auto parked = session.sharedSnapshot({owner, 0});
      const auto playScore = blue::RuntimeScoreSharedControl{
          owner, 4, nextRevision + 1, parked.runToken, RuntimeScoreSharedKind::PLAY};
      require(session.controlShared(playScore).code == RuntimeScoreSharedResultCode::READY,
              "Start the prepared Score on the warm graph");
      step();
      const auto started = session.sharedSnapshot({owner, 0});
      const auto *scoreBlock = Loader::csoundGetSpout(cs);
      require(started.scoreParticipating && started.records.back().result.kind == RuntimeScoreSharedKind::PLAY &&
                  std::any_of(scoreBlock, scoreBlock + blockSamples, [](double sample) { return sample != 0; }),
              "The prepared Score reader is audibly active");
      blue::RuntimeScoreSharedCandidate removeScore;
      removeScore.score = {owner, nextRevision + 2, nextRevision + 1, 1, .1, {{0, 60, false}}, {}, {}};
      removeScore.trackKeys = {7, 8};
      require(session.publishShared(std::move(removeScore)).code == RuntimeScoreSharedResultCode::READY,
              "Replace the Score with a revision that has no readers");
      step();
      expectScoreReader();
      for (int block = 0; block < tailBlocks; ++block) step();
      require(session.sharedSnapshot({owner, 0}).retirement->scoreReaders->empty(),
              "Retire the Score reader after the actual release ends");
    }
    session.finish();
    blue::discardScoreHost(cs);
  }
}

std::string clipTapOrchestra(int rate, const std::filesystem::path &capture, bool launcher) {
  std::string orchestra = "sr = " + std::to_string(rate) + R"(
ksmps = 64
nchnls = 2
0dbfs = 1
gkGain chnexport "runtime-gain", 3
gkFixed chnexport "runtime-fixed", 3
)";
  if (launcher) orchestra += ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets 1 2\n";
  for (const auto track : {1, 2}) {
    const auto trackText = std::to_string(track);
    orchestra += "instr " + trackText + "\n";
    if (launcher) {
      // The launcher uses the same numeric UTF-8 path packet and remaining p3
      // contract as the generated Track AudioClip reader.
      orchestra += R"(blueClipVoice p1
Sfile init ""
iField = 13
while iField < 13 + p4 do
  iByte pindex iField
  Sbyte sprintf "%c", iByte
  Sfile strcat Sfile, Sbyte
  iField += 1
od
iOffset = p5 + max(p6, p7 - p3)
)";
    } else {
      orchestra += "Sfile = p4\niOffset = p5\n";
    }
    orchestra += R"(aLeft, aRight diskin2 Sfile, 1, iOffset, 0
outs aLeft, aRight
)";
    orchestra += "iStarts chnget \"starts-" + trackText + "\"\n";
    orchestra += "chnset iStarts + 1, \"starts-" + trackText + "\"\n";
    orchestra += "chnset filesr(Sfile), \"source-rate-" + trackText + "\"\n";
    orchestra += "chnset filenchnls(Sfile), \"source-channels-" + trackText + "\"\n";
    orchestra += "chnset filelen(Sfile), \"source-seconds-" + trackText + "\"\n";
    orchestra += "chnmix aLeft, \"left-" + trackText + "\"\n";
    orchestra += "chnmix aRight, \"right-" + trackText + "\"\nendin\n";
  }
  orchestra += R"(instr 99
aL1 chnget "left-1"
aR1 chnget "right-1"
aL2 chnget "left-2"
aR2 chnget "right-2"
)";
  orchestra += "fout " + clipPathLiteral(capture) + R"(, 0, aL1, aR1, aL2, aR2
chnclear "left-1", "right-1", "left-2", "right-2"
chnset 0, "runtime-rendered"
chnset 0, "runtime-observed-gain"
endin
alwayson 99
)";
  return orchestra;
}

using ClipTapFrame = std::array<float, 4>;

std::vector<ClipTapFrame> readClipTap(const std::filesystem::path &file) {
  const auto bytes = std::filesystem::file_size(file);
  require(bytes > 0 && bytes % sizeof(ClipTapFrame) == 0, "Csound wrote an incomplete clip audio capture");
  std::vector<ClipTapFrame> frames(bytes / sizeof(ClipTapFrame));
  std::ifstream input(file, std::ios::binary);
  require(static_cast<bool>(input.read(reinterpret_cast<char *>(frames.data()), bytes)),
          "Could not read captured Csound audio");
  return frames;
}

std::vector<ClipTapFrame> directClipReference(
    int rate, const std::filesystem::path &capture,
    const std::filesystem::path &shortClip, const std::filesystem::path &longClip) {
  {
    const std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>
        instance(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
    auto *csound = instance.get();
    const auto orchestra = clipTapOrchestra(rate, capture, false);
    require(csound && Loader::csoundSetOption(csound, "-n -d -m0") == 0 &&
                Loader::csoundCompileOrc(csound, orchestra.c_str(), 0) == 0 &&
                Loader::csoundStart(csound) == 0,
            "Could not start the direct Score audio reference");
    const auto scoreText = "i 1 0 0.1 " + clipPathLiteral(shortClip) +
        " 0\ni 2 0 0.15 " + clipPathLiteral(longClip) + " 0";
    Loader::csoundEventString(csound, scoreText.c_str(), 0);
    for (int frame = 0; frame < rate / 5; frame += kRuntimeBlock) {
      require(Loader::csoundPerformKsmps(csound) == 0, "Direct Score reference stopped early");
    }
    for (const int track : {1, 2}) {
      const auto read = [&](const std::string &property) {
        int error = 0;
        const auto key = "source-" + property + '-' + std::to_string(track);
        const auto value = Loader::csoundGetControlChannel(csound, key.c_str(), &error);
        require(error == 0, "Could not inspect prepared WAV metadata");
        return value;
      };
      require(read("rate") == rate && read("channels") == 2 &&
                  std::lround(read("seconds") * rate) == (track == 1 ? rate / 10 : 3 * rate / 20),
              "The prepared audio must be stereo, at the output rate, and exactly one musical cycle");
    }
  }
  return readClipTap(capture);
}

blue::RuntimeScoreClip preparedAudioClip(
    uint64_t instance, uint32_t track, double beats, const std::filesystem::path &dryFile) {
  const auto filename = dryFile.generic_u8string();
  auto note = event(1, 0, beats, track, static_cast<double>(filename.size()));
  note.pfields.insert(note.pfields.end(), {0, 0, beats * 0.4, 0, 0, 0, 0, 0});
  for (const unsigned char byte : filename) note.pfields.push_back(byte);
  return {instance, beats, true, {std::move(note)}, 0, track, true};
}

void compareClipTap(const ClipTapFrame &actual, const ClipTapFrame &expected,
                    size_t actualChannel, size_t expectedChannel) {
  require(std::abs(actual[actualChannel] - expected[expectedChannel]) < 0.0001 &&
              std::abs(actual[actualChannel + 1] - expected[expectedChannel + 1]) < 0.0001,
          "The numerical reader's audible phase, level or stereo order disagreed with direct Score");
}

void checkPreparedClipPcm(const char *options) {
  constexpr int wraps = 32;
  const AudioClipCaptureDirectory workspace;
  const char *preparedRoot = std::getenv("BLUE_PREPARED_CLIP_PCM_ROOT");
  for (const int rate : {44100, 48000}) {
    const std::string suffix = std::to_string(rate);
    const auto shortFile = (preparedRoot ? std::filesystem::u8path(preparedRoot) : workspace.path) /
        ("short-" + suffix + ".wav");
    const auto launcherShortFile = workspace.path / ("dry beat $short-" + suffix + ".wav");
    const auto longFile = (preparedRoot ? std::filesystem::u8path(preparedRoot) : workspace.path) /
        ("long-" + suffix + ".wav");
    const uint64_t shortFrames = rate / 10, longFrames = 3 * rate / 20;
    if (!preparedRoot) {
      writeDryStereoClip(shortFile, rate, shortFrames, false);
      writeDryStereoClip(longFile, rate, longFrames, true);
    }
    std::filesystem::copy_file(shortFile, launcherShortFile);
    const auto oracle = directClipReference(rate, workspace.path / ("score-" + suffix + ".raw"), shortFile, longFile);
    require(oracle.size() >= longFrames, "The direct Score capture ended prematurely");
    for (const size_t channel : {0, 1, 2, 3}) {
      const auto end = oracle.begin() + 256;
      require(std::any_of(oracle.begin(), end, [channel](const auto &sample) {
                return std::abs(sample[channel]) > 0.1;
              }), "The direct Score reference has no stereo audio");
    }

    const auto capturedFile = workspace.path / ("launcher-" + suffix + ".raw");
    const auto shortClip = preparedAudioClip(111, 1, 0.25, launcherShortFile);
    const auto longClip = preparedAudioClip(222, 2, 0.375, longFile);
    auto candidate = score(1, 0, {});
    candidate.tempo.front().bpm = 150;
    candidate.tailSeconds = 0;
    candidate.clips = {{shortClip, longClip}};
    std::array<std::vector<uint64_t>, 2> onsets;
    uint64_t released = 0;
    {
      RuntimeFixture fixture(*Loader::scoreHostApi(), true, options,
                             clipTapOrchestra(rate, capturedFile, true), rate);
      fixture.publish(candidate);
      while (onsets[1].size() <= wraps) {
        const auto block = fixture.step();
        const auto captureStart = [&](size_t track, const char *channel, uint64_t duration) {
          const auto starts = fixture.channel(channel);
          if (starts == onsets[track].size()) return;
          const auto expected = onsets[track].size() * duration;
          require(starts == onsets[track].size() + 1 && block.status.frame >= expected &&
                      block.status.frame - expected < kRuntimeBlock,
                  "A captured clip onset missed its absolute beat boundary");
          onsets[track].push_back(block.status.frame);
        };
        captureStart(0, "starts-1", shortFrames);
        captureStart(1, "starts-2", longFrames);
        require(block.status.frame <= wraps * longFrames + kRuntimeBlock, "A clip skipped its 32nd wrap");
      }
      require(fixture.clipsStatus().activeCount == 2, "Mixed-length scene lost a voice");
      candidate.revision = 2;
      candidate.expectedAppliedRevision = 1;
      candidate.clips->clear();
      fixture.publish(candidate);
      released = fixture.step().status.frame;
      for (int block = 0; block < 8; ++block) fixture.step();
      require(fixture.clipsStatus().activeCount == 0, "Clip release left an active file reader");
    }
    const auto pcm = readClipTap(capturedFile);
    require(pcm.size() >= released + 3 * kRuntimeBlock, "The launcher capture ended prematurely");
    for (size_t track = 0; track < onsets.size(); ++track) {
      const auto channel = track * 2;
      const auto duration = track == 0 ? shortFrames : longFrames;
      const auto edge = rate / 400; // 2.5 ms on each side of a wrap.
      uint64_t maxOnsetDelay = 0;
      for (size_t pass = 0; pass < onsets[track].size(); ++pass) {
        const auto time = onsets[track][pass];
        maxOnsetDelay = std::max(maxOnsetDelay, time - pass * duration);
        if (time + 128 < released) {
          for (uint64_t sample = 32; sample < 128; ++sample)
            compareClipTap(pcm[time + sample], oracle[sample], channel, channel);
        }
      }
      double stepRatio = 0, rmsRatio = 1;
      for (const auto side : {channel, channel + 1}) {
        double referenceStep = 0, referenceEnergy = 0;
        for (uint64_t i = kRuntimeBlock; i < duration - 2 * kRuntimeBlock; ++i) {
          const double sample = oracle[i][side];
          referenceStep = std::max(referenceStep, std::abs(sample - oracle[i - 1][side]));
          referenceEnergy += sample * sample;
        }
        const double typicalRms = std::sqrt(referenceEnergy / (duration - 3 * kRuntimeBlock));
        double worstStep = 0, lowestRms = typicalRms;
        for (size_t pass = 1; pass < onsets[track].size(); ++pass) {
          const auto time = onsets[track][pass];
          if (time + edge >= released) continue;
          double seamEnergy = 0;
          for (uint64_t sample = time - edge; sample < time + edge; ++sample) {
            const double value = pcm[sample][side];
            worstStep = std::max(worstStep, std::abs(value - pcm[sample - 1][side]));
            seamEnergy += value * value;
          }
          lowestRms = std::min(lowestRms, std::sqrt(seamEnergy / (2 * edge)));
        }
        stepRatio = std::max(stepRatio, worstStep / referenceStep);
        rmsRatio = std::min(rmsRatio, lowestRms / typicalRms);
      }
      std::cout << "Prepared clips " << rate << " Hz Track " << track + 1
                << ": " << onsets[track].size() - 1 << " wraps, max onset delay " << maxOnsetDelay
                << " frames, stereo seam-step ratio " << stepRatio << ", RMS ratio " << rmsRatio << '\n';
      require(stepRatio <= 2 && rmsRatio >= 0.5,
              "The prepared clip wrap exceeded the audible seam bound");
    }
    require(std::all_of(pcm.begin() + static_cast<ptrdiff_t>(released + 2 * kRuntimeBlock), pcm.end(),
                        [](const ClipTapFrame &sample) { return sample == ClipTapFrame{}; }),
            "The stock file reader still sounded after the scene was released");

    for (const auto mode : {blue::ClipLaunchMode::FromStart, blue::ClipLaunchMode::FromClip,
                            blue::ClipLaunchMode::FromProject}) {
      const auto file = workspace.path / ("entry-" + suffix + '-' + std::to_string(static_cast<int>(mode)) + ".raw");
      const uint64_t replacement = ((9 * rate / 50 + kRuntimeBlock - 1) / kRuntimeBlock) * kRuntimeBlock;
      const auto incoming = preparedAudioClip(333, 1, 0.375, longFile);
      candidate.revision = 1;
      candidate.expectedAppliedRevision = 0;
      candidate.clipLaunchMode = mode;
      candidate.clips = {{shortClip, longClip}};
      {
        RuntimeFixture fixture(*Loader::scoreHostApi(), true, options, clipTapOrchestra(rate, file, true), rate);
        fixture.publish(candidate);
        for (uint64_t frame = 0; frame < replacement; frame += kRuntimeBlock) fixture.step();
        candidate.revision = 2;
        candidate.expectedAppliedRevision = 1;
        candidate.clips = {{incoming, longClip}};
        fixture.publish(candidate);
        for (int block = 0; block < 5; ++block) fixture.step();
      }
      const auto entry = readClipTap(file);
      require(entry.size() >= replacement + 128, "The legato capture ended prematurely");
      const uint64_t source = mode == blue::ClipLaunchMode::FromStart ? 0 :
                              mode == blue::ClipLaunchMode::FromClip ? replacement % shortFrames :
                                                                      replacement % longFrames;
      const uint64_t retainedStart = ((longFrames + kRuntimeBlock - 1) / kRuntimeBlock) * kRuntimeBlock;
      for (uint64_t sample = 32; sample < 128; ++sample) {
        compareClipTap(entry[replacement + sample], oracle[source + sample], 0, 2);
        compareClipTap(entry[replacement + sample], oracle[replacement - retainedStart + sample], 2, 2);
      }
    }
  }
}

void checkRuntimeScoreClock() {
  RuntimeFixture fixture;
  constexpr double loopStart = 128 / kRuntimeSampleRate;
  constexpr double tempoChange = 192 / kRuntimeSampleRate;
  constexpr double onset = 238.5 / kRuntimeSampleRate;
  constexpr double loopEnd = 403 / kRuntimeSampleRate;
  constexpr double loopFrames = 169.5;
  constexpr double firstOnsetFrame = 87.25;
  constexpr double noteFrames = 56;
  constexpr uint64_t passes = 110;
  auto candidate = score(1, 0.04,
                         {event(1, onset, onset + (2 * noteFrames) / kRuntimeSampleRate, 2, 0.25),
                          event(2, loopEnd, loopEnd + 0.004, 2, 0.5)});
  candidate.tempo.push_back({tempoChange, 120, false});
  candidate.automations.push_back(
      {"runtime-gain", blue::AutomationCurve::LINEAR, {{0, 0}, {0.02, 1}}, true, "-1"});
  fixture.publish(std::move(candidate));
  fixture.loop(loopStart, loopEnd);
  fixture.control(Command::PLAY, 1, loopStart);

  uint64_t observedOnsets = 0;
  double maxOnsetError = 0;
  uint64_t frame = 0;
  while (observedOnsets < passes && frame < 20000) {
    const auto block = fixture.step();
    require(block.status.transport == Transport::PLAYING && block.status.appliedRevision == 1 &&
                block.status.frame == frame,
            "Runtime Score clock did not publish the applied boundary");
    const auto expectedPass = static_cast<uint64_t>(std::floor(frame / loopFrames));
    const double phase = 128 + frame - expectedPass * loopFrames;
    const double expectedBeat = (phase < 192 ? phase : 192 + 2 * (phase - 192)) /
                                kRuntimeSampleRate;
    require(block.status.pass == expectedPass &&
                std::abs(block.status.positionBeat - expectedBeat) < 1e-12 &&
                std::abs(block.gain - expectedBeat * 50) < 1e-10,
            "Runtime Score position and automation diverged from the tempo/loop reference");
    if (block.samples != 0) {
      const double expected = firstOnsetFrame + observedOnsets * loopFrames;
      const double error = frame - expected;
      require(block.samples == 0.25 && error >= 0 && error < kRuntimeBlock,
              "Runtime Score rendered an early, late, duplicate or half-open endpoint note");
      maxOnsetError = std::max(maxOnsetError, error);
      ++observedOnsets;
    }
    frame += kRuntimeBlock;
  }
  require(observedOnsets == passes, "Runtime Score loop skipped onsets");

  fixture.control(Command::PAUSE, 1);
  const auto paused = fixture.step();
  require(paused.status.transport == Transport::PAUSED, "Pause did not apply");
  for (int block = 0; block < 4; ++block) {
    const auto frozen = fixture.step();
    require(frozen.status.transport == Transport::PAUSED &&
                frozen.status.positionBeat == paused.status.positionBeat &&
                frozen.gain == paused.gain && frozen.samples == 0,
            "Paused position, automation or audio advanced");
  }
  fixture.control(Command::SEEK, 1, onset);
  const auto seek = fixture.step();
  require(seek.status.transport == Transport::PAUSED &&
              std::abs(seek.status.positionBeat - onset) < 1e-12 && seek.samples == 0,
          "Paused seek dispatched a voice or missed its requested position");
  fixture.control(Command::RESUME, 1);
  const auto resumed = fixture.step();
  require(resumed.status.transport == Transport::PLAYING && resumed.samples == 0.25,
          "Resume did not start the onset at the seek boundary");
  fixture.control(Command::PAUSE, 1);
  require(fixture.step().status.transport == Transport::PAUSED, "Second pause did not apply");
  fixture.control(Command::STOP, 1);
  require(fixture.step().status.transport == Transport::STOPPED,
          "Stop while paused did not transition to STOPPED after tracked voices drained");

  RuntimeFixture emptyFixture;
  emptyFixture.publish(score(1, 0.0, {}));
  emptyFixture.control(Command::PLAY, 1, 0);
  const auto emptyComplete = emptyFixture.step();
  require(emptyComplete.status.transport == Transport::COMPLETED && emptyComplete.samples == 0,
          "Empty Runtime Score range did not complete cleanly");

  RuntimeFixture finiteFixture;
  finiteFixture.publish(score(1, 0.01, {event(1, 0, 0.005, 2, 0.25)}));
  finiteFixture.control(Command::PLAY, 1, 0);
  int finiteSoundingBlocks = 0;
  RuntimeBlock finiteBlock{};
  for (int block = 0; block < 20; ++block) {
    finiteBlock = finiteFixture.step();
    if (finiteBlock.status.transport == Transport::COMPLETED) {
      break;
    }
    if (finiteBlock.samples == 0.25) {
      ++finiteSoundingBlocks;
    }
  }
  require(finiteSoundingBlocks >= 3 && finiteBlock.status.transport == Transport::COMPLETED &&
              finiteFixture.renderHostBlock() == 0,
          "Finite non-looping Runtime Score did not complete cleanly after its endpoint");

  std::cout << "Runtime Score actual host clock: " << observedOnsets
            << " loop onsets, maximum error " << maxOnsetError
            << " frames, automation matched every applied boundary\n";
}

// Inspect the previous handles immediately before forwarding each real Csound
// dispatch, including two logically distinct onsets delivered in the wrap block.
int32_t inspectWrapDispatch(blue::csound::CSOUND *csound, uint64_t id,
                            const double *fields, uint32_t count, double duration) {
  const auto *host = Loader::scoreHostApi();
  const auto stateOf = [&](uint64_t triggerId) {
    blue::csound::ScoreTriggerResult trigger{};
    uint32_t state = 0;
    if (host->trigger(csound, triggerId, &trigger) == 0 && (trigger.state == 1 || trigger.state == 4)) {
      host->activation(csound, &trigger.activation, &state);
    }
    return state;
  };
  const bool loopStart = fields[3] == 0.25;
  if (loopStart != (id % 2 == 1)) return -101;
  if (!loopStart && stateOf(id - 1) != 1) return -102;
  if (loopStart && id > 1 && (stateOf(id - 1) != 2 || stateOf(id - 2) != 2)) return -103;
  return host->dispatch(csound, id, fields, count, duration);
}

void checkRuntimeScoreWrapRelease() {
  auto host = *Loader::scoreHostApi();
  host.dispatch = inspectWrapDispatch;
  RuntimeFixture fixture(host);
  constexpr uint64_t loopFrames = 2032;
  constexpr double loopEnd = loopFrames / kRuntimeSampleRate;
  fixture.publish(score(1, 1.0, {
      event(1, 0, 1, 1.125, 0.25),
      event(2, (loopFrames - 1) / kRuntimeSampleRate, 1, 1.125, 0.0625),
  }));
  fixture.loop(0, loopEnd);
  fixture.control(Command::PLAY, 1);
  fixture.unrelatedLiveInput();
  uint64_t previousPass = 0;
  uint64_t wraps = 0;
  uint64_t tailsHeard = 0;
  uint64_t tailBlocksLeft = 0;
  for (uint64_t frame = 0; frame < 5 * loopFrames; frame += kRuntimeBlock) {
    const auto block = fixture.step();
    if (block.status.pass != previousPass) {
      require(block.status.pass == ++previousPass, "Skipped loop pass");
      ++wraps;
      tailBlocksLeft = 15; // 20 ms at 48 kHz / 64 frames.
    }
    // Independent untracked input 0.5 and current-pass note 0.25. Across a
    // wrap both outgoing notes contribute half amplitude until tail completion.
    const double expected = 0.75 + (tailBlocksLeft > 0 ? 0.15625 : 0.0);
    require(block.samples == expected, "Loop pass, release tails or independent voice changed");
    if (tailBlocksLeft > 0) {
      --tailBlocksLeft;
      ++tailsHeard;
    }
  }
  require(wraps == 4 && tailsHeard == 60, "Did not observe every wrap and complete tail");
  std::cout << "Runtime Score actual host wraps: 5 loop starts, 4 outgoing onsets, "
               "60 tail blocks; independent same-target input stayed audible\n";
}

void checkForcedLoopWrap() {
  enum Edit { Control, SetLoop, Revision };
  auto render = [](Edit edit) {
    auto host = *Loader::scoreHostApi();
    host.dispatch = inspectWrapDispatch;
    RuntimeFixture fixture(host);
    constexpr double shortEnd = 112 / kRuntimeSampleRate;
    auto candidate = score(1, 1, {event(1, 0, 1, 1.125, 0.25),
                                  event(2, 80 / kRuntimeSampleRate, 1, 1.125, 0.0625)});
    candidate.loop = blue::RuntimeScoreLoop{true, 0, edit == Control ? shortEnd : 256 / kRuntimeSampleRate};
    fixture.publish(candidate);
    fixture.control(Command::PLAY, 1);
    std::vector<double> samples;
    for (int block = 0; block < 25; ++block) {
      if (block == 2 && edit == SetLoop) fixture.loop(0, shortEnd);
      if (block == 2 && edit == Revision) {
        candidate.revision = 2;
        candidate.expectedAppliedRevision = 1;
        candidate.loop->endBeat = shortEnd;
        fixture.publish(candidate);
      }
      const auto rendered = fixture.step();
      require(rendered.status.appliedRevision == (edit == Revision && block >= 2 ? 2u : 1u) &&
                  rendered.status.result.code == Code::APPLIED,
              "shortened loop and its dependent controls must apply");
      samples.push_back(rendered.samples);
    }
    return samples;
  };
  const auto control = render(Control);
  require(control[0] == 0.25 && control[1] == 0.25 && control[2] == 0.40625,
          "short loop control includes both outgoing release tails and the new head");
  for (auto edit : {SetLoop, Revision}) {
    require(render(edit) == control, "forced wrap must preserve real dispatch order and all rendered tails");
  }
}

void checkRuntimeScoreLoopEditAfterCrossing() {
  for (const bool extend : {true, false}) {
    auto host = *Loader::scoreHostApi();
    host.dispatch = inspectWrapDispatch;
    RuntimeFixture fixture(host);
    constexpr double oldEnd = 96 / kRuntimeSampleRate;
    auto candidate = score(1, 1, {
        event(1, 0, 1, 1.125, 0.25),
        event(2, 80 / kRuntimeSampleRate, 1, 1.125, 0.0625),
        event(3, oldEnd, 1, 1.125, 0.5),
    });
    candidate.loop = blue::RuntimeScoreLoop{true, 0, oldEnd};
    fixture.publish(candidate);
    fixture.control(Command::PLAY, 1);
    require(fixture.step().samples == 0.25 && fixture.step().samples == 0.25,
            "Expected a single sounding onset before the loop crossing");
    if (extend) {
      candidate.revision = 2;
      candidate.expectedAppliedRevision = 1;
      candidate.loop->endBeat = 192 / kRuntimeSampleRate;
      fixture.publish(candidate);
    } else {
      fixture.loop(0, oldEnd);
    }
    const auto block = fixture.step();
    require(block.status.frame == 128 && block.status.pass == 1 &&
                block.status.positionBeat == 32 / kRuntimeSampleRate &&
                block.status.appliedRevision == (extend ? 2u : 1u) &&
                block.status.result.code == Code::APPLIED && block.samples == 0.40625,
            "Edited wrap must sound the two outgoing tails and new loop head at project frame 32");
  }
}

void checkRuntimeScoreTrackGate() {
  RuntimeFixture reference;
  RuntimeFixture muted;
  const auto candidate = score(1, 1, {event(1, 0, 1, 3, 1.0 / 256),
                                       event(2, 0.015625, 1, 3, 1.0 / 128)});
  for (auto *fixture : {&reference, &muted}) {
    fixture->publish(candidate);
    fixture->control(Command::PLAY, 1);
    fixture->trackGate(1);
  }

  blue::csound::ScoreActivation first{}, second{};
  for (int block = 0; block < 40; ++block) {
    if (block == 3 || block == 32) muted.trackGate(0);
    if (block == 21) muted.trackGate(1);
    const auto audible = reference.step();
    const auto actual = muted.step();
    // Voice amplitude encodes its age, so frame-for-frame equality also
    // checks both advancing envelopes after the 5 ms mixer ramp.
    const double firstSignal = (block + 1) / 256.0;
    const double secondSignal = std::max(0, block - 11) / 128.0;
    require(audible.samples == firstSignal + secondSignal, "Unmuted envelope reference diverged");
    if (block == 0) first = muted.activation(1);
    muted.requireSounding(first);
    if (block == 12) {
      second = muted.activation(2);
      require(first.slot != second.slot, "Overlapping Track voices shared a handle");
    }
    if (block >= 12) muted.requireSounding(second);
    if ((block >= 6 && block < 21) || block >= 35) {
      require(actual.samples == 0, "Muted Track leaked audio after gate ramp");
    } else if (block < 3 || (block >= 24 && block < 32)) {
      require(actual.samples == audible.samples, "Unmuted Track lost its current envelopes");
    }
  }
  std::cout << "Runtime Score actual Track gate: second activation began at block 12 while muted; "
               "both original handles stayed sounding; undo matched the unmuted envelopes and redo silenced them\n";
}

void checkTrackedSlotReuseAndStaleHandle() {
  const auto *api = Loader::scoreHostApi();
  require(api != nullptr, "Blue voice host missing for slot reuse check");
  const std::unique_ptr<blue::csound::CSOUND, blue::csound::csoundDestroy_t>
      csound(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(csound != nullptr, "Failed to create tracked slot reuse fixture");
  require(Loader::csoundSetOption(csound.get(), "-n -d -m0") == 0,
          "Failed to configure slot reuse null audio");
  require(blue::compileScoreOrchestra(csound.get(), runtimeOrchestra) == 0,
          "Failed to compile slot reuse orchestra");
  require(Loader::csoundStart(csound.get()) == 0, "Failed to start slot reuse fixture");
  require(api->prepare(csound.get(), 2) == 0,
          "Failed to prepare bounded tracked table for slot reuse check");

  const std::array<double, 4> voice1{1.125, 0, 0.5, 0.0625};
  const std::array<double, 4> voice2{1.125, 0, 0.5, 0.125};
  const std::array<double, 4> voice3{1.125, 0, 0.5, 0.25};
  require(api->dispatch(csound.get(), 1, voice1.data(), 4, voice1[2]) == 0,
          "Failed to dispatch first slot-reuse voice");
  require(api->dispatch(csound.get(), 2, voice2.data(), 4, voice2[2]) == 0,
          "Failed to dispatch second slot-reuse voice");

  blue::csound::ScoreTriggerResult first{};
  blue::csound::ScoreTriggerResult second{};
  require(api->trigger(csound.get(), 1, &first) == 0 && first.state == 4,
          "First slot-reuse voice did not activate");
  require(api->trigger(csound.get(), 2, &second) == 0 && second.state == 4,
          "Second slot-reuse voice did not activate");
  require(first.activation.slot != second.activation.slot,
          "Overlapping tracked activations shared a slot");

  Loader::csoundEventString(csound.get(), "i 1.125 0 3 0.5", 0);
  const auto renderMix = [&] {
    require(Loader::csoundPerformKsmps(csound.get()) == 0,
            "Slot reuse fixture stopped unexpectedly");
    api->performed(csound.get());
    int error = 0;
    const double value = Loader::csoundGetControlChannel(csound.get(), "runtime-rendered", &error);
    require(error == 0, "Could not read runtime-rendered in slot reuse fixture");
    return value;
  };
  require(renderMix() == 0.6875, "Initial slot-reuse voices and live input sum mismatch");

  uint32_t state = 0;
  require(api->release(csound.get(), &first.activation, &state) == 0 && state == 2,
          "First slot-reuse voice did not enter release");
  for (int block = 0; block < 15; ++block) {
    require(renderMix() == 0.65625, "First slot-reuse tail did not hold for 20 ms");
  }
  require(renderMix() == 0.625, "First slot-reuse voice did not finish before reuse");
  require(api->activation(csound.get(), &first.activation, &state) == 0 && state == 3,
          "Finished slot-reuse voice did not report finished");
  require(api->acknowledge(csound.get(), 1) == 0,
          "Failed to acknowledge finished slot-reuse trigger");

  require(api->dispatch(csound.get(), 3, voice3.data(), 4, voice3[2]) == 0,
          "Failed to dispatch replacement into reused tracked slot");
  blue::csound::ScoreTriggerResult reused{};
  require(api->trigger(csound.get(), 3, &reused) == 0 && reused.state == 4,
          "Replacement voice in reused slot did not activate");
  require(reused.activation.slot == first.activation.slot &&
              reused.activation.generation == first.activation.generation + 1,
          "Reused tracked slot did not increment activation generation");

  constexpr int32_t kCsoundTrackedStale = -4;
  require(api->activation(csound.get(), &first.activation, &state) == kCsoundTrackedStale,
          "Stale activation handle was not rejected on observation");
  require(api->release(csound.get(), &first.activation, &state) == kCsoundTrackedStale,
          "Stale activation handle was not rejected on release");

  require(api->activation(csound.get(), &reused.activation, &state) == 0 && state == 1 &&
              api->activation(csound.get(), &second.activation, &state) == 0 && state == 1,
          "Stale handle rejection disturbed active voices");
  require(renderMix() == 0.875 && renderMix() == 0.875,
          "Reused slot voice, surviving voice, and live input did not continue cleanly");
  blue::discardScoreHost(csound.get());
}

void checkStockVoiceLifecycle() {
  const auto *api = Loader::scoreHostApi();
  auto destroy = [](blue::csound::CSOUND *instance) {
    blue::discardScoreHost(instance);
    Loader::csoundDestroy(instance);
  };
  std::unique_ptr<blue::csound::CSOUND, decltype(destroy)> instance(Loader::csoundCreate(nullptr, nullptr), destroy);
  auto *cs = instance.get();
  const std::string orchestra = std::string(runtimeOrchestra) + R"(
instr 5
;@blue-score-voice 5
  chnset p1, "init-p1"
  chnset p2, "init-p2"
  chnset p3, "init-p3"
  chnset pcount(), "field-count"
  chnset p4, "field-four"
  chnset p32767, "last-field"
  kstart = p2
  kinstr = p1
  chnset kstart, "perf-p2"
  chnset kinstr, "perf-p1"
;@blue-score-end
endin
instr 6
;@blue-score-voice 6
  ibad pindex 1000
;@blue-score-end
endin
instr 7
;@blue-score-voice 7
  turnoff(getinstance())
;@blue-score-end
endin
instr 8
;@blue-score-voice 8
  p3 = 0
;@blue-score-end
endin
)";
  require(cs && Loader::csoundSetOption(cs, "-n -d -m0") == 0, "Stock voice lifecycle setup");
  const std::string marked = ";@blue-score-host-v1\ninstr 1\n;@blue-score-voice ";
  require(blue::compileScoreOrchestra(cs, marked + "2147483648\n;@blue-score-end\nendin") != 0 &&
              blue::compileScoreOrchestra(cs, orchestra + "\ninstr 10\n;@blue-score-voice 1\n;@blue-score-end\nendin") != 0,
          "Out-of-range and duplicate target declarations must be rejected");
  require(blue::compileScoreOrchestra(cs, marked + "1\ninvalid_opcode()\n;@blue-score-end\nendin") != 0 &&
              !blue::hasScoreHost(cs) && api->prepare(cs, 2) != 0,
          "An unsuccessful compile qualified a voice host");
  require(blue::compileScoreOrchestra(cs, orchestra) == 0 && Loader::csoundStart(cs) == 0 &&
              api->prepare(cs, 2) == 0, "Cannot retry the voice host after a failed compile");
  const auto block = [&] {
    require(Loader::csoundPerformKsmps(cs) == 0, "Stock voice render stopped");
    api->performed(cs);
  };
  const auto read = [&](const char *name) {
    int32_t error = 0;
    auto value = Loader::csoundGetControlChannel(cs, name, &error);
    require(!error, name);
    return value;
  };
  auto result = [&](uint64_t id) {
    blue::csound::ScoreTriggerResult out{};
    require(api->trigger(cs, id, &out) == 0, "Missing trigger outcome");
    return out;
  };
  for (int i = 0; i < 12; ++i) block();
  std::vector<double> fields(32767);
  fields[0] = 5.125;
  fields[1] = 2.75;
  fields[2] = 0.5;
  fields[3] = 0.375;
  const double duration = 0.008;
  fields.back() = -13.250000000000004;
  auto tooWide = fields;
  tooWide.push_back(1);
  require(api->dispatch(cs, 1, tooWide.data(), tooWide.size(), duration) != 0,
          "An oversized event consumed the trigger or was truncated");
  require(api->dispatch(cs, 1, fields.data(), fields.size(), duration) == 0 && result(1).state == 4,
          "Admission must precede the instrument's actual initialization");
  block();
  require(read("init-p1") == fields[0] && read("perf-p1") == fields[0] &&
              read("init-p2") == fields[1] && read("perf-p2") == fields[1] &&
              read("init-p3") == duration && read("field-count") == fields.size() &&
              read("field-four") == fields[3] && read("last-field") == fields.back(),
          "Authored fields changed at init or performance");
  const auto voice = result(1).activation;
  uint32_t state = 0;
  auto foreign = voice;
  ++foreign.epoch;
  require(api->release(cs, &foreign, &state) == -4, "Foreign performance handle was accepted");
  for (int i = 0; i < 7; ++i) block();
  require(api->activation(cs, &voice, &state) == 0 && state == 3 &&
              api->acknowledge(cs, 1) == 0, "Finite deadline must use engine time after a seek");
  const double missing[]{99, 0, 1};
  const double invalid[]{6, 0, 1};
  const double self[]{7, 0, 1};
  require(api->dispatch(cs, 2, missing, 3, missing[2]) != 0 &&
              api->dispatch(cs, 2, invalid, 3, invalid[2]) == 0 &&
              api->dispatch(cs, 3, self, 3, self[2]) == 0 &&
              api->dispatch(cs, 4, self, 3, self[2]) == -3,
          "Target validation and the two-record admission limit");
  block();
  const auto failure = result(2);
  const auto stopped = result(3);
  require(failure.state == 2 && api->acknowledge(cs, 2) == 0, "A failed init retained as an activation");
  // Stock Csound completes an init-time turnoff at the next boundary.
  block();
  require((stopped.state == 3 || (stopped.state == 1 && api->activation(cs, &stopped.activation, &state) == 0 &&
              state == 3)) && api->acknowledge(cs, 3) == 0,
          "Successful self-turnoff must finish without reporting a failed init");
  require(api->dispatch(cs, 4, fields.data(), 3, duration) == 0, "Freed capacity unavailable");
  block();
  require(read("field-count") == 3 && read("field-four") == 0 && read("last-field") == 0,
          "A short note retained the field count or value of the previous wide note");

  // An independent held note can share the exact authored target with a finite Blue voice.
  Loader::csoundEventString(cs, "i 1.125 0 -1 0.5", 0);
  block();
  const double finite[]{1.125, 0.012, 0.5, 0.25};
  require(api->dispatch(cs, 5, finite, 4, finite[2]) == 0, "Held input prevented independent Score dispatch");
  block();
  require(read("runtime-rendered") == 0.75, "Score dispatch tied into the held input");
  const auto overlapping = result(5).activation;
  require(api->release(cs, &overlapping, &state) == 0, "Cannot release independent Score voice");
  for (int i = 0; i < 16; ++i) block();
  require(read("runtime-rendered") == 0.5, "Releasing the Score voice changed the held input");
  require(api->acknowledge(cs, 5) == 0, "Release tail did not finish");
  const double initOnly[]{8, 0, 1};
  require(api->dispatch(cs, 6, initOnly, 3, initOnly[2]) == 0, "Cannot submit init-only fixture");
  block();
  require(result(6).state == 3 && api->acknowledge(cs, 6) == 0,
          "A successful initialization that suppressed the voice must produce a retained no-voice result");
}

void checkTempoEditOnsets() {
  enum Edit { Control, FutureNote, FutureTempo, CurrentTempo };
  auto render = [](double bpm, double beat, uint64_t editFrame, Edit edit) {
    RuntimeFixture fixture;
    const auto changedBpm = bpm == 96 ? 76 : 124;
    const auto note = event(1, beat, beat + kRuntimeBlock * bpm / (kRuntimeSampleRate * 60), 2, 0.25);
    auto initial = score(1, 24, {note});
    initial.tempo[0].bpm = bpm;
    fixture.publish(initial);
    fixture.control(Command::PLAY, 1);
    std::vector<uint64_t> sounding;
    for (uint64_t frame = 0; frame <= editFrame + 128; frame += kRuntimeBlock) {
      if (edit != Control && frame == editFrame) {
        auto next = score(2, 24, {note});
        next.tempo[0].bpm = edit == CurrentTempo ? changedBpm : bpm;
        if (edit == FutureNote) next.events.push_back(event(2, 20, 21, 2, 0.5));
        if (edit == FutureTempo) next.tempo.push_back({20, 120, false});
        fixture.publish(next);
      }
      const auto block = fixture.step();
      if (frame >= editFrame) {
        const double beatAtEdit = editFrame * bpm / (kRuntimeSampleRate * 60);
        const double activeBpm = edit == CurrentTempo ? changedBpm : bpm;
        const double expected = beatAtEdit + (frame - editFrame) * activeBpm / (kRuntimeSampleRate * 60);
        require(std::abs(block.status.positionBeat - expected) < 1e-12,
                "tempo edit moved the musical playhead or advanced at the wrong tempo");
      }
      require(block.status.appliedRevision == (edit != Control && frame >= editFrame ? 2u : 1u),
              "Expected revision was not audible at the selected frame");
      if (block.samples != 0) {
        require(block.samples == 0.25, "Onset doubled at a single boundary");
        sounding.push_back(frame);
      }
    }
    require(fixture.channel("runtime-note-starts") == 1, "Expected exactly one Csound initialization");
    return sounding;
  };
  auto compare = [&](double bpm, double beat, uint64_t frame) {
    const auto control = render(bpm, beat, frame, Control);
    require(control.size() == 1, "Control must render the one-block note exactly once");
    for (auto edit : {FutureNote, FutureTempo, CurrentTempo}) {
      require(render(bpm, beat, frame, edit) == control,
              "Score or tempo edit changed the rendered onset");
    }
  };
  compare(96, 28.0 / 3, 280064);
  compare(75, 25.0 / 24, 40064);
  // The neighbouring pair collapses to one projected frame at 76 or 124 BPM.
  // Each note must stay on the side of the old dispatch boundary where it fell.
  compare(96, std::nextafter(28.0 / 3, 10.0), 280064);
  compare(75, std::nextafter(25.0 / 24, 1.0), 40064);
}

void checkAuthoredRangeEdges() {
  const double earlier = 28.0 / 3;
  const double edge = std::nextafter(earlier, 10.0);
  const double span = 100.0 * 76 / (kRuntimeSampleRate * 60);
  using Loop = blue::RuntimeScoreTransport::Loop;
  auto render = [&](double begin, double end, std::optional<Loop> loop, bool seek,
                    int silentBlocks, double expectedAmplitude) {
    RuntimeFixture fixture;
    auto initial = score(1, end, {event(1, earlier, earlier + 0.001, 2, 0.25),
                                  event(2, edge, edge + 0.001, 2, 0.5)});
    initial.tempo[0].bpm = 76;
    fixture.publish(initial);
    if (loop) fixture.loop(loop->startBeat, loop->endBeat);
    fixture.control(Command::PLAY, 1, begin);
    if (seek) {
      require(fixture.step().samples == 0, "Seek control starts from silence");
      fixture.control(Command::SEEK, 1, edge);
    }
    for (int i = 0; i < silentBlocks; ++i) {
      require(fixture.step().samples == 0, "Both onsets are still ahead");
    }
    const auto boundary = fixture.step();
    require(fixture.channel("runtime-note-starts") == 1, "Exactly one voice starts at the authored edge");
    require(fixture.channel("runtime-last-onset-amplitude") == expectedAmplitude,
            "Csound initialized the wrong note at the authored edge");
    // At a loop end Csound releases the outgoing voice before rendering the block.
    if (!loop || loop->endBeat != edge) {
      require(boundary.samples == expectedAmplitude, "Wrong note rendered at the authored edge");
    }
    fixture.step();
    require(fixture.channel("runtime-note-starts") == 1, "The edge dispatch occurs only once");
  };
  render(edge, 20, {}, false, 0, 0.5);
  render(0, 20, {}, true, 0, 0.5);
  render(edge + span / 2, 20, Loop{edge, edge + span}, false, 1, 0.5);
  render(edge - span, 20, Loop{edge - span, edge}, false, 2, 0.25);
  render(edge - span, edge, {}, false, 2, 0.25);
}

void checkPausedTempoSeek() {
  RuntimeFixture fixture;
  const double first = 28.0 / 3;
  const double second = std::nextafter(first, 10.0);
  const auto notes = std::vector<blue::RuntimeScoreEvent>{
      event(1, first, first + 0.0017, 2, 0.25), event(2, second, second + 0.0017, 2, 0.5)};
  auto initial = score(1, 20, notes);
  initial.tempo[0].bpm = 96;
  fixture.publish(initial);
  fixture.control(Command::PLAY, 1, first);
  require(fixture.step().samples == 0.25, "Old tempo starts only the first adjacent beat");
  fixture.control(Command::PAUSE, 1);
  fixture.control(Command::SEEK, 1, second);
  require(fixture.step().samples == 0, "Paused Seek leaves its target pending");
  auto revised = score(2, 20, notes);
  revised.tempo[0].bpm = 76;
  fixture.publish(revised);
  fixture.control(Command::RESUME, 2);
  const auto resumed = fixture.step();
  require(resumed.status.appliedRevision == 2 && resumed.samples == 0.5 &&
              fixture.channel("runtime-note-starts") == 2,
          "Resume starts exactly the paused target when its new projected frame matches the old note");
  require(fixture.step().samples == 0 && fixture.channel("runtime-note-starts") == 2,
          "No later block may replay either onset");
}

void checkOffGridReleaseEnvelope() {
  auto render = [](int end, int changedEnd, double changedTempo, bool edit, bool undo) {
    RuntimeFixture fixture;
    auto candidate = [](int id, int endFrame, double bpm) {
      auto revision = score(id, 4, {event(1, 1.0 / kRuntimeSampleRate,
                                          endFrame / kRuntimeSampleRate, 1, 0.25)});
      revision.tempo[0].bpm = bpm;
      return revision;
    };
    fixture.publish(candidate(1, end, 60));
    fixture.control(Command::PLAY, 1);
    std::vector<double> envelope;
    for (int frame = 0; frame <= 1600; frame += kRuntimeBlock) {
      if (edit && frame == 128) {
        auto next = candidate(2, changedEnd, changedTempo);
        next.events.push_back(event(2, 2, 3, 2, 0.5));
        fixture.publish(next);
      }
      if (undo && frame == 192) fixture.publish(candidate(3, end, 60));
      const auto block = fixture.step();
      const auto expected = undo && frame >= 192 ? 3u : edit && frame >= 128 ? 2u : 1u;
      require(block.status.appliedRevision == expected, "Release fixture edit failed to apply");
      envelope.push_back(block.samples);
    }
    return envelope;
  };
  auto releaseAt = [](const std::vector<double> &envelope, size_t frame) {
    for (size_t i = 0; i < frame / kRuntimeBlock; ++i)
      require(envelope[i] == (i == 0 ? 0.0 : 0.25), "Unexpected pre-release envelope");
    require(envelope[frame / kRuntimeBlock] == 0.125, "Wrong first release block");
    require(envelope.back() == 0.0, "Release tail must finish");
  };
  const auto control = render(192, 192, 60, false, false);
  releaseAt(control, 256);
  require(render(192, 192, 60, true, false) == control, "Unrelated edit changed release envelope");
  releaseAt(render(448, 256, 60, true, false), 256);
  releaseAt(render(448, 448, 120, true, false), 320);
  const auto original = render(448, 448, 60, false, false);
  releaseAt(original, 512);
  require(render(448, 256, 60, true, true) == original, "Undo failed to restore the original release");
}

void checkRuntimeScoreEdits() {
  RuntimeFixture fixture;
  const auto first = event(1, 0, 0.5, 1.125, 0.0625);
  const auto middle = event(2, 0, 0.5, 1.125, 0.125);
  const auto last = event(3, 0, 0.5, 1.125, 0.25);
  fixture.publish(score(1, 0.6, {first, middle, last}));
  fixture.control(Command::PLAY, 1);
  fixture.unrelatedLiveInput();
  const auto initial = fixture.step();
  require(initial.status.appliedRevision == 1 && initial.samples == 0.9375,
          "Initial Score and unrelated same-target input did not sound together");

  fixture.publish(score(2, 0.6, {first, last}));
  const auto deleted = fixture.step();
  require(deleted.status.appliedRevision == 2 && deleted.samples == 0.875,
          "Deleting the middle source released an unrelated voice");

  const auto replacement = event(1, 0, 0.5, 1.125, 0.015625);
  fixture.publish(score(3, 0.6, {replacement, last}));
  const auto retriggered = fixture.step();
  require(retriggered.status.appliedRevision == 3 && retriggered.samples == 0.859375,
          "Edited voice did not retrigger while old tails continued");
  for (int block = 0; block < 13; ++block) {
    require(fixture.step().samples == 0.859375, "A release tail ended prematurely");
  }
  require(fixture.step().samples == 0.796875, "Middle voice did not finish first");
  require(fixture.step().samples == 0.765625,
          "A late old-voice completion affected the replacement or unrelated input");
  for (int block = 0; block < 3; ++block) {
    require(fixture.step().samples == 0.765625,
            "Replacement voice did not remain sounding after late predecessor completion");
  }
  const auto followUp = event(4, 0.032, 0.5, 1.125, 0.03125);
  fixture.publish(score(4, 0.6, {replacement, last, followUp}));
  RuntimeBlock scheduledAfterReuse{};
  for (int block = 0; block < 20; ++block) {
    scheduledAfterReuse = fixture.step();
    if (scheduledAfterReuse.samples == 0.796875) {
      break;
    }
  }
  require(scheduledAfterReuse.status.appliedRevision == 4 &&
              scheduledAfterReuse.samples == 0.796875,
          "Follow-up voice did not start cleanly using reclaimed tracked storage");

  fixture.control(Command::STOP, 4);
  auto stopped = fixture.step();
  for (int block = 0; block < 20 && stopped.status.transport != Transport::STOPPED; ++block) {
    require(stopped.samples >= 0.5, "Score Stop affected unrelated live input");
    stopped = fixture.step();
  }
  require(stopped.status.transport == Transport::STOPPED,
          "Score Stop did not observe its tails through STOPPED");
  require(fixture.renderHostBlock() == 0.5,
          "An unrelated live voice did not survive tracked Score completion");
  std::cout << "Runtime Score actual host edits: exact deletion, retrigger, ordered tails and "
               "independent same-target live input\n";
}

void checkMissingAutomationBinding() {
  RuntimeFixture fixture;
  fixture.publish(score(1, 4, {event(1, 0, 4, 2, 0.25)}));
  fixture.control(Command::PLAY, 1);
  require(fixture.step().samples == 0.25 && fixture.channel("runtime-fixed") == 1,
          "Missing-target fixture must start with the original note and fixed value");

  auto edited = score(2, 4, {event(1, 0, 4, 2, 0.5)});
  edited.automations.push_back({"missing-envelope", blue::AutomationCurve::STEP,
                               {{0, 2}, {1, 3}}, true, "0"});
  edited.fixedChannels.emplace_back("runtime-fixed", 9);
  require(fixture.tryPublish(edited) == Code::REJECTED, "Missing envelope target admitted a live edit");
  const auto retained = fixture.step();
  require(retained.status.appliedRevision == 1 && retained.samples == 0.25 &&
              fixture.channel("runtime-fixed") == 1,
          "Missing envelope changed the audible revision, note, or valid fixed channel");

  edited.revision = 3;
  edited.automations[0].channelName = "runtime-gain";
  fixture.publish(edited);
  const auto corrected = fixture.step();
  require(corrected.status.appliedRevision == 3 && corrected.samples == 0.5 &&
              corrected.gain == 2 && fixture.channel("runtime-fixed") == 9,
          "Corrected revision did not apply note, envelope and fixed value in one block");
}

void checkQueuedMixerGain() {
  blue::SharedMemory mirror;
  const auto name = "be-gain-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count());
  require(mirror.create(name), "Could not create the mixer audio mirror");
  blue::CsoundEngine engine;
  engine.setSharedMemory(&mirror);
  engine.setThreadPriorityElevationEnabled(false);
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
  const std::string orchestra = std::string(runtimeOrchestra) + R"(
chn_k "runtime-product", 2
chn_k "runtime-wrong-products", 2
chn_k "runtime-filler-at-redo", 2
instr 4
;@blue-score-voice 4
  if p6 == 4 && timeinstk() == 1 then
    chnset gkGain, "runtime-filler-at-redo"
  endif
  asignal = p4 * gkFixed
  out asignal
  ksample downsamp asignal
  chnset ksample, "runtime-product"
  if p5 > 0 && ksample != p5 then
    kerrors chnget "runtime-wrong-products"
    chnset kerrors + 1, "runtime-wrong-products"
  endif
;@blue-score-end
endin
)";
  require(engine.compileOrc(orchestra) && engine.readScore("f 0 z"), engine.getLastError());
  const blue::RuntimeScoreOwner owner{93, engine.runtimeScoreStatus({}).owner.generation};
  const auto publish = [&](uint64_t revision, double amplitude, double gain, double expected) {
    auto note = event(1, 0, 8, 4, amplitude);
    note.pfields.push_back(expected);
    note.pfields.push_back(static_cast<double>(revision));
    auto candidate = score(revision, 8, {std::move(note)});
    candidate.owner = owner;
    candidate.fixedChannels.emplace_back("runtime-fixed", gain);
    require(engine.publishRuntimeScore(std::move(candidate)).code == Code::ADMITTED,
            "Mixer revision was not admitted");
  };
  const auto waitUntil = [&](const auto &done) {
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(4);
    while (!done() && std::chrono::steady_clock::now() < deadline)
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    require(done(), "Timed out waiting for the audible mixer edit");
  };
  const auto read = [&](const std::string &name) {
    double value = 0;
    require(engine.getChannel(name, value), engine.getLastError());
    return value;
  };
  publish(1, 0.25, 1, 0);
  require(engine.controlRuntimeScore({owner, 1, 1, Command::PLAY}).code == Code::ADMITTED &&
              engine.start(), "Could not start mixer audio");
  waitUntil([&] { return read("runtime-product") == 0.25; });
  for (size_t i = 0; i < 80; ++i)
    require(engine.setChannel("runtime-gain", i), engine.getLastError());
  blue::CsoundEngine::ChannelWriteReceipt receipt;
  require(engine.setChannels({{"runtime-fixed", 0.25}}, &receipt), engine.getLastError());
  const auto drained = [&] {
    const auto progress = engine.channelWriteProgress().drained;
    return receipt.generation == progress.generation && receipt.position <= progress.position;
  };
  require(receipt.position != 0 && !drained(), "Expected gain to be queued behind the backlog");
  publish(2, 0.5, 0.75, 0.375);
  require(engine.controlRuntimeScore({owner, 2, 2, Command::SET_LOOP}).code == Code::ADMITTED,
          "Dependent transport command was not admitted");
  waitUntil([&] { return drained() &&
      engine.runtimeScoreStatus({owner, 0}).appliedRevision == 2; });
  waitUntil([&] { return read("runtime-product") == 0.375 || read("runtime-wrong-products") > 0; });
  require(read("runtime-product") == 0.375 && read("runtime-wrong-products") == 0,
          "An older live gain overwrote the new note after revision adoption");
  require(engine.runtimeScoreStatus({owner, 2}).result.code == Code::APPLIED,
          "A control depending on the gain revision did not wait for adoption");
  publish(3, 0.25, 0.25, 0.0625);
  waitUntil([&] { return read("runtime-product") == 0.0625; });
  for (size_t i = 0; i < 80; ++i)
    require(engine.setChannel("runtime-gain", i), engine.getLastError());
  require(engine.setChannel("runtime-gain", 1000), engine.getLastError());
  publish(4, 0.5, 0.75, 0.375);
  waitUntil([&] { return read("runtime-product") == 0.375; });
  require(read("runtime-wrong-products") == 0, "Undo or redo rendered a mismatched gain");
  require(read("runtime-filler-at-redo") != 1000,
          "Unrelated queued channels delayed the mixer revision");
  engine.stop();
  engine.destroy();
}

void checkRuntimeScoreEngine() {
  struct ScopedTestProfileEnv {
    bool restoreUnset = false;
    std::string previousValue;
    ScopedTestProfileEnv() {
      const char *existing = std::getenv("BLUE_RUNTIME_SCORE_TEST_PROFILE");
      if (existing) {
        previousValue = existing;
      } else {
        restoreUnset = true;
      }
#ifdef _WIN32
      _putenv_s("BLUE_RUNTIME_SCORE_TEST_PROFILE", "1");
#elif defined(__APPLE__) && defined(__aarch64__)
      unsetenv("BLUE_RUNTIME_SCORE_TEST_PROFILE");
#else
      setenv("BLUE_RUNTIME_SCORE_TEST_PROFILE", "1", 1);
#endif
    }
    ~ScopedTestProfileEnv() {
#ifdef _WIN32
      _putenv_s("BLUE_RUNTIME_SCORE_TEST_PROFILE",
                restoreUnset ? "" : previousValue.c_str());
#else
      if (restoreUnset) {
        unsetenv("BLUE_RUNTIME_SCORE_TEST_PROFILE");
      } else {
        setenv("BLUE_RUNTIME_SCORE_TEST_PROFILE", previousValue.c_str(), 1);
      }
#endif
    }
  } testProfileScope;

  checkQueuedMixerGain();

  blue::CsoundEngine engine;
  engine.setThreadPriorityElevationEnabled(false);
#if defined(__APPLE__) && defined(__aarch64__)
  {
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
    require(engine.compileOrc(runtimeOrchestra), engine.getLastError());
    require(engine.readScore("f 0 z"), engine.getLastError());
    setenv("BLUE_RUNTIME_SCORE_TEST_PROFILE", "0", 1);
    const auto forcedFallback = engine.runtimeScoreStatus({});
    require(forcedFallback.readiness == blue::RuntimeScoreReadiness::UNQUALIFIED,
            "BLUE_RUNTIME_SCORE_TEST_PROFILE=0 did not force UNQUALIFIED fallback");
    unsetenv("BLUE_RUNTIME_SCORE_TEST_PROFILE");
    engine.destroy();
  }
#endif
  for (const auto *options : {"-+rtaudio=pa -odac -d", "-+rtaudio=null -odac -d"}) {
    require(engine.create(), engine.getLastError());
    require(engine.setOption(options), engine.getLastError());
    std::string orchestra = runtimeOrchestra;
    if (std::string(options).find("=null") != std::string::npos) {
      orchestra.replace(orchestra.find("48000"), 5, "44100");
      orchestra.replace(orchestra.find("ksmps = 64"), 10, "ksmps = 32");
    }
    require(engine.compileOrc(orchestra), engine.getLastError());
    require(engine.runtimeScoreStatus({}).readiness == blue::RuntimeScoreReadiness::UNQUALIFIED,
            "An unqualified audio backend or orchestra format passed the runtime gate");
    engine.destroy();
  }
  uint64_t previousGeneration = 0;
  for (uint64_t sessionId = 1; sessionId <= 2; ++sessionId) {
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
    require(engine.compileOrc(runtimeOrchestra), engine.getLastError());
    require(engine.readScore("f 0 z"), engine.getLastError());

    const auto earlierOrchestra = engine.runtimeScoreStatus({});
    require(engine.compileOrc("instr 77\nendin"), engine.getLastError());
    auto obsolete = score(1, 0.03, {});
    obsolete.owner = {sessionId, earlierOrchestra.owner.generation};
    require(engine.publishRuntimeScore(std::move(obsolete)).code == Code::STALE_OWNER,
            "Recompilation admitted a candidate prepared for the old orchestra");
    require(engine.runtimeScoreStatus({}).readiness != blue::RuntimeScoreReadiness::READY,
            "An unmarked orchestra edit kept the old target manifest");
    engine.destroy();
    require(engine.create() && engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
    require(engine.compileOrc(runtimeOrchestra), engine.getLastError());
    const auto ready = engine.runtimeScoreStatus({});
    require(ready.readiness == blue::RuntimeScoreReadiness::READY &&
                ready.owner.generation != previousGeneration,
            "Normal engine entry point did not expose a fresh qualification profile");
    previousGeneration = ready.owner.generation;
    const blue::RuntimeScoreOwner owner{sessionId, ready.owner.generation};

    const auto unownedLookup = engine.runtimeScoreStatus({owner, 0, 1});
    require(unownedLookup.result.code == Code::STALE_OWNER && unownedLookup.result.identity == 1,
            "revision query cannot reserve an owner on an unowned orchestra");

    if (sessionId == 1) {
      auto mismatch = score(1, 0.03, {event(1, 0, 0.01, 2, 0.25)});
      mismatch.owner = owner;
      mismatch.expectedAppliedRevision = 1;
      require(engine.publishRuntimeScore(std::move(mismatch)).code == Code::DEPENDENCY,
              "Initial predecessor mismatch must return DEPENDENCY");
      auto zeroRev = score(0, 0.03, {event(1, 0, 0.01, 2, 0.25)});
      zeroRev.owner = owner;
      zeroRev.expectedAppliedRevision = 0;
      require(engine.publishRuntimeScore(std::move(zeroRev)).code == Code::DEPENDENCY,
              "Zero initial revision must return DEPENDENCY");
    }

    auto candidate = score(1, sessionId == 1 ? 0.5 : 0.03, {event(1, 0, 0.01, 2, 0.25)});
    candidate.owner = owner;
    if (sessionId == 1) {
      candidate.automations.push_back(
          {"runtime-gain", blue::AutomationCurve::LINEAR, {{0, 0}, {0.5, 1}}, true, "0.01"});
    }
    require(engine.publishRuntimeScore(std::move(candidate)).code == Code::ADMITTED,
            "Normal engine entry point did not admit the first candidate");
    require(!engine.setOption("-+rtaudio=pa"),
            "An admitted runtime session changed its qualified audio backend");
    require(engine.controlRuntimeScore({owner, 1, 1, Command::PLAY}).code == Code::ADMITTED,
            "Normal engine entry point did not admit Play");
    uint64_t lastCommand = 1;
    if (sessionId == 1) {
      require(engine.controlRuntimeScore({owner, 2, 1, Command::PAUSE}).code == Code::ADMITTED,
              "Normal engine entry point did not admit Pause");
      lastCommand = 2;
    }
    require(engine.start(), engine.getLastError());

    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(5);
    if (sessionId == 1) {
      while (engine.isRunning() && engine.runtimeScoreStatus({owner, 2}).appliedRevision != 1 &&
             std::chrono::steady_clock::now() < deadline) {
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
      }
      require(engine.isRunning(),
              "Paused Runtime Score session exited before STOP was issued");
      require(!engine.setChannel("runtime-gain", 0.5) &&
                  engine.getLastError() ==
                      "Cannot set automated channel during playback: runtime-gain",
              "Manual SET_CHANNEL to automated Runtime Score channel must be rejected");
      require(!engine.setChannels({{"runtime-rendered", 0.0}, {"runtime-gain", 0.5}}) &&
                  engine.getLastError() ==
                      "Cannot set automated channel during playback: runtime-gain",
              "Manual BATCH_SET_CHANNELS to automated Runtime Score channel must be rejected");
      require(engine.controlRuntimeScore({owner, 3, 1, Command::STOP}).code == Code::ADMITTED,
              "Normal engine entry point did not admit paused Stop");
      lastCommand = 3;
    }

    while (engine.isRunning() && std::chrono::steady_clock::now() < deadline) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    }
    const auto complete = engine.runtimeScoreStatus({owner, lastCommand});
    const auto expectedTransport =
        sessionId == 1 ? Transport::STOPPED : Transport::COMPLETED;
    const auto expectedStopReason = sessionId == 1
                                        ? blue::EngineStopReason::STOP_REQUESTED
                                        : blue::EngineStopReason::COMPLETED;
    require(!engine.isRunning() && complete.transport == expectedTransport &&
                complete.appliedRevision == 1 && complete.failedDispatchCount == 0 &&
                complete.result.code == Code::APPLIED &&
                engine.getStateSnapshot().stopReason == expectedStopReason,
            "Runtime Score session did not distinguish explicit STOP from natural completion");
    require(engine.retireRuntimeScore(owner).code == Code::APPLIED,
            "Runtime Score did not retire its completed session");
    engine.destroy();
  }

  {
    const auto meteredOrchestra = std::string(runtimeOrchestra) + "\nchn_k \"bm_meter_rms_src1_0\", 2\n";
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
    require(engine.compileOrc(meteredOrchestra), engine.getLastError());
    require(engine.readScore("f 0 z"), engine.getLastError());
    auto initial = score(1, 1, {event(1, 0, 1, 2, 0.5)});
    initial.owner = {83, engine.runtimeScoreStatus({}).owner.generation};
    initial.fixedChannels.emplace_back("runtime-fixed", 9);
    initial.automations.push_back({"missing-envelope", blue::AutomationCurve::STEP,
                                  {{0, 2}, {1, 3}}, true, "0"});
    require(engine.publishRuntimeScore(initial).code == Code::ADMITTED, "Missing-target startup staging failed");
    require(!engine.start() && engine.getLastError().find("missing-envelope") != std::string::npos &&
                engine.runtimeScoreStatus({initial.owner, 0}).result.code == Code::STALE_OWNER,
            "Missing envelope target started playback or failed to identify the fallback reason");
    require(engine.getChannelBindings()->controlChannels.empty() && !engine.hasMeterChannels(),
            "Failed startup still exposes bindings from the reset orchestra");
    require(engine.setOption("-+rtaudio=null -odac -d -m0"), engine.getLastError());
    require(engine.compileOrc(meteredOrchestra) && engine.readScore("i2 0 1 0.5") && engine.start(),
            "Failed runtime bindings prevented whole-CSD fallback playback");
    require(engine.hasMeterChannels(), "Fallback did not restore its meter binding");
    engine.destroy();
  }

  // Verify prepareHost() failure cleanup resets runtimeScore_ and Csound.
  {
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null -odac -d -m0 --sample-accurate"), engine.getLastError());
    require(engine.compileOrc(runtimeOrchestra), engine.getLastError());
    require(engine.readScore("f 0 z"), engine.getLastError());
    const auto ready = engine.runtimeScoreStatus({});
    require(ready.readiness == blue::RuntimeScoreReadiness::READY,
            "Engine ready before --sample-accurate start");
    const blue::RuntimeScoreOwner owner{99, ready.owner.generation};
    auto candidate = score(1, 0.03, {event(1, 0, 0.01, 2, 0.25)});
    candidate.owner = owner;
    require(engine.publishRuntimeScore(std::move(candidate)).code == Code::ADMITTED,
            "Candidate admitted before prepareHost() failure");
    require(!engine.start(), "start() must fail under --sample-accurate");
    require(engine.runtimeScoreStatus({owner, 0}).result.code == Code::STALE_OWNER,
            "prepareHost() failure must reset runtimeScore_");
    require(engine.compileOrc(runtimeOrchestra),
            "prepareHost() failure must reset runtimeScore_ and Csound so compileOrc succeeds");
    require(engine.setOption("-+rtaudio=null -odac"), engine.getLastError());
    const auto freshGeneration = engine.runtimeScoreStatus({}).owner.generation;
    require(freshGeneration != owner.generation, "Failed preparation reused its orchestra generation");
    auto fresh = score(1, 0.03, {});
    fresh.owner = owner;
    require(engine.publishRuntimeScore(fresh).code == Code::STALE_OWNER, "Old generation accepted after reset");
    fresh.owner.generation = freshGeneration;
    require(engine.publishRuntimeScore(std::move(fresh)).code == Code::ADMITTED, "New generation refused after reset");
    engine.destroy();
  }
  std::cout << "Runtime Score engine startup, completion, retirement and fresh replay passed\n";
}
} // namespace

int main(int argc, char **argv) {
  try {
    if (!blue::CsoundLoader::initialize()) {
      std::cout << "Skipping Csound integration test: "
                << blue::CsoundLoader::getError() << '\n';
      return kCtestSkipReturnCode;
    }

    const std::string_view mode = argc == 2 ? argv[1] : "";
    if (mode == "--prepared-reader-probe-only") {
      require(blue::qualifyRuntimeScoreReaderMath() != blue::RuntimeScoreReaderMath::IntegerOnly,
              "The stock fractional reader did not qualify in the configured temporary directory");
      std::cout << "Stock fractional reader qualified in the configured temporary directory\n";
      return 0;
    }
    if (mode == "--shared-playback-host-only") {
      if (!Loader::scoreHostApi() || !Loader::csoundGetSpout) return kCtestSkipReturnCode;
#ifdef _WIN32
      _putenv_s("BLUE_SHARED_PLAYBACK_TEST_PROFILE", "1");
#else
      setenv("BLUE_SHARED_PLAYBACK_TEST_PROFILE", "1", 1);
#endif
      checkSharedPlaybackOriginalHost();
      checkStockScoreWakesWhenParked();
      checkWideRoutingMeterUsesNativeValues();
      checkSharedOrchestraHelperClock();
      checkSharedAllocationSuppression();
      checkSharedPlaybackAudibleFieldTime();
      checkSharedLegatoEntryAgainstStock();
      checkPreparedSharedReaderAgainstStock();
      checkSharedAutomationAtSeek();
      return 0;
    }
    if (mode == "--runtime-score-clips-only" || mode == "--runtime-score-clips-macos-dac") {
      if (!Loader::scoreHostApi()) return kCtestSkipReturnCode;
      if (mode == "--runtime-score-clips-macos-dac") {
        checkRuntimeScoreClipsEngine("-+rtaudio=auhal -odac -d -m0", {{44100}, {48000}});
      } else {
        checkRuntimeScoreClipsAudio("-+rtaudio=null -odac -d -m0");
        checkQuantizedClipAudio("-+rtaudio=null -odac -d -m0");
        checkLegatoClipAudio("-+rtaudio=null -odac -d -m0");
        checkTwoTrackSharedInstrumentStopAndRelaunch("-+rtaudio=null -odac -d -m0");
        checkClipsFeedbackAcousticAgreement("-+rtaudio=null -odac -d -m0");
        checkPreparedClipPcm("-+rtaudio=null -odac -d -m0");
        checkRuntimeScoreClipsEngine("-+rtaudio=null -odac -d -m0",
                                     {{32000}, {44100}, {48000}, {88200}, {96000}, {192000},
                                      {48000, 1, 63}, {48000, 4, 1536}, {48000, 12, 96},
                                      {48000, 128, 75}, {48000, 256, 63}});
      }
      return 0;
    }
    if (mode == "--runtime-score-only") {
      if (blue::CsoundLoader::scoreHostApi() == nullptr) {
        std::cout << "Skipping Runtime Score integration: Blue Engine or the selected Csound library lacks stock voice support\n";
        return kCtestSkipReturnCode;
      }
      checkMissingAutomationBinding();
      checkRuntimeScoreClock();
      checkRuntimeScoreWrapRelease();
      checkForcedLoopWrap();
      checkRuntimeScoreLoopEditAfterCrossing();
      checkRuntimeScoreTrackGate();
      checkRuntimeScoreEdits();
      checkTempoEditOnsets();
      checkAuthoredRangeEdges();
      checkPausedTempoSeek();
      checkOffGridReleaseEnvelope();
      checkTrackedSlotReuseAndStaleHandle();
      checkStockVoiceLifecycle();
      checkRuntimeScoreEngine();
      return 0;
    }
    if (mode == "--legacy-overlap-only") {
      checkLegacyFiniteVoiceRelease();
      return 0;
    }

    checkQualifiedOrdinaryStartup();
    checkQualifiedErrorCount();
    if (mode == "--qualified-start-only") return 0;

    blue::CsoundEngine engine;
    engine.setThreadPriorityElevationEnabled(false);
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-n"), engine.getLastError());
    require(engine.setOption("-d"), engine.getLastError());
    require(engine.compileOrc(R"(
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1
instr 1
  a0 init 0.125
  out a0, a0 * -2
endin
)"), engine.getLastError());
    require(engine.readScore("i1 0 0.05"), engine.getLastError());
    require(engine.observeMaster(4096), "Could not arm the native double master observation");
    require(engine.start(), engine.getLastError());

    const auto deadline =
        std::chrono::steady_clock::now() + std::chrono::seconds(5);
    while (engine.isRunning() && std::chrono::steady_clock::now() < deadline) {
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
    }
    require(!engine.isRunning(), "Null-audio performance did not complete");
    const auto state = engine.getStateSnapshot();
    require(state.stopReason == blue::EngineStopReason::COMPLETED,
            "Null-audio performance did not report completion");
    const auto master = engine.readMaster(0, 0);
    require(master.closed && !master.overflow && master.nextBlock == master.nextReceipt &&
                !master.samples.empty() && master.samples[0] == .125 && master.samples[1] == -.25 &&
                master.receipts.front().frame == 0 && master.receipts.back().frame == (master.nextBlock - 1) * 32,
            "Master observation changed native precision, channel order, frame zero, or block continuity");
    engine.destroy();

    if (Loader::csoundGetChannels) {
      // A raw Orchestra with no shared host can reach START directly.
      // Csound's output statistics cannot represent a channel above MAXCHNLS.
      require(engine.create() && engine.setOption("-n -d -m0"), engine.getLastError());
      const std::string beyondCsoundOutput = "sr = 48000\nksmps = 32\nnchnls = " +
          std::to_string(blue::CsoundMaxAudioChannels + 1) +
          "\ninstr 1\naSample = 0.125\nout aSample\nendin\n";
      if (engine.compileOrc(beyondCsoundOutput)) {
        require(engine.readScore("i1 0 0.05"), engine.getLastError());
        require(!engine.start() && engine.getLastError().find("output layout") != std::string::npos,
                "The ordinary engine must validate a wide layout before starting Csound");
      }
      engine.destroy();
    }

    // Live compilation pauses performance internally; consumers must not see
    // that pause as a terminal stop and tear down their running session.
    std::atomic<int> terminalStops{0};
    blue::CsoundEngine liveEngine;
    liveEngine.setStateChangeCallback([&](const blue::EngineStateSnapshot &snapshot) {
      if (snapshot.state == blue::EngineLifecycleState::STOPPED) {
        terminalStops.fetch_add(1);
      }
    });
    liveEngine.setThreadPriorityElevationEnabled(false);
    require(liveEngine.create(), liveEngine.getLastError());
    require(liveEngine.setOption("-n"), liveEngine.getLastError());
    require(liveEngine.setOption("-d"), liveEngine.getLastError());
    require(liveEngine.compileOrc("sr=48000\nksmps=32\nnchnls=2\n"
                                  "instr 1\na0 init 0\nout a0,a0\nendin"),
            liveEngine.getLastError());
    require(liveEngine.readScore("i1 0 -1"), liveEngine.getLastError());
    require(liveEngine.start(), liveEngine.getLastError());
    require(liveEngine.compileOrc("instr 2\na0 init 0\nout a0,a0\nendin"),
            liveEngine.getLastError());
    require(terminalStops.load() == 0,
            "Live compilation published a terminal stop");
    require(liveEngine.isRunning(), "Live compilation did not resume performance");
    liveEngine.stop();
    require(terminalStops.load() == 1,
            "Explicit stop did not publish exactly one terminal stop");
    liveEngine.destroy();

    // Exercise the one-shot Csound API lifecycle with the committed fixture.
    auto *csound = blue::CsoundLoader::csoundCreate(nullptr, nullptr);
    require(csound != nullptr, "Failed to create one-shot Csound instance");
    blue::CsoundLoader::csoundCreateMessageBuffer(csound, 0);
    const auto fixture = (std::filesystem::path(__FILE__).parent_path().parent_path() /
                          "fixtures" / "csound-runtime.csd").string();
    std::string messages;
    const int performance = blue::CsoundRuntimeServices::runPerformance(
        csound, {"-n", "-d", "-m0", fixture},
        [&messages](const std::string &message) { messages += message; });
    blue::CsoundLoader::csoundReset(csound);
    blue::CsoundLoader::csoundDestroyMessageBuffer(csound);
    blue::CsoundLoader::csoundDestroy(csound);
    require(performance == blue::csound::CSOUND_SUCCESS,
            "One-shot Csound performance did not complete");

    // Module enumeration without a selected backend must be a valid empty
    // device result and must not activate every installed audio/MIDI module.
    auto *ioCsound = blue::CsoundLoader::csoundCreate(nullptr, nullptr);
    require(ioCsound != nullptr, "Failed to create I/O discovery Csound instance");
    blue::CsoundIoReport ioReport;
    std::string ioError;
    require(blue::CsoundRuntimeServices::queryIo(
                ioCsound, "", "", ioReport, ioError),
            "I/O module enumeration failed: " + ioError);
    require(ioReport.selectedAudioModule.empty() &&
                ioReport.selectedMidiModule.empty(),
            "Unselected I/O discovery unexpectedly selected a backend");
    require(ioReport.audioInputs.empty() && ioReport.audioOutputs.empty() &&
                ioReport.midiInputs.empty() && ioReport.midiOutputs.empty(),
            "Unselected I/O discovery returned device entries");
    blue::CsoundLoader::csoundReset(ioCsound);
    blue::CsoundLoader::csoundDestroy(ioCsound);

    const auto repositoryRoot = std::filesystem::path(__FILE__)
                                    .parent_path()
                                    .parent_path()
                                    .parent_path()
                                    .parent_path()
                                    .parent_path();
    const auto sourceAudio = repositoryRoot / "examples" / "techniques" /
                             "hellorcb.aif";
    require(std::filesystem::exists(sourceAudio),
            "sndinfo integration fixture is missing");
    const auto utilityDirectory = std::filesystem::temp_directory_path() /
                                  "blue runtime utility fixture";
    std::filesystem::create_directories(utilityDirectory);
    const auto copiedAudio = utilityDirectory / "fixture with spaces.aif";
    std::filesystem::copy_file(sourceAudio, copiedAudio,
                               std::filesystem::copy_options::overwrite_existing);
    auto *utilityCsound = blue::CsoundLoader::csoundCreate(nullptr, nullptr);
    require(utilityCsound != nullptr, "Failed to create utility Csound instance");
    blue::CsoundLoader::csoundCreateMessageBuffer(utilityCsound, 0);
    std::string utilityMessages;
    const int utilityResult = blue::CsoundRuntimeServices::runUtility(
        utilityCsound, "sndinfo", {copiedAudio.string()},
        [&utilityMessages](const std::string &message) { utilityMessages += message; });
    blue::CsoundLoader::csoundReset(utilityCsound);
    blue::CsoundLoader::csoundDestroyMessageBuffer(utilityCsound);
    blue::CsoundLoader::csoundDestroy(utilityCsound);
    std::filesystem::remove_all(utilityDirectory);
    require(utilityResult == blue::csound::CSOUND_SUCCESS,
            "sndinfo utility did not complete");
    require(utilityMessages.find("fixture with spaces.aif") != std::string::npos,
            "sndinfo output did not retain the path argument");
    std::cout << "Csound 7 null-audio integration test passed\n";
    return 0;
  } catch (const std::exception &error) {
    std::cerr << "Csound integration test failed: " << error.what() << '\n';
    return 1;
  }
}
