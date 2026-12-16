#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"
#include "engine/MixerRevisionPublication.h"

#include <algorithm>
#include <cstring>
#include <fstream>
#include <iomanip>
#include <iterator>
#include <memory>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

namespace {

using namespace blue;
using Loader = CsoundLoader;
using Instance = std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)>;
constexpr size_t blockSize = 64;
constexpr size_t removal = 2 * blockSize;
constexpr size_t firstEcho = 432;
constexpr size_t parked = 2'000'000;
constexpr size_t channelCount = 2;

double gainAfterBlock(double initial, size_t fade) {
  const double increase = (1 - initial) * (double(blockSize) / double(fade - 1));
  return initial + increase;
}

struct Timeline {
  bool resumeInFade;
  size_t rate;
  size_t fade;
  size_t expiry;
  size_t undo;
  size_t redo;
  size_t frames;
  double undoGain;
  double redoGain;

  Timeline(size_t sampleRate, bool restore)
      : resumeInFade(restore), rate(sampleRate), fade(rate / 100), expiry(removal + fade),
        undo(restore ? removal + 4 * blockSize : parked),
        redo(restore ? undo + blockSize : parked),
        frames((expiry / blockSize) * blockSize + 16 * blockSize),
        undoGain(restore ? double(expiry - 1 - undo) / double(fade - 1) : 1),
        redoGain(gainAfterBlock(undoGain, fade)) {}
};

enum class Mutation { None, SilentCut, WrongAnchor, Reset, DoubledTail, DoubledRestore };

void require(bool pass, const std::string &message) {
  if (!pass) throw std::runtime_error(message);
}

std::string load(const char *name) {
  std::ifstream stream(std::string(BLUE_LIVE_MIXER_FIXTURES) + '/' + name);
  require(stream.good(), std::string("Could not open retirement audio fixture ") + name);
  return {std::istreambuf_iterator<char>(stream), {}};
}

void replace(std::string &text, std::string_view key, std::string_view value) {
  for (auto i = text.find(key); i != std::string::npos; i = text.find(key, i + value.size())) {
    text.replace(i, key.size(), value);
  }
}

template <class Value> void number(std::string &text, std::string_view key, Value value) {
  std::ostringstream format;
  format << std::setprecision(17) << value;
  replace(text, key, format.str());
}

std::string source(const Timeline &timeline) {
  auto orc = load("adjacent-tail-source.orc");
  number(orc, "@RATE@", timeline.rate);
  number(orc, "@REMOVE@", removal);
  return orc;
}

Instance create() {
  Instance cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0,
          "Could not create stock Csound for retirement audio");
  return cs;
}

void audioBlock(csound::CSOUND *cs, std::vector<double> &pcm) {
  require(Loader::csoundPerformKsmps(cs) == 0, "Retirement performance ended before the comparison");
  const auto *spout = Loader::csoundGetSpout(cs);
  pcm.insert(pcm.end(), spout, spout + blockSize * channelCount);
}

std::vector<double> stock(const Timeline &timeline, Mutation change = Mutation::None,
                          size_t freshFrame = parked) {
  auto csd = load("adjacent-tail-reference.csd");
  replace(csd, "@SOURCE@", source(timeline));
  number(csd, "@REMOVE@", removal);
  number(csd, "@UNDO@", timeline.undo);
  number(csd, "@REDO@", timeline.redo);
  number(csd, "@UNDO_GAIN@", timeline.undoGain);
  number(csd, "@REDO_GAIN@", timeline.redoGain);
  number(csd, "@FADE_DENOM@", timeline.fade - 1);
  number(csd, "@FIRST_LAST@", timeline.expiry - 1);
  number(csd, "@SECOND_LAST@", timeline.redo + timeline.fade - 1);
  number(csd, "@FRESH_FRAME@", freshFrame);
  number(csd, "@NEGATIVE@", static_cast<unsigned>(change));
  auto cs = create();
  require(Loader::csoundCompileCSD(cs.get(), csd.c_str(), 1, 0) == 0 &&
              Loader::csoundStart(cs.get()) == 0,
          "Could not start independent retirement CSD");
  std::vector<double> pcm;
  pcm.reserve(timeline.frames * channelCount);
  for (size_t frame = 0; frame < timeline.frames; frame += blockSize) audioBlock(cs.get(), pcm);
  return pcm;
}

std::vector<double> native(const Timeline &timeline, bool useCold = false) {
  const auto sourceOrchestra = source(timeline);
  auto dispatcher = load("adjacent-tail-dispatch.orc");
  replace(dispatcher, "@COLD_MARKER@", useCold ? ";@blue-live-mixer-cold-bank-v1" : "");
  const auto orc = sourceOrchestra + dispatcher;
  MixerStartup startup;
  require(readMixerStartup(orc, startup) == MixerStartupResult::Valid,
          "Could not read adjacent tail startup markers");
  MixerRevisionPublication mixer(1, std::move(startup));
  auto cs = create();
  size_t opcodeCount = 0;
  require(installLiveMixerHost(cs.get(), &mixer, opcodeCount) &&
              Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile the stock indexed retirement performance");
  Loader::csoundEventString(cs.get(), "i 1 0 -1\ni 100 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start stock Csound for native retirement");
  auto cold = useCold ? openStockColdBank(cs.get()) : MixerRevisionPublication::PrepareCold{};
  require(!useCold || cold, "Could not open the single-instance cold bank for native retirement");
  require(mixer.start(timeline.rate, {}, {}, std::move(cold)),
          "Could not start the native retirement performance");

  const MixerChains detached = timeline.resumeInFade
      ? MixerChains{{MixerBypassFlag, 2, MixerSendOffset}}
      : MixerChains{{2, MixerSendOffset}};
  const MixerChains reattached{{0, 2, MixerSendOffset}};
  const auto firstPostFadeBlock = (timeline.expiry + blockSize - 1) / blockSize * blockSize;
  const auto freshFrame = firstPostFadeBlock + blockSize;
  uint64_t request = 1;
  uint64_t base = 0;
  const auto prepare = [&](const MixerChains &ordered, std::vector<MixerColdDescriptor> definitions = {}) {
    const MixerRevisionFence fence{"retirement", 1, request, base, request};
    ++request;
    const auto result = mixer.prepare({fence, ordered, std::move(definitions)});
    require(result.outcome == MixerOutcome::Prepared, "Could not prepare a retirement change: " + result.detail);
    return fence;
  };
  const auto queue = [&](const MixerChains &ordered, std::vector<MixerColdDescriptor> definitions = {}) {
    const auto fence = prepare(ordered, std::move(definitions));
    require(mixer.publish(fence).outcome == MixerOutcome::Pending,
            "Could not queue the retirement change");
    return fence;
  };

  std::vector<double> pcm;
  pcm.reserve(timeline.frames * channelCount);
  for (size_t frame = 0; frame < timeline.frames; frame += blockSize) {
    std::optional<MixerRevisionFence> pending;
    if (frame == blockSize) {
      const auto cancelled = prepare(detached);
      require(mixer.cancel(cancelled).outcome == MixerOutcome::Cancelled,
              "Undo did not cancel a prepared removal before publication");
    }
    if (frame == removal || frame == timeline.redo) pending = queue(detached);
    if (frame == timeline.undo) pending = queue(reattached);
    if (!timeline.resumeInFade && frame == firstPostFadeBlock) {
      const MixerRevisionFence fence{"retirement", 1, request, base, request};
      ++request;
      const auto refused = mixer.prepare({fence, reattached});
      require(refused.outcome == MixerOutcome::Unsupported && refused.audibleRevision == base,
              "Undo reused the removed stateful processor");
    }
    if (useCold && frame == freshFrame) {
      const auto first = sourceOrchestra.find("opcode AdjacentA");
      const auto last = sourceOrchestra.find("endop", first) + 5;
      pending = queue(reattached, {{0, true, "AdjacentA", sourceOrchestra.substr(first, last - first)}});
    }

    mixer.beginBlock(frame);
    audioBlock(cs.get(), pcm);
    const auto applied = mixer.completeBlock(true);
    if (!pending) {
      require(applied == 0, "A superseded edit produced an unexpected retirement receipt");
      continue;
    }
    const auto receipt = mixer.inspect(*pending);
    require(applied == pending->requestId && receipt.outcome == MixerOutcome::Applied &&
                receipt.sampleFrame == frame,
            "A fade reached the wrong control block");
    base = receipt.audibleRevision;
  }
  if (useCold) {
    const auto status = mixer.status();
    require(status.activeChains == reattached && status.coldOwned == 1 && status.released == 2,
            "The retry did not reclaim both retired owners and attach a new lifetime to the original slot");
  }
  return pcm;
}

size_t firstDifference(const std::vector<double> &a, const std::vector<double> &b) {
  const auto unequal = std::mismatch(a.begin(), a.end(), b.begin(), b.end());
  return static_cast<size_t>(unequal.first - a.begin()) / channelCount;
}

void requirePcm(const std::vector<double> &actual, const std::vector<double> &expected,
                const std::string &description) {
  require(actual.size() == expected.size(), description + " rendered a different length");
  if (std::memcmp(actual.data(), expected.data(), actual.size() * sizeof(double)) == 0) return;
  const auto frame = firstDifference(actual, expected);
  require(frame * channelCount < expected.size(), description + " has different floating-point zero encodings");
  std::ostringstream details;
  details << std::setprecision(17) << description << " first differed at frame " << frame
          << ": engine (" << actual[2 * frame] << ", " << actual[2 * frame + 1]
          << ") versus reference (" << expected[2 * frame] << ", " << expected[2 * frame + 1] << ')';
  throw std::runtime_error(details.str());
}

constexpr size_t firstStereo = 2 * blockSize;
constexpr size_t lastStereo = 5 * blockSize;
constexpr size_t pannerExpiry = lastStereo + 441;
constexpr size_t plainPanner = (pannerExpiry / blockSize + 1) * blockSize;

std::string pannerOrchestra(const char *filename) {
  return "sr = 44100\nksmps = 64\nnchnls = 2\n0dbfs = 1\n" + load(filename);
}

std::vector<double> stockPanner(size_t first, size_t plain) {
  auto orc = pannerOrchestra("stereo-panner-reference.orc");
  number(orc, "@FIRST_STEREO@", first);
  number(orc, "@LAST_STEREO@", lastStereo);
  number(orc, "@LAST_FADE_SAMPLE@", pannerExpiry - 1);
  number(orc, "@PLAIN_PANNER@", plain);
  auto cs = create();
  require(Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile independent stereo panner");
  Loader::csoundEventString(cs.get(), "i 100 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start independent stereo panner");
  std::vector<double> pcm;
  pcm.reserve((plainPanner + 2 * blockSize) * channelCount);
  for (size_t frame = 0; frame < plainPanner + 2 * blockSize; frame += blockSize) {
    audioBlock(cs.get(), pcm);
  }
  return pcm;
}

void checkStereoPanner() {
  const auto orc = pannerOrchestra("stereo-panner-dispatch.orc");
  MixerStartup startup;
  require(readMixerStartup(orc, startup) == MixerStartupResult::Valid,
          "Could not read stereo panner startup markers");
  MixerRevisionPublication mixer(1, std::move(startup));
  auto cs = create();
  size_t opcodeCount = 0;
  require(installLiveMixerHost(cs.get(), &mixer, opcodeCount) &&
              Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile indexed stereo panner");
  Loader::csoundEventString(cs.get(), "i 100 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 &&
              mixer.start(44'100, [](const std::string &) -> double * { return nullptr; }),
          "Could not start the indexed stereo panner");

  std::vector<double> pcm;
  pcm.reserve((plainPanner + 2 * blockSize) * channelCount);
  for (size_t frame = 0; frame < plainPanner + 2 * blockSize; frame += blockSize) {
    uint64_t request = 0;
    if (frame == firstStereo || frame == lastStereo) {
      const bool adding = frame == firstStereo;
      request = adding ? 1 : 2;
      const MixerRevisionFence fence{"panner", 1, request, request - 1, request};
      const MixerChains order = adding ? MixerChains{{0}, {}, {}} : MixerChains{{}, {}, {}};
      require(mixer.prepare({fence, order}).outcome == MixerOutcome::Prepared &&
                  mixer.publish(fence).outcome == MixerOutcome::Pending,
              "Could not queue the first/last stereo effect");
    }
    mixer.beginBlock(frame);
    audioBlock(cs.get(), pcm);
    require(mixer.completeBlock(true) == request, "Panner layout revision reached a different audio block");
  }
  requirePcm(pcm, stockPanner(firstStereo, plainPanner), "First stereo move and last stereo drain");
  require(firstDifference(pcm, stockPanner(firstStereo + blockSize, plainPanner)) == firstStereo,
          "Starting stereo balance late did not change the first moved block");
  require(firstDifference(pcm, stockPanner(firstStereo, plainPanner - blockSize)) == plainPanner - blockSize,
          "Finishing stereo balance early did not affect the last partially draining block");
}

void checkNestedReturnRetirement() {
  MixerStartup startup;
  startup.routeChannels = channelCount;
  startup.coldBank = true;
  startup.chains.resize(MixerMaxSites);
  startup.routes.strips = {{0, MixerRouteRole::Source, 1, 1},
                           {1, MixerRouteRole::Master, MixerNoDestination, 1},
                           {4, MixerRouteRole::Return, 1, 1}};
  auto mixer = std::make_unique<MixerRevisionPublication>(61, startup);
  require(mixer->bindRouteAudio(channelCount, blockSize) &&
              mixer->start(48000, {}, {}, [](auto, const auto &, auto &, auto &) {
                return MixerOutcome::Prepared;
              }) && mixer->bind(),
          "Could not start nested return resource verification");
  uint64_t frame = 0;
  uint64_t base = 0;
  uint64_t request = 0;
  const auto perform = [&](bool smooth = false) {
    mixer->beginBlock(frame);
    require(!smooth || mixer->smoothTopology(), "The removal did not start a transition");
    mixer->prepareControls();
    mixer->routeBegin();
    mixer->markMixerComplete();
    frame += blockSize;
    return mixer->completeBlock(true);
  };
  require(perform() == 0, "A new mixer reported an unexpected receipt");
  const auto fence = [&] { return MixerRevisionFence{"nested", 61, ++request, base, request}; };
  const auto queue = [&](const MixerRoutingCandidate &candidate) {
    const auto result = mixer->prepareRouting(candidate, std::to_string(request));
    require(result.outcome == MixerOutcome::Prepared &&
                mixer->publish(candidate.mixer.fence).outcome == MixerOutcome::Pending,
            "Could not queue the nested edit: " + result.detail);
  };
  const auto adopted = [&](const MixerRoutingCandidate &candidate) {
    const auto receipt = mixer->inspect(candidate.mixer.fence);
    require(receipt.outcome == MixerOutcome::Applied && receipt.sampleFrame == frame - blockSize &&
                receipt.audibleRevision == ++base,
            "Nested edit did not acknowledge its actual performed block");
  };
  for (uint64_t incarnation = 1; incarnation <= 5; ++incarnation) {
    MixerRoutingCandidate attached{1, {fence(), startup.chains}, startup.routes};
    attached.graph.strips[0].output = 2;
    attached.graph.strips[2].output = 3;
    attached.graph.strips.push_back({2, MixerRouteRole::Return, 3, incarnation});
    attached.graph.strips.push_back({3, MixerRouteRole::Return, 1, incarnation});
    attached.graph.sends = {{MixerSendOffset, 2, 1, true, 0.25, 1},
                           {MixerSendOffset + 1, 3, 1, true, 0.5, 1}};
    attached.mixer.chains[0] = {MixerSendOffset};
    attached.mixer.chains[9] = {MixerSendOffset + 1};
    attached.mixer.chains[4] = {0};
    attached.mixer.chains[6] = {1};
    attached.mixer.cold = {{0, true, "Upstream", "test"}, {1, true, "Downstream", "test"}};
    queue(attached);
    require(perform() == attached.mixer.fence.requestId, "Nested returns did not become active");
    adopted(attached);
    require(mixer->routeCount() == 5 && mixer->status().coldOwned == 2,
            "Both restored returns did not acquire processors");

    auto dangling = attached;
    dangling.mixer.fence = fence();
    dangling.mixer.chains[4].clear();
    dangling.mixer.chains[6].clear();
    dangling.mixer.cold.clear();
    dangling.graph.strips.resize(3);
    require(mixer->prepareRouting(dangling, "dangling").outcome == MixerOutcome::Unsupported &&
                mixer->routeCount() == 5 && mixer->status().coldOwned == 2,
            "Dangling incoming routes mutated the sounding mixer");

    auto removed = dangling;
    removed.mixer.fence = fence();
    removed.graph.strips = startup.routes.strips;
    for (auto &send : removed.graph.sends) send.destination = 1;
    queue(removed);
    require(mixer->status().coldOwned == 2 && mixer->routeCount() == 5,
            "Prepared removal freed processors before the final reader");
    require(perform(true) == removed.mixer.fence.requestId, "Simultaneous return removal did not apply");
    adopted(removed);
    const auto firstTap = mixer->routeSend(MixerSendOffset);
    const auto secondTap = mixer->routeSend(MixerSendOffset + 1);
    const auto status = mixer->status();
    require(mixer->routeCount() == 3 && mixer->count(4) == 0 && mixer->count(6) == 0,
            "Removed returns still have a schedule or processor");
    require(firstTap.destination == 1 && firstTap.amount == 0.25 &&
                secondTap.destination == 1 && secondTap.amount == 0.5,
            "Return removal lost or changed an incoming tap");
    require(status.coldOwned == 0 && status.draining == 0 && status.released == 2 * incarnation,
            "Return removal did not release processors: " + std::to_string(status.coldOwned) +
                " owned, " + std::to_string(status.draining) + " draining, " +
                std::to_string(status.released) + " released");
  }
  mixer->end();
  require(mixer->routingStatus().mixer.audibleRevision == base && mixer->ended(),
          "Shutting down audio revived retired routes");
}

} // namespace

void checkRetirementMixerAudio() {
  const Timeline fading(44'100, true);
  const auto actual = native(fading);
  requirePcm(actual, stock(fading), "Adjacent effects with bypass, removal and rapidly reversed fades");
  for (const auto regression : {Mutation::SilentCut, Mutation::WrongAnchor, Mutation::Reset, Mutation::DoubledTail}) {
    const auto first = firstDifference(actual, stock(fading, regression));
    require(first >= removal && first < fading.frames,
            "Transition regression " + std::to_string(static_cast<unsigned>(regression)) +
                " first changed frame " + std::to_string(first));
  }
  const auto duplicate = firstDifference(actual, stock(fading, Mutation::DoubledRestore));
  require(duplicate >= fading.undo && duplicate < fading.redo,
          "An extra restoration processor first changed frame " + std::to_string(duplicate));

  const Timeline exact(48'000, false);
  const auto expired = native(exact);
  requirePcm(expired, stock(exact), "Removed effects reached dry audio 10 ms after the edit");
  checkStereoPanner();
  checkNestedReturnRetirement();
}

void checkExactExpiryMixerAudio() {
  const Timeline exact(48'000, false);
  const auto actual = native(exact, true);
  const size_t firstPostFadeBlock = (exact.expiry + blockSize - 1) / blockSize * blockSize;
  const size_t retry = firstPostFadeBlock + blockSize;
  requirePcm(actual, stock(exact, Mutation::None, retry),
             "A stateful effect began a fresh crossfade when restored after removal");
  require(firstDifference(actual, stock(exact)) > retry,
          "The fresh retry changed audio before or at the first sample of its fade-in");
  require(firstDifference(actual, stock(exact, Mutation::None, firstPostFadeBlock)) == firstPostFadeBlock + 1,
          "The reference did not discriminate an erroneously early Undo");
}
