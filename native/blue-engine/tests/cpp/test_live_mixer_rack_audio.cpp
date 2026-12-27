#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"
#include "engine/MixerRevisionPublication.h"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace {

using namespace blue;
using Loader = CsoundLoader;
constexpr uint64_t quantum = 64;
constexpr uint64_t fade = 480; // 10 ms at 48 kHz
constexpr uint16_t replacement = 16;
static_assert(MixerMaxColdStages == replacement);

void require(bool ok, const std::string &message) {
  if (!ok)
    throw std::runtime_error(message);
}

// One stock Csound instance. Dispatch the physical rack returned by the host,
// independent of the authored processor token and its position in the chain.
std::string rackOrchestra() {
  std::string source = "sr = 48000\nksmps = 64\nnchnls = 2\n0dbfs = 1\n";
  for (int rack = 0; rack < MixerMaxColdStages; ++rack)
    source += "blueMixerCold" + std::to_string(rack) + "@global:Opcode = create(opcoderef(\"abs\"))\n";
  source += R"(
;@blue-live-mixer-v1
;@blue-live-mixer-cold-bank-v1
;@blue-live-mixer-site

instr 1
  iRegistered blueMixerBind
  aLeft = 0.125
  aRight = 0.25
  kCount blueMixerCount 0
  kIndex = 0
  while kIndex < kCount do
    kEntry, kMode, kElapsed, kGain blueMixerEntry 0, kIndex
    if kEntry != -1 then
      aInputL = aLeft
      aInputR = aRight
)";
  for (int rack = 0; rack < MixerMaxColdStages; ++rack) {
    source += std::string(rack ? "      elseif" : "      if") + " kEntry == " +
              std::to_string(-2 - rack) + " then\n        aWetL, aWetR perf blueMixerCold" +
              std::to_string(rack) + ", aInputL, aInputR\n";
  }
  return source + R"(
      endif
      if kMode != 0 then
        aFade blueMixerGain kMode, kElapsed, kGain
        aLeft += (aWetL - aLeft) * aFade
        aRight += (aWetR - aRight) * aFade
      else
        aLeft = aWetL
        aRight = aWetR
      endif
    endif
    kIndex += 1
  od
  outc aLeft, aRight
  kComplete blueMixerEnd
endin
)";
}

// The removed owner and its replacement have a 96-frame delay. A clean
// instance contributes nothing at first, even though its fade has started.
MixerColdDescriptor stage(uint16_t token) {
  const auto name = "RackStage" + std::to_string(token);
  const int n = token + 1;
  std::string definition = "opcode " + name + ", aa, aa\naL, aR xin\naDelta = " +
                           std::to_string(n) + " / 4096\n";
  if (token == 0 || token == replacement)
    definition += "aOffset delay aDelta, 0.002\n";
  else
    definition += "aOffset = aDelta\n";
  definition += "xout aL + aOffset, aR - aOffset * " + std::to_string(n) + "\nendop\n";
  return {token, true, name, definition};
}

struct Mix {
  double left = 0.125;
  double right = 0.25;
};

Mix settled(const MixerChains &chains, uint64_t age, bool adding) {
  Mix result;
  for (const auto token : chains.front()) {
    if ((token & MixerBypassFlag) || (adding && age < 96 && (token == 0 || token == replacement)))
      continue;
    const double n = token + 1;
    result.left += n / 4096;
    result.right -= n * n / 4096;
  }
  return result;
}

} // namespace

void checkColdRackAudio() {
  const auto source = rackOrchestra();
  MixerStartup startup;
  require(readMixerStartup(source, startup) == MixerStartupResult::Valid, "Invalid rack fixture");
  auto mixer = std::make_unique<MixerRevisionPublication>(55, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodes = 0;
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
          installLiveMixerHost(cs.get(), mixer.get(), opcodes) &&
          Loader::csoundCompileOrc(cs.get(), source.c_str(), 0) == 0, "Could not compile rack fixture");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && mixer->start(48000, {}, [&](const auto &name) {
            return reserveMixerString(cs.get(), name);
          }, openStockColdBank(cs.get())), "Could not start stock rack bank");

  uint64_t frame = 0;
  uint64_t transition = 0;
  uint64_t request = 0;
  uint64_t audible = 0;
  MixerChains before{{}}, current{{}};
  bool adding = false;
  const auto finishBlock = [&]() {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Rack fixture stopped");
    mixer->completeBlock(true);
    const auto *pcm = Loader::csoundGetSpout(cs.get());
    require(pcm != nullptr, "Missing rack output");
    const auto from = settled(before, 0, false);
    for (uint64_t i = 0; i < quantum; ++i) {
      const auto age = frame + i - transition;
      const auto to = settled(current, age, adding);
      const double g = std::min(1.0, static_cast<double>(age) / (fade - 1));
      const auto left = from.left + g * (to.left - from.left);
      const auto right = from.right + g * (to.right - from.right);
      if (!(std::abs(pcm[2 * i] - left) < 1e-10 && std::abs(pcm[2 * i + 1] - right) < 1e-10))
        throw std::runtime_error("Unexpected rack output at frame " + std::to_string(frame + i) +
                                 ", expected " + std::to_string(left) + "/" + std::to_string(right) +
                                 ", got " + std::to_string(pcm[2 * i]) + "/" + std::to_string(pcm[2 * i + 1]));
    }
    frame += quantum;
  };
  const auto block = [&]() {
    mixer->beginBlock(frame);
    finishBlock();
  };
  const auto next = [&]() {
    ++request;
    return MixerRevisionFence{"racks", 55, request, audible, request};
  };
  const auto adopt = [&](MixerChains chains, std::vector<MixerColdDescriptor> definitions = {}) {
    const auto fence = next();
    const auto prepared = mixer->prepare({fence, chains, definitions, true, true});
    require(prepared.outcome == MixerOutcome::Prepared, "Rack preparation failed: " + prepared.detail);
    require(mixer->publish(fence).outcome == MixerOutcome::Pending, "Rack publication failed");
    before = current;
    current = std::move(chains);
    adding = !definitions.empty();
    transition = frame;
    block();
    const auto receipt = mixer->inspect(fence);
    ++audible;
    require(receipt.outcome == MixerOutcome::Applied && receipt.audibleRevision == audible &&
            receipt.sampleFrame == transition, "Rack revision missed its audio boundary");
  };
  const auto settle = [&]() {
    while (frame - transition <= 512)
      block();
  };
  block(); // Bind the empty chain before any cold compilation.
  MixerChains full{{}};
  std::vector<MixerColdDescriptor> definitions;
  for (uint16_t token = 0; token < MixerMaxColdStages; ++token) {
    full.front().push_back(token);
    definitions.push_back(stage(token));
  }
  adopt(full, definitions);
  settle();
  const auto filled = mixer->status();
  require(filled.coldOwned == 16 && filled.activeOwners == 16 && filled.residentOwners == 16 &&
          filled.highWater == 16, "Did not install all sixteen stock processors");
  full.front().back() |= MixerBypassFlag;
  adopt(full);
  settle();
  const auto bypassed = mixer->status();
  require(bypassed.activeOwners == 15 && bypassed.coldOwned == 16 && bypassed.draining == 0 &&
          bypassed.released == 0 && bypassed.activeChains == full, "Bypass lost a rack reservation");

  auto remaining = full;
  remaining.front().erase(remaining.front().begin());
  adopt(remaining);
  auto wanted = remaining;
  wanted.front().push_back(replacement);
  const auto refuse = [&]() {
    const auto fence = next();
    const auto result = mixer->prepare({fence, wanted, {stage(replacement)}, true, true});
    const auto status = mixer->status();
    require(result.outcome == MixerOutcome::Capacity &&
            result.capacityReason == MixerCapacityReason::ProcessorSlots && !result.failedColdSlot &&
            !result.detail.empty() && result.audibleRevision == audible,
            "Expected a physical processor capacity refusal: " + result.detail);
    require(status.coldOwned == 16 && status.activeOwners == 14 && status.coldReserved == 0 &&
            status.draining == 1 && status.released == 0 && status.currentFrame == frame - quantum &&
            status.activeChains == remaining && status.audibleRevision == audible,
            "Refusal disturbed fourteen active racks, one bypassed rack or one drain");
    std::cout << "Rack age " << frame - transition << ", owned " << status.coldOwned
              << ", draining " << status.draining << ": " << result.detail << '\n';
  };
  refuse();
  while (frame - transition < fade)
    block();
  mixer->beginBlock(frame); // First block starting after all 480 fade frames.
  refuse();
  finishBlock();
  const auto expired = mixer->status();
  require(expired.coldOwned == 15 && expired.draining == 0 && expired.released == 1 &&
          expired.activeChains == remaining && expired.audibleRevision == audible,
          "Expiry did not release exactly one rack");

  auto abandoned = remaining;
  abandoned.front().push_back(replacement + 1);
  const auto cancel = next();
  const auto prepared = mixer->prepare({cancel, abandoned, {stage(replacement + 1)}, true, true});
  require(prepared.outcome == MixerOutcome::Prepared && mixer->status().coldReserved == 1,
          "Free rack did not accept a reservation: " + prepared.detail);
  require(mixer->cancel(cancel).outcome == MixerOutcome::Cancelled &&
          mixer->publish(cancel).outcome == MixerOutcome::Cancelled, "Cancelled plan could still publish");
  block();
  const auto cancelled = mixer->status();
  require(cancelled.coldReserved == 0 && cancelled.coldOwned == 15 && cancelled.activeChains == remaining &&
          cancelled.audibleRevision == audible, "Cancelled preparation changed rack ownership");
  adopt(wanted, {stage(replacement)});
  settle();
  wanted.front()[14] = 15; // Re-enable the original bypassed processor without recompiling it.
  adopt(wanted);
  settle();
  const auto restored = mixer->status();
  require(restored.activeChains == wanted && restored.activeOwners == 16 && restored.coldOwned == 16 &&
          restored.coldReserved == 0 && restored.released == 1 && restored.highWater == 16 &&
          restored.audibleRevision == audible, "Explicit retry failed to recover the entire bank");
  std::cout << "Recovered " << restored.activeOwners << " active racks at revision " << audible << '\n';
}
