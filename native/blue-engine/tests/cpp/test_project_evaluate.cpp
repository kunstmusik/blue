#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockOrchestraRevision.h"
#include "engine/CsoundEngine.h"

#include <atomic>
#include <chrono>
#include <cstring>
#include <fstream>
#include <future>
#include <iostream>
#include <iterator>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>

namespace {
using namespace blue;
using Loader = CsoundLoader;
using Disposition = ProjectPerformanceDisposition;
using Language = ProjectEvaluateLanguage;
using Kind = RuntimeScoreSharedKind;
using Result = RuntimeScoreSharedResultCode;

void require(bool condition, const std::string &message) {
  if (!condition) throw std::runtime_error(message);
}

template <typename Predicate>
void waitFor(const Predicate &predicate, const std::string &message) {
  using namespace std::chrono_literals;
  const auto deadline = std::chrono::steady_clock::now() + 2s;
  while (!predicate()) {
    require(std::chrono::steady_clock::now() < deadline, message);
    std::this_thread::sleep_for(1ms);
  }
}

struct Fixture {
  CsoundEngine engine;
  RuntimeScoreOwner owner;

  Fixture() = default;

  explicit Fixture(bool stock, const std::string &mixerOrchestra = {}, bool revisable = false) {
    engine.setThreadPriorityElevationEnabled(false);
    std::string source = std::string(R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets)") + (revisable ? " 2\n" : "\n") +
    ";@blue-score-shared-v1\n" + (stock ? ";@blue-score-shared-stock-v1\n" : "") + R"(
chn_k "retained-control", 3
chn_k "startup-count", 3
iBlueStarted chnget "startup-count"
chnset iBlueStarted + 1, "startup-count"
)";
    if (revisable) {
      source += ";@blue-live-orchestra-v1\n;@blue-live-orchestra-source 2 64 65 79\ninstr 64\n";
      source += OrchestraVoicePrefix;
      source += "aTone oscili 0.125, 440\noutc aTone, aTone\n";
      source += OrchestraVoiceSuffix;
    } else {
      source += "instr 2\nchnset p4, \"retained-control\"\n";
    }
    source += "endin\n";
    require(engine.create() && engine.setOption("-+rtaudio=null -odac -d -m0") &&
                engine.compileOrc(mixerOrchestra + source) &&
                engine.readScore(mixerOrchestra.empty() ? "f 0 z\n" : "i 1 0 -1\nf 0 z\n"),
            engine.getLastError());
    owner = {9, snapshot().owner.generation};
    RuntimeScoreSharedCandidate candidate;
    candidate.score = {owner, 1, 0, 16, 0, {{0, 120, false}}, {}, {}};
    candidate.score.fixedChannels.emplace_back("retained-control", 2.0);
    require(engine.publishRuntimeScoreShared(std::move(candidate)).code == Result::READY,
            "Shared fixture could not prepare");
  }

  RuntimeScoreSharedSnapshot snapshot() { return engine.runtimeScoreSharedSnapshot({owner}); }

  ProjectPerformanceReceipt evaluate(uint64_t request, Language language, std::string text) {
    return engine.evaluateProject({{owner.sessionId, owner.generation, request}, language, std::move(text)});
  }

  void start() {
    require(engine.start(), engine.getLastError());
    waitFor([&] { return snapshot().appliedRevision == 1; }, "Initial revision never applied");
  }

  void play() {
    const auto observed = snapshot();
    require(engine.controlRuntimeScoreShared({owner, 1, observed.appliedRevision, observed.runToken, Kind::PLAY}).code ==
                Result::READY, "Play was not queued");
    // Csound's null backend is unpaced, so a short managed Score can finish
    // between polls. A stock score runs until its own score events end.
    waitFor([&] { return snapshot().runToken != observed.runToken; }, "Play never ran");
  }

  double channel(const char *name) {
    double value = 0;
    require(engine.getChannel(name, value), engine.getLastError());
    return value;
  }
};

void evaluatePerformance(bool stock) {
  Fixture fixture(stock);
  const auto parked = fixture.evaluate(1, Language::Orchestra, "chn_k \"startup-forbidden\", 3");
  require(parked.disposition == Disposition::Rejected, "Accepted evaluation before START");
  fixture.start();
  const auto owner = fixture.owner;
  const ProjectEvaluate stale{{owner.sessionId + 1, owner.generation, 1}, Language::Orchestra,
                             "chn_k \"stale-forbidden\", 3"};
  require(fixture.engine.evaluateProject(stale).disposition == Disposition::Rejected,
          "Accepted a foreign evaluation");
  require(fixture.engine.setChannel("retained-control", 13), fixture.engine.getLastError());
  const auto initial = fixture.snapshot();
  const auto marker = fixture.channel("startup-count");
  const auto bindingGeneration = fixture.engine.getChannelBindingGeneration();
  const auto compiled = fixture.evaluate(2, Language::Orchestra, R"(
chn_k "evaluated-value", 3
instr EvaluateProbe
  chnset p4, "evaluated-value"
endin
)");
  require(compiled.disposition == Disposition::Evaluated && compiled.frame.has_value(),
          "Could not compile into the existing instance: " + compiled.diagnostic);
  require(fixture.engine.getChannelBindingGeneration() > bindingGeneration &&
              fixture.channel("evaluated-value") == 0 && fixture.channel("retained-control") == 13,
          "Orchestra evaluation did not refresh channels and settle earlier writes");
  require(fixture.channel("startup-count") == marker, "Evaluate reran startup");
  require(fixture.evaluate(2, Language::Orchestra, "chnset 27, \"retained-control\"").disposition ==
              Disposition::Rejected && fixture.channel("retained-control") == 13,
          "Duplicate request ran again");
  const auto failure = fixture.evaluate(3, Language::Orchestra, "invalidEvaluateOpcode\n");
  require(failure.disposition == Disposition::RuntimeFailure && !failure.diagnostic.empty() &&
              fixture.engine.isRunning(),
          "Orchestra error failed to return a recoverable diagnostic");
  if (stock) {
    const auto after = fixture.snapshot();
    require(after.frame == initial.frame && after.runToken == initial.runToken &&
                after.appliedRevision == initial.appliedRevision,
            "Evaluation advanced or replaced a parked stock Score");
    fixture.play();
  }
  const auto before = fixture.snapshot();
  const auto submitted = fixture.evaluate(4, Language::Score, "i \"EvaluateProbe\" 0 0.1 71\r\n");
  require(submitted.disposition == Disposition::Submitted && submitted.frame.has_value(),
          "Score evaluation did not report submission");
  waitFor([&] { return fixture.channel("evaluated-value") == 71; }, "Score event was not performed");
  const auto missing = fixture.evaluate(5, Language::Score, "i \"MissingEvaluateInstrument\" 0 1\n");
  require(missing.disposition == Disposition::Submitted,
          "Void score submission cannot report whether a future event exists");
  const auto after = fixture.snapshot();
  require(before.runToken == after.runToken && before.appliedRevision == after.appliedRevision &&
              fixture.channel("startup-count") == marker, "Score evaluation changed session ownership");
}

void privateStageChannelRefresh() {
  using Outcome = SharedTransactionOutcome;
  using Reason = SharedTransactionReason;
  Fixture fixture(false, {}, true);
  fixture.start();
  const auto audition = [&](uint64_t command, std::string source) {
    SharedTransactionStage stage;
    stage.header = {fixture.owner, command, 1, command, 0, 1};
    stage.startBeat = 0;
    stage.endBeat = 4;
    stage.score.score = {fixture.owner, command, 0, 4, 0, {{0, 120, false}},
                          {{1, 0, 2, {2, 0, 1}}}, {}};
    stage.score.scoreOrder = {0};
    stage.score.scoreTrackKeys = {0};
    stage.privateWire = source;
    stage.privateBundle = SharedPrivateBundle{
        {{2, 0, std::move(source)}}, {{0, 11, 0, 1, {}}}, {{0, 1, 0}}};
    return stage;
  };
  auto &engine = fixture.engine;
  require(engine.setChannel("retained-control", 13), engine.getLastError());
  const auto initialGeneration = engine.getChannelBindingGeneration();
  const auto rejected = engine.stageSharedPlaybackTransaction(
      audition(1, "aTone MissingPrivateStageOpcode 440\nouts aTone, aTone\n"));
  require(rejected.outcome == Outcome::Rejected && rejected.reason == Reason::Unsupported &&
              engine.getChannelBindingGeneration() > initialGeneration && engine.isRunning() &&
              fixture.channel("retained-control") == 13,
          "A rejected private compile must refresh channels and keep earlier writes");

  auto candidate = audition(2, "aTone oscili 0.125, 330\nouts aTone, aTone\n");
  require(engine.stageSharedPlaybackTransaction(candidate).outcome == Outcome::Staged,
          "A subsequent valid private voice must still prepare");
  const auto stagedGeneration = engine.getChannelBindingGeneration();
  require(engine.stageSharedPlaybackTransaction(candidate).outcome == Outcome::Staged,
          "An identical Stage retry must preserve the original candidate");
  candidate.privateBundle->definitions.front().body = "aTone oscili 0.25, 220\nouts aTone, aTone\n";
  candidate.privateWire = candidate.privateBundle->definitions.front().body;
  const auto conflicting = engine.stageSharedPlaybackTransaction(std::move(candidate));
  require(conflicting.outcome == Outcome::Rejected && conflicting.reason == Reason::Conflict &&
              engine.getChannelBindingGeneration() == stagedGeneration,
          "A conflicting Stage retry must skip compilation and channel refresh");
}

void privateTransactionIdentity() {
  using Action = SharedTransactionAction;
  using Outcome = SharedTransactionOutcome;
  using Reason = SharedTransactionReason;
  Fixture fixture(false, {}, true);
  fixture.start();

  const auto shared = [&](uint64_t command, uint64_t candidate) {
    SharedTransactionStage stage;
    stage.header = {fixture.owner, command, 1, candidate, 0, 1};
    stage.endBeat = 4;
    stage.score.score = {fixture.owner, candidate, 0, 4, 0, {{0, 120, false}}, {}, {}};
    return stage;
  };
  const auto live = [&](uint64_t command, uint64_t candidate) {
    auto stage = shared(command, candidate);
    stage.purpose = SharedTransactionPurpose::Live;
    stage.privateWire = "aTone oscili 0.125, 330\nouts aTone, aTone\n";
    stage.privateBundle = SharedPrivateBundle{
        {{0, 0, stage.privateWire}}, {{0, 11, 0, 1, {}}}, {{0, 1, 0}}};
    const auto append = [&](auto value) {
      for (size_t i = 0; i < sizeof(value); ++i)
        stage.inputWire.push_back(static_cast<char>((value >> (8 * i)) & 0xff));
    };
    const auto appendNumber = [&](double number) {
      uint64_t bits;
      std::memcpy(&bits, &number, sizeof(bits));
      append(bits);
    };
    append(uint8_t{1}); // Batch version.
    append(fixture.owner.sessionId);
    append(fixture.owner.generation);
    append(uint64_t{1}); // Input request.
    append(uint64_t{11}); // Input owner.
    append(stage.header.epoch);
    append(stage.header.project);
    append(uint16_t{1}); // Row count.
    append(uint64_t{1}); // Row token.
    append(uint64_t{0}); // Onset.
    appendNumber(.25);
    append(uint32_t{2}); // Target.
    append(uint8_t{0}); // Numeric instrument.
    appendNumber(2.0);
    append(uint16_t{0}); // P-fields.
    return stage;
  };
  auto &engine = fixture.engine;
  require(engine.stageSharedPlaybackTransaction(shared(1, 1)).outcome == Outcome::Staged &&
              engine.stageSharedPlaybackTransaction(live(2, 1)).outcome == Outcome::Expired &&
              engine.decideSharedPlaybackTransaction({shared(3, 1).header, Action::Cancel}).outcome ==
                  Outcome::Queued,
          "An audition candidate prevents Live from claiming the same identity");

  const auto liveStage = live(4, 2);
  require(engine.stageSharedPlaybackTransaction(liveStage).outcome == Outcome::Staged &&
              engine.stageSharedPlaybackTransaction(shared(5, 2)).outcome == Outcome::Expired,
          "A Live candidate prevents audition from claiming the same identity");
  auto decision = SharedTransactionDecision{liveStage.header, Action::Adopt};
  decision.header.command = 6;
  ++decision.header.epoch;
  const auto original = engine.decideSharedPlaybackTransaction(decision);
  const auto replay = engine.decideSharedPlaybackTransaction(decision);
  require(original.outcome == Outcome::Stale && original.reason == Reason::Dependency &&
              replay.outcome == original.outcome && replay.reason == original.reason,
          "An identical early Live decision retry must replay the stale verdict");
  auto valid = decision;
  valid.header.epoch = liveStage.header.epoch;
  const auto conflict = engine.decideSharedPlaybackTransaction(valid);
  require(conflict.outcome == Outcome::Rejected && conflict.reason == Reason::Conflict,
          "Changing a consumed Live decision cannot alter the staged candidate");
  ++valid.header.command;
  require(engine.decideSharedPlaybackTransaction(valid).outcome == Outcome::Applied &&
              engine.decideSharedPlaybackTransaction(decision).outcome == Outcome::Stale,
          "A fresh Live decision can adopt the candidate and preserve earlier evidence");
}

std::string mixerFixture() {
  std::ifstream file(std::string(BLUE_EVALUATION_MIXER_FIXTURES) + "/cold-bank.orc");
  require(file.good(), "Missing the cold mixer orchestra fixture");
  return std::string(std::istreambuf_iterator<char>(file), {});
}

// One fixture per process. Observe only Blue's public opcode registry reads.
std::atomic<unsigned> registryReads{0};
decltype(Loader::csoundNewOpcodeList) listOpcodes;

int32_t observeRegistry(csound::CSOUND *cs, csound::OpcodeListEntry **entries) {
  ++registryReads;
  return listOpcodes(cs, entries);
}

void preserveMixerCallback() {
  Fixture fixture(false, mixerFixture());
  fixture.start();
  waitFor([&] { return fixture.engine.mixerRevisionStatus().flags & MixerReady; },
          "Mixer did not bind");
  const auto mixer = fixture.engine.mixerRevisionStatus();
  const auto marker = fixture.evaluate(1, Language::Orchestra, "chn_k \"after-mixer-evaluation\", 3\n");
  require(marker.disposition == Disposition::Evaluated, marker.diagnostic);
  const MixerRevisionFence invalid{"mixer-evaluation", mixer.engineGeneration, 1, 0, 1};
  const auto beforeFailure = registryReads.load();
  const auto failure = fixture.engine.prepareMixerRevision(
      {invalid, {{0}, {}}, {{0, true, "MissingCallbackEffect",
          "opcode MissingCallbackEffect, aa, aa\n"
          "aL, aR xin\naWet BlueEvaluationMissingOpcode aL\nxout aWet, aR\nendop\n"}}, true});
  require((failure.outcome == MixerOutcome::Failed || failure.outcome == MixerOutcome::Unsupported) &&
              failure.detail.find("BlueEvaluationMissingOpcode") != std::string::npos,
          "Evaluation replaced the mixer's diagnostic callback: " + failure.detail);
  require(registryReads > beforeFailure, "Recoverable compiler failure skipped registration accounting");
  const MixerRevisionFence valid{"mixer-evaluation", mixer.engineGeneration, 2, 0, 2};
  const auto candidate = fixture.engine.prepareMixerRevision(
      {valid, {{0}, {}}, {{0, true, "CallbackEffect",
          "opcode CallbackEffect, aa, aa\naL, aR xin\nxout aL * 0.5, aR\nendop\n"}}});
  require(candidate.outcome == MixerOutcome::Prepared,
          "Cold mixer installation did not observe its initialization after evaluation: " + candidate.detail);
  require(fixture.engine.publishMixerRevision(valid).outcome == MixerOutcome::Pending,
          "Cold mixer was not queued after evaluation");
  waitFor([&] { return fixture.engine.inspectMixerRevision(valid).outcome == MixerOutcome::Applied; },
          "Cold mixer revision did not start");
  require(fixture.channel("after-mixer-evaluation") == 0, "Mixer installation lost evaluated bindings");
}

void explicitExit(bool stock) {
  Fixture fixture(stock, {}, !stock);
  fixture.start();
  if (stock) fixture.play();
  OrchestraRevisionRequest revision;
  revision.sessionId = fixture.owner.sessionId;
  revision.generation = fixture.owner.generation;
  if (!stock)
    require(fixture.engine.orchestraRevision(Command::ORCHESTRA_REVISION_STATUS, revision).outcome ==
                OrchestraOutcome::Ready, "Managed fixture did not install a live Orchestra layout");
  const auto compiled = fixture.evaluate(1, Language::Orchestra, stock
      ? "instr ExitProbe\nexitnow 3\nendin\n"
      : "instr ExitProbe\nexitnow 0\nendin\n");
  require(compiled.disposition == Disposition::Evaluated, compiled.diagnostic);
  require(fixture.evaluate(2, Language::Score, "i \"ExitProbe\" 0 1\n").disposition == Disposition::Submitted,
          "Explicit exit was never sent to Csound");
  waitFor([&] { return !fixture.engine.isRunning(); }, "Csound ignored explicit exit");
  require(fixture.snapshot().readiness == RuntimeScoreSharedReadiness::HOST_FAULT,
          "Explicit exit left the terminated project host ready");
  require(fixture.evaluate(3, Language::Score, "i 2 0 1\n").disposition == Disposition::Rejected,
          "Evaluation was sent to the ended performance");
  fixture.engine.stop();
  if (!stock) {
    const auto late = fixture.engine.orchestraRevision(Command::ORCHESTRA_REVISION_STATUS, revision);
    require(late.outcome == OrchestraOutcome::SessionEnded, "Late Orchestra status did not acknowledge STOP");
    if (Loader::csoundGetVersion() == 7000)
      require(late.detail == "The Orchestra session ended",
              "Late Orchestra status still used the discarded 7.0 layout");
  }
  fixture.engine.destroy();
  require(fixture.engine.create(), "Could not create a fresh engine after explicit exit");
}

// Each CTest case runs in its own process. Hold the last block just after
// Csound returns so the worker can deterministically race terminal publication.
csound::csoundPerformKsmps_t performBlock;
csound::csoundCompileOrc_t compileOrc;
std::atomic<bool> exiting{false}, resumeExit{false}, enteredCompiler{false};

int holdExit(csound::CSOUND *cs) {
  const auto result = performBlock(cs);
  if (result != 0) {
    exiting = true;
    while (!resumeExit) std::this_thread::yield();
  }
  return result;
}

int observeCompile(csound::CSOUND *cs, const char *text, int async) {
  if (exiting) {
    // On 7.0 entering the real merge here would wait forever on the
    // performer's API lock. Record the violation without hanging the test.
    enteredCompiler = true;
    return csound::CSOUND_ERROR;
  }
  return compileOrc(cs, text, async);
}

enum class ExitCase { Orchestra, SharedMixer, OrdinaryMixer };

void competingExit(ExitCase mode) {
  const bool mixer = mode != ExitCase::Orchestra;
  const bool ordinary = mode == ExitCase::OrdinaryMixer;
  auto instance = ordinary ? std::make_unique<Fixture>()
                           : std::make_unique<Fixture>(false, mixer ? mixerFixture() : std::string{}, !mixer);
  auto &fixture = *instance;
  performBlock = Loader::csoundPerformKsmps;
  compileOrc = Loader::csoundCompileOrc;
  Loader::csoundPerformKsmps = holdExit;
  Loader::csoundCompileOrc = observeCompile;
  std::future<MixerRevisionReceipt> pending;
  struct ReleaseBlock { ~ReleaseBlock() { resumeExit = true; } } release;
  const std::string probe = "instr ExitProbe\nexitnow 0\nendin\n";
  if (ordinary) {
    fixture.engine.setThreadPriorityElevationEnabled(false);
    require(fixture.engine.create() && fixture.engine.setOption("-+rtaudio=null -odac -d -m0") &&
                fixture.engine.compileOrc(mixerFixture() + "\n" + probe) &&
                fixture.engine.readScore("i 1 0 -1\ni \"ExitProbe\" 0.1 1\nf 0 z\n") &&
                fixture.engine.start(), "Could not start the ordinary mixer");
  } else {
    fixture.start();
    require(fixture.evaluate(1, Language::Orchestra, probe).disposition ==
                Disposition::Evaluated, "Failed to install exit probe");
    require(fixture.evaluate(2, Language::Score, "i \"ExitProbe\" 0 1\n").disposition == Disposition::Submitted,
            "Exit event was not submitted");
  }
  waitFor([] { return exiting.load(); }, "Exit event did not reach the last block");
  OrchestraRevisionRequest request;
  const auto beforeExit = registryReads.load();
  if (mixer) {
    const auto state = fixture.engine.mixerRevisionStatus();
    const MixerRevisionFence fence{"exit", state.engineGeneration, 1, 0, 1};
    pending = std::async(std::launch::async, [&, fence] {
      return fixture.engine.prepareMixerRevision(
          {fence, {{0}, {}}, {{0, true, "ExitEffect",
              "opcode ExitEffect, aa, aa\naL, aR xin\nxout aL * 0.5, aR\nendop\n"}}});
    });
  } else {
    request.sessionId = fixture.owner.sessionId;
    request.generation = fixture.owner.generation;
    const auto state = fixture.engine.orchestraRevision(Command::ORCHESTRA_REVISION_STATUS, request);
    request.scoreRevision = state.scoreRevision;
    request.mixerRevision = state.mixerRevision;
    request.baseRevision = state.appliedRevision;
    request.requestId = request.definition = request.desiredRevision = state.appliedRevision + 1;
    request.target = request.route = request.ownerKey = 2;
    request.source = "aTone oscili 0.125, 330\noutc aTone, aTone";
    require(fixture.engine.orchestraRevision(Command::ORCHESTRA_REVISION_PREPARE, request).outcome ==
                OrchestraOutcome::Pending, "Could not queue a competing Orchestra compile");
  }
  waitFor([&] { return enteredCompiler || fixture.engine.isProjectBoundaryRequestedForTesting(); },
          "Compiler did not reach the last block");
  resumeExit = true;
  const bool stock70 = Loader::csoundGetVersion() == 7000;
  if (mixer) {
    const auto result = pending.get();
    require(result.outcome != MixerOutcome::Prepared, "Installed a mixer after exit");
    if (stock70) {
      require(result.outcome == MixerOutcome::SessionEnded && result.detail.empty(),
              "Shutdown misreported a waiting mixer compile: " + result.detail);
      require(registryReads == beforeExit, "A declined mixer compile queried the opcode registry");
    }
  }
  waitFor([&] { return !fixture.engine.isRunning(); }, "Exit did not settle the competing compiler");
  if (!mixer && stock70) {
    const auto result = fixture.engine.orchestraRevision(Command::ORCHESTRA_REVISION_INSPECT, request);
    require(result.programs == 0 && result.sourceBytes == 0, "A declined compile consumed Orchestra budget");
    require(result.outcome == OrchestraOutcome::SessionEnded && result.detail.empty(),
            "Shutdown misreported a waiting Orchestra compile: " + result.detail);
  }
  if (ordinary && stock70)
    require(!fixture.engine.start(), "Restart reused an exited mixer instance");
  fixture.engine.stop();
  require(enteredCompiler.load() == (Loader::csoundGetVersion() != 7000),
          "Unexpected Csound compiler access during the terminal block");
  if (!ordinary)
    require(fixture.snapshot().readiness == RuntimeScoreSharedReadiness::HOST_FAULT,
            "Competing compile lost the terminal fault");
  if (Loader::csoundGetVersion() == 7000)
    require(!fixture.engine.getStateSnapshot().engineCreated,
            "The failed 7.0 instance survived Stop");
  fixture.engine.destroy();
  require(fixture.engine.create(), "Could not create a fresh engine after competing exit");
}

csound::csoundEventString_t submitScore;
std::atomic<bool> sentAfterExit{false};

void observeScore(csound::CSOUND *cs, const char *text, int async) {
  if (exiting) sentAfterExit = true;
  else submitScore(cs, text, async);
}

void ordinaryScoreExit(bool runtime) {
  Fixture fixture;
  auto &engine = fixture.engine;
  performBlock = Loader::csoundPerformKsmps;
  submitScore = Loader::csoundEventString;
  Loader::csoundPerformKsmps = holdExit;
  Loader::csoundEventString = observeScore;
  std::future<bool> pending;
  struct ReleaseBlock { ~ReleaseBlock() { resumeExit = true; } } release;
  engine.setThreadPriorityElevationEnabled(false);
  auto orchestra = mixerFixture() + "\ninstr ExitProbe\nexitnow 0\nendin\n";
  if (runtime) {
    orchestra = ";@blue-score-host-v1\n" + orchestra +
        "instr 2\n;@blue-score-voice 2\n;@blue-score-end\nendin\n";
  }
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -d -m0") &&
              engine.compileOrc(orchestra) && engine.readScore("i 1 0 -1\nf 0 z\n"),
          "Could not prepare the ordinary Score fixture");
  if (runtime) {
    const auto startup = engine.runtimeScoreStatus({});
    const RuntimeScoreOwner owner{72, startup.owner.generation};
    RuntimeScoreCandidate score;
    score.owner = owner;
    score.revision = 1;
    score.endBeat = 64;
    score.tempo = {{0, 60, false}};
    require(engine.publishRuntimeScore(std::move(score)).code == RuntimeScoreResultCode::ADMITTED &&
                engine.controlRuntimeScore({owner, 1, 1, RuntimeScoreCommandKind::PLAY, 0}).code ==
                    RuntimeScoreResultCode::ADMITTED,
            "Could not admit the non-shared Runtime Score");
  }
  require(engine.start(), "Could not start the ordinary Score fixture");
  require(engine.readScore("i \"ExitProbe\" 0 1\n"), "Rejected live input on a healthy mixer");
  waitFor([] { return exiting.load(); }, "Live Score did not reach its exit block");
  if (Loader::csoundGetVersion() == 7000) {
    pending = std::async(std::launch::async, [&] { return engine.readScore("i 1 0 1\n"); });
    waitFor([&] { return sentAfterExit || engine.isProjectBoundaryRequestedForTesting(); },
            "Live Score did not reach the terminal block");
  }
  resumeExit = true;
  if (pending.valid()) require(!pending.get(), "A racing Score entered an exited mixer");
  waitFor([&] { return !engine.isRunning(); }, "Ordinary Score did not stop after exit");
  if (Loader::csoundGetVersion() == 7000) {
    require(!engine.readScore("i 1 0 1\n") && !sentAfterExit,
            "Score reached Csound after the performer exited");
    if (!runtime)
      require(!engine.compileOrc("instr 9\nendin\n") && !engine.getStateSnapshot().engineCreated,
              "Recompilation reused a failed instance after joining its performer");
  }
  engine.destroy();
  require(engine.create(), "Ordinary Score exit prevented engine replacement");
}

void mixerInitializerExit() {
  Fixture fixture(false, mixerFixture());
  fixture.start();
  waitFor([&] { return fixture.engine.mixerRevisionStatus().flags & MixerReady; }, "Mixer did not bind");
  const auto state = fixture.engine.mixerRevisionStatus();
  const MixerRevisionFence fence{"exit", state.engineGeneration, 1, 0, 1};
  const auto beforeExit = registryReads.load();
  const auto result = std::async(std::launch::async, [&] {
    return fixture.engine.prepareMixerRevision(
        {fence, {{0}, {}}, {{0, true, "ExitEffect",
            "opcode ExitEffect, aa, aa\naL, aR xin\nexitnow 3\nxout aL, aR\nendop\n"}}});
  }).get();
  require(result.outcome != MixerOutcome::Prepared, "Installed an effect that exited at initialization");
  if (Loader::csoundGetVersion() == 7000) {
    require(registryReads == beforeExit, "A fatal initializer queried the opcode registry");
    waitFor([&] { return !fixture.engine.isRunning(); }, "Cold initializer left Project Audio running");
    require(!fixture.engine.getStateSnapshot().engineCreated &&
                fixture.snapshot().readiness == RuntimeScoreSharedReadiness::HOST_FAULT,
            "Cold initializer did not clean up the failed instance");
    fixture.engine.destroy();
    require(fixture.engine.create(), "Could not create a fresh engine after cold initializer exit");
  }
}

void synchronousExit(bool stock, bool negative = false) {
  auto fixture = std::make_unique<Fixture>(stock, std::string{}, !stock);
  if (negative) {
    // Exercise a negative fatal status while preserving the actual exit and
    // lock ownership. The pinned 7.0 compiler normalizes jump codes to positive.
    compileOrc = Loader::csoundCompileOrc;
    Loader::csoundCompileOrc = [](csound::CSOUND *cs, const char *text, int async) {
      const auto result = compileOrc(cs, text, async);
      return result > 0 ? -2 : result;
    };
  }
  fixture->start();
  // Mimic a control thread different from the owner performing teardown.
  // CTest bounds the process if a Csound API lock remains held by that thread.
  const auto exited = std::async(std::launch::async, [&] {
    return fixture->evaluate(1, Language::Orchestra, negative ? "exitnow -300\n" : "exitnow 3\n");
  }).get();
  require(exited.disposition == Disposition::RuntimeFailure && !exited.diagnostic.empty(),
          "Synchronous exit did not report a failure");
  if (negative && Loader::csoundGetVersion() == 7000)
    require(exited.diagnostic.find("code -2") != std::string::npos, "Negative compiler result was lost");
  waitFor([&] { return !fixture->engine.isRunning(); }, "Synchronous exit left Project Audio running");
  require(fixture->snapshot().readiness == RuntimeScoreSharedReadiness::HOST_FAULT,
          "Synchronous exit left the terminated project host ready");
  const auto state = fixture->engine.getStateSnapshot();
  require(state.state == EngineLifecycleState::STOPPED && state.stopReason == EngineStopReason::FAILED,
          "Synchronous exit did not leave a failed engine state");
  if (Loader::csoundGetVersion() == 7000)
    require(!state.engineCreated, "The evaluating thread left the ended Csound instance alive");
  require(fixture->evaluate(2, Language::Score, "i 2 0 1\n").disposition == Disposition::Rejected,
          "Evaluation was sent after synchronous exit");
  fixture.reset();
}
} // namespace

int main(int argc, char **argv) {
  if (!Loader::initialize() || !Loader::scoreHostApi()) return 77;
  listOpcodes = Loader::csoundNewOpcodeList;
  if (listOpcodes) Loader::csoundNewOpcodeList = observeRegistry;
  std::cout << "Csound " << Loader::csoundGetVersion() << " at " << Loader::getLoadedPath() << '\n';
  try {
    const std::string_view mode = argc == 2 ? argv[1] : "";
    if (mode == "shared") evaluatePerformance(false);
    else if (mode == "stock") evaluatePerformance(true);
    else if (mode == "private-stage") {
      if (!Loader::scoreHostApi()->dispatchPrivate) return 77;
      privateStageChannelRefresh();
    }
    else if (mode == "private-identity") {
      if (!Loader::scoreHostApi()->dispatchPrivate) return 77;
      privateTransactionIdentity();
    }
    else if (mode == "exit") explicitExit(false);
    else if (mode == "stock-exit") explicitExit(true);
    else if (mode == "sync-exit") synchronousExit(false);
    else if (mode == "stock-sync-exit") synchronousExit(true);
    else if (mode == "negative-exit") synchronousExit(false, true);
    else if (mode == "orchestra-exit") competingExit(ExitCase::Orchestra);
    else if (mode == "ordinary-score-exit" || mode == "runtime-score-exit") {
      if (!liveMixerHostBuilt()) return 77;
      ordinaryScoreExit(mode == "runtime-score-exit");
    }
    else if (mode == "mixer-initializer-exit") {
      if (!liveMixerHostBuilt()) return 77;
      mixerInitializerExit();
    }
    else if (mode == "mixer-exit" || mode == "ordinary-mixer-exit") {
      if (!liveMixerHostBuilt()) return 77;
      competingExit(mode == "mixer-exit" ? ExitCase::SharedMixer : ExitCase::OrdinaryMixer);
    }
    else if (mode == "mixer") {
      if (!liveMixerHostBuilt()) return 77;
      preserveMixerCallback();
    }
    else throw std::runtime_error("Specify a fixture mode");
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
