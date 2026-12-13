#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cstring>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>

namespace {
using namespace blue;
using Loader = CsoundLoader;
using Instance = std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)>;
constexpr size_t quantum = 17;
constexpr size_t channels = 3;
constexpr size_t addBlock = 4;
constexpr size_t removeBlock = 18;
constexpr char score[] = "i1 0 -1\ni100 0 -1\nf0 z";
constexpr char audioSource[] = R"(
sr = 96000
ksmps = 17
nchnls = 3
0dbfs = 1
gaSource init 0
gaNamed init 0
gaMaster init 0
instr 1
gaSource oscili 0.125, 819
gaNamed oscili 0.03125, 251
gaMaster oscili 0.015625, 179
endin
)";

constexpr char scheduledMixer[] = R"(
;@blue-live-mixer-v1
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site 0
;@blue-live-mixer-site
;@blue-live-mixer-routing-v1 3
;@blue-live-mixer-route-strip 0 0 1 1 0 0 1
;@blue-live-mixer-route-strip 1 2 65535 1 0 0 1
;@blue-live-mixer-route-strip 2 1 1 1 0 0 1
instr 100
iRegistered blueMixerBind
kChanged blueMixerRouteBegin
blueMixerRouteSeed 0, 2, gaSource
blueMixerRouteSeed 1, 2, gaMaster
blueMixerRouteSeed 2, 2, gaNamed

kCount blueMixerRouteCount
kIndex = 0
while kIndex < kCount do
  kStrip blueMixerRouteSlot kIndex
  kRole, kDb, kPan, kGain blueMixerRouteControls kStrip
  kTarget blueMixerRouteOutput kStrip
  aInput blueMixerRouteRead kStrip, 2
  if kStrip == 0 then
    kSendCount blueMixerRouteChainCount 1
    if kSendCount > 0 then
      kToken, kMode, kElapsed, kHeld blueMixerRouteChainEntry 1, 0
      kSend, kAmount, kGate blueMixerRouteSend kToken
      aTap = aInput * kAmount
      aTap *= kGate
      blueMixerRouteAdd kSend, 2, aTap
    endif
  elseif kStrip == 2 then
    kEffects blueMixerRouteChainCount 4
    if kEffects > 0 then
      aInput delay1 aInput
    endif
  elseif kStrip == 3 then
    aInput *= ampdb(kDb)
    blueMixerRouteMeter kStrip, 2, aInput, 1
  endif
  if kRole == 2 then
    outch 3, aInput
  else
    blueMixerRouteAdd kTarget, 2, aInput
  endif
  kIndex += 1
od
kCompleted blueMixerEnd
endin
)";

constexpr char stockMixer[] = R"(
instr 100
kBlock = timeinstk() - 1
aResult = gaMaster
aResult += gaSource
aReturn = gaNamed
if kBlock >= 4 && kBlock < 18 then
  aTap = gaSource * 0.375
  aReturn += aTap
endif
aReturn delay1 aReturn
aResult += aReturn
outch 3, aResult
endin
)";

void require(bool condition, const std::string &message) {
  if (!condition)
    throw std::runtime_error(message);
}

Instance create() {
  Instance cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0, "Could not create the mixer routing fixture");
  return cs;
}

void start(const Instance &cs, std::string_view mixer) {
  const auto orc = std::string(audioSource) + std::string(mixer);
  require(Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0, "Could not compile the mixer routing fixture");
  Loader::csoundEventString(cs.get(), score, 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start the mixer routing fixture");
}
} // namespace

void checkRoutingMixerAudio() {
  MixerStartup startup;
  require(readMixerStartup(scheduledMixer, startup) == MixerStartupResult::Valid,
          "The startup routing graph is invalid");
  auto mixer = std::make_unique<MixerRevisionPublication>(91, startup);
  auto live = create();
  size_t installed = 0;
  require(installLiveMixerHost(live.get(), mixer.get(), installed), "Could not install routing operators");
  start(live, scheduledMixer);
  double meterRms = 0;
  double meterPeak = 0;
  require(mixer->bindRouteAudio(channels, quantum, [&](const std::string &name) -> double * {
            if (name == "bm_meter_rms_route_3_2") return &meterRms;
            if (name == "bm_meter_peak_route_3_2") return &meterPeak;
            return nullptr;
          }) && mixer->start(96000, {}), "Could not allocate the three-lane routing mix");

  auto stock = create();
  start(stock, stockMixer);
  MixerRoutingCandidate added{1, {{"route", 91, 1, 0, 100}, startup.chains}, startup.routes};
  added.graph.strips.push_back({3, MixerRouteRole::Return, 2, 1});
  added.graph.sends.push_back({MixerSendOffset, 3, 1, true, 0.375, 1});
  added.mixer.chains[1] = {MixerSendOffset};
  MixerRoutingCandidate removed{1, {{"route", 91, 2, 1, 101}, startup.chains}, startup.routes};
  for (size_t block = 0; block < 32; ++block) {
    bool changed = false;
    if (block == addBlock || block == removeBlock) {
      const auto &candidate = block == addBlock ? added : removed;
      const auto result = mixer->prepareRouting(candidate, block == addBlock ? "add" : "remove");
      require(result.outcome == MixerOutcome::Prepared, "Native Room edit refused: " + result.detail);
      require(mixer->publish(candidate.mixer.fence).outcome == MixerOutcome::Pending,
              "Native Room edit was not queued");
      changed = true;
    }
    mixer->beginBlock(block * quantum);
    require(Loader::csoundPerformKsmps(live.get()) == 0, "Routing playback ended early");
    require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock playback ended early");
    const auto receipt = mixer->completeBlock(true);
    require((receipt != 0) == changed, "Room receipt did not describe the performed block");
    if (changed) {
      const auto &candidate = block == addBlock ? added : removed;
      const auto observed = mixer->inspect(candidate.mixer.fence);
      require(observed.outcome == MixerOutcome::Applied && observed.sampleFrame == block * quantum,
              "Room receipt frame disagrees with the first wet sample");
    }
    const auto *actual = Loader::csoundGetSpout(live.get());
    const auto *expected = Loader::csoundGetSpout(stock.get());
    require(std::memcmp(actual, expected, quantum * channels * sizeof(double)) == 0,
            "Scheduled mixer and independent stock output differ at block " + std::to_string(block));
    if (block >= addBlock && block < removeBlock)
      require(meterRms > 0 && meterPeak >= meterRms, "Dynamic Room meter is silent or invalid");
  }
}

void checkCoincidentRoutingOrchestra() {
  constexpr char declarations[] = R"(
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-route 1 ga_bluemix_0_0 ga_bluemix_0_1 ga_bluemix_0_2
;@blue-live-orchestra-mixer 100 2
ga_bluemix_0_0 init 0
ga_bluemix_0_1 init 0
ga_bluemix_0_2 init 0
)";
  const auto voice = [](const char *value) {
    return std::string("aVoice = ") + value + "\n" +
        "ga_bluemix_0_0 += aVoice\nga_bluemix_0_1 += aVoice\nga_bluemix_0_2 += aVoice\n";
  };
  auto routed = std::string(scheduledMixer);
  const std::string_view seed = "blueMixerRouteSeed 0, 2, gaSource";
  const auto seedAt = routed.find(seed);
  require(seedAt != std::string::npos, "Missing source ingress in routed fixture");
  routed.replace(seedAt, seed.size(),
                 "blueMixerRouteSeed 0, 2, ga_bluemix_0_2\n"
                 "clear ga_bluemix_0_0, ga_bluemix_0_1, ga_bluemix_0_2");
  const std::string_view audioSettings(audioSource);
  const auto source = std::string(audioSettings.substr(0, audioSettings.find("instr 1"))) +
      declarations + "instr 64\n" +
      std::string(OrchestraVoicePrefix) + voice("0.125") + std::string(OrchestraVoiceSuffix) +
      "endin\n" + routed;

  MixerStartup startup;
  require(readMixerStartup(source, startup) == MixerStartupResult::Valid,
          "The coincident routing startup manifest is invalid");
  auto mixer = std::make_unique<MixerRevisionPublication>(71, startup);
  auto cs = create();
  size_t installed = 0;
  require(installLiveMixerHost(cs.get(), mixer.get(), installed) &&
              compileScoreOrchestra(cs.get(), source) == 0,
          "Could not start the coincident routing and Orchestra fixture");
  auto *layout = stockOrchestraRevision(cs.get());
  auto *api = Loader::scoreHostApi();
  Loader::csoundEventString(cs.get(), "i100 0 -1\nf0 z", 0);
  require(layout && layout->ready() && Loader::csoundStart(cs.get()) == 0 &&
              api->prepare(cs.get(), 8) == 0 &&
              mixer->bindRouteAudio(channels, quantum, {}) && mixer->start(96000, {}),
          "Could not qualify the coincident routing and Orchestra layouts");
  const auto dispatch = [&](uint64_t id, double p1) {
    const double fields[]{p1, 0, 0.5};
    require(api->dispatchWithTiming(cs.get(), id, fields, 3, 0.5, 0, 0.5) == 0,
            "The private note did not schedule");
  };
  dispatch(1, 1.25);
  mixer->beginBlock(0);
  require(Loader::csoundPerformKsmps(cs.get()) == 0, "The held voice failed");
  api->performed(cs.get());
  mixer->completeBlock(true);
  require(Loader::csoundGetSpout(cs.get())[channels - 1] == 0.125, "The held voice did not sound");

  OrchestraRevisionRequest edit;
  edit.sessionId = 41;
  edit.generation = 71;
  edit.requestId = 1;
  edit.desiredRevision = 2;
  edit.scoreRevision = 1;
  edit.mixerRevision = mixer->orchestraMixerFence();
  edit.ownerKey = edit.target = edit.route = edit.definition = 1;
  edit.source = "aVoice = 0.25\ngaNamed += aVoice\n";
  require(layout->prepare(cs.get(), edit).outcome == OrchestraOutcome::Invalid,
          "An instrument could change its compiled ingress to a named return");
  edit.source = voice("0.25");
  OrchestraRevisionPublication orchestra(41, 71, [&](const auto &intent) {
    return layout->prepare(cs.get(), intent);
  });
  const OrchestraFences fences{1, mixer->orchestraMixerFence()};
  require(orchestra.prepare(edit, fences).outcome == OrchestraOutcome::Pending,
          "The source change could not prepare");
  const auto expiry = std::chrono::steady_clock::now() + std::chrono::seconds(3);
  auto state = orchestra.inspect(edit, fences);
  while (state.outcome == OrchestraOutcome::Pending && std::chrono::steady_clock::now() < expiry) {
    std::this_thread::yield();
    state = orchestra.inspect(edit, fences);
  }
  require(state.outcome == OrchestraOutcome::Ready &&
              orchestra.submit(edit, fences).outcome == OrchestraOutcome::Submitted,
          "The replacement instrument did not become ready: " + state.detail);

  MixerRoutingCandidate route{1, {{"route", 71, 1, 0, 10}, startup.chains}, startup.routes};
  route.graph.strips.push_back({3, MixerRouteRole::Return, 2, 1});
  route.graph.sends.push_back({MixerSendOffset, 3, 1, true, 0.375, 1});
  route.mixer.chains[1] = {MixerSendOffset};
  require(mixer->prepareRouting(route, "coincident").outcome == MixerOutcome::Prepared &&
              mixer->publish(route.mixer.fence).outcome == MixerOutcome::Pending,
          "The coincident Room edit was not queued");
  mixer->beginBlock(quantum);
  const OrchestraFences compatible{1, mixer->orchestraMixerFence(), mixer->changingThisBlock()};
  const auto *claim = orchestra.claim(compatible, quantum, 1);
  require(claim && layout->adoptOwnerChange(*claim, 1.50), "Compatible route adoption fenced out Apply");
  dispatch(2, 1.50);
  require(Loader::csoundPerformKsmps(cs.get()) == 0, "The coincident Room and source block failed");
  api->performed(cs.get());
  require(mixer->completeBlock(true) == 1 && orchestra.completeBlock(true) == 1,
          "The successful audio block lost a concurrent receipt");
  const auto sourceReceipt = orchestra.inspect(edit, compatible);
  const auto mixReceipt = mixer->inspect(route.mixer.fence);
  require(sourceReceipt.outcome == OrchestraOutcome::Applied && sourceReceipt.frame == quantum &&
              sourceReceipt.order == 1 && mixReceipt.outcome == MixerOutcome::Applied &&
              mixReceipt.sampleFrame == quantum && mixReceipt.order == 0,
          "The routing and Orchestra receipts disagree on their first frame or order");
  const auto *audio = Loader::csoundGetSpout(cs.get());
  require(audio[channels - 1] == 0.375 &&
              audio[channels * 2 - 1] == 0.375 + 0.375 * 0.375,
          "The new and held notes did not simultaneously feed the newly added Send");
  discardScoreHost(cs.get());
}
