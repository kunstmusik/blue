#include "automation/AutomationStore.h"
#include "engine/CsoundEngine.h"
#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <iterator>
#include <locale>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

namespace {
using namespace blue;
using Loader = CsoundLoader;
using Instance = std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)>;
constexpr size_t quantum = 17;
constexpr size_t channels = 3;
constexpr size_t addBlock = 4;
constexpr size_t adjustBlock = 9;
constexpr size_t removeBlock = 18;
constexpr size_t restoreBlock = 23;
constexpr uint32_t coincidentRate = 48000;
constexpr size_t coincidentQuantum = 64;
constexpr size_t switchBlock = 8;
constexpr size_t heldEndBlock = 20;
constexpr size_t replacementBlocks = 16;
constexpr size_t delayBlocks = 3;
constexpr size_t silenceBlock = switchBlock + replacementBlocks + delayBlocks;
constexpr size_t capturedBlocks = 32;
constexpr uint32_t mediaFrames = 2048;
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
kSendGate init 0
if kBlock == 4 || kBlock == 23 then
  kSendGate = 0
endif
if kBlock >= 4 && kBlock < 18 || kBlock >= 23 then
  kSendGate += limit(1 - kSendGate, 0, ksmps / (0.005 * sr))
  kAmount = (kBlock >= 9 && kBlock < 18) ? 0.125 : 0.375
  aTap = gaSource * kAmount
  aTap *= kSendGate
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

std::string readFile(const std::filesystem::path &file) {
  std::ifstream stream(file, std::ios::binary);
  require(stream.good(), "Could not read " + file.u8string());
  return {std::istreambuf_iterator<char>(stream), {}};
}

void replaceMarker(std::string &text, std::string_view marker, std::string_view value) {
  const auto at = text.find(marker);
  require(at != std::string::npos, "Missing stock render marker " + std::string(marker));
  text.replace(at, marker.size(), value);
}

std::string csoundPath(const std::filesystem::path &path) {
  std::string quoted = "\"";
  for (const char character : path.generic_u8string()) {
    if (character == '"' || character == '\\') quoted += '\\';
    quoted += character;
  }
  return quoted + '"';
}

struct CoincidentMedia {
  const std::filesystem::path root = std::filesystem::temp_directory_path() /
      ("blue-coincident-routing-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  const std::filesystem::path live = root / "live" / "media" / "recording.wav";
  const std::filesystem::path stockDirectory = root / "stock render";
  const std::filesystem::path stock = stockDirectory / "media" / live.filename();

  CoincidentMedia() {
    const auto authored = root / "authored" / "media" / live.filename();
    std::filesystem::create_directories(authored.parent_path());
    std::filesystem::create_directories(live.parent_path());
    std::filesystem::create_directories(stock.parent_path());
    std::ofstream wave(authored, std::ios::binary);
    const auto littleEndian = [&](uint32_t value, int width) {
      for (int byte = 0; byte < width; ++byte)
        wave.put(static_cast<char>((value >> (8 * byte)) & 255));
    };
    wave.write("RIFF", 4);
    littleEndian(36 + 2 * mediaFrames, 4);
    wave.write("WAVEfmt ", 8);
    littleEndian(16, 4);
    littleEndian(1, 2);
    littleEndian(1, 2);
    littleEndian(coincidentRate, 4);
    littleEndian(2 * coincidentRate, 4);
    littleEndian(2, 2);
    littleEndian(16, 2);
    wave.write("data", 4);
    littleEndian(2 * mediaFrames, 4);
    for (size_t frame = 0; frame < mediaFrames; ++frame)
      littleEndian(static_cast<uint16_t>(8192 + (frame * 31) % 4096), 2);
    wave.close();
    require(wave.good(), "Could not write the authored PCM fixture");
    std::filesystem::copy_file(authored, stock);
    std::filesystem::rename(authored, live);
  }

  ~CoincidentMedia() {
    std::error_code ignored;
    std::filesystem::remove_all(root, ignored);
  }
};

constexpr double blockSeconds(size_t block) {
  return static_cast<double>(block * coincidentQuantum) / coincidentRate;
}

uint64_t readLittleEndian(std::string_view bytes) {
  uint64_t value = 0;
  for (size_t i = 0; i < bytes.size(); ++i)
    value |= static_cast<uint64_t>(static_cast<unsigned char>(bytes[i])) << (8 * i);
  return value;
}

std::vector<double> readStockWave(const std::filesystem::path &path) {
  const std::string file = readFile(path);
  const std::string_view bytes(file);
  require(bytes.substr(0, 4) == "RIFF" && bytes.size() >= 12 && bytes.substr(8, 4) == "WAVE",
          "The reference is not a RIFF WAVE file");
  bool doubleFormat = false;
  for (size_t offset = 12; offset + 8 <= bytes.size();) {
    const auto label = bytes.substr(offset, 4);
    const auto size = readLittleEndian(bytes.substr(offset + 4, 4));
    offset += 8;
    require(size <= bytes.size() - offset, "Truncated reference WAVE chunk");
    const auto chunk = bytes.substr(offset, size);
    if (label == "fmt " && size >= 16) {
      const auto format = readLittleEndian(chunk.substr(0, 2));
      const bool ieeeFloat = format == 3 ||
          (format == 0xfffe && size >= 40 && readLittleEndian(chunk.substr(24, 4)) == 3);
      doubleFormat = ieeeFloat && readLittleEndian(chunk.substr(2, 2)) == channels &&
          readLittleEndian(chunk.substr(4, 4)) == coincidentRate &&
          readLittleEndian(chunk.substr(14, 2)) == 64;
    }
    if (label == "data") {
      require(doubleFormat && size % sizeof(double) == 0,
              "The independent stock render must be 48 kHz, three-channel double WAV");
      std::vector<double> samples(size / sizeof(double));
      for (size_t i = 0; i < samples.size(); ++i) {
        const auto bits = readLittleEndian(chunk.substr(i * sizeof(double), sizeof(double)));
        std::memcpy(&samples[i], &bits, sizeof(double));
      }
      return samples;
    }
    offset += size + (size % 2);
  }
  throw std::runtime_error("The independent stock render has no WAVE data chunk");
}

std::vector<double> stockCoincidentRender(const CoincidentMedia &media, size_t routeBlock) {
  require(Loader::csoundCompileCSD, "The routing parity reference requires stock CSD compilation");
  const auto csdPath = media.stockDirectory / "render.csd";
  const auto output = media.stockDirectory / "render.wav";
  auto csd = readFile(std::filesystem::path(BLUE_LIVE_MIXER_FIXTURES) / "coincident-routing-stock.csd");
  replaceMarker(csd, "@OUTPUT@", csoundPath(output));
  replaceMarker(csd, "@MEDIA@", csoundPath(media.stock));
  replaceMarker(csd, "@SWITCH@", std::to_string(routeBlock * coincidentQuantum));
  std::ostringstream events;
  events.imbue(std::locale::classic());
  events << std::setprecision(17) << "i1 0 " << blockSeconds(heldEndBlock) << " 0.25\n"
         << "i1 " << blockSeconds(switchBlock) << ' ' << blockSeconds(replacementBlocks) << " 0.5\n"
         << "i100 0 " << blockSeconds(capturedBlocks) << '\n';
  replaceMarker(csd, "@SCORE@", events.str());
  std::ofstream file(csdPath, std::ios::binary);
  file << csd;
  file.close();
  require(file.good(), "Could not write the relocated stock CSD");

  Instance cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundCompileCSD(cs.get(), csdPath.u8string().c_str(), 0, 0) == 0 &&
              Loader::csoundStart(cs.get()) == 0,
          "Could not start the relocated stock CSD");
  int status = 0;
  for (size_t block = 0; status == 0 && block <= capturedBlocks; ++block)
    status = Loader::csoundPerformKsmps(cs.get());
  require(status > 0, "The relocated stock CSD did not finish within its declared frame window");
  cs.reset();
  return readStockWave(output);
}
void checkRoutedRecompile() {
  std::string first = std::string(audioSource) + scheduledMixer;
  replaceMarker(first, ";@blue-live-mixer-site\n;@blue-live-mixer-site\n",
                ";@blue-live-mixer-site\n;@blue-live-mixer-site 1024\n");
  replaceMarker(first, "instr 100", ";@blue-live-mixer-route-send 1024 2 1 1 0.375 1\ninstr 100");
  auto second = first;
  replaceMarker(second, "1024 2 1 1 0.375", "1024 1 1 1 0.125");

  CsoundEngine engine;
  require(engine.create(), "Could not create the routed test engine");
  if (!engine.compileOrc(first))
    require(false, engine.getLastError());
  const auto generation = engine.mixerRoutingStatus().mixer.engineGeneration;
  const auto store = engine.getAutomationStore();
  constexpr auto send = "blue_route_send_1024_1";
  require(generation && store->createAutomations({
      {send, AutomationCurve::LINEAR, {{0, 0.875}}, true, "-1"},
      {"ordinary", AutomationCurve::LINEAR, {{0, 0.5}}, true, "-1"},
  }) == AutomationPrepareError::Ok, "Could not stage the prior Mixer's automation");
  require(!engine.compileOrc(second) && engine.getLastError().find("route automation") != std::string::npos &&
          engine.mixerRoutingStatus().mixer.engineGeneration == generation,
          "Recompilation replaced a routed Mixer with pending automation");
  // Dropping the old publication cannot confer its names on a later Mixer.
  require(store->setEnabled(send, false) && engine.compileOrc("instr 201\nendin\n"),
          "A parked route definition obstructed an ordinary compilation");
  require(!engine.compileOrc(second) && engine.getLastError().find("route automation") != std::string::npos,
          "An intervening ordinary compile let a disabled route definition escape its generation");
  require(store->deleteAutomation(send) && engine.compileOrc(second) &&
          store->getList()->automations.count("ordinary") == 1 &&
          engine.mixerRoutingStatus().mixer.engineGeneration != generation,
          "Removing only the obsolete route must permit recompile and preserve global automation");
}
} // namespace

void checkRoutingMixerAudio() {
  checkRoutedRecompile();
  MixerStartup startup;
  require(readMixerStartup(scheduledMixer, startup) == MixerStartupResult::Valid,
          "The startup routing graph is invalid");
  auto mixer = std::make_unique<MixerRevisionPublication>(91, startup);
  auto live = create();
  size_t installed = 0;
  require(installLiveMixerHost(live.get(), mixer.get(), installed), "Could not install routing operators");
  start(live, scheduledMixer);
  require(mixer->bindRouteAudio(channels, quantum) && mixer->start(96000, {}),
          "Could not allocate the three-lane routing mix");

  auto stock = create();
  start(stock, stockMixer);
  MixerRoutingCandidate added{1, {{"route", 91, 1, 0, 100}, startup.chains}, startup.routes};
  added.graph.strips.push_back({3, MixerRouteRole::Return, 2, 1});
  added.graph.sends.push_back({MixerSendOffset, 3, 1, true, 0.375, 1});
  added.mixer.chains[1] = {MixerSendOffset};
  MixerRoutingCandidate removed{1, {{"route", 91, 2, 1, 101}, startup.chains}, startup.routes};
  auto restored = added;
  restored.mixer.fence = {"route", 91, 3, 2, 102};
  restored.graph.strips.back().incarnation = 2;
  restored.graph.sends.back().incarnation = 2;
  for (size_t block = 0; block < 32; ++block) {
    const auto *candidate = block == addBlock ? &added : block == removeBlock ? &removed :
                            block == restoreBlock ? &restored : nullptr;
    if (block == adjustBlock) {
      const MixerRevisionFence fence{"route", 91, 1, 1, 100};
      const MixerRoutingWrite amount{fence, MixerSendOffset, 1, 1, MixerRouteControl::Send, 0.125};
      require(mixer->writeRoutingControl(amount).outcome == MixerOutcome::Pending,
              "The confirmed Send amount owner could not write to the raw audio block");
    }
    if (block == restoreBlock + 1) {
      const MixerRevisionFence fence{"route", 91, 3, 3, 102};
      const MixerRoutingWrite stale{fence, MixerSendOffset, 1, 2, MixerRouteControl::Send, 0.75};
      require(mixer->writeRoutingControl(stale).outcome == MixerOutcome::Unsupported,
              "The restored Send accepted an old incarnation's amount");
    }
    if (candidate) {
      const auto result = mixer->prepareRouting(*candidate, std::to_string(block));
      require(result.outcome == MixerOutcome::Prepared, "Native Room edit refused: " + result.detail);
      require(mixer->publish(candidate->mixer.fence).outcome == MixerOutcome::Pending,
              "Native Room edit was not queued");
    }
    mixer->beginBlock(block * quantum);
    require(Loader::csoundPerformKsmps(live.get()) == 0, "Routing playback ended early");
    require(Loader::csoundPerformKsmps(stock.get()) == 0, "Stock playback ended early");
    const auto receipt = mixer->completeBlock(true);
    require((receipt != 0) == (candidate != nullptr), "Room receipt did not describe the performed block");
    if (candidate) {
      const auto observed = mixer->inspect(candidate->mixer.fence);
      require(observed.outcome == MixerOutcome::Applied && observed.sampleFrame == block * quantum,
              "Room receipt frame disagrees with the first wet sample");
    }
    const auto *actual = Loader::csoundGetSpout(live.get());
    const auto *expected = Loader::csoundGetSpout(stock.get());
    require(std::memcmp(actual, expected, quantum * channels * sizeof(double)) == 0,
            "Scheduled mixer and independent stock output differ at block " + std::to_string(block));
    std::array<double, channels> rms{}, peak{};
    const auto incarnation = mixer->readRouteMeter(3, rms.data(), peak.data());
    if ((block >= addBlock && block < removeBlock) || block >= restoreBlock)
      require(incarnation == (block < restoreBlock ? 1 : 2) && rms[2] > 0 && peak[2] >= rms[2] &&
                  rms[0] == 0 && rms[1] == 0,
              "Dynamic Room meter used the wrong lane, value or incarnation");
    else
      require(incarnation == 0, "An unoccupied return slot published a meter");
  }
}

void checkCoincidentRoutingOrchestra() {
  constexpr char declarations[] = R"(
sr = 48000
ksmps = 64
nchnls = 3
0dbfs = 1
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
gaNamed init 0
)";
  const CoincidentMedia media;
  const auto voice = [](const char *scale) {
    return std::string("aRead phasor sr / ftlen(giMedia)\naMedia table aRead, giMedia, 1\naVoice = aMedia * ") + scale + '\n' +
        "ga_bluemix_0_0 += aVoice\nga_bluemix_0_1 += aVoice * -0.5\nga_bluemix_0_2 += aVoice * 0.75\n";
  };
  // Load the authored audio into a startup table. Live Apply can read that
  // table, while opening files remains outside the editable voice contract.
  const auto source = std::string(declarations) +
      "giMedia ftgen 0, 0, " + std::to_string(mediaFrames) + ", -1, " + csoundPath(media.live) +
      ", 0, 0, 1\ninstr 64\n" +
      std::string(OrchestraVoicePrefix) + voice("0.25") + std::string(OrchestraVoiceSuffix) +
      "endin\n" + readFile(std::filesystem::path(BLUE_LIVE_MIXER_FIXTURES) / "coincident-routing-live.orc");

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
              mixer->bindRouteAudio(channels, coincidentQuantum) && mixer->start(coincidentRate, {}),
          "Could not qualify the coincident routing and Orchestra layouts");
  const auto dispatch = [&](uint64_t id, double p1, double duration) {
    const double fields[]{p1, 0, duration};
    require(api->dispatchWithTiming(cs.get(), id, fields, 3, duration, 0, duration) == 0,
            "The private note did not schedule");
  };
  std::vector<double> actual;
  const auto perform = [&] {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "The shared render ended early");
    api->performed(cs.get());
    const auto *audio = Loader::csoundGetSpout(cs.get());
    actual.insert(actual.end(), audio, audio + channels * coincidentQuantum);
    return mixer->completeBlock(true);
  };
  dispatch(1, 1.25, blockSeconds(heldEndBlock));
  for (size_t block = 0; block < switchBlock; ++block) {
    mixer->beginBlock(block * coincidentQuantum);
    require(perform() == 0, "A routing change preceded the Apply");
  }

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
  edit.source = voice("0.5");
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
  route.graph.strips.push_back({2, MixerRouteRole::Return, 1, 1});
  route.graph.sends.push_back({MixerSendOffset, 2, 1, true, 0.375, 1});
  route.mixer.chains[1] = {MixerSendOffset};
  require(mixer->prepareRouting(route, "coincident").outcome == MixerOutcome::Prepared &&
              mixer->publish(route.mixer.fence).outcome == MixerOutcome::Pending,
          "The coincident Room edit was not queued");
  constexpr size_t switchFrame = switchBlock * coincidentQuantum;
  mixer->beginBlock(switchFrame);
  const OrchestraFences compatible{1, mixer->orchestraMixerFence(), mixer->changingThisBlock()};
  const auto *claim = orchestra.probe(compatible, switchFrame, 1);
  require(claim && orchestra.confirmClaim(true, 0) && layout->adoptOwnerChange(*claim, 1.50),
          "Compatible route adoption fenced out Apply");
  dispatch(2, 1.50, blockSeconds(replacementBlocks));
  require(perform() == 1 && orchestra.completeBlock(true) == 1,
          "The successful audio block lost a concurrent receipt");
  const auto sourceReceipt = orchestra.inspect(edit, compatible);
  const auto mixReceipt = mixer->inspect(route.mixer.fence);
  require(sourceReceipt.outcome == OrchestraOutcome::Applied && sourceReceipt.frame == switchFrame &&
              sourceReceipt.order == 1 && mixReceipt.outcome == MixerOutcome::Applied &&
              mixReceipt.sampleFrame == switchFrame && mixReceipt.order == 0,
          "The routing and Orchestra receipts disagree on their first frame or order");
  for (size_t block = switchBlock + 1; block < capturedBlocks; ++block) {
    mixer->beginBlock(block * coincidentQuantum);
    require(perform() == 0, "A routing change repeated after the Apply");
  }
  discardScoreHost(cs.get());

  const auto compareLength = [&](const std::vector<double> &stock) {
    require(stock.size() == actual.size() && stock.size() == capturedBlocks * coincidentQuantum * channels,
            "Capture length differs: shared " + std::to_string(actual.size() / channels) +
            " frames, stock " + std::to_string(stock.size() / channels) + " frames");
  };
  const auto firstDifference = [&](const std::vector<double> &stock) {
    compareLength(stock);
    return static_cast<size_t>(std::mismatch(actual.begin(), actual.end(), stock.begin()).first - actual.begin());
  };
  const auto expected = stockCoincidentRender(media, switchBlock);
  const size_t differingSample = firstDifference(expected);
  if (differingSample < actual.size()) {
    std::ostringstream detail;
    detail << std::setprecision(17) << "Coincident Apply and Room differ at frame " << differingSample / channels
           << " channel " << differingSample % channels + 1 << ": shared " << actual[differingSample]
           << ", stock " << expected[differingSample] << "; Apply and Room receipts at " << switchFrame;
    throw std::runtime_error(detail.str());
  }
  require(std::all_of(actual.begin(), actual.end(), [](double value) { return std::isfinite(value); }),
          "The shared and stock renders must contain finite samples");
  for (size_t channel = 0; channel < channels; ++channel) {
    require(actual[channel] != 0 && actual[(silenceBlock * coincidentQuantum - 1) * channels + channel] != 0,
            "The input or delayed tail was absent from channel " + std::to_string(channel + 1));
  }
  require(std::all_of(actual.begin() + silenceBlock * coincidentQuantum * channels, actual.end(),
                      [](double value) { return value == 0; }),
          "The entire post-tail suffix must be silent");

  const auto late = stockCoincidentRender(media, switchBlock + 1);
  require(firstDifference(late) / channels == (switchBlock + delayBlocks) * coincidentQuantum,
          "A one-block-late route must first differ at the first delayed sample of the coincident block");
}
