#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"
#include "engine/MixerRevisionPublication.h"

#include <algorithm>
#include <cmath>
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

// A held, non-repeating stereo ramp makes even a one-block discontinuity
// visible. Run the same delay definition in the initial slot and cold bank.
const std::string rapidDelay = R"(opcode RapidStereo, aa, aa
  aL, aR xin
  aEchoL delay aL, 624 / sr
  aEchoR delay aR, 912 / sr
  xout aEchoL * 0.25, aEchoR * -0.5
endop)";

std::string rapidOrchestra() {
  return R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1

gaHeldL init 0
gaHeldR init 0
)" + rapidDelay + R"(

instr 1
  aCursor phasor sr / 16384
  gaHeldL = 0.125 + aCursor * 0.25
  gaHeldR = 0.25 - aCursor * 0.125
endin

;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
;@blue-live-mixer-site 1024
;@blue-live-mixer-site 0
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-site
;@blue-live-mixer-stereo 0
;@blue-live-mixer-routing-v1 2
;@blue-live-mixer-route-strip 0 0 2 1 0 0 1
;@blue-live-mixer-route-strip 1 1 2 1 0 0 1
;@blue-live-mixer-route-strip 2 2 65535 1 0 0 1
;@blue-live-mixer-route-send 1024 1 1 1 0.5 1
blueMixerCold0@global:Opcode = create(opcoderef("abs"))
blueMixerCold1@global:Opcode = create(opcoderef("abs"))

instr 100
  iReady blueMixerBind
  igoto Initialize
  kgoto Perform
Initialize:
  saved:Opcode = create(opcoderef("RapidStereo"))
  aZero init 0
  aWetL, aWetR init saved, aZero, aZero
Perform:
  kCalls = 0
  kChanged blueMixerRouteBegin
  blueMixerRouteSeed 0, 0, gaHeldL
  blueMixerRouteSeed 0, 1, gaHeldR
  kCount blueMixerRouteCount
  kIndex = 0
  while kIndex < kCount do
    kStrip blueMixerRouteSlot kIndex
    kTarget blueMixerRouteOutput kStrip
    aLeft blueMixerRouteRead kStrip, 0
    aRight blueMixerRouteRead kStrip, 1
    if kStrip == 0 then
      kToken, kUnused, kAge, kGain blueMixerRouteChainEntry 1, 0
      kSend, kAmount, kGate blueMixerRouteSend kToken
      blueMixerRouteAdd kSend, 0, aLeft * kAmount * kGate
      blueMixerRouteAdd kSend, 1, aRight * kAmount * kGate
    elseif kStrip == 1 then
      kEffects blueMixerRouteChainCount 2
      kPos = 0
      while kPos < kEffects do
        kSlot, kMode, kElapsed, kHeld blueMixerRouteChainEntry 2, kPos
        if kSlot != -1 then
          aInL = aLeft
          aInR = aRight
          if kSlot == -2 then
            aWetL, aWetR perf blueMixerCold0, aInL, aInR
            kCalls = kCalls * 4 + 2
          elseif kSlot == -3 then
            aWetL, aWetR perf blueMixerCold1, aInL, aInR
            kCalls = kCalls * 4 + 3
          elseif kSlot == 0 then
            aWetL, aWetR perf saved, aInL, aInR
            kCalls = kCalls * 4 + 1
          else
            kCalls = -1
          endif
          aMix blueMixerGain kMode, kElapsed, kHeld
          aLeft = aInL + (aWetL - aInL) * aMix
          aRight = aInR + (aWetR - aInR) * aMix
        endif
        kPos += 1
      od
    endif
    if kStrip == 2 then
      outc aLeft, aRight
    else
      blueMixerRouteAdd kTarget, 0, aLeft
      blueMixerRouteAdd kTarget, 1, aRight
    endif
    kIndex += 1
  od
  chnset kCalls, "rapid-dispatch"
  kComplete blueMixerEnd
endin
)";
}

struct RapidCycle {
  size_t removed;
  size_t restored;
  uint16_t token;
};

constexpr RapidCycle rapidCycles[] = {
    {2048, 2048 + 64, 1}, {4096, 4096 + 448, 2}, {6144, 6144 + 576, 3}};

double rapidSample(size_t frame, size_t lane) {
  const auto source = [lane](size_t n) {
    const double phase = double(n) / 16384;
    return lane == 0 ? 0.125 + phase * 0.25 : 0.25 - phase * 0.125;
  };
  const auto ramp = [](size_t age) { return std::min(1.0, double(age) / 479); };
  const auto lag = lane == 0 ? 624u : 912u;
  const double direct = source(frame);
  const double delayed = frame < lag ? 0 : source(frame - lag) * 0.5 * (lane == 0 ? 0.25 : -0.5);
  double wet = delayed;
  for (const auto &cycle : rapidCycles) {
    if (frame < cycle.removed) break;
    // The restored effect precedes the retiring tail at this site. It
    // receives the unmodified Send, even while its output fades in. Both
    // lags exceed the fade, so the old echo came from before removal.
    double signal = direct * 0.5;
    if (frame >= cycle.restored) {
      const auto age = frame - cycle.restored;
      const double echo = age < lag ? 0 : delayed;
      signal += (echo - signal) * ramp(age);
    }
    wet = delayed + (signal - delayed) * ramp(frame - cycle.removed);
  }
  return direct + wet;
}

// The dispatcher records each perf call in order, one base-four digit
// per processor. Cold effect definitions cannot write a global channel.
int rapidDispatch(const MixerRevisionPublication &mixer, size_t frame) {
  std::vector<MixerRenderEntry> expected{{0}};
  int original = 0;
  for (const auto &cycle : rapidCycles) {
    if (frame < cycle.removed) break;
    expected.clear();
    // First free rack. The second Undo overlaps the first cold rack's
    // retirement, while the third occurs after both racks are free.
    const int restored = cycle.token == 2 ? -3 : -2;
    if (frame >= cycle.restored) {
      const auto age = frame - cycle.restored;
      if (age < 480)
        expected.push_back({restored, 2, age, 0});
      else
        expected.push_back({restored});
    }
    if (frame - cycle.removed < 480)
      expected.push_back({original, 1, frame - cycle.removed, 1});
    original = restored;
  }
  size_t row = 0;
  int calls = 0;
  for (size_t i = 0; i < mixer.count(2); ++i) {
    const auto entry = mixer.entry(2, i);
    if (entry.slot == -1) continue;
    require(row < expected.size(), "Unexpected live delay after retirement");
    const auto &want = expected[row++];
    require(entry.slot == want.slot && entry.mode == want.mode &&
                entry.elapsed == want.elapsed && entry.initialGain == want.initialGain,
            "Wrong delay owner or fade at frame " + std::to_string(frame));
    calls = calls * 4 + (want.slot == 0 ? 1 : -want.slot);
  }
  require(row == expected.size(), "Missing delay processor at frame " + std::to_string(frame));
  return calls;
}

void checkRapidDelayUndo() {
  const auto orc = rapidOrchestra();
  MixerStartup startup;
  require(readMixerStartup(orc, startup) == MixerStartupResult::Valid,
          "Invalid saved stereo delay routing markers");
  auto mixer = std::make_unique<MixerRevisionPublication>(61, startup);
  auto cs = create();
  size_t installed = 0;
  require(installLiveMixerHost(cs.get(), mixer.get(), installed) &&
              Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile rapid delay Undo");
  Loader::csoundEventString(cs.get(), "i 1 0 -1\ni 100 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0, "Could not start rapid delay Undo");
  auto cold = openStockColdBank(cs.get());
  require(cold && mixer->bindRouteAudio(channelCount, blockSize) &&
              mixer->start(48000, {}, {}, std::move(cold)),
          "Could not bind the routed delay and stock cold bank");

  uint64_t request = 0;
  uint64_t base = 0;
  const auto candidate = [&] {
    MixerRevisionFence fence{"rapid", 61, ++request, base, request};
    return MixerRoutingCandidate{1, {fence, startup.chains}, startup.routes};
  };
  const auto prepare = [&](const MixerRoutingCandidate &edit, MixerOutcome expected) {
    const auto receipt = mixer->prepareRouting(edit, std::to_string(edit.mixer.fence.requestId));
    require(receipt.outcome == expected && receipt.audibleRevision == base,
            "Unexpected rapid delay preparation for request " +
                std::to_string(edit.mixer.fence.requestId) + ": " + receipt.detail);
  };

  MixerChains expected = startup.chains;
  MixerRevisionFence cancelled;
  std::optional<MixerRevisionFence> previous;
  uint64_t previousFrame = 0;
  const auto checkReceipt = [](const MixerRevisionReceipt &receipt, const MixerRevisionFence &fence,
                               MixerOutcome outcome, uint64_t revision, uint64_t frame) {
    require(receipt.outcome == outcome && receipt.engineGeneration == fence.engineGeneration &&
                receipt.requestId == fence.requestId && receipt.desiredRevision == fence.desiredRevision &&
                receipt.audibleRevision == revision && receipt.sampleFrame == frame,
            "Unexpected delay receipt for request " + std::to_string(fence.requestId));
  };
  const auto replayOld = [&] {
    checkReceipt(mixer->publish(cancelled), cancelled, MixerOutcome::Cancelled, 0, 0);
    if (previous)
      checkReceipt(mixer->publish(*previous), *previous, MixerOutcome::Applied, base, previousFrame);
  };
  std::vector<double> pcm;
  constexpr size_t frames = 8704;
  pcm.reserve(frames * channelCount);
  for (size_t frame = 0; frame < frames; frame += blockSize) {
    std::optional<MixerRevisionFence> pending;
    if (frame == 1024) {
      auto edit = candidate();
      edit.mixer.chains[2].clear();
      prepare(edit, MixerOutcome::Prepared);
      cancelled = edit.mixer.fence;
      checkReceipt(mixer->cancel(cancelled), cancelled, MixerOutcome::Cancelled, 0, 0);
    }
    for (const auto &cycle : rapidCycles) {
      if (frame != cycle.removed && frame != cycle.restored) continue;
      if (frame == cycle.restored) {
        auto stale = candidate();
        --stale.mixer.fence.baseRevision;
        prepare(stale, MixerOutcome::StaleBase);
        auto reuse = candidate();
        reuse.mixer.chains[2] = {static_cast<uint16_t>(cycle.token - 1)};
        prepare(reuse, MixerOutcome::Unsupported);
      }
      auto edit = candidate();
      if (frame == cycle.removed) {
        edit.mixer.chains[2].clear();
      } else {
        edit.mixer.chains[2] = {cycle.token};
        edit.mixer.cold = {{cycle.token, true, "RapidStereo", rapidDelay}};
      }
      prepare(edit, MixerOutcome::Prepared);
      expected = edit.mixer.chains;
      pending = edit.mixer.fence;
      const auto queued = mixer->publish(*pending);
      require(queued.outcome == MixerOutcome::Pending, "Could not publish the delay edit");
      replayOld();
      checkReceipt(mixer->inspect(*pending), *pending, MixerOutcome::Pending, base, queued.sampleFrame);
    }
    mixer->beginBlock(frame);
    const int calls = rapidDispatch(*mixer, frame);
    audioBlock(cs.get(), pcm);
    int error = 0;
    require(Loader::csoundGetControlChannel(cs.get(), "rapid-dispatch", &error) == calls && !error,
            "Incorrect delay dispatch sequence at frame " + std::to_string(frame));
    const auto applied = mixer->completeBlock(true);
    require(applied == (pending ? pending->requestId : 0), "Unexpected delay edit receipt");
    if (pending) {
      replayOld();
      ++base;
      checkReceipt(mixer->inspect(*pending), *pending, MixerOutcome::Applied, base, frame);
      previous = pending;
      previousFrame = frame;
    }
    const auto status = mixer->status();
    if (previous)
      checkReceipt(status.lastApplied, *previous, MixerOutcome::Applied, base, previousFrame);
    require(status.activeChains == expected && status.audibleRevision == base &&
                mixer->routeCount() == 3 && mixer->routeSlot(2) == 2,
            "A rejected, cancelled or stale delay edit displaced the confirmed routing");
  }
  const auto finalStatus = mixer->status();
  require(finalStatus.released == 3 && finalStatus.draining == 0 && finalStatus.activeOwners == 1 &&
              finalStatus.coldOwned == 1 && finalStatus.coldReserved == 0,
          "Unexpected delay ownership after the final fade");
  require(base == 6 && pcm.size() == frames * channelCount, "Incomplete delay Undo performance");
  for (size_t frame = 0; frame < frames; ++frame) {
    for (size_t lane = 0; lane < channelCount; ++lane) {
      const auto actual = pcm[frame * channelCount + lane];
      const auto predicted = rapidSample(frame, lane);
      if (!(std::abs(actual - predicted) < 1e-9))
        throw std::runtime_error("Rapid Undo frame " + std::to_string(frame) + " lane " +
                                 std::to_string(lane) + ": got " + std::to_string(actual) +
                                 ", expected " + std::to_string(predicted));
    }
  }
}

// The reusable Instr path waits for multiple cleanup blocks. Exercise
// the same publication and fade code one block apart using stock Opcode
// racks, without a timing race between the compiler and audio thread.
const std::string cutoffOrchestra = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site
blueMixerCold0@global:Opcode = create(opcoderef("abs"))
blueMixerCold1@global:Opcode = create(opcoderef("abs"))
blueMixerCold2@global:Opcode = create(opcoderef("abs"))
blueMixerCold3@global:Opcode = create(opcoderef("abs"))
instr 100
  iReady blueMixerBind
  aPhase phasor sr / 128
  aLeft = aPhase * 0.5 - 0.25
  aRight = 0.25 - aPhase * 0.125
  kCount blueMixerCount 0
  kPosition = 0
  while kPosition < kCount do
    kEntry, kMode, kElapsed, kHeld blueMixerEntry 0, kPosition
    if kEntry != -1 then
      if kEntry == -2 then
        aWetL, aWetR perf blueMixerCold0, aLeft, aRight
      elseif kEntry == -3 then
        aWetL, aWetR perf blueMixerCold1, aLeft, aRight
      elseif kEntry == -4 then
        aWetL, aWetR perf blueMixerCold2, aLeft, aRight
      elseif kEntry == -5 then
        aWetL, aWetR perf blueMixerCold3, aLeft, aRight
      endif
      aGain blueMixerGain kMode, kElapsed, kHeld
      aLeft = aLeft + (aWetL - aLeft) * aGain
      aRight = aRight + (aWetR - aRight) * aGain
    endif
    kPosition += 1
  od
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
)";

// Independent direct-form Butterworth history per incarnation, including
// the one whose cutoff matches a processor still draining in another rack.
struct CutoffReference {
  size_t start;
  int cutoff;
  double x1 = 0, x2 = 0, y1 = 0, y2 = 0;

  double process(double input, double mix) {
    const double k = std::tan(std::acos(-1.) * cutoff / 48000);
    const double norm = 1 / (1 + std::sqrt(2.) * k + k * k);
    const double y = norm * (k * k * (input + 2 * x1 + x2) -
                            2 * (k * k - 1) * y1 - (1 - std::sqrt(2.) * k + k * k) * y2);
    x2 = x1;
    x1 = input;
    y2 = y1;
    y1 = y;
    return input + mix * (y - input);
  }
};

void checkRapidCutoffReplacement() {
  const auto &orc = cutoffOrchestra;
  MixerStartup startup;
  require(readMixerStartup(orc, startup) == MixerStartupResult::Valid, "Invalid filter rack markers");
  auto mixer = std::make_unique<MixerRevisionPublication>(61, std::move(startup));
  auto cs = create();
  size_t installed = 0;
  require(installLiveMixerHost(cs.get(), mixer.get(), installed) &&
              Loader::csoundCompileOrc(cs.get(), orc.c_str(), 0) == 0,
          "Could not compile the cutoff dispatcher");
  Loader::csoundEventString(cs.get(), "i 100 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 &&
              mixer->start(48000, {}, {}, openStockColdBank(cs.get())),
          "Could not start the cutoff dispatcher");

  // Let the initial insertion settle. Replace, Undo and Redo one block apart.
  CutoffReference filters[] = {{64, 800}, {1024, 250}, {1088, 800}, {1152, 250}};
  constexpr size_t frames = 2048;
  const auto fade = [](size_t age) { return std::min(1., double(age) / 479); };
  std::vector<double> pcm;
  pcm.reserve(frames * channelCount);
  size_t active = 0;
  for (size_t frame = 0; frame < frames; frame += blockSize) {
    const bool change = active < std::size(filters) && frame == filters[active].start;
    if (change) {
      const auto token = static_cast<uint16_t>(active);
      const MixerRevisionFence fence{"cutoff", 61, active + 1, active, active + 1};
      const auto source = "opcode Filter, aa, aa\n  aL, aR xin\n  aWet butterlp aL, " +
                          std::to_string(filters[active].cutoff) + "\n  xout aWet, aR\nendop";
      const auto result = mixer->prepare({fence, {{token}}, {{token, true, "Filter", source}}});
      require(result.outcome == MixerOutcome::Prepared, "Could not prepare filter: " + result.detail);
      require(mixer->publish(fence).outcome == MixerOutcome::Pending, "Could not queue filter");
      ++active;
    }
    mixer->beginBlock(frame);
    audioBlock(cs.get(), pcm);
    require(mixer->completeBlock(true) == (change ? active : 0), "Unexpected cutoff receipt");
    if (change) {
      const auto status = mixer->status();
      require(status.lastApplied.sampleFrame == frame && status.coldOwned == active &&
                  status.draining == active - 1 && status.activeChains == MixerChains{{uint16_t(active - 1)}},
              "Filter adoption displaced a draining owner at frame " + std::to_string(frame));
    }
    for (size_t n = frame; n < frame + blockSize; ++n) {
      const double phase = double(n % 128) / 128;
      double left = phase * 0.5 - 0.25;
      // Empty successor list: the fresh owner runs first, followed by
      // retiring tails newest to oldest. Each keeps its own input history.
      for (size_t i = active; i > 0; --i) {
        auto &filter = filters[i - 1];
        double mix = fade(n - filter.start);
        if (i < active) {
          const size_t retired = filters[i].start;
          if (n - retired >= 480) continue;
          mix = fade(retired - filter.start) * (1 - fade(n - retired));
        }
        left = filter.process(left, mix);
      }
      require(pcm[2 * n + 1] == 0.25 - phase * 0.125, "Right lane changed at frame " + std::to_string(n));
      if (!(std::abs(pcm[2 * n] - left) < 1e-9)) {
        std::ostringstream message;
        message << std::setprecision(17) << "Cutoff at frame " << n << ": got " << pcm[2 * n]
                << ", expected " << left;
        throw std::runtime_error(message.str());
      }
    }
  }
  const auto status = mixer->status();
  require(status.released == 3 && status.draining == 0 && status.coldOwned == 1,
          "Rapid cutoff history did not release the three former processors");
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
  checkRapidDelayUndo();
  checkRapidCutoffReplacement();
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
