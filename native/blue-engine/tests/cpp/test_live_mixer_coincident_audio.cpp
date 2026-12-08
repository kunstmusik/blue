#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"
#include "engine/RuntimeScoreSession.h"

#include <algorithm>
#include <array>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <iterator>
#include <memory>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

namespace {

using namespace blue;
using Loader = CsoundLoader;
using Result = RuntimeScoreSharedResultCode;
using Kind = RuntimeScoreSharedKind;
constexpr unsigned blockSize = 64;
constexpr unsigned rate = 48'000;
constexpr unsigned startFrame = blockSize;
constexpr unsigned editFrame = 2304;
constexpr unsigned capturedFrames = 4096;
constexpr const char *meterKeys[]{
    "bm_meter_peak_0_0", "bm_meter_peak_0_1", "bm_meter_peak_1_0", "bm_meter_peak_1_1",
    "test_send_peak_0", "test_send_peak_1",
    "bm_meter_peak_sub_Return_0", "bm_meter_peak_sub_Return_1",
    "bm_meter_peak_sub_Master_0", "bm_meter_peak_sub_Master_1",
    "bm_meter_rms_0_0", "bm_meter_rms_0_1", "bm_meter_rms_1_0", "bm_meter_rms_1_1",
    "bm_meter_rms_sub_Return_0", "bm_meter_rms_sub_Return_1",
    "bm_meter_rms_sub_Master_0", "bm_meter_rms_sub_Master_1",
};
using Meters = std::array<double, std::size(meterKeys)>;
using Instance = std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)>;
constexpr const char *tapKeys[]{
    "capture-dry-l", "capture-dry-r", "capture-peer-l", "capture-peer-r",
    "capture-send-l", "capture-send-r", "capture-return-l", "capture-return-r",
};

struct Capture {
  std::vector<double> pcm;
  std::array<std::vector<double>, std::size(tapKeys)> taps;
  std::vector<std::array<double, 2>> gates;
  std::vector<Meters> meters;
};

void require(bool passed, const std::string &description) {
  if (!passed)
    throw std::runtime_error(description);
}

std::string load(const char *name) {
  std::ifstream stream(std::string(BLUE_LIVE_MIXER_FIXTURES) + '/' + name);
  require(stream.good(), std::string("Could not open coincident mixer fixture ") + name);
  return {std::istreambuf_iterator<char>(stream), {}};
}

void frameMarker(std::string &text, std::string_view marker, unsigned value) {
  const std::string frame = std::to_string(value);
  for (auto at = text.find(marker); at != std::string::npos; at = text.find(marker, at + frame.size())) {
    text.replace(at, marker.size(), frame);
  }
}

double getChannel(csound::CSOUND *cs, const char *channel) {
  int error = 0;
  const auto value = Loader::csoundGetControlChannel(cs, channel, &error);
  require(!error, std::string("Missing coincident mixer channel ") + channel);
  return value;
}

void capture(csound::CSOUND *cs, Capture &output) {
  const auto *pcm = Loader::csoundGetSpout(cs);
  output.pcm.insert(output.pcm.end(), pcm, pcm + 2 * blockSize);
  for (size_t index = 0; index < std::size(tapKeys); ++index) {
    void *channel = nullptr;
    const auto flags = csound::CSOUND_AUDIO_CHANNEL | csound::CSOUND_OUTPUT_CHANNEL;
    require(Loader::csoundGetChannelPtr(cs, &channel, tapKeys[index], flags) == 0 && channel,
            std::string("Missing coincident mixer tap ") + tapKeys[index]);
    const auto *samples = static_cast<const double *>(channel);
    output.taps[index].insert(output.taps[index].end(), samples, samples + blockSize);
  }
  output.gates.push_back({getChannel(cs, "capture-tap-gate"), getChannel(cs, "capture-dry-gate")});
  auto &meters = output.meters.emplace_back();
  std::transform(std::begin(meterKeys), std::end(meterKeys), meters.begin(),
                 [cs](const char *key) { return getChannel(cs, key); });
}

std::string sourceOrchestra(bool shared) {
  const auto wrap = [shared](int instrument, std::string_view body) {
    auto text = "instr " + std::to_string(instrument) + '\n';
    if (shared) {
      text += "iBlueSharedClock = p2\niBlueSharedDuration = p3\n"
              "p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n";
    }
    text += body;
    if (shared)
      text += "p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\n";
    return text + "endin\n";
  };
  auto source = load("coincident-source.orc");
  if (shared) {
    source += "\n;@blue-score-host-v1\n;@blue-score-clips-v2\n"
              ";@blue-clip-targets 1 2\n;@blue-score-shared-v1\n";
  }
  source += wrap(1, "aLeft = p4\naRight = p4 * -0.5\ngaInputL += aLeft\ngaInputR += aRight\n");
  source += wrap(2, "aPeer oscili 0.03125, 379\ngaPeerL += aPeer\ngaPeerR += aPeer * 0.75\n");
  return source;
}

Instance create() {
  Instance cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0,
          "Could not create the stock coincident mixer instance");
  return cs;
}

Capture stock(unsigned bankFrame, unsigned ownerFrame) {
  auto instrument = load("coincident-reference.orc");
  frameMarker(instrument, "@BANK_FRAME@", bankFrame);
  frameMarker(instrument, "@OWNER_FRAME@", ownerFrame);
  auto cs = create();
  const auto orchestra = sourceOrchestra(false) + instrument;
  require(Loader::csoundCompileOrc(cs.get(), orchestra.c_str(), 0) == 0,
          "Could not compile the flat coincident reference");
  std::ostringstream score;
  score << std::setprecision(17) << "i 100 0 1\n"
        << "i 1 " << double(startFrame) / rate << ' ' << double(editFrame - startFrame) / rate << " 0.125\n"
        << "i 2 " << double(startFrame) / rate << " 0.25\n"
        << "i 1 " << double(editFrame) / rate << " 0.25 -0.1875\nf 0 1\n";
  Loader::csoundEventString(cs.get(), score.str().c_str(), 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start the flat coincident reference");
  Capture captured;
  for (unsigned frame = 0; frame < capturedFrames; frame += blockSize) {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Flat coincident reference ended early");
    capture(cs.get(), captured);
  }
  return captured;
}

Capture hosted() {
  const auto orchestra = sourceOrchestra(true) + load("coincident-mixer.orc");
  MixerStartup startup;
  require(readMixerStartup(orchestra, startup) == MixerStartupResult::Valid,
          "Could not read coincident mixer startup");
  MixerRevisionPublication mixer(1, std::move(startup));
  auto cs = create();
  size_t opcodeCount = 0;
  require(installLiveMixerHost(cs.get(), &mixer, opcodeCount) &&
              compileScoreOrchestra(cs.get(), orchestra) == 0,
          "Could not compile the shared stock mixer performance");
  Loader::csoundEventString(cs.get(), "i 100 0 -1\nf 0 z\n", 0);
  require(Loader::csoundStart(cs.get()) == 0 &&
              mixer.start(rate, [](const std::string &) -> double * { return nullptr; }),
          "Could not start the shared stock mixer performance");
  const RuntimeScoreOwner owner{1, 2};
  RuntimeScoreSession session(owner, rate, blockSize, cs.get(), *Loader::scoreHostApi(),
                              {}, {}, false, true);
  RuntimeScoreSharedCandidate candidate;
  candidate.score = {owner, 1, 0, 1, 0, {{0, 60, false}},
                     {{1, 0, 0.25, {1, 0, 0.25, 0.125}}, {2, 0, 0.25, {2, 0, 0.25}}}, {}};
  candidate.score.clips = std::vector<RuntimeScoreClip>{
      {7, .25, false, {{3, 0, .25, {1, 0, .25, -0.1875}}}, 0, 10}};
  candidate.trackKeys = {10, 20};
  candidate.scoreTrackKeys = {10, 20};
  candidate.scoreOrder = {0, 1};
  std::string error;
  require(session.publishShared(std::move(candidate)).code == Result::READY &&
              session.prepareHost() && session.bindInitialChannels(error),
          "Could not prepare the two tracked source voices");

  Capture captured;
  auto step = [&](uint64_t frame) {
    mixer.beginBlock(frame);
    require(session.boundary() == RuntimeScoreSession::Boundary::Continue,
            "Shared source host stopped before the comparison boundary");
    mixer.prepareControls();
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "The hosted mixer performance stopped");
    session.didPerformBlock();
    const auto applied = mixer.completeBlock(true);
    capture(cs.get(), captured);
    return applied;
  };
  step(0);
  require(session.controlShared({owner, 1, 1, 0, Kind::PLAY}).code == Result::READY,
          "Could not start the tracked Score");
  step(startFrame);
  const auto running = session.sharedSnapshot({owner, 0});
  RuntimeScoreSharedControl handoff{owner, 2, 1, running.runToken, Kind::RESERVE};
  handoff.crossing = RuntimeScoreSharedBeat{double(editFrame - startFrame) / rate, 0};
  handoff.prepared = true;
  handoff.changes = {{10, {RuntimeScoreSharedSourceKind::CLIP, 7}}};
  const auto reserved = session.controlShared(handoff);
  require(reserved.code == Result::RESERVED && reserved.crossing && reserved.crossing->frame == editFrame,
          "Shared source control was not reserved for the measured block");

  const MixerRevisionFence fence{"coincident", 1, 1, 0, 1};
  require(mixer.prepare({fence, {{1, 0, MixerSendOffset}}}).outcome == MixerOutcome::Prepared,
          "Could not prepare the same-block processor move");
  require(getChannel(cs.get(), "bank-applied") == 0,
          "Gate bank was adopted before the requested control block");
  // Soloing the peer closes the edited strip's dry and send gates while its
  // peer, which also feeds the return, keeps that return open.
  Loader::csoundSetControlChannel(cs.get(), "tap-bank-1", 0);
  Loader::csoundSetControlChannel(cs.get(), "dry-bank-1", 0);

  for (unsigned frame = 2 * blockSize; frame < capturedFrames; frame += blockSize) {
    if (frame == editFrame) {
      require(mixer.publish(fence).outcome == MixerOutcome::Pending,
              "Could not publish the prepared mixer move");
      Loader::csoundSetControlChannel(cs.get(), "bank-commit", 1);
    }
    const auto applied = step(frame);
    if (frame == editFrame) {
      const auto mix = mixer.inspect(fence);
      const auto source = session.sharedSnapshot({owner, 0});
      const auto completed = std::find_if(source.results.begin(), source.results.end(),
          [](const auto &record) { return record.identity == 2; });
      require(applied == 1 && mix.outcome == MixerOutcome::Applied && mix.sampleFrame == editFrame &&
                  getChannel(cs.get(), "bank-applied") == 1 && completed != source.results.end() &&
                  completed->code == Result::APPLIED && completed->effective &&
                  completed->effective->frame == editFrame,
              "The order, source handoff and gate bank did not enter the same audio block");
    }
  }

  session.finish();
  discardScoreHost(cs.get());
  return captured;
}

size_t firstDifference(const std::vector<double> &a, const std::vector<double> &b) {
  const auto found = std::mismatch(a.begin(), a.end(), b.begin(), b.end());
  return static_cast<size_t>(found.first - a.begin()) / 2;
}

} // namespace

void checkCoincidentMixerAudio() {
  const auto actual = hosted();
  const auto expected = stock(editFrame, editFrame);
  require(actual.pcm.size() == expected.pcm.size() &&
              std::memcmp(actual.pcm.data(), expected.pcm.data(), actual.pcm.size() * sizeof(double)) == 0,
          "Coincident mixer PCM differs at frame " + std::to_string(firstDifference(actual.pcm, expected.pcm)));
  require(actual.meters == expected.meters,
          "Source, send, return and Master meters differ from the flat coincident reference");
  require(actual.taps == expected.taps,
          "The dry strip, continuing peer, send or return differs from the flat PCM reference");
  require(actual.gates == expected.gates && actual.gates.front() == std::array{1.0, 1.0} &&
              actual.gates[editFrame / blockSize].front() < 1 &&
              actual.gates[editFrame / blockSize + 4] == std::array{0.0, 0.0},
          "The first block and the timed mute/solo ramp use unexpected dry and send gates");
  const auto preRamp = actual.meters[editFrame / blockSize - 1];
  const auto afterRamp = actual.meters[editFrame / blockSize + 4];
  require(preRamp[0] > 0 && preRamp[4] > 0 && afterRamp[0] == 0 &&
              afterRamp[4] == 0 && afterRamp[2] > 0 && afterRamp[6] > 0,
          "Solo ramp did not close both edited routes while the peer and return continued");
  const auto lateGate = stock(editFrame + blockSize, editFrame);
  const auto lateOwner = stock(editFrame, editFrame + blockSize);
  for (const auto *late : {&lateGate, &lateOwner}) {
    const auto mismatch = firstDifference(actual.pcm, late->pcm);
    require(mismatch >= editFrame && mismatch < editFrame + blockSize &&
                late->meters[editFrame / blockSize] != actual.meters[editFrame / blockSize],
            "A one-block-late gate bank or mixer owner did not change the measured boundary");
  }
  require(lateGate.gates[editFrame / blockSize] == std::array{1.0, 1.0} &&
              lateGate.taps[0][editFrame] != actual.taps[0][editFrame] &&
              lateOwner.taps[4][editFrame] != actual.taps[4][editFrame],
          "A one-block delay was not visible at the affected dry or send tap");
}
