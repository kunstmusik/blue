#include "live_mixer_capture.h"

#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <iterator>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

namespace {

using namespace blue;
using Loader = CsoundLoader;
constexpr size_t quantum = 64;
constexpr size_t channels = 2;
constexpr char score[] = "i1 0 -1\ni2 0 -1\ni100 0 -1\nf0 z";

void require(bool condition, const std::string &message) {
  if (!condition)
    throw std::runtime_error(message);
}

std::string fixture(const char *name) {
  std::ifstream file(std::string(BLUE_LIVE_MIXER_FIXTURES) + "/" + name);
  require(file.good(), "Could not read live mixer reference fixture");
  return {std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>()};
}

void replace(std::string &orchestra, std::string_view marker, uint64_t value) {
  size_t position = 0;
  const auto text = std::to_string(value);
  while ((position = orchestra.find(marker, position)) != std::string::npos) {
    orchestra.replace(position, marker.size(), text);
    position += text.size();
  }
}

std::vector<double> reference(const std::string &source, size_t frames,
                              const std::array<uint64_t, 5> &edits, bool wrongTap) {
  std::string orchestra = source + fixture("reorder-reference.orc");
  const char *markers[] = {"@MOVE@", "@REMOVE@", "@RESTORE_TAIL@", "@CROSS@", "@RESTORE_ORDER@"};
  for (size_t i = 0; i < edits.size(); ++i)
    replace(orchestra, markers[i], edits[i]);
  replace(orchestra, "@WRONG_TAP@", wrongTap ? 1 : 0);
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs != nullptr && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          Loader::csoundCompileOrc(cs.get(), orchestra.c_str(), 0) == 0,
          "Could not compile the independent stock Csound reference");
  Loader::csoundEventString(cs.get(), score, 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start the independent stock reference");
  std::vector<double> pcm(frames * channels);
  for (size_t frame = 0; frame < frames; frame += quantum) {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Unexpected standalone render length");
    std::copy_n(Loader::csoundGetSpout(cs.get()), quantum * channels,
                pcm.data() + frame * channels);
  }
  return pcm;
}

void checkLiveMixerAudio() {
  const auto source = fixture("reorder-source.orc");
  const auto orchestra = source + fixture("reorder-dispatch.orc");

  CsoundEngine engine;
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -d -m0 -b128 -B512"), engine.getLastError());
  require(engine.compileOrc(orchestra), engine.getLastError());
  require(engine.readScore(score), engine.getLastError());
  require(engine.observeMaster(64 * 2048), "Could not arm the master observation");
  require(engine.start(), engine.getLastError());
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto observed = engine.mixerRevisionStatus();
    return observed.flags & MixerReady ? std::optional(observed) : std::nullopt;
  });

  require((status.flags & MixerCold) == 0, "Unqualified cold profiles must stay disabled");
  uint64_t nextRequest = 1;
  uint64_t audible = 0;
  const auto publish = [&](MixerChains chains, std::vector<MixerColdDescriptor> cold = {}) {
    std::this_thread::sleep_for(std::chrono::milliseconds(12));
    const MixerRevisionFence fence{"fixture", status.engineGeneration, nextRequest, audible, nextRequest};
    ++nextRequest;
    const auto prepared = engine.prepareMixerRevision({fence, std::move(chains), std::move(cold)});
    require(prepared.outcome == MixerOutcome::Prepared, "Could not prepare live mixer: " + prepared.detail);
    const auto queued = engine.publishMixerRevision(fence);
    require(queued.outcome == MixerOutcome::Pending || queued.outcome == MixerOutcome::Applied,
            "Could not publish the live mixer change");
    const auto receipt = test::waitForMixerReceipt(engine, fence);
    require(receipt.outcome == MixerOutcome::Applied && receipt.audibleRevision == audible + 1 &&
            receipt.order == 0 && receipt.sampleFrame % quantum == 0, "Bad applied mixer receipt");
    audible = receipt.audibleRevision;
    return receipt.sampleFrame;
  };

  std::array<uint64_t, 5> edits{};
  edits[0] = publish({{1, 0, MixerSendOffset}, {}});
  edits[1] = publish({{1, MixerBypassFlag, MixerSendOffset}, {}});
  edits[2] = publish({{1, 0, MixerSendOffset}, {}});
  edits[3] = publish({{0, MixerSendOffset}, {1}});
  edits[4] = publish({{0, MixerSendOffset, 1}, {}});
  const MixerRevisionFence coldFence{"fixture", status.engineGeneration, 100, audible, 100};
  const std::string coldSource = "opcode ColdCross, aa, aa\naL, aR xin\nxout aL, aR\nendop\n";
  const auto declined = engine.prepareMixerRevision({coldFence, {{0, MixerSendOffset, 1}, {3}},
                                                      {{3, true, "ColdCross", coldSource}}});
  require(declined.outcome == MixerOutcome::Unsupported && declined.audibleRevision == audible &&
          engine.isRunning(), "Unqualified cold insert disrupted the sounding graph");
  std::this_thread::sleep_for(std::chrono::milliseconds(24));
  engine.stop();

  const auto captured = engine.readMaster(0, 0);
  require(captured.closed && !captured.overflow && captured.samples.size() / channels > edits.back(),
          "Master capture missed an applied edit");
  size_t editIndex = 0;
  for (const auto &receipt : captured.receipts) {
    if (receipt.identity == 0)
      continue;
    require(editIndex < edits.size() && receipt.identity == editIndex + 1 &&
            receipt.frame == edits[editIndex] && receipt.order == 0,
            "Master receipt disagrees with publication");
    ++editIndex;
  }
  require(editIndex == edits.size(), "Master capture missed a mixer receipt");

  const auto frames = captured.samples.size() / channels;
  const auto expected = reference(source, frames, edits, false);
  const auto difference = std::mismatch(expected.begin(), expected.end(), captured.samples.begin());
  if (difference.first != expected.end()) {
    const auto sample = static_cast<size_t>(difference.first - expected.begin());
    std::cerr << "First numeric PCM difference at frame " << sample / 2 << ", channel "
              << sample % 2 << ", expected=" << *difference.first
              << ", actual=" << *difference.second << '\n';
  }
  require(std::memcmp(expected.data(), captured.samples.data(), expected.size() * sizeof(double)) == 0,
          "The host-driven mixer differs from the independent flat reference");

  const auto wrong = reference(source, frames, edits, true);
  require(wrong != expected, "Wrong send tap negative control did not change audible samples");


}

std::vector<double> renderTail(const std::string &source, size_t frames,
                               uint64_t applied, uint64_t mutation) {
  auto csd = fixture("remove-tail.csd");
  const auto sourcePosition = csd.find("@SOURCE@");
  require(sourcePosition != std::string::npos, "Missing independent tail source marker");
  csd.replace(sourcePosition, 8, source);
  replace(csd, "@REMOVE@", applied);
  replace(csd, "@MUTATION@", mutation);
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundCompileCSD(cs.get(), csd.c_str(), 1, 0) == 0 &&
          Loader::csoundStart(cs.get()) == 0, "Could not start independent tail CSD");
  std::vector<double> pcm(frames * channels);
  for (size_t frame = 0; frame < frames; frame += quantum) {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Standalone tail stopped early");
    std::copy_n(Loader::csoundGetSpout(cs.get()), quantum * channels,
                pcm.data() + frame * channels);
  }
  return pcm;
}

void checkLiveMixerTail() {
  auto source = fixture("reorder-source.orc");
  // The released echo keeps repeating at exact unit feedback through the cap.
  const auto referenceCoefficient = source.find("aWetL * 0.75");
  require(referenceCoefficient != std::string::npos, "Missing reference feedback gain");
  source.replace(referenceCoefficient, std::string_view("aWetL * 0.75").size(), "aWetL");
  const auto rightCoefficient = source.find("aWetR * 0.625");
  require(rightCoefficient != std::string::npos, "Missing right feedback gain");
  source.replace(rightCoefficient, std::string_view("aWetR * 0.625").size(), "aWetR");

  CsoundEngine engine;
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -b128 -B512 -d -m0"), engine.getLastError());
  require(engine.compileOrc(source + fixture("reorder-dispatch.orc")), engine.getLastError());
  require(engine.readScore(score), engine.getLastError());
  require(engine.observeMaster(64 * 8192), "Could not arm tail audio capture");
  require(engine.start(), engine.getLastError());
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto current = engine.mixerRevisionStatus();
    return current.flags & MixerReady ? std::optional(current) : std::nullopt;
  });
  std::this_thread::sleep_for(std::chrono::milliseconds(25));
  const MixerRevisionFence fence{"fixture", status.engineGeneration, 1, 0, 1};
  require(engine.prepareMixerRevision({fence, {{MixerSendOffset, 1}, {}}}).outcome == MixerOutcome::Prepared,
          "Could not prepare the tail revision");
  engine.publishMixerRevision(fence);
  const auto receipt = test::waitForMixerReceipt(engine, fence);
  require(receipt.outcome == MixerOutcome::Applied && receipt.sampleFrame > 0, "No audible tail edit");

  const auto endFrame = receipt.sampleFrame + 441;
  test::waitForMixer([&]() -> std::optional<uint64_t> {
    const auto frame = static_cast<uint64_t>(engine.getStateSnapshot().sampleFrames);
    return frame > endFrame + 1024 ? std::optional(frame) : std::nullopt;
  }, std::chrono::seconds(20));
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  const auto frames = capture.samples.size() / channels;
  require(capture.closed && !capture.overflow && frames > endFrame, "Capture missed the tail expiry");
  const auto expected = renderTail(source, frames, receipt.sampleFrame, 0);
  require(std::memcmp(expected.data(), capture.samples.data(), expected.size() * sizeof(double)) == 0,
          "The full drain differs from the independent 44.1 kHz sample-fade reference");
  require(renderTail(source, frames, receipt.sampleFrame, 1) != expected &&
          renderTail(source, frames, receipt.sampleFrame, 2) != expected,
          "An early-cut or duplicate-tail negative control failed");
}

void checkWarmReactivation() {
  const auto orc = fixture("reactivation.orc");
  MixerStartup startup;
  require(readMixerStartup(orc, startup) == MixerStartupResult::Valid && startup.historyFree[0],
          "Could not admit the known history-free processor");
  auto mixer = std::make_unique<MixerRevisionPublication>(13, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodeCount = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodeCount) &&
          Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile the stock reactivation fixture");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start the stock reactivation fixture");

  void *channel = nullptr;
  require(Loader::csoundGetChannelPtr(cs.get(), &channel, "shape-gain",
                                      csound::CSOUND_CONTROL_CHANNEL | csound::CSOUND_INPUT_CHANNEL) == 0 &&
          channel, "No live binding for the history-free processor");
  auto &gain = *static_cast<double *>(channel);
  require(mixer->start(44100, [&](const auto &) { return &gain; }), "Could not bind the test port");

  uint64_t nextRequest = 1, audible = 0;
  const auto submit = [&](MixerChains chains) {
    const MixerRevisionFence fence{"repeat", 13, nextRequest, audible, nextRequest};
    ++nextRequest;
    require(mixer->prepare({fence, std::move(chains)}).outcome == MixerOutcome::Prepared &&
            mixer->publish(fence).outcome == MixerOutcome::Pending, "Warm edit was not prepared");
    return fence;
  };
  const auto block = [&](uint64_t frame, double expectedLeft, double expectedRight, int direction = 0) {
    mixer->beginBlock(frame);
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Stock reactivation performance stopped");
    const auto applied = mixer->completeBlock(true);
    const auto *pcm = Loader::csoundGetSpout(cs.get());
    for (size_t sample = 0; sample < quantum; ++sample) {
      const double weight = direction == 0 ? 1 : (direction == 1 ? sample : 440 - sample) / 440.0;
      require(pcm[sample * 2] == 0.25 + (expectedLeft - 0.25) * weight &&
              pcm[sample * 2 + 1] == -0.125 + (expectedRight + 0.125) * weight,
              "Consumed the wrong PCM or control after a reactivation");
    }
    return applied;
  };

  // The stock processor performs at its real 64-sample quantum. The release
  // clock skips forward between cases to exercise >128 grants without a
  // wall-clock soak; LiveMixerTailTests covers the actual 10 ms PCM.
  uint64_t frame = 0;
  block(frame, 0.375, -0.125);
  for (size_t iteration = 0; iteration < 140; ++iteration) {
    const double previous = gain;
    const double desired = iteration % 2 == 0 ? 2 : 1;
    const auto remove = submit({{}});
    frame += quantum;
    gain = desired;
    require(block(frame, 0.375 * previous, -0.125 * previous, -1) == remove.requestId &&
            mixer->inspect(remove).outcome == MixerOutcome::Applied, "The detached owner failed to drain");
    ++audible;
    require(gain == desired, "The tail overwrote current desired control input");
    if (iteration % 2 == 0) {
      frame += 448;
      block(frame, 0.25, -0.125);
    }
    const auto restore = submit({{0}});
    frame += iteration % 2 == 0 ? quantum : 448;
    require(block(frame, 0.375 * desired, -0.125 * desired, 1) == restore.requestId,
            "The restored processor did not apply on the intended block");
    const auto receipt = mixer->inspect(restore);
    require(receipt.outcome == MixerOutcome::Applied && receipt.sampleFrame == frame &&
            receipt.audibleRevision == ++audible, "Lost reactivation receipt");
    frame += 448;
    block(frame, 0.375 * desired, -0.125 * desired);
  }
  clearLiveMixerHost(cs.get());
}

void checkScopedMixerControls() {
  const auto source = fixture("scoped-controls.orc");
  MixerStartup startup;
  require(readMixerStartup(source, startup) == MixerStartupResult::Valid,
          "Could not read scoped mixer startup metadata");
  auto mixer = std::make_unique<MixerRevisionPublication>(23, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodeCount = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodeCount) &&
          Loader::csoundCompileOrc(cs.get(), source.c_str(), 0) == 0,
          "Could not compile the stock string and numeric controls");
  Loader::csoundEventString(cs.get(), "i100 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start the scoped fixture");
  require(mixer->start(44100, [&](const auto &name) -> double * {
      void *port = nullptr;
      constexpr auto kind = csound::CSOUND_CONTROL_CHANNEL | csound::CSOUND_INPUT_CHANNEL;
      return Loader::csoundGetChannelPtr(cs.get(), &port, name.c_str(), kind) == 0
                 ? static_cast<double *>(port) : nullptr;
    }, [&](const auto &name) {
      return reserveMixerString(cs.get(), name);
    }), "Could not prepare the independent stock owner ports");

  uint64_t frame = 0;
  const auto render = [&](double left, double right, int relative = -1) {
    mixer->beginBlock(frame);
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Scoped fixture stopped unexpectedly");
    mixer->completeBlock(true);
    const auto *samples = Loader::csoundGetSpout(cs.get());
    for (size_t sample = 0; sample < quantum; ++sample) {
      const double weight = relative == -1 ? 1 : relative == -2 ? sample / 440.0 : (440 - relative - sample) / 440.0;
      const auto expected = 0.25 + (right - 0.25) * weight;
      if (samples[sample * 2] != left || samples[sample * 2 + 1] != expected)
        throw std::runtime_error("Scoped controls differ at frame " + std::to_string(frame + sample) +
                                 ", expected " + std::to_string(left) + "," + std::to_string(right) +
                                 ", got " + std::to_string(samples[sample * 2]) + "," +
                                 std::to_string(samples[sample * 2 + 1]));
    }
    frame += quantum;
  };

  constexpr double originalB = 10.0 / 128;
  render(6.0 / 128, originalB);
  require(mixer->status().flags & MixerScopedControls, "Native string reservation failed");
  const MixerRevisionFence initial{"scoped", 23, 1, 0, 1};
  require(mixer->writeControl({initial, 1, "fixture-a-file", true, "invalid"}).outcome ==
              MixerOutcome::Unsupported,
          "A string write crossed to the other effect");
  require(mixer->writeControl({initial, 0, "fixture-a-file", true, "abc"}).outcome ==
              MixerOutcome::Pending, "An active admitted file alias did not accept its write");
  render(8.0 / 128, originalB);
  const MixerRevisionFence numeric{"scoped", 23, 2, 0, 2};
  require(mixer->writeControl({numeric, 0, "fixture-a-level", false, "", 0.5}).outcome ==
              MixerOutcome::Pending, "An active numeric alias did not accept its write");
  render(23.0 / 128, originalB);

  const MixerRevisionFence queuedLevel{"scoped", 23, 3, 0, 3};
  const MixerRevisionFence queuedFile{"scoped", 23, 4, 0, 4};
  require(mixer->writeControl({queuedLevel, 1, "fixture-b-level", false, "", 0.5}).outcome ==
              MixerOutcome::Pending &&
          mixer->writeControl({queuedFile, 1, "fixture-b-file", true, "abc"}).outcome ==
              MixerOutcome::Pending,
          "Could not queue an independent owner's controls ahead of its move");
  const MixerRevisionFence move{"scoped", 23, 5, 0, 10};
  require(mixer->prepare({move, {{1}, {0}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({move, 0, "fixture-a-file", true, "voice.wav"}).outcome ==
              MixerOutcome::Prepared &&
          mixer->publish(move).outcome == MixerOutcome::Pending,
          "Could not attach the new file value and cross-strip move in one revision");
  render(18.0 / 128, 29.0 / 128);
  constexpr double movedB = 19.0 / 128;
  render(movedB, 29.0 / 128);

  const auto file = reserveMixerString(cs.get(), "fixture-a-file");
  require(static_cast<bool>(file), "Could not read the native file control after the mixer block");
  const auto checkScoreValues = [&](double level, std::string_view value) {
    int32_t channelError = 0;
    require(Loader::csoundGetControlChannel(cs.get(), "fixture-a-level", &channelError) == level &&
            channelError == 0 && std::string_view(*file.data) == value,
            "The mixer overwrote the values set by a later stock Score instrument");
  };
  Loader::csoundEventString(cs.get(), "i101 0 0.001 0.75 \"new.wav\"", 0);
  render(movedB, 29.0 / 128);
  checkScoreValues(0.75, "new.wav");

  const MixerRevisionFence remove{"scoped", 23, 6, 1, 11};
  require(mixer->prepare({remove, {{1}, {MixerBypassFlag}}}).outcome == MixerOutcome::Prepared &&
          mixer->publish(remove).outcome == MixerOutcome::Pending, "Could not detach the string owner");
  // A queued old-live write at the same boundary must never change the frozen
  // value of the owner that is about to drain.
  const MixerRevisionFence competing{"scoped", 23, 7, 1, 11};
  require(mixer->writeControl({competing, 0, "fixture-a-file", true, "obsolete"}).outcome ==
              MixerOutcome::Pending, "Could not stage the competing write");
  render(movedB, 29.0 / 128, 0);
  checkScoreValues(0.75, "new.wav");
  const MixerRevisionFence detached{"scoped", 23, 8, 2, 12};
  require(mixer->writeControl({detached, 0, "fixture-a-file", true, "ignored"}).outcome ==
              MixerOutcome::Unsupported, "Detached file alter escaped the owner fence");
  require(mixer->writeControl({competing, 0, "fixture-a-level", false, "", 0.75}).outcome ==
              MixerOutcome::StaleBase, "An old numeric write was accepted after removal");
  Loader::csoundEventString(cs.get(), "i101 0 0.001 1 \"later.wav\"", 0);
  render(movedB, 29.0 / 128, 64);
  checkScoreValues(1, "later.wav");
  Loader::csoundEventString(cs.get(), "i2 0 0.001", 0);
  render(movedB, 29.0 / 128, 128);
  checkScoreValues(0.75, "later.wav");

  frame += 448;
  render(movedB, 0.25);
  const MixerRevisionFence restore{"scoped", 23, 9, 2, 13};
  require(mixer->prepare({restore, {{1}, {0}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({restore, 0, "fixture-a-file", true, "defg.wav"}).outcome ==
              MixerOutcome::Prepared &&
          mixer->writeControl({restore, 0, "fixture-a-level", false, "", 0.25}).outcome ==
              MixerOutcome::Prepared &&
          mixer->publish(restore).outcome == MixerOutcome::Pending,
          "Prepared restore could not stage its current string and numeric controls");
  render(movedB, 18.0 / 128, -2);
  frame += 448;
  render(movedB, 18.0 / 128);
  clearLiveMixerHost(cs.get());
}

std::string repeatedStartupMacroCalls() {
  // Each panner-style call is small, but together they exceed the work
  // budget of a single cold edit. They all write only instrument locals.
  std::string orchestra = "\n#define BLUE_REPEAT_PANNER(POS'LEFT'RIGHT) #\n;" + std::string(1024, '.') +
      "\n$LEFT = sqrt(1 - $POS)\n$RIGHT = sqrt($POS)\n#\ninstr 9\n";
  for (unsigned call = 0; call < 300; ++call)
    orchestra += "$BLUE_REPEAT_PANNER(0.5'kLeft'kRight)\n";
  return orchestra + "endin\n#undef BLUE_REPEAT_PANNER\n";
}

struct Samples {
  std::filesystem::path directory = std::filesystem::temp_directory_path() /
      ("blue-live-mixer-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
  Samples() {
    require(std::filesystem::create_directory(directory), "Could not create mixer sample fixture");
  }
  Samples(const Samples &) = delete;
  Samples &operator=(const Samples &) = delete;
  void removeChecked() {
    const auto removed = std::filesystem::remove_all(directory);
    directory.clear();
    require(removed == 4, "Incomplete reader fixture cleanup");
  }
  ~Samples() {
    if (directory.empty())
      return;
    std::error_code ignored;
    std::filesystem::remove_all(directory, ignored);
  }
  void write(const char *name, unsigned frames, unsigned char high = 0x20, unsigned char low = 0x20) const {
    // Mono signed 16-bit PCM at 48 kHz with a single-byte RIFF size.
    require(frames > 0 && frames <= 109, "Unsupported mixer sample length");
    const unsigned char header[]{'R','I','F','F',static_cast<unsigned char>(36 + 2 * frames),0,0,0,
        'W','A','V','E','f','m','t',' ',16,0,0,0,1,0,1,0,0x80,0xbb,0,0,0,0x77,1,0,2,0,16,0,
        'd','a','t','a',static_cast<unsigned char>(2 * frames),0,0,0};
    std::filesystem::create_directory(directory / "Samples");
    std::ofstream file(directory / "Samples" / name, std::ios::binary);
    file.write(reinterpret_cast<const char *>(header), sizeof(header));
    for (unsigned frame = 0; frame < frames; ++frame)
      file.put(0).put(static_cast<char>(frame < frames / 2 ? high : low));
    file.close();
    require(file.good(), "Could not write the mixer sample fixture");
  }
};

void checkColdStockBank(std::string directive = {}, const char *macroOption = nullptr,
                        uint64_t earliestSecondFrame = 0, const std::string &startupSuffix = {}) {
  constexpr size_t captureFrames = 20 * 48000;
  // Two complete pulse periods cover both delay lengths, regardless of the
  // phase at which the processor was added.
  constexpr uint64_t effectFrames = 2 * 17 * quantum;
  Samples samples;
  samples.write("$Room.wav", 8);
  samples.write("$Hall.wav", 16);
  const auto sampleSearch = "--env:SSDIR=\"" + samples.directory.generic_u8string() + "\"";
  CsoundEngine engine;
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"), engine.getLastError());
  require(engine.setOption(sampleSearch), engine.getLastError());
  if (macroOption)
    require(engine.setOption(macroOption), engine.getLastError());
  require(engine.compileOrc(directive + fixture("cold-bank.orc") + startupSuffix), engine.getLastError());
  require(engine.readScore("i1 0 -1\nf0 z"), engine.getLastError());
  // Keep a contiguous capture from frame zero across all negative and
  // positive prepares, even when Csound's compiler takes several seconds.
  require(engine.observeMaster(captureFrames), "Could not arm capture for the cold bank");
  require(engine.start(), engine.getLastError());
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto current = engine.mixerRevisionStatus();
    return current.flags & MixerReady ? std::optional(current) : std::nullopt;
  });
  require((status.flags & (MixerCold | MixerColdControls)) == (MixerCold | MixerColdControls),
          "The same-instance stock bank and its scoped controls were not admitted");
  uint64_t request = 1;
  for (const auto *statement : {"gkProjectGain init 0", "chnset 0, \"external-effect-level\"", "tableiw 0, 0, giProjectTable"}) {
    const auto writer = "#define BLUE_WRITE # " + std::string(statement) + " #\n"
        "opcode ColdSharedWriter, aa, aa\naL, aR xin\n$BLUE_WRITE\n"
        "aD delay aL, 0.00000001\nxout aD, aR\nendop\n#undef BLUE_WRITE\n";
    const MixerRevisionFence fence{"cold", status.engineGeneration, request++, 0, 1};
    const auto declined = engine.prepareMixerRevision({fence, {{0}, {}}, {{0, true, "ColdSharedWriter", writer}}});
    require(declined.outcome == MixerOutcome::Unsupported && engine.mixerRevisionStatus().audibleRevision == 0,
            "A cold initializer was allowed to write shared project state before failing");
  }
  const auto effect = [](uint16_t slot, const std::string &name, double gain, std::string file) {
    const auto level = "gk_" + name + "_0";
    const auto fileName = "gS_" + name + "_0";
    auto definition = "#define BLUE_EFFECT_FACTOR # " + std::to_string(slot + 2) + " #\n"
        "#define BLUE_EFFECT_GAIN(X) # ($X * $BLUE_EFFECT_FACTOR) #\n"
        "#define BLUE_EFFECT_BOTH(X'Y) #\n"
        "; $NO_SUCH_MACRO in a comment\n"
        "aScaledL = $BLUE_EFFECT_GAIN($X)\naScaledR = $BLUE_EFFECT_GAIN($Y)\n#\n"
        "opcode PrivateTaps, aa, aa\naL, aR xin\n"
        "aDelayL delay aL, 0.002\naDelayR delay aR, 0.003\nxout aDelayL, aDelayR\nendop\n"
        "opcode " + name + ", aa, aa\naL, aR xin\n"
        "aTapL, aTapR PrivateTaps aL, aR\n$BLUE_EFFECT_BOTH(aTapL'(aTapR))\n"
        "iFileDuration filelen " + fileName + "\n"
        "iProjectGain table 0, giProjectTable\n"
        "iLiteralLength strlen \"x\\$z\"\n"
        "#undef BLUE_EFFECT_BOTH\n#undef BLUE_EFFECT_GAIN\n#undef BLUE_EFFECT_FACTOR\n"
        "xout aL * gkProjectGain * $BLUE_EFFECT_FACTOR + aScaledL * " + level + " * ($M_PI / 8), "
        "aR * iProjectGain - aScaledR * iFileDuration * sr * (iLiteralLength / 3) / 32\nendop\n";
    return MixerColdDescriptor{slot, true, name, std::move(definition), {{level, gain}},
                               {{fileName, std::move(file)}}};
  };
  const MixerRevisionFence unavailable{"cold", status.engineGeneration, request++, 0, 1};
  const auto absent = engine.prepareMixerRevision(
      {unavailable, {{0}, {}},
       {{0, true, "ColdNeedsPlugin",
         "opcode ColdNeedsPlugin, aa, aa\naL, aR xin\n"
         "aWet BlueUninstalledFixturePlugin aL\nxout aWet, aR\nendop\n"}}, true});
  require((absent.outcome == MixerOutcome::Unsupported || absent.outcome == MixerOutcome::Failed) &&
              absent.failedColdSlot == 0 &&
              absent.detail.find("BlueUninstalledFixturePlugin") != std::string::npos &&
              engine.mixerRevisionStatus().audibleRevision == 0 && engine.isRunning(),
          "A missing plugin had the wrong diagnostic or changed the audible graph: " + absent.detail);
  for (const std::string expression : {"$PROJECT_MACRO", "$M_PI(123)", "$BLUE_UNSAFE_MIXER"}) {
    const std::string source = "opcode ColdMacro, aa, aa\naL, aR xin\n"
        "xout aL * " + expression + ", aR\nendop\n";
    const MixerRevisionFence fence{"cold", status.engineGeneration, request++, 0, 1};
    const auto unsafe = engine.prepareMixerRevision(
        {fence, {{0}, {}}, {{0, true, "ColdMacro", source}}});
    require(unsafe.outcome == MixerOutcome::Unsupported && !unsafe.failedColdSlot &&
                unsafe.detail.find(expression.substr(0, expression.find('('))) != std::string::npos &&
                engine.mixerRevisionStatus().audibleRevision == 0,
            "A project-defined or callable macro bypassed cold source admission");
  }
  for (const auto *directives : {"#undef BLUE_EFFECT_FACTOR\n", "#include \"blue-no-such-orchestra.orc\"\n",
                                  "#define BLUE_EFFECT_FACTOR # $BLUE_EFFECT_FACTOR #\n"}) {
    const MixerRevisionFence fence{"cold", status.engineGeneration, request++, 0, 1};
    const auto declined = engine.prepareMixerRevision({fence, {{0}, {}}, {{0, true, "ColdMacro",
        std::string(directives) + "opcode ColdMacro, aa, aa\naL, aR xin\n"
        "xout aL * $BLUE_EFFECT_FACTOR, aR\nendop\n"}}});
    require(declined.outcome == MixerOutcome::Unsupported && !declined.detail.empty() &&
                engine.mixerRevisionStatus().audibleRevision == 0 && engine.isRunning(),
            "An unsafe macro directive reached the performing orchestra");
  }
  const std::string failing = "#define BLUE_EFFECT_FACTOR # 0.00000001 #\n"
      "opcode ColdFault, aa, aa\naL, aR xin\n"
      "aD delay aL, $BLUE_EFFECT_FACTOR\nxout aD, aR\nendop\n#undef BLUE_EFFECT_FACTOR\n";
  const MixerRevisionFence refuse{"cold", status.engineGeneration, request++, 0, 1};
  const auto failure = engine.prepareMixerRevision(
      {refuse, {{0}, {1}},
       {effect(0, "ColdValidBeforeFailure", 0.25, "Samples/$Room.wav"),
        {1, true, "ColdFault", failing}},
       true});
  const auto refusedStatus = engine.mixerRevisionStatus();
  require(failure.outcome == MixerOutcome::Failed && failure.failedColdSlot == 1 &&
              failure.detail.find("illegal delay time") != std::string::npos &&
              refusedStatus.audibleRevision == 0 && refusedStatus.coldOwned == 0 &&
              refusedStatus.coldReserved == 0,
          "A failed Paste did not identify the failing initializer or preserve the previous mix: " + failure.detail);
  const auto duplicateRefusal = engine.inspectMixerRevision(refuse);
  require(duplicateRefusal.failedColdSlot == 1 && duplicateRefusal.detail == failure.detail,
          "Receipt inspection lost the failing cold owner");

  const MixerRevisionFence willCancel{"cold", status.engineGeneration, request++, 0, 2};
  const auto reservation = engine.prepareMixerRevision(
      {willCancel, {{0}, {}}, {effect(0, "ColdCancelledBeforePublish", 0.25, "Samples/$Room.wav")}});
  require(reservation.outcome == MixerOutcome::Prepared &&
              engine.mixerRevisionStatus().coldReserved == 1,
          "Could not reserve the cold effect before cancelling it");
  const auto cancelled = engine.cancelMixerRevision(willCancel);
  require(cancelled.outcome == MixerOutcome::Cancelled &&
              engine.publishMixerRevision(willCancel).outcome == MixerOutcome::Cancelled &&
              engine.mixerRevisionStatus().coldReserved == 0 &&
              engine.mixerRevisionStatus().audibleRevision == 0,
          "Cancelled cold DSP reservation was retained or published");

  const MixerRevisionFence first{"cold", status.engineGeneration, request++, 0, 8};
  const auto one = engine.prepareMixerRevision({first, {{0}, {}}, {effect(0, "FreshFilter", 0.5, "Samples/$Room.wav")}});
  require(one.outcome == MixerOutcome::Prepared, "Could not prepare the first cold effect: " + one.detail);
  engine.publishMixerRevision(first);
  const auto firstReceipt = test::waitForMixerReceipt(engine, first);
  require(firstReceipt.outcome == MixerOutcome::Applied && firstReceipt.audibleRevision == 1 &&
              firstReceipt.order == 0 && firstReceipt.sampleFrame > 0 &&
              firstReceipt.sampleFrame % quantum == 0,
          "No valid first cold effect audio receipt");
  const auto performThrough = [&](uint64_t frame) {
    test::waitForMixer([&]() -> std::optional<bool> {
      const auto state = engine.getStateSnapshot();
      require(state.running, "Cold-bank performance ended before frame " + std::to_string(frame));
      return state.sampleFrames >= static_cast<int64_t>(frame) ? std::optional(true) : std::nullopt;
    });
  };
  performThrough(std::max(firstReceipt.sampleFrame + effectFrames, earliestSecondFrame));
  // Leave FreshFilter running across both failures. The continuous reference
  // below permits only the two successful insertions, including their tails.
  const auto refuseWhilePlaying = [&](uint64_t desired, MixerColdDescriptor processor, std::string_view diagnostic) {
    const MixerRevisionFence fence{"cold", status.engineGeneration, request++, 1, desired};
    const auto declined = engine.prepareMixerRevision({fence, {{0}, {1}}, {std::move(processor)}, true});
    require(declined.outcome == MixerOutcome::Failed && declined.failedColdSlot == 1 &&
                declined.detail.find(diagnostic) != std::string::npos && declined.audibleRevision == 1,
            "Expected cold preparation failure for " + std::string(diagnostic) + ": " + declined.detail);
    // Explicitly abandon the failed attempt. A late publish must still see
    // the terminal error and cannot apply a partially prepared processor.
    const auto rollback = engine.cancelMixerRevision(fence);
    const auto late = engine.publishMixerRevision(fence);
    require(rollback.outcome == MixerOutcome::Failed && late.outcome == MixerOutcome::Failed &&
                late.failedColdSlot == 1 && late.detail == declined.detail,
            "Cancellation or late publication lost the failed processor receipt");
    const auto current = engine.mixerRevisionStatus();
    require(current.audibleRevision == 1 && current.lastApplied.requestId == first.requestId &&
                current.activeChains == MixerChains{{0}, {}} && current.coldOwned == 1 &&
                current.coldReserved == 0,
            "Refusal changed the confirmed processor or retained a reservation");
    performThrough(current.currentFrame + effectFrames);
  };
  // A distinct definition avoids reusing the negative cache from startup.
  refuseWhilePlaying(9, {1, true, "ColdCompileFault",
                         "opcode ColdCompileFault, aa, aa\naL, aR xin\n"
                         "aWet BlueAbsentInsertPlugin aL\nxout aWet, aR\nendop\n"},
                     "BlueAbsentInsertPlugin");
  refuseWhilePlaying(11, {1, true, "ColdInitFault",
                          "opcode ColdInitFault, aa, aa\naL, aR xin\n"
                          "aWet delay aR, 0.00000002\nxout aL, aWet\nendop\n"},
                     "illegal delay time");

  const MixerRevisionFence collision{"cold", status.engineGeneration, request++, 1, 13};
  const auto rejected = engine.prepareMixerRevision({collision, {{0}, {1}}, {effect(1, "FreshFilter", 0.75, "Samples/$Hall.wav")}});
  require(rejected.outcome == MixerOutcome::Unsupported && engine.mixerRevisionStatus().audibleRevision == 1,
          "The duplicate effect was allowed to claim an existing owner's control aliases");

  const MixerRevisionFence second{"cold", status.engineGeneration, request++, 1, 14};
  const auto two = engine.prepareMixerRevision({second, {{0}, {1}}, {effect(1, "CopyFilter", 0.75, "Samples/$Hall.wav")}});
  require(two.outcome == MixerOutcome::Prepared, "Could not prepare the independent duplicate: " + two.detail);
  engine.publishMixerRevision(second);
  const auto secondReceipt = test::waitForMixerReceipt(engine, second);
  require(secondReceipt.outcome == MixerOutcome::Applied && secondReceipt.audibleRevision == 2 &&
              secondReceipt.order == 0 && secondReceipt.sampleFrame % quantum == 0 &&
              secondReceipt.sampleFrame >= firstReceipt.sampleFrame + effectFrames &&
              secondReceipt.sampleFrame >= earliestSecondFrame,
          "No valid independent duplicate effect audio receipt");
  require(engine.mixerRevisionStatus().coldOwned == 2, "The two cold effects share ownership");

  performThrough(secondReceipt.sampleFrame + effectFrames);
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow,
          "Cold-bank master capture was incomplete or overran after " +
              std::to_string(capture.nextBlock * quantum) + " frames (second Add at " +
              std::to_string(secondReceipt.sampleFrame) + ")");
  require(capture.frame == 0 && capture.samples.size() == capture.nextBlock * quantum * channels &&
              capture.samples.size() / channels >= secondReceipt.sampleFrame + effectFrames,
          "Cold-bank master capture missed startup or post-Add audio");
  const std::array applied{firstReceipt, secondReceipt};
  size_t appliedIndex = 0;
  for (const auto &observed : capture.receipts) {
    if (!observed.identity)
      continue;
    require(appliedIndex < applied.size() && observed.identity == applied[appliedIndex].requestId &&
                observed.frame == applied[appliedIndex].sampleFrame && observed.order == applied[appliedIndex].order,
            "Cold-bank master observed an unexpected edit or mismatched audio receipt");
    ++appliedIndex;
  }
  require(appliedIndex == applied.size(), "Cold-bank master missed an applied audio receipt");
  auto source = directive + fixture("cold-bank-reference.orc");
  replace(source, "@FIRST@", firstReceipt.sampleFrame);
  replace(source, "@SECOND@", secondReceipt.sampleFrame);
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> reference(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  const std::string csd = "<CsoundSynthesizer>\n<CsOptions>\n-n -d -m0\n" +
      sampleSearch + "\n" + (macroOption ? macroOption : "") + "\n</CsOptions>\n<CsInstruments>\n" +
      source + "\n</CsInstruments>\n<CsScore>\ni1 0 -1\nf0 z\n</CsScore>\n</CsoundSynthesizer>\n";
  require(reference && Loader::csoundCompileCSD &&
          Loader::csoundCompileCSD(reference.get(), csd.c_str(), 1, 0) == 0,
          "Could not compile the independent cold effect CSD");
  require(Loader::csoundStart(reference.get()) == 0, "Could not start the independent cold reference");
  for (size_t sample = 0; sample < capture.samples.size(); sample += quantum * channels) {
    require(Loader::csoundPerformKsmps(reference.get()) == 0, "Reference stopped before the compared interval");
    const auto expected = Loader::csoundGetSpout(reference.get());
    require(std::memcmp(expected, capture.samples.data() + sample, quantum * channels * sizeof(double)) == 0,
            "The independent cold effect reference differs at or after frame " + std::to_string(sample / 2));
  }
}

void checkUnverifiedProjectMacros() {
  // The Csound 7.0 preprocessor limits the length of the include token.
  // Pass the fixture directory through the instance's search path.
  const std::string include = "#include \"cold-bank-macro-override.orc\"\n";
  const auto includeSearch = "--env:INCDIR=\"" +
      std::filesystem::path(BLUE_LIVE_MIXER_FIXTURES).generic_u8string() + "\"";
  const std::string conditional =
      "#define BLUE_USE_OVERRIDE #1#\n#ifdef BLUE_USE_OVERRIDE\n#define M_PI #0.75#\n#end\n";
  for (const auto &directive : {include, conditional}) {
    const auto orchestra = directive + fixture("cold-bank.orc") +
        "\ninstr 9\naSilence = 0\naMacro = $M_PI / 8\noutc aSilence, aMacro\nendin\n";
    CsoundEngine engine;
    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"), engine.getLastError());
    require(engine.setOption(includeSearch), engine.getLastError());
    require(engine.compileOrc(orchestra), engine.getLastError());
    require(engine.readScore("i1 0 -1\ni9 0 -1\nf0 z"), engine.getLastError());
    require(engine.observeMaster(48000 * 6), "Could not arm the macro refusal observation");
    require(engine.start(), engine.getLastError());
    const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
      const auto current = engine.mixerRevisionStatus();
      return current.flags & MixerReady ? std::optional(current) : std::nullopt;
    });
    const MixerRevisionFence unverified{"project-macro", status.engineGeneration, 1, 0, 1};
    const auto refused = engine.prepareMixerRevision({unverified, {{0}, {}}, {{0, true, "ColdUnverified",
        "opcode ColdUnverified, aa, aa\naL, aR xin\nxout aL * $M_PI, aR\nendop\n"}}});
    require(refused.outcome == MixerOutcome::Unsupported &&
                refused.detail.find("$M_PI") != std::string::npos && engine.isRunning() &&
                engine.mixerRevisionStatus().audibleRevision == 0,
            "An unverified project macro was substituted or stopped the prior mix");
    const MixerRevisionFence known{"project-macro", status.engineGeneration, 2, 0, 2};
    const auto literal = engine.prepareMixerRevision({known, {{0}, {}}, {{0, true, "ColdKnown",
        "opcode ColdKnown, aa, aa\naL, aR xin\nxout aL, aR\nendop\n"}}});
    require(literal.outcome == MixerOutcome::Prepared, "The unrelated literal Add was refused: " + literal.detail);
    engine.publishMixerRevision(known);
    const auto applied = test::waitForMixerReceipt(engine, known);
    require(applied.outcome == MixerOutcome::Applied, "The unrelated literal Add did not apply");
    engine.stop();
    const auto capture = engine.readMaster(0, 0);
    require(capture.closed && !capture.overflow && capture.frame == 0 &&
                capture.samples.size() / channels >= applied.sampleFrame + quantum,
            "The unverified project macro check missed live audio");
    for (size_t offset = 0; offset < capture.samples.size(); offset += channels) {
      const auto pulse = (offset / channels / quantum + 1) % 17;
      const double left = (pulse == 1 || pulse == 2) ? 0.125 : 0;
      const double right = ((pulse == 8 || pulse == 9) ? 0.25 : 0) + 0.75 / 8;
      require(capture.samples[offset] == left && capture.samples[offset + 1] == right,
              "The stock project's macro or the preceding mix changed after a refusal");
    }
  }
}

// A stale 64-frame output block must not pass as a repeating sample.
constexpr size_t secondReaderPeriod = 96;

void exerciseColdSampleReader(const Samples &samples, bool instrument) {
  const std::string source = R"(
sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
blueMixerCold0@global:Opcode = create(opcoderef("abs"))
;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
;@blue-live-mixer-instr-v1
gaBlueMixerColdIn1_0 init 0
gaBlueMixerColdIn2_0 init 0
gaBlueMixerColdOut1_0 init 0
gaBlueMixerColdOut2_0 init 0
instr +blueMixerColdRunner0
endin
blueMixerColdDef0:InstrDef init nstrnum("blueMixerColdRunner0")
blueMixerColdInstr0@global:Instr = create(blueMixerColdDef0)
iBlueMixerColdReady0 init blueMixerColdInstr0
instr +blueMixerColdCleanup0
  xtratim 0
  delete blueMixerColdInstr0
  blueMixerColdReleased 0
endin
instr 1
  iRegistered blueMixerBind
  aLeft = 0.5
  aRight = 0.375
  kStatus = 0
  kCount blueMixerCount 0
  if kCount > 0 then
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, 0
    if kEntry == -2 then
      aWetL, aWetR perf blueMixerCold0, aLeft, aRight
    elseif kEntry == -)" + std::to_string(MixerMaxColdStages + 2) + R"( then
      gaBlueMixerColdIn1_0 = aLeft
      gaBlueMixerColdIn2_0 = aRight
      kStatus perf blueMixerColdInstr0
      aWetL = gaBlueMixerColdOut1_0
      aWetR = gaBlueMixerColdOut2_0
    elseif kEntry != -1 then
      kStatus = -1
    endif
    if kEntry != -1 then
      aFade blueMixerGain kMode, kElapsed, kGain
      aLeft += (aWetL - aLeft) * aFade
      aRight += (aWetR - aRight) * aFade
    endif
  endif
  outc aLeft, aRight
  if kStatus == 0 then
    kComplete blueMixerEnd
  endif
endin
)";
  CsoundEngine engine;
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"), engine.getLastError());
  require(engine.compileOrc(source), engine.getLastError());
  require(engine.readScore("i1 0 -1\nf0 z"), engine.getLastError());
  require(engine.observeMaster(48000 * 20), "Could not arm reader capture");
  require(engine.start(), engine.getLastError());
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto state = engine.mixerRevisionStatus();
    return state.flags & MixerReady ? std::optional(state) : std::nullopt;
  });
  const auto reader = [&](const std::string &name, const char *file) {
    const auto selector = "gS_" + name + "_0";
    const auto definition = instrument
        ? ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\naSample diskin2 " + selector +
          ", 1, 0, 1\ngaBlueMixerColdOut1 = gaBlueMixerColdIn1 * 0.8 + aSample * 0.1\n"
          "gaBlueMixerColdOut2 = gaBlueMixerColdIn2\n"
        : "opcode " + name + ", aa, aa\naL, aR xin\naSample diskin2 " +
        selector + ", 1, 0, 1\nxout aL * 0.8 + aSample * 0.1, aR\nendop\n";
    const auto path = (samples.directory / "Samples" / file).generic_u8string();
    return MixerColdDescriptor{0, true, name, definition, {}, {{selector, path}}};
  };
  const auto apply = [&](uint64_t revision, MixerChains chains, std::vector<MixerColdDescriptor> cold) {
    const MixerRevisionFence fence{"reader", status.engineGeneration, revision, revision - 1, revision};
    const auto prepared = engine.prepareMixerRevision({fence, std::move(chains), std::move(cold)});
    require(prepared.outcome == MixerOutcome::Prepared, "Reader preparation failed: " + prepared.detail);
    engine.publishMixerRevision(fence);
    const auto receipt = test::waitForMixerReceipt(engine, fence);
    require(receipt.outcome == MixerOutcome::Applied && receipt.audibleRevision == revision &&
            receipt.requestId == revision && receipt.sampleFrame % quantum == 0,
            "Reader edit missing its block receipt");
    return receipt.sampleFrame;
  };
  const auto settle = [&](uint64_t boundary, uint64_t released, uint16_t owned) {
    test::waitForMixer([&]() -> std::optional<bool> {
      require(engine.isRunning(), "Sample reader stopped playback");
      const auto state = engine.mixerRevisionStatus();
      if (state.currentFrame < boundary + 1024 || state.released != released || state.coldOwned != owned)
        return std::nullopt;
      return true;
    });
  };
  settle(0, 0, 0);
  const auto first = apply(1, {{0}}, {reader("FirstReader", "first take.wav")});
  settle(first, 0, 1);
  const auto removed = apply(2, {{}}, {});
  settle(removed, 1, 0);
  const auto second = apply(3, {{0}}, {reader("SecondReader", "second take.wav")});
  settle(second, 1, 1);
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow && capture.frame == 0 &&
          first >= quantum && removed >= first + 1024 && second >= removed + 1024 &&
          capture.samples.size() / channels >= second + 1024, "Incomplete reader capture");
  // A half-period change distinguishes looping from a held sample. Check all 480
  // transition samples as well as the dry gap and the settled loops.
  for (size_t frame = 0; frame < capture.samples.size() / channels; ++frame) {
    const bool high = frame < second ? frame % quantum < quantum / 2
                                     : (frame - second) % secondReaderPeriod < secondReaderPeriod / 2;
    const double sample = frame < second ? (high ? 0.25 : 0.125) : (high ? 0.5 : 0.375);
    const double wet = 0.5 * 0.8 + sample * 0.1;
    const double weight = frame < first ? 0.0 : frame < removed ? std::min(1.0, (frame - first) / 479.0)
        : frame < second ? std::max(0.0, 1.0 - (frame - removed) / 479.0)
                         : std::min(1.0, (frame - second) / 479.0);
    const auto expected = 0.5 + (wet - 0.5) * weight;
    if (!(std::abs(capture.samples[2 * frame] - expected) < 1e-12 && capture.samples[2 * frame + 1] == 0.375))
      throw std::runtime_error("Reader stereo mismatch at frame " + std::to_string(frame));
  }
}

void checkColdSampleReader() {
  Samples samples;
  samples.write("first take.wav", quantum, 0x20, 0x10);
  samples.write("second take.wav", secondReaderPeriod, 0x40, 0x30);
  exerciseColdSampleReader(samples, false);
  exerciseColdSampleReader(samples, true);
  // Both engines have been destroyed. Report locked files on platforms
  // where they block deletion. The destructor covers exceptional exits.
  samples.removeChecked();
}

void checkColdSelectorPublication() {
  const auto source = fixture("cold-bank.orc");
  MixerStartup startup;
  require(readMixerStartup(source, startup) == MixerStartupResult::Valid, "Invalid selector fixture");
  auto mixer = std::make_unique<MixerRevisionPublication>(55, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodeCount = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodeCount) &&
          Loader::csoundCompileOrc(cs.get(), source.c_str(), 0) == 0, "Could not compile selector fixture");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && mixer->start(48000, {}, [&](const auto &name) {
            return reserveMixerString(cs.get(), name);
          }, openStockColdBank(cs.get())), "Could not start selector fixture");

  uint64_t frame = 0;
  const auto render = [&](double left, double right) {
    mixer->beginBlock(frame);
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Selector fixture stopped");
    mixer->completeBlock(true);
    const auto *pcm = Loader::csoundGetSpout(cs.get());
    require(pcm != nullptr, "Missing selector output");
    for (size_t i = 0; i < quantum; ++i) {
      if (pcm[2 * i] != left || pcm[2 * i + 1] != right)
        throw std::runtime_error("Selector/gain mismatch at frame " + std::to_string(frame + i) +
                                 ": " + std::to_string(pcm[2 * i]) + "/" + std::to_string(pcm[2 * i + 1]));
    }
    frame += quantum;
  };
  render(0.125, 0.0);

  // Each site exposes one copy. Equal-length selectors encode a distinct
  // offset from the numeric gain, without opening either file.
  const auto copy = [](uint16_t slot, const std::string &name, double gain) {
    const auto numeric = "gk_" + name + "_0";
    const auto selector = "gS_" + name + "_0";
    const auto definition = "opcode " + name + ", aa, aa\naL, aR xin\n"
        "kOld strcmpk " + selector + ", \"old.wav\"\n"
        "kNew strcmpk " + selector + ", \"new.wav\"\n"
        "kOffset = (kOld == 0 ? 0 : (kNew == 0 ? 0.25 : 0.5))\n"
        "aProbe = " + numeric + " + kOffset\nxout aProbe, aProbe\nendop\n";
    return MixerColdDescriptor{slot, true, name, definition, {{numeric, gain}}, {{selector, "old.wav"}}};
  };
  const MixerChains chains{{7}, {8}};
  const MixerRevisionFence insert{"selector", 55, 1, 0, 1};
  const auto prepared = mixer->prepare({insert, chains, {copy(7, "SelectorA", 0.125), copy(8, "SelectorB", 0.1875)}});
  require(prepared.outcome == MixerOutcome::Prepared, "Selector owners did not prepare: " + prepared.detail);
  require(mixer->publish(insert).outcome == MixerOutcome::Pending, "Selector owners did not publish");
  render(0.125, 0.1875);
  require(mixer->inspect(insert).outcome == MixerOutcome::Applied, "Selector owners were not adopted");

  const auto stage = [&](const MixerRevisionFence &fence, const std::string &label, double gain) {
    require(mixer->prepare({fence, chains}).outcome == MixerOutcome::Prepared &&
            mixer->writeControl({fence, 7, "gS_SelectorA_0", true, label}).outcome == MixerOutcome::Prepared &&
            mixer->writeControl({fence, 7, "gk_SelectorA_0", false, "", gain}).outcome == MixerOutcome::Prepared,
            "Could not stage both retained controls under one fence");
    render(0.125, 0.1875);
    require(mixer->publish(fence).outcome == MixerOutcome::Pending, "Selector edit did not publish");
  };
  const MixerRevisionFence cancel{"selector", 55, 2, 1, 2};
  stage(cancel, "off.wav", 0.03125);
  require(mixer->cancel(cancel).outcome == MixerOutcome::Cancelled, "Selector edit did not cancel");
  render(0.125, 0.1875);

  // Publish the same chain without touching either port. The cancelled
  // pair must not leak into a later adoption that does not overwrite it.
  const MixerRevisionFence retain{"selector", 55, 3, 1, 3};
  require(mixer->prepare({retain, chains}).outcome == MixerOutcome::Prepared &&
          mixer->publish(retain).outcome == MixerOutcome::Pending, "Could not retain both selector owners");
  render(0.125, 0.1875);
  require(mixer->inspect(retain).outcome == MixerOutcome::Applied, "Retained selector owners were not adopted");

  const MixerRevisionFence edit{"selector", 55, 4, 2, 4};
  stage(edit, "new.wav", 0.0625);
  const auto adoption = frame;
  render(0.3125, 0.1875);
  const auto receipt = mixer->inspect(edit);
  require(receipt.outcome == MixerOutcome::Applied && receipt.requestId == edit.requestId &&
          receipt.audibleRevision == 3 && receipt.sampleFrame == adoption,
          "Retained controls did not share the audible publication boundary");
  require(mixer->writeControl({edit, 7, "gS_SelectorA_0", true, "old.wav"}).outcome == MixerOutcome::StaleBase &&
          mixer->writeControl({edit, 7, "gk_SelectorA_0", false, "", 0.125}).outcome == MixerOutcome::StaleBase,
          "A stale selector or numeric write was admitted");
  // The direct queue can consume just one write per block.
  for (int i = 0; i < 2; ++i) render(0.3125, 0.1875);
  clearLiveMixerHost(cs.get());
}

void checkColdStockRestoration() {
  const auto source = fixture("cold-restore.orc");
  MixerStartup startup;
  require(readMixerStartup(source, startup) == MixerStartupResult::Valid, "Invalid cold restore fixture");
  auto mixer = std::make_unique<MixerRevisionPublication>(55, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodeCount = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodeCount) &&
          Loader::csoundCompileOrc(cs.get(), source.c_str(), 0) == 0, "Could not compile cold restore fixture");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && mixer->start(48000, {}, [&](const auto &name) {
            return reserveMixerString(cs.get(), name);
          }, openStockColdBank(cs.get())),
          "Could not start private rack restoration fixture");
  uint64_t frame = 0;
  uint64_t request = 1;
  uint64_t audible = 0;
  const auto block = [&]() {
    mixer->beginBlock(frame);
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Private rack restore fixture stopped");
    mixer->completeBlock(true);
    frame += quantum;
    return Loader::csoundGetSpout(cs.get());
  };
  const auto adopt = [&](MixerChains chains, std::vector<MixerColdDescriptor> definitions = {}) {
    const MixerRevisionFence fence{"restore", 55, request, audible, request};
    ++request;
    const auto prepared = mixer->prepare({fence, std::move(chains), std::move(definitions)});
    require(prepared.outcome == MixerOutcome::Prepared, "Restore did not prepare: " + prepared.detail);
    require(mixer->publish(fence).outcome == MixerOutcome::Pending, "Restore did not publish");
    const auto *samples = block();
    const auto result = mixer->inspect(fence);
    require(result.outcome == MixerOutcome::Applied && result.audibleRevision == ++audible,
            "Restore did not return its applied receipt");
    return samples;
  };

  const std::string definition = "opcode FreshEcho, aa, aa\naL, aR xin\n"
      "iTime = i(gk_FreshEcho_0)\niNameLength strlen gS_FreshEcho_0\n"
      "kNameLength strlenk gS_FreshEcho_0\n"
      "aLeft delay aL, iTime\naRight delay aR, iNameLength * 0.001\n"
      "xout aLeft * gk_FreshEcho_1, aRight * kNameLength / iNameLength\nendop\n";
  for (size_t iteration = 0; iteration < 40; ++iteration) {
    const double *samples = nullptr;
    for (size_t bucket = 0; bucket < 9; ++bucket)
      samples = block();
    require(samples && samples[0] == 0.125 && samples[1] == 0.25,
            "The previously activated processor should contain real delay state before removal");
    samples = adopt({{}});
    require(samples[0] == 0.125 && samples[1] == 0.25, "Removing the effect discarded its ringing state");
    // Fake only the passage of release time. The Csound delay state remains
    // nonzero, so accidentally reusing it without initialization must fail.
    frame += 512;
    samples = block();
    require(samples[0] == 0.125 && samples[1] == 0.25, "An expired effect contributed to the output");
    const auto retired = mixer->status();
    require(retired.released == iteration + 1 && retired.coldOwned == 0,
            "Cold ownership did not retire at the sample cutoff");

    require(!mixer->findColdControl("gk_FreshEcho_0"), "A retired cold automation alias remained active");
    const auto delay = iteration % 2 == 0 ? 0.004 : 0.0039;
    const auto file = iteration % 2 == 0 ? "abc" : "xy";
    samples = adopt({{7}}, {{7, true, "FreshEcho", definition,
                             {{"gk_FreshEcho_0", delay}, {"gk_FreshEcho_1", 1}},
                             {{"gS_FreshEcho_0", file}}}});
    const auto *port = mixer->findColdControl("gk_FreshEcho_0");
    require(port && *port == delay, "A recycled rack did not expose its newly initialized numeric alias");
    for (size_t sample = 0; sample < quantum * channels; ++sample) {
      const auto dry = sample % 2 ? 0.25 : 0.125;
      require(samples[sample] == dry - dry * ((sample / 2) / 479.0),
              "A post-expiry restoration reused old delay state");
    }
    const auto restored = mixer->status();
    require(restored.activeChains == MixerChains{{7}} && restored.coldOwned == 1 &&
            restored.residentOwners == 2 && restored.highWater == 1,
            "Restoring one logical owner did not recycle one physical stock rack");
  }

  for (size_t bucket = 0; bucket < 9; ++bucket)
    block();
  auto control = MixerRevisionFence{"restore", 55, request++, audible, 99};
  require(mixer->writeControl({control, 7, "gk_FreshEcho_1", false, "", 0.5}).outcome == MixerOutcome::Pending,
          "The current cold owner rejected its numeric widget value");
  auto *samples = block();
  require(samples[0] == 0.0625 && samples[1] == 0.25, "Numeric values did not reach the cold processor");
  control.requestId = request++;
  require(mixer->writeControl({control, 7, "gS_FreshEcho_0", true, "test.wav"}).outcome == MixerOutcome::Pending,
          "The current cold owner rejected its file widget value");
  samples = block();
  require(samples[0] == 0.0625 && samples[1] == 1.0, "File values did not reach the cold processor");

  control.requestId = request++;
  require(mixer->writeControl({control, 7, "gS_FreshEcho_0", true, "obsolete.wav"}).outcome == MixerOutcome::Pending,
          "Could not queue a competing file widget value");
  samples = adopt({{MixerBypassFlag | 7}});
  require(samples[0] == 0.0625 && samples[1] == 1.0, "The cold tail did not hold its last audible values");
  require(mixer->writeControl({control, 7, "gS_FreshEcho_0", true, "obsolete.wav"}).outcome == MixerOutcome::StaleBase,
          "A stale write was delivered to the cold tail");

  frame += 512;
  const MixerRevisionFence restore{"restore", 55, request++, audible, 100};
  require(mixer->prepare({restore, {{7}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({restore, 7, "gk_FreshEcho_1", false, "", 0.25}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({restore, 7, "gS_FreshEcho_0", true, "xy"}).outcome == MixerOutcome::Prepared &&
          mixer->publish(restore).outcome == MixerOutcome::Pending,
          "Could not stage current cold widget values under the Undo fence");
  samples = block();
  require(mixer->inspect(restore).outcome == MixerOutcome::Applied && samples[0] == 0.125 && samples[1] == 0.25,
          "Re-enable did not start at dry input");
  frame += 512;
  samples = block();
  require(samples[0] == 0.03125 && samples[1] == 0.25, "Bypass lost delay state or restored the wrong controls");
  clearLiveMixerHost(cs.get());
}

void checkColdScoreAutomation(bool instrument) {
  constexpr uint64_t rate = 48000;
  CsoundEngine engine;
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"),
          engine.getLastError());
  // Ordinary Score has no runtime host marker, tempo map or launch grid.
  const auto orchestra = fixture(instrument ? "cold-instrument-bank.orc" : "cold-bank.orc");
  require(engine.compileOrc(orchestra) && engine.readScore("i1 0 -1\nf0 z") &&
              engine.observeMaster(10 * rate) && engine.start(), engine.getLastError());
  const auto through = [&](uint64_t frame) {
    return test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
      const auto current = engine.mixerRevisionStatus();
      require(engine.isRunning(), "Stock Score ended before the automation measurement");
      return (current.flags & MixerReady) && current.currentFrame >= frame
          ? std::optional(current) : std::nullopt;
    });
  };
  const auto status = through(rate / 8);
  const std::string level = "gk_InsertedGain_0";
  // The instrument bank supplies steady audio. Give the opcode bank a steady
  // probe too, so its sparse dry pulses cannot hide an incorrect first block.
  const std::string definition = instrument
      ? ";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n"
        "gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * gk_InsertedGain_0\n"
        "gaBlueMixerColdOut2 = gaBlueMixerColdIn2\n"
      : "opcode InsertedGain, aa, aa\naL, aR xin\n"
        "aProbe = 0.125 * gk_InsertedGain_0\nxout aProbe, aR\nendop\n";
  const MixerColdDescriptor gain{0, true, "InsertedGain", definition, {{level, 0.875}}, {}};
  const MixerChains chains = instrument ? MixerChains{{0}} : MixerChains{{0}, {}};
  const auto store = engine.getAutomationStore();
  const auto stage = [&](const MixerRevisionFence &fence, double start, double end) {
    require(store->createAutomations({
                {level, AutomationCurve::LINEAR, {{0, start}, {10, end}}, true, "-1"}}) ==
                AutomationPrepareError::Ok,
            "Could not stage the ordinary Score curve");
    const auto prepared = engine.prepareMixerRevision({fence, chains, {gain}});
    require(prepared.outcome == MixerOutcome::Prepared,
            "Could not prepare the stock Score gain: " + prepared.detail);
    const auto held = through(engine.mixerRevisionStatus().currentFrame + 8 * quantum);
    require(held.audibleRevision == 0 && held.coldReserved == 1 && held.coldOwned == 0 &&
                engine.inspectMixerRevision(fence).outcome == MixerOutcome::Prepared,
            "An unpublished gain did not remain prepared across processing blocks");
    return held.currentFrame;
  };

  const MixerRevisionFence cancelled{"seconds", status.engineGeneration, 1, 0, 1};
  stage(cancelled, 0.75, 0.625);
  require(engine.cancelMixerRevision(cancelled).outcome == MixerOutcome::Cancelled &&
              store->deleteAutomation(level) && store->listAutomations().empty() &&
              engine.publishMixerRevision(cancelled).outcome == MixerOutcome::Cancelled &&
              engine.mixerRevisionStatus().coldReserved == 0 && engine.mixerRevisionStatus().coldOwned == 0,
          "Cancelled gain retained a reservation, automation or publication");
  through(engine.mixerRevisionStatus().currentFrame + 4 * quantum);

  const MixerRevisionFence insert{"seconds", status.engineGeneration, 2, 0, 2};
  const auto lastPrepared = stage(insert, 0.125, 0.75);
  engine.publishMixerRevision(insert);
  const auto applied = test::waitForMixerReceipt(engine, insert);
  require(applied.outcome == MixerOutcome::Applied && applied.audibleRevision == 1 &&
              applied.sampleFrame > lastPrepared && applied.sampleFrame % quantum == 0 && applied.order == 0,
          "No matching mid-ramp Score adoption frame");
  const MixerRevisionFence manual{"seconds", status.engineGeneration, 3, 1, 3};
  const auto conflict = engine.writeScopedMixerControl({manual, 0, level, false, "", 0.5});
  require(conflict.outcome == MixerOutcome::Unsupported &&
              conflict.detail.find("automation") != std::string::npos,
          "The adopted automated control did not reject a competing manual write: " + conflict.detail);
  const auto end = engine.mixerRevisionStatus().currentFrame + 32 * quantum;
  through(end);
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow && capture.frame == 0 &&
              capture.samples.size() / channels >= end && end > applied.sampleFrame + quantum,
          "Stock Score capture missed the adoption or subsequent ramp");
  size_t edits = 0;
  for (const auto &receipt : capture.receipts) {
    if (!receipt.identity)
      continue;
    require(receipt.identity == insert.requestId && receipt.frame == applied.sampleFrame &&
                receipt.order == applied.order, "Unexpected stock Score revision in the audio stream");
    ++edits;
  }
  require(edits == 1, "Expected exactly one gain adoption in the stock Score capture");
  // Both fixtures route the insert directly at admission. Compute elapsed
  // seconds independently at each k boundary, including the first wet block.
  for (size_t frame = 0; frame < end; ++frame) {
    const auto block = frame / quantum;
    const auto pulse = (block + 1) % 17;
    const double dry = instrument || pulse == 1 || pulse == 2 ? 0.125 : 0;
    const double right = instrument || pulse == 8 || pulse == 9 ? 0.25 : 0;
    const double seconds = static_cast<double>(block * quantum) / rate;
    const double left = frame < applied.sampleFrame ? dry : 0.125 * (0.125 + seconds / 16);
    if (!(std::abs(capture.samples[frame * channels] - left) < 1e-14 &&
          capture.samples[frame * channels + 1] == right))
      throw std::runtime_error("Stock Score automation differs at frame " + std::to_string(frame) +
                               " (adopted at " + std::to_string(applied.sampleFrame) + ")");
  }
}

void checkColdScoreGainMode() {
  static constexpr uint64_t rate = 48000;
  constexpr double manual = 0.9375;
  CsoundEngine engine;
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"),
          engine.getLastError());
  // The recycling fixture normally monitors only the left return. Listen to
  // both outputs and mark each held input block so restarting i1 is observable.
  auto orchestra = fixture("cold-instrument-bank.orc");
  const std::string left = "aLeft = gaBlueMixerColdOut1_0";
  const std::string right = "aRight = 0.25";
  const auto output = orchestra.find(left);
  require(output != std::string::npos && orchestra.find(right) != std::string::npos,
          "Missing held stereo fixture routing");
  orchestra.insert(output + left.size(), "\n        aRight = gaBlueMixerColdOut2_0");
  orchestra.replace(orchestra.find(right), right.size(),
                    "kBlock init 0\n  kBlock += 1\n  aRight = 0.25 + kBlock / 65536");
  require(engine.compileOrc(orchestra) && engine.readScore("i1 0 -1\nf0 z") &&
              engine.observeMaster(10 * rate) && engine.start(), engine.getLastError());
  const auto through = [&](uint64_t frame) {
    return test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
      const auto current = engine.mixerRevisionStatus();
      require(engine.isRunning(), "Score stopped during paired gain automation");
      return (current.flags & MixerReady) && current.currentFrame >= frame
          ? std::optional(current) : std::nullopt;
    });
  };
  const auto startup = through(rate / 8);
  const auto pass = engine.getStateSnapshot().passId;
  const std::string level = "gk_ModeGain_0", mode = "gk_ModeGain_1";
  // Direct automation remembers the preceding audible block. For a manual
  // target, use the native ten-millisecond fade as a sample interpolation weight.
  const std::string body = R"(;@blue-live-mixer-instr-v1
;@blue-live-mixer-body
kFrom init 0
kTarget init 0
kElapsed init 0
if gk_ModeGain_1 == 1 then
  kFrom = gk_ModeGain_0
  kElapsed = 0
  aLevel = kFrom
else
  if kElapsed > 0 && kTarget != gk_ModeGain_0 then
    kFrom = kTarget
    kElapsed = 0
  endif
  if kElapsed == 0 then
    kTarget = gk_ModeGain_0
  endif
  aWeight blueMixerGain 2, kElapsed, 0
  aLevel = kFrom + (kTarget - kFrom) * aWeight
  kElapsed += ksmps
endif
; Disjoint ranges let the capture expose even a single split block.
; Without this check, automatic mode with the old fixed level could
; sound like a legal extension of the manual interval.
if (gk_ModeGain_1 == 1 && gk_ModeGain_0 > 0.75) || (gk_ModeGain_1 == 0 && gk_ModeGain_0 != 0.9375) then
  aLevel = -1
endif
gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * aLevel
gaBlueMixerColdOut2 = gaBlueMixerColdIn2 * aLevel
)";
  const MixerColdDescriptor gain{0, true, "ModeGain", body, {{level, 0}, {mode, 0}}, {}};
  const auto store = engine.getAutomationStore();
  const AutomationBatchEntry curve{level, AutomationCurve::LINEAR, {{0, 0.125}, {10, 0.75}}, true, "-1"};
  const AutomationBatchEntry automatic{mode, AutomationCurve::LINEAR, {{0, 1}}, true, "-1"};
  const AutomationBatchEntry fixed{level, AutomationCurve::LINEAR, {{0, manual}}, true, "-1"};
  const AutomationBatchEntry released{mode, AutomationCurve::LINEAR, {{0, 0}}, true, "-1"};
  require(store->createAutomations({curve, automatic}) == AutomationPrepareError::Ok,
          "Could not create the gain and mode pair");
  const auto original = store->getList();
  const MixerRevisionFence insert{"paired", startup.engineGeneration, 1, 0, 1};
  const auto prepared = engine.prepareMixerRevision({insert, {{0}}, {gain}});
  require(prepared.outcome == MixerOutcome::Prepared, "Gain mode preparation failed: " + prepared.detail);
  engine.publishMixerRevision(insert);
  const auto applied = test::waitForMixerReceipt(engine, insert);
  require(applied.outcome == MixerOutcome::Applied && applied.sampleFrame > startup.currentFrame &&
              applied.sampleFrame % quantum == 0, "Missing paired gain admission");
  through(applied.sampleFrame + 16 * quantum);
  auto missing = released;
  missing.channelName = "gk_ModeGain_missing";
  require(store->updateAutomations({fixed, missing}) == AutomationPrepareError::NotFound &&
              store->getList() == original, "Rejected mode update changed the gain definitions");

  // The writer acknowledges publication, not adoption. Bracket each update
  // with completed blocks, then find the actual transition in the capture.
  const auto releaseAfter = through(engine.mixerRevisionStatus().currentFrame + 16 * quantum).currentFrame;
  require(store->updateAutomations({fixed, released}) == AutomationPrepareError::Ok,
          "Could not release the curve to a manual gain");
  const auto releaseBy = engine.mixerRevisionStatus().currentFrame + 2 * quantum;
  const auto restoreAfter = through(releaseBy + 32 * quantum).currentFrame;
  require(store->updateAutomations({curve, automatic}) == AutomationPrepareError::Ok,
          "Could not restore paired automation");
  const auto restoreBy = engine.mixerRevisionStatus().currentFrame + 2 * quantum;
  const auto final = through(restoreBy + 32 * quantum);
  require(engine.getStateSnapshot().passId == pass && final.engineGeneration == startup.engineGeneration &&
              final.audibleRevision == 1 && final.activeChains == MixerChains{{0}} &&
              final.coldOwned == 1 && final.released == 0, "Gain mode switched processor or pass");
  const auto restored = store->getList();
  require(restored->automations.size() == 2, "Unexpected gain definition count");
  for (const auto &name : {level, mode}) {
    const auto &first = original->automations.at(name);
    const auto &last = restored->automations.at(name);
    require(last->id == first->id && last->definitionRevision == first->definitionRevision + 2,
            "Gain mode did not update the two original definitions in place");
  }
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow && capture.frame == 0 &&
              capture.samples.size() / channels >= final.currentFrame + quantum,
          "Incomplete paired gain capture");
  size_t admissions = 0;
  for (const auto &receipt : capture.receipts) {
    if (!receipt.identity)
      continue;
    require(receipt.identity == insert.requestId && receipt.frame == applied.sampleFrame &&
                receipt.order == applied.order, "Unexpected revision during gain mode switch");
    ++admissions;
  }
  require(admissions == 1, "Expected only the initial gain admission");

  const auto automated = [](uint64_t frame) {
    return 0.125 + static_cast<double>(frame / quantum * quantum) / (16 * rate);
  };
  auto release = releaseAfter + quantum;
  while (release <= releaseBy && std::abs(capture.samples[release * channels] - 0.125 * automated(release)) < 1e-14)
    release += quantum;
  auto restore = restoreAfter + quantum;
  while (restore <= restoreBy && capture.samples[restore * channels] == 0.125 * manual)
    restore += quantum;
  require(release <= releaseBy && restore <= restoreBy, "Missing measured gain mode boundary");
  const double preceding = automated(release - quantum);
  for (size_t frame = 0; frame < capture.samples.size() / channels; ++frame) {
    double expected = frame < applied.sampleFrame ? 1 : automated(frame);
    if (frame >= release && frame < restore) {
      const double weight = std::min(1.0, (frame - release) / 479.0);
      expected = preceding + (manual - preceding) * weight;
    }
    const double rightInput = 0.25 + (frame / quantum + 1) / 65536.0;
    if (!(std::abs(capture.samples[frame * channels] - 0.125 * expected) < 1e-14 &&
          std::abs(capture.samples[frame * channels + 1] - rightInput * expected) < 1e-14))
      throw std::runtime_error("Paired gain differs at frame " + std::to_string(frame) +
                               " (release " + std::to_string(release) +
                               ", restore " + std::to_string(restore) + ")");
  }
}

void checkColdRuntimeAutomation() {
  CsoundEngine engine;
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"),
          engine.getLastError());
  const auto orchestra = ";@blue-score-host-v1\n" + fixture("cold-bank.orc") +
      "\ninstr 2\n;@blue-score-voice 2\n;@blue-score-end\nendin\n";
  require(engine.compileOrc(orchestra) && engine.readScore("i1 0 -1\nf0 z"), engine.getLastError());
  const auto startup = engine.runtimeScoreStatus({});
  require(startup.readiness == RuntimeScoreReadiness::READY, "Runtime Score fixture is unavailable");
  RuntimeScoreCandidate score;
  const RuntimeScoreOwner session{72, startup.owner.generation};
  score.owner = session;
  score.revision = 1;
  score.endBeat = 64;
  score.tempo = {{0, 60, false}};
  require(engine.publishRuntimeScore(std::move(score)).code == RuntimeScoreResultCode::ADMITTED &&
          engine.controlRuntimeScore({session, 1, 1, RuntimeScoreCommandKind::PLAY, 4}).code ==
              RuntimeScoreResultCode::ADMITTED &&
          engine.observeMaster(64 * 2048) && engine.start(), "Runtime Score did not start at beat four");
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto current = engine.mixerRevisionStatus();
    return current.flags & MixerReady ? std::optional(current) : std::nullopt;
  });
  const std::string level = "gk_ColdAutomated_0";
  const std::string definition = "opcode ColdAutomated, aa, aa\naL, aR xin\n"
      "aConstant = 0.125 * " + level + "\nxout aConstant, aR\nendop\n";
  require(engine.getAutomationStore()->createAutomations({
      {level, AutomationCurve::LINEAR, {{0, 0.125}, {3, 0.125}, {4, 0.75}, {64, 0.75}}, true, "-1"}}) ==
          AutomationPrepareError::Ok, "Could not stage the cold owner's beat automation");
  const MixerRevisionFence fence{"cold-automation", status.engineGeneration, 1, 0, 1};
  const auto result = engine.prepareMixerRevision({fence, {{0}, {}},
      {{0, true, "ColdAutomated", definition, {{level, 0.25}}, {}}}});
  require(result.outcome == MixerOutcome::Prepared, "Could not prepare the automated cold owner: " + result.detail);
  engine.publishMixerRevision(fence);
  const auto applied = test::waitForMixerReceipt(engine, fence);
  require(applied.outcome == MixerOutcome::Applied, "No cold automation adoption receipt");
  std::this_thread::sleep_for(std::chrono::milliseconds(5));
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow && capture.samples.size() / channels >= applied.sampleFrame + quantum,
          "Runtime Score capture missed the automated cold owner");
  for (size_t frame = applied.sampleFrame; frame < capture.samples.size() / channels; ++frame) {
    require(capture.samples[frame * channels] == 0.09375,
            "The cold owner did not start at the adopted project's automation beat");
  }
}

void checkColdStandaloneClipAutomation(bool addAfterStopAll) {
  constexpr uint64_t rate = 48000;
  constexpr uint64_t framesPerBeat = rate / 5; // 300 BPM and the real standalone launch grid.
  CsoundEngine engine;
  require(engine.create() && engine.setOption("-+rtaudio=null -odac -b128 -B256 -d -m0"),
          engine.getLastError());
  require(engine.compileOrc(fixture("standalone-clip-clock.orc")) &&
              engine.readScore("i99 0 -1\nf0 z"),
          engine.getLastError());

  const auto readiness = engine.runtimeScoreClipsStatus({});
  require(readiness.readiness == RuntimeScoreReadiness::READY, "Standalone Clips fixture is unavailable");
  const RuntimeScoreOwner owner{73, readiness.owner.generation};
  const auto candidate = [&](uint64_t revision, RuntimeScoreClip clip) {
    RuntimeScoreCandidate update;
    update.owner = owner;
    update.revision = revision;
    update.expectedAppliedRevision = revision - 1;
    update.tempo = {{0, 300, false}};
    if (revision > 1) update.clipLaunchGrid = {{0, 1}};
    update.clips = {{std::move(clip)}};
    return update;
  };
  const RuntimeScoreClip first{11, 20, true, {{1, 0, 20, {1, 0, 4, 0.25}}}, 0, 1};
  const RuntimeScoreClip second{12, 20, true, {{2, 0, 20, {1, 0, 4, 0.5}}}, 0, 1};
  require(engine.publishRuntimeScore(candidate(1, first)).code == RuntimeScoreResultCode::ADMITTED &&
              engine.observeMaster(20 * rate) && engine.start(),
          engine.getLastError());

  const auto initial = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto mixer = engine.mixerRevisionStatus();
    const auto clips = engine.runtimeScoreClipsStatus(owner);
    return (mixer.flags & MixerReady) && clips.activeCount == 1 && clips.frame >= 2 * framesPerBeat
        ? std::optional(mixer) : std::nullopt;
  });
  const std::string channel = "gk_ClipClock_0";
  const auto definition = "opcode ClipClock, aa, aa\naLeft, aRight xin\n"
      "aLevel = aLeft + " + channel + "\nxout aLevel, aRight\nendop\n";
  require(engine.getAutomationStore()->createAutomations({
              {channel, AutomationCurve::LINEAR, {{0, 0.125}, {64, 4.125}}, true, "-1"}}) ==
              AutomationPrepareError::Ok,
          "Could not stage the standalone mixer's nonflat curve");
  uint64_t request = 0;
  const auto apply = [&](MixerChains chains, std::vector<MixerColdDescriptor> cold = {}) {
    const auto current = ++request;
    const MixerRevisionFence fence{"clips-clock", initial.engineGeneration, current, current - 1, current};
    const auto prepared = engine.prepareMixerRevision({fence, std::move(chains), std::move(cold)});
    require(prepared.outcome == MixerOutcome::Prepared, "Could not prepare a Clips mixer edit: " + prepared.detail);
    engine.publishMixerRevision(fence);
    const auto receipt = test::waitForMixerReceipt(engine, fence);
    require(receipt.outcome == MixerOutcome::Applied && receipt.audibleRevision == current &&
                receipt.sampleFrame % quantum == 0,
            "No matching standalone Clips audio receipt");
    return receipt.sampleFrame;
  };
  const auto renderThrough = [&](uint64_t frame) {
    test::waitForMixer([&]() -> std::optional<bool> {
      require(engine.isRunning(), "Standalone playback ended before a measured block");
      return engine.mixerRevisionStatus().currentFrame >= frame ? std::optional(true) : std::nullopt;
    });
  };
  const auto stopAll = [&] {
    auto stopped = first;
    stopped.stopRevision = 2;
    require(engine.publishRuntimeScore(candidate(2, stopped)).code == RuntimeScoreResultCode::ADMITTED,
            "Could not schedule standalone Stop All");
    test::waitForMixer([&]() -> std::optional<bool> {
      const auto status = engine.runtimeScoreClipsStatus(owner);
      return status.appliedRevision == 2 && status.activeCount == 0 ? std::optional(true) : std::nullopt;
    });
  };
  if (addAfterStopAll) stopAll();

  const auto added = apply({{0}, {}}, {{0, true, "ClipClock", definition, {{channel, 0.125}}, {}}});
  require(added >= 2 * framesPerBeat, "Cold Add did not exercise a mid-performance beat");
  renderThrough(added + 1024);
  const auto moved = apply({{}, {0}});
  require(moved > added, "The retained owner did not move to another mixer position");
  renderThrough(moved + 1024);

  if (!addAfterStopAll) stopAll();
  const auto removed = apply({{}, {MixerBypassFlag}});
  renderThrough(removed + 1024);
  const auto restored = apply({{}, {0}});
  renderThrough(restored + 1024);

  require(engine.publishRuntimeScore(candidate(3, second)).code == RuntimeScoreResultCode::ADMITTED,
          "Could not relaunch after standalone Stop All");
  const auto relaunched = test::waitForMixer([&]() -> std::optional<uint64_t> {
    const auto status = engine.runtimeScoreClipsFeedback(owner);
    if (status.appliedRevision != 3 || status.count != 1 ||
        status.rows[0].state != RuntimeScoreClipFeedbackState::ACTIVE)
      return std::nullopt;
    require(status.rows[0].instanceId == second.instanceId, "The stopped clip was relaunched");
    return status.frame - status.rows[0].phaseFrames;
  });
  require(relaunched > restored && relaunched % framesPerBeat == 0,
          "Relaunch lost the original standalone beat grid");
  renderThrough(relaunched + 1024);
  engine.stop();

  const auto capture = engine.readMaster(0, 0);
  require(capture.closed && !capture.overflow && capture.samples.size() / channels >= relaunched + 1024,
          "Standalone capture missed a Mixer or launch boundary");
  const auto levelAt = [beatFrames = framesPerBeat](uint64_t frame) {
    return 0.125 + static_cast<double>(frame) / beatFrames / 16;
  };
  for (size_t firstFrame = 0; firstFrame < capture.samples.size() / channels; firstFrame += quantum) {
    const auto expected = firstFrame < added ? 0 : levelAt(
        firstFrame >= removed && firstFrame < restored ? removed - quantum : firstFrame);
    for (size_t sample = 0; sample < quantum; ++sample) {
      const auto frame = firstFrame + sample;
      const auto weight = frame < added ? 0.0 : frame < removed ? std::min(1.0, (frame - added) / 479.0)
          : frame < restored ? std::max(0.0, (479.0 - (frame - removed)) / 479.0)
                             : std::min(1.0, (frame - restored) / 479.0);
      const auto actual = capture.samples[(firstFrame + sample) * channels];
      if (std::abs(actual - expected * weight) >= 1e-14)
        throw std::runtime_error("Standalone automation differs at frame " +
            std::to_string(firstFrame + sample) + " (actual " + std::to_string(actual) +
            ", expected " + std::to_string(expected) + ")");
    }
  }
  require(capture.samples[added * channels + 1] == (addAfterStopAll ? 0 : 0.25) &&
              capture.samples[removed * channels + 1] == 0 &&
              capture.samples[restored * channels + 1] == 0 &&
              capture.samples[relaunched * channels + 1] == 0.5,
          "The native audio did not confirm the Clip source, silence and relaunch");
}

void checkWideColdStockBank(bool reusableInstrument) {
  constexpr size_t width = 256;
  constexpr std::string_view last = "256";
  std::string orchestra = R"(sr = 48000
ksmps = 64
nchnls = 256
0dbfs = 1
;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
)";
  std::string body, definition;
  if (reusableInstrument) {
    orchestra += R"(;@blue-live-mixer-instr-v1
gaBlueMixerColdIn256_0 init 0
gaBlueMixerColdOut256_0 init 0
instr +blueMixerColdRunner0
endin
blueMixerColdDef0:InstrDef init nstrnum("blueMixerColdRunner0")
blueMixerColdInstr0@global:Instr = create(blueMixerColdDef0)
iBlueMixerColdStartup init blueMixerColdInstr0
instr +blueMixerColdCleanup0
xtratim 0
delete blueMixerColdInstr0
blueMixerColdReleased 0
endin
)";
    body = R"(  gaBlueMixerColdIn256_0 = aDry
  kStatus perf blueMixerColdInstr0
  aLast = gaBlueMixerColdOut256_0
)";
    definition = R"(;@blue-live-mixer-instr-v1
;@blue-live-mixer-body
gaBlueMixerColdOut256 = 3 * gaBlueMixerColdIn256
)";
  } else {
    orchestra += "blueMixerCold0@global:Opcode = create(opcoderef(\"abs\"))\n";
    std::string signals, inputs;
    for (size_t lane = 1; lane <= width; ++lane) {
      if (lane > 1) {
        signals += ", ";
        inputs += ", ";
      }
      signals += "aWide" + std::to_string(lane);
      inputs += "aDry";
    }
    body = "  " + signals + " perf blueMixerCold0, " + inputs + "\n  aLast = aWide" +
        std::string(last) + "\n";
    const std::string types(width, 'a');
    definition = "opcode WideGain, " + types + ", " + types + "\n" + signals +
        " xin\naWide256 *= 3\nxout " + signals + "\nendop\n";
  }
  orchestra += "instr 1\niRegistered blueMixerBind\naDry = 0.125\naLast = aDry\n"
      "kCount blueMixerCount 0\nif kCount > 0 then\n" + body +
      "endif\noutch 1, aDry, 256, aLast\nkComplete blueMixerEnd\nendin\n";

  CsoundEngine engine;
  require(engine.create(), engine.getLastError());
  require(engine.setOption("-+rtaudio=null -odac -d -m0 -b128 -B256"), engine.getLastError());
  require(engine.compileOrc(orchestra), engine.getLastError());
  require(engine.readScore("i1 0 -1\nf0 z"), engine.getLastError());
  require(engine.observeMaster(32'768), "Could not arm the wide mixer capture");
  require(engine.start(), engine.getLastError());
  const auto status = test::waitForMixer([&]() -> std::optional<MixerRevisionStatus> {
    const auto current = engine.mixerRevisionStatus();
    return current.flags & MixerReady ? std::optional(current) : std::nullopt;
  });
  const MixerRevisionFence fence{"wide-cold", status.engineGeneration, 1, 0, 1};
  const auto prepared = engine.prepareMixerRevision(
      {fence, {{0}}, {{0, true, "WideGain", std::move(definition)}}});
  require(prepared.outcome == MixerOutcome::Prepared, "Could not prepare the wide effect: " + prepared.detail);
  require(engine.publishMixerRevision(fence).outcome == MixerOutcome::Pending, "Could not publish the wide effect");
  const auto receipt = test::waitForMixerReceipt(engine, fence);
  require(receipt.outcome == MixerOutcome::Applied, "The wide effect was not applied");
  engine.stop();
  const auto capture = engine.readMaster(0, 0);
  const auto at = receipt.sampleFrame * width;
  require(at + width <= capture.samples.size() && capture.samples[at] == 0.125 &&
              capture.samples[at + width - 1] == 0.375,
          "The inserted effect did not reach output 256 at the applied frame");
}

void checkStockInstrumentRecycling() {
  const auto orchestra = fixture("cold-instrument-bank.orc");
  MixerStartup startup;
  require(readMixerStartup(orchestra, startup) == MixerStartupResult::Valid && startup.coldInstruments,
          "The reusable instrument fixture needs the generated marker");
  auto mixer = std::make_unique<MixerRevisionPublication>(77, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodeCount = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m2") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodeCount) &&
          Loader::csoundCompileOrc(cs.get(), orchestra.c_str(), 0) == 0,
          "The reusable instrument fixture could not compile");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 &&
          mixer->start(48000, {}, {}, openStockColdBank(cs.get(), mixer.get())),
          "The reusable instrument fixture could not start");

  struct Performance {
    std::atomic<bool> stop{false}, advanceReleaseClock{false};
    std::atomic<uint64_t> observed{0};
    double left = 0, right = 0;
    std::thread thread;
    ~Performance() {
      stop.store(true, std::memory_order_release);
      if (thread.joinable())
        thread.join();
    }
  } performance;
  performance.thread = std::thread([&] {
    uint64_t frame = 0;
    while (!performance.stop.load(std::memory_order_acquire)) {
      if (performance.advanceReleaseClock.exchange(false, std::memory_order_acq_rel))
        frame += 512;
      mixer->beginBlock(frame);
      const bool performed = Loader::csoundPerformKsmps(cs.get()) == 0;
      const auto receipt = mixer->completeBlock(performed);
      if (!performed)
        break;
      if (receipt) {
        const auto *samples = Loader::csoundGetSpout(cs.get());
        performance.left = samples[0];
        performance.right = samples[1];
        performance.observed.store(receipt, std::memory_order_release);
      }
      frame += quantum;
      std::this_thread::sleep_for(std::chrono::microseconds(100));
    }
  });
  test::waitForMixer([&]() -> std::optional<bool> {
    return mixer->status().flags & MixerReady ? std::optional(true) : std::nullopt;
  });
  const auto adopt = [&](uint64_t revision, MixerChains chains, std::vector<MixerColdDescriptor> cold) {
    const MixerRevisionFence fence{"instrument-recycle", 77, revision, revision - 1, revision};
    const auto result = mixer->prepare({fence, std::move(chains), std::move(cold)});
    require(result.outcome == MixerOutcome::Prepared, "Could not prepare the reusable body: " + result.detail);
    require(mixer->publish(fence).outcome == MixerOutcome::Pending, "Could not publish the reusable body");
    test::waitForMixer([&]() -> std::optional<bool> {
      return performance.observed.load(std::memory_order_acquire) == revision ? std::optional(true) : std::nullopt;
    });
    require(mixer->inspect(fence).outcome == MixerOutcome::Applied, "No applied receipt for the reusable body");
  };
  constexpr std::string_view definition = ";@blue-live-mixer-instr-v1\r\n"
      "/* #define IGNORE that text\nopcode also ignored\n*/\n"
      ";@blue-live-mixer-body\r\n"
      "aL = gaBlueMixerColdIn1\naR = gaBlueMixerColdIn2\n"
      "SFile = \"capture#take.wav\" // # never a preprocessor inside a comment\n"
      "iLength strlen SFile\n"
      "gaBlueMixerColdOut2 = aR\n";
  for (uint64_t iteration = 1; iteration <= 160; ++iteration) {
    auto source = std::string(definition) + "gaBlueMixerColdOut1 = aL * iLength * " +
                  std::to_string(iteration) + " / 4096\n";
    adopt(2 * iteration - 1, {{0}}, {{0, true, "StockRack", std::move(source)}});
    require(performance.left == 0.125 * 16 * iteration / 4096 && performance.right == 0.25,
            "The first audible stock block did not use instrument body " + std::to_string(iteration) +
                " (received " + std::to_string(performance.left) + ", " + std::to_string(performance.right) + ')');
    adopt(2 * iteration, {{}}, {});
    performance.advanceReleaseClock.store(true, std::memory_order_release);
    test::waitForMixer([&]() -> std::optional<bool> {
      const auto state = mixer->status();
      return state.released == iteration && state.coldOwned == 0 && state.residentOwners == 1
                 ? std::optional(true) : std::nullopt;
    });
  }

  auto budget = mixer->status().compileBudget;
  require(budget.compilerProgramsUsed == 320 && budget.maxCompilerPrograms >= 320 &&
          budget.compiledSourceBytes > 0 && budget.maxCompiledSourceBytes > budget.compiledSourceBytes,
          "The reusable rack did not report its actual stock compiler cost");
  uint64_t request = 321;
  const auto prepare = [&](const std::string &source) {
    const MixerRevisionFence fence{"instrument-recycle", 77, request++, 320, 321};
    return std::pair(fence, mixer->prepare({fence, {{0}}, {{0, true, "StockRack", source}}, true, true}));
  };
  require(prepare(std::string(definition) + "gk = 1\n").second.outcome == MixerOutcome::Unsupported &&
              mixer->status().compileBudget.compilerProgramsUsed == budget.compilerProgramsUsed,
          "Cold preparation must reject a two-character global before compiling");
  const std::string missing = "opcode StockRack, aa, aa\naL, aR xin\n"
      "aWet MissingMixerPlugin aL\nxout aWet, aR\nendop\n";
  require(prepare(missing).second.outcome == MixerOutcome::Failed, "A missing stock effect unexpectedly ran");
  ++budget.compilerProgramsUsed;
  for (size_t attempt = 0; attempt < 1025; ++attempt)
    require(prepare(missing).second.outcome == MixerOutcome::Failed, "A rejected definition changed classification");
  const auto rejected = mixer->status().compileBudget;
  require(rejected.compilerProgramsUsed == budget.compilerProgramsUsed &&
          rejected.compiledSourceBytes > budget.compiledSourceBytes,
          "Pathological retries consumed more compiler programs or escaped their first compile charge");

  const auto valid = std::string(definition) + "gaBlueMixerColdOut1 = aL * iLength / 16\n";
  const auto badInstrument = std::string(definition) + "aL MissingMixerPlugin aL\n";
  require(prepare(badInstrument).second.outcome == MixerOutcome::Failed,
          "A syntax error in a reusable stock instrument was accepted");
  const auto beforeRecovery = mixer->status().compileBudget.compilerProgramsUsed;
  const auto [recoveredFence, recovered] = prepare(valid);
  require(recovered.outcome == MixerOutcome::Prepared &&
              mixer->status().compileBudget.compilerProgramsUsed == beforeRecovery + 1 &&
              mixer->cancel(recoveredFence).outcome == MixerOutcome::Cancelled,
          "A failed stock instrument parse left an empty template marked as installed");
  for (uint32_t used = mixer->status().compileBudget.compilerProgramsUsed; used + 2 <= budget.maxCompilerPrograms; used += 2) {
    const auto replacement = std::string(definition) + "gaBlueMixerColdOut1 = aL * iLength / " +
                             std::to_string(16 + used) + "\n";
    const auto [fence, prepared] = prepare(replacement);
    require(prepared.outcome == MixerOutcome::Prepared && mixer->cancel(fence).outcome == MixerOutcome::Cancelled,
            "A reserved private template could not be cancelled while the last mix continued");
  }
  const auto exhaustedAt = mixer->status().compileBudget.compilerProgramsUsed;
  const auto capacity = prepare(valid).second;
  require(capacity.outcome == MixerOutcome::Capacity &&
          capacity.capacityReason == MixerCapacityReason::CompilerBudget && capacity.failedColdSlot == 0 &&
          mixer->status().compileBudget.compilerProgramsUsed == exhaustedAt &&
          mixer->status().audibleRevision == 320 && mixer->status().activeChains == MixerChains{{}},
          "Exhausting the actual stock compile budget disturbed the previous mix");
  const MixerRevisionFence retain{"instrument-recycle", 77, request, 320, 322};
  require(mixer->prepare({retain, {{}}}).outcome == MixerOutcome::Prepared &&
          mixer->publish(retain).outcome == MixerOutcome::Pending,
          "A retained mixer revision incorrectly charged exhausted compiler capacity");
  test::waitForMixer([&]() -> std::optional<bool> {
    return mixer->inspect(retain).outcome == MixerOutcome::Applied ? std::optional(true) : std::nullopt;
  });
  require(mixer->status().compileBudget.compilerProgramsUsed == exhaustedAt,
          "Publishing without a cold processor changed compiler resource ownership");
}

} // namespace

void checkCoincidentMixerAudio();
void checkRoutingMixerAudio();
void checkCoincidentRoutingOrchestra();
void checkRetirementMixerAudio();
void checkExactExpiryMixerAudio();
void checkColdRackAudio();

int main(int argc, char **argv) {
  if (!Loader::initialize() || !Loader::scoreHostApi() || !Loader::csoundGetSpout) {
    std::cerr << "A compatible Csound 7 SDK and double-precision Csound 7 runtime are required\n";
    return 77;
  }
  try {
    if (argc == 2 && std::string_view(argv[1]) == "--tail") {
      if (!Loader::csoundCompileCSD)
        return 77;
      checkLiveMixerTail();
    } else if (argc == 2 && std::string_view(argv[1]) == "--retirement") {
      if (!Loader::csoundCompileCSD)
        return 77;
      checkRetirementMixerAudio();
    } else if (argc == 2 && std::string_view(argv[1]) == "--cold-racks") {
      checkColdRackAudio();
    } else if (argc == 2 && std::string_view(argv[1]) == "--cold") {
      checkColdStockBank({}, nullptr, 0, repeatedStartupMacroCalls());
      checkColdStockBank("#define M_PI #2#\n#define BLUE_UNSAFE_MIXER #(2 + 3)#\n", "--omacro:M_PI=3");
      // Keep one case beyond the previous 131,072-frame capture limit.
      checkColdStockBank({}, "--omacro:M_PI=2.5", 3 * 48000);
      checkUnverifiedProjectMacros();
      checkColdStockRestoration();
      checkColdSelectorPublication();
      checkColdSampleReader();
      checkColdScoreAutomation(true);
      checkColdScoreAutomation(false);
      checkColdScoreGainMode();
      checkColdRuntimeAutomation();
      checkColdStandaloneClipAutomation(false);
      checkColdStandaloneClipAutomation(true);
    } else if (argc == 2 && std::string_view(argv[1]) == "--cold-expiry") {
      if (!Loader::csoundCompileCSD)
        return 77;
      checkExactExpiryMixerAudio();
    } else if (argc == 2 && std::string_view(argv[1]) == "--cold-instrument") {
      checkStockInstrumentRecycling();
    } else if (argc == 2 && std::string_view(argv[1]) == "--cold-wide") {
      checkWideColdStockBank(false);
      checkWideColdStockBank(true);
    } else if (argc == 2 && std::string_view(argv[1]) == "--routing") {
      checkRoutingMixerAudio();
      checkCoincidentRoutingOrchestra();
    } else if (argc == 2 && std::string_view(argv[1]) == "--coincident") {
      checkCoincidentMixerAudio();
    } else {
      checkCoincidentMixerAudio();
      checkLiveMixerAudio();
      checkWarmReactivation();
      checkScopedMixerControls();
    }
    return 0;
  } catch (const std::exception &failure) {
    std::cerr << failure.what() << '\n';
    return 1;
  }
}
