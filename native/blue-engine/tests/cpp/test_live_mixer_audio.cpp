#include "live_mixer_capture.h"

#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cstdint>
#include <cstring>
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
  edits[1] = publish({{1, MixerSendOffset}, {}});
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

  const auto endFrame = receipt.sampleFrame + 441000;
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
  const auto block = [&](uint64_t frame, double expectedLeft, double expectedRight) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Stock reactivation performance stopped");
    const auto applied = mixer->completeBlock(true);
    const auto *pcm = Loader::csoundGetSpout(cs.get());
    for (size_t sample = 0; sample < quantum; ++sample) {
      require(pcm[sample * 2] == expectedLeft && pcm[sample * 2 + 1] == expectedRight,
              "Consumed the wrong PCM or control after a reactivation");
    }
    return applied;
  };

  // The stock processor performs at its real 64-sample quantum. The release
  // clock skips forward between cases to exercise >128 grants without a
  // wall-clock soak; LiveMixerTailTests covers the actual 10-second PCM.
  uint64_t frame = 0;
  block(frame, 0.375, -0.125);
  for (size_t iteration = 0; iteration < 140; ++iteration) {
    const double previous = gain;
    const double desired = iteration % 2 == 0 ? 2 : 1;
    const auto remove = submit({{}});
    frame += quantum;
    gain = desired;
    require(block(frame, 0.25 + 0.125 * previous, -0.125) == remove.requestId &&
            mixer->inspect(remove).outcome == MixerOutcome::Applied, "The detached owner failed to drain");
    ++audible;
    require(gain == desired, "The tail overwrote current desired control input");
    if (iteration % 2 == 0) {
      frame += 441024;
      block(frame, 0.25, -0.125);
    }
    const auto restore = submit({{0}});
    frame += iteration % 2 == 0 ? quantum : 441024;
    require(block(frame, 0.375 * desired, -0.125 * desired) == restore.requestId,
            "The restored processor did not apply on the intended block");
    const auto receipt = mixer->inspect(restore);
    require(receipt.outcome == MixerOutcome::Applied && receipt.sampleFrame == frame &&
            receipt.audibleRevision == ++audible, "Lost reactivation receipt");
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
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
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
  const auto render = [&](double left, double right) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Scoped fixture stopped unexpectedly");
    mixer->completeBlock(true);
    const auto *samples = Loader::csoundGetSpout(cs.get());
    for (size_t sample = 0; sample < quantum; ++sample) {
      if (samples[sample * 2] != left || samples[sample * 2 + 1] != right)
        throw std::runtime_error("Scoped controls differ at frame " + std::to_string(frame + sample) +
                                 ", expected " + std::to_string(left) + "," + std::to_string(right) +
                                 ", got " + std::to_string(samples[sample * 2]) + "," +
                                 std::to_string(samples[sample * 2 + 1]));
    }
    frame += quantum;
  };

  constexpr double originalB = 10.0 / 128;
  render(5.0 / 128, originalB);
  require(mixer->status().flags & MixerScopedControls, "Native string reservation failed");
  const MixerRevisionFence initial{"scoped", 23, 1, 0, 1};
  require(mixer->writeControl({initial, 1, "fixture-a-file", true, "invalid"}).outcome ==
              MixerOutcome::Unsupported,
          "A string write crossed to the other effect");
  require(mixer->writeControl({initial, 0, "fixture-a-file", true, "abc"}).outcome ==
              MixerOutcome::Pending, "An active admitted file alias did not accept its write");
  render(7.0 / 128, originalB);
  const MixerRevisionFence numeric{"scoped", 23, 2, 0, 2};
  require(mixer->writeControl({numeric, 0, "fixture-a-level", false, "", 0.5}).outcome ==
              MixerOutcome::Pending, "An active numeric alias did not accept its write");
  render(19.0 / 128, originalB);

  const MixerRevisionFence move{"scoped", 23, 3, 0, 10};
  require(mixer->prepare({move, {{1}, {0}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({move, 0, "fixture-a-file", true, "voice.wav"}).outcome ==
              MixerOutcome::Prepared &&
          mixer->publish(move).outcome == MixerOutcome::Pending,
          "Could not attach the new file value and cross-strip move in one revision");
  render(originalB, 25.0 / 128);

  const MixerRevisionFence remove{"scoped", 23, 4, 1, 11};
  require(mixer->prepare({remove, {{1}, {}}}).outcome == MixerOutcome::Prepared &&
          mixer->publish(remove).outcome == MixerOutcome::Pending, "Could not detach the string owner");
  // A queued old-live write at the same boundary must never change the frozen
  // value of the owner that is about to drain.
  const MixerRevisionFence competing{"scoped", 23, 5, 1, 11};
  require(mixer->writeControl({competing, 0, "fixture-a-file", true, "obsolete"}).outcome ==
              MixerOutcome::Pending, "Could not stage the competing write");
  render(originalB, 41.0 / 128);
  const MixerRevisionFence detached{"scoped", 23, 6, 2, 12};
  require(mixer->writeControl({detached, 0, "fixture-a-file", true, "ignored"}).outcome ==
              MixerOutcome::Unsupported, "Detached file alter escaped the owner fence");
  require(mixer->writeControl({competing, 0, "fixture-a-level", false, "", 0.75}).outcome ==
              MixerOutcome::StaleBase, "An old numeric write was accepted after removal");
  render(originalB, 41.0 / 128);

  const MixerRevisionFence restore{"scoped", 23, 7, 2, 13};
  require(mixer->prepare({restore, {{1}, {0}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({restore, 0, "fixture-a-file", true, "defg.wav"}).outcome ==
              MixerOutcome::Prepared &&
          mixer->writeControl({restore, 0, "fixture-a-level", false, "", 0.25}).outcome ==
              MixerOutcome::Prepared &&
          mixer->publish(restore).outcome == MixerOutcome::Pending,
          "Prepared restore could not stage its current string and numeric controls");
  render(originalB, 16.0 / 128);
  clearLiveMixerHost(cs.get());
}

} // namespace

void checkCoincidentMixerAudio();

int main(int argc, char **argv) {
  if (!Loader::initialize() || !Loader::scoreHostApi() || !Loader::csoundGetSpout) {
    std::cerr << "Stock double-precision Csound 7.0 SDK and runtime are required\n";
    return 77;
  }
  try {
    if (argc == 2 && std::string_view(argv[1]) == "--tail") {
      if (!Loader::csoundCompileCSD)
        return 77;
      checkLiveMixerTail();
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
