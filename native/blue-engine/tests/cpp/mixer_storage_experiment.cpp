// Test-only, fixed storage. The control and render phases are deliberately
// serialized. No real-time device, concurrent recompilation or live resize.
#include "MixerRackOrchestra.h"
#include "csound/CsoundLoader.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string_view>
#if defined(__APPLE__) || defined(__linux__)
#include <sys/resource.h>
#endif

namespace {
using namespace blue;
using Loader = CsoundLoader;
using Clock = std::chrono::steady_clock;
static_assert(MixerMaxColdStages == BLUE_STORAGE_COUNT);
static_assert(BLUE_STORAGE_COUNT == 16 || BLUE_STORAGE_COUNT == 32);
constexpr uint16_t slots = MixerMaxColdStages;
constexpr uint64_t block = 64;
constexpr uint64_t fade = 480;
constexpr double deadlineUs = 1e6 * block / 48000.;
constexpr uint16_t recycled = 128;

void check(bool valid, const std::string &reason) {
  if (!valid)
    throw std::runtime_error(reason);
}

long peakKiB() {
#if defined(__APPLE__) || defined(__linux__)
  struct rusage usage{};
  if (getrusage(RUSAGE_SELF, &usage) == 0) {
#ifdef __APPLE__
    return usage.ru_maxrss / 1024;
#else
    return usage.ru_maxrss;
#endif
  }
#endif
  return -1;
}

double elapsed(Clock::time_point start) {
  return std::chrono::duration<double, std::micro>(Clock::now() - start).count();
}

struct Blocks {
  unsigned count = 0, over = 0;
  double total = 0, worst = 0;
  void record(double cost) {
    ++count;
    over += cost > deadlineUs;
    total += cost;
    worst = std::max(worst, cost);
  }
  void report(const char *phase) const {
    if (count)
      std::cout << phase << " blocks=" << count << " mean_us=" << total / count
                << " max_us=" << worst << " over_budget=" << over << '\n';
  }
};

// Distinct offsets and side ratios expose skipped and wrong logical owners.
// A newly installed delay must also start empty on a recycled physical rack.
bool delayed(uint16_t token) { return token % 16 == 0 || token >= recycled; }

MixerColdDescriptor stage(uint16_t token) {
  const auto name = "StorageTrial" + std::to_string(token);
  const auto n = std::to_string(token + 1);
  std::string code = "opcode " + name + ", aa, aa\naL, aR xin\naD = " + n + " / 131072\n";
  code += delayed(token) ? "aV delay aD, 0.002\n" : "aV = aD\n";
  code += "xout aL + aV, aR - aV * " + n + "\nendop\n";
  return {token, true, name, code};
}

struct Pair { double l = 0.125, r = 0.25; };

Pair expected(const MixerChains &chains, const MixerChains &previous, bool early) {
  Pair result;
  for (auto token : chains.front()) {
    if (token & MixerBypassFlag)
      continue;
    if (early && delayed(token) &&
        std::find(previous.front().begin(), previous.front().end(), token) == previous.front().end())
      continue;
    const double n = token + 1;
    result.l += n / 131072;
    result.r -= n * n / 131072;
  }
  return result;
}

void run(bool measure) {
  const auto orchestra = test::rackOrchestra();
  MixerStartup startup;
  check(readMixerStartup(orchestra, startup) == MixerStartupResult::Valid, "bad storage fixture");
  auto mixer = std::make_unique<MixerRevisionPublication>(55, std::move(startup));
  std::unique_ptr<csound::CSOUND, decltype(Loader::csoundDestroy)> cs(
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  size_t opcodes = 0;
  check(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
            installLiveMixerHost(cs.get(), mixer.get(), opcodes) &&
            Loader::csoundCompileOrc(cs.get(), orchestra.c_str(), 0) == 0, "compile silent fixture");
  Loader::csoundEventString(cs.get(), "i1 0 -1\nf0 z", 0);
  check(Loader::csoundStart(cs.get()) == 0, "start silent fixture");

  double compileUs = 0;
  // The public budget report is limited to instrument banks. Count the
  // actual opcode compiler inputs here, including cancelled reservations.
  uint32_t calls = 0;
  size_t sourceBytes = 0;
  auto bank = openStockColdBank(cs.get(), mixer.get(), {}, [&](const char *source) {
    const auto start = measure ? Clock::now() : Clock::time_point{};
    const auto result = Loader::csoundCompileOrc(cs.get(), source, 0);
    if (measure)
      compileUs += elapsed(start);
    ++calls;
    sourceBytes += std::string_view(source).size();
    return std::optional<int>(result);
  });
  check(bool(bank), "stock compiler unavailable");
  std::vector<int> physical(MixerSendOffset, -1);
  check(mixer->start(48000, {}, [&](const auto &name) { return reserveMixerString(cs.get(), name); },
                     [&](uint16_t rack, const MixerColdDescriptor &effect, MixerColdPorts &ports,
                         std::string &detail) {
                       auto outcome = bank(rack, effect, ports, detail);
                       if (outcome == MixerOutcome::Prepared)
                         physical.at(effect.slot) = rack;
                       return outcome;
                     }), "start publication");

  if (measure)
    std::cout << "slots=" << slots << " publication_bytes=" << sizeof(*mixer)
              << " peak_kib_start=" << peakKiB() << " block_budget_us=" << deadlineUs << '\n';
  uint64_t frame = 0, transition = 0, request = 0, audible = 0;
  MixerChains before{{}}, current{{}};
  Blocks adoption, drain, expiry, steady16, steady32;
  const auto perform = [&](Blocks &stats) {
    auto start = measure ? Clock::now() : Clock::time_point{};
    mixer->beginBlock(frame);
    int rc = Loader::csoundPerformKsmps(cs.get());
    mixer->completeBlock(rc == 0);
    if (measure)
      stats.record(elapsed(start));
    const auto *pcm = Loader::csoundGetSpout(cs.get());
    check(!rc && pcm, "silent block failed");
    auto from = expected(before, before, false);
    auto fresh = expected(current, before, true);
    auto settled = expected(current, before, false);
    for (uint64_t i = 0; i < block; ++i) {
      const auto age = frame + i - transition;
      const auto g = std::min(1., double(age) / (fade - 1));
      auto to = age < 96 ? fresh : settled;
      const auto l = from.l + g * (to.l - from.l);
      const auto r = from.r + g * (to.r - from.r);
      if (!(std::abs(pcm[2*i] - l) < 1e-10 && std::abs(pcm[2*i+1] - r) < 1e-10))
        throw std::runtime_error("stereo mismatch at frame " + std::to_string(frame+i));
    }
    frame += block;
  };
  const auto settle = [&] {
    while (frame - transition <= 512)
      perform(drain);
  };
  const auto next = [&] {
    ++request;
    return MixerRevisionFence{"storage", 55, request, audible, request};
  };
  const auto prepare = [&](const MixerRevisionFence &fence, const MixerChains &chains,
                           const std::vector<MixerColdDescriptor> &definitions) {
    MixerRevisionCandidate candidate{fence, chains, definitions, true, true};
    compileUs = 0;
    const auto prior = calls;
    auto start = measure ? Clock::now() : Clock::time_point{};
    auto result = mixer->prepare(std::move(candidate));
    if (measure) {
      auto cost = elapsed(start);
      std::cout << "request=" << fence.requestId << " outcome=" << int(result.outcome)
                << " prepare_us=" << cost << " compiler_calls=" << calls - prior
                << " compiler_us=" << compileUs << " programs=" << calls
                << " source_bytes=" << sourceBytes << " peak_kib=" << peakKiB() << '\n';
    }
    return result;
  };
  const auto apply = [&](MixerChains chains, const std::vector<MixerColdDescriptor> &definitions = {}) {
    const auto fence = next();
    const auto reply = prepare(fence, chains, definitions);
    check(reply.outcome == MixerOutcome::Prepared, "prepare failed: " + reply.detail);
    check(mixer->status().coldReserved == definitions.size(), "wrong reservation count");
    auto start = measure ? Clock::now() : Clock::time_point{};
    auto pending = mixer->publish(fence);
    if (measure) {
      const auto publishUs = elapsed(start);
      std::cout << "publish_us=" << publishUs << '\n';
    }
    check(pending.outcome == MixerOutcome::Pending, "publish failed");
    before = current;
    current = std::move(chains);
    transition = frame;
    perform(adoption);
    const auto ack = mixer->inspect(fence);
    ++audible;
    check(ack.outcome == MixerOutcome::Applied && ack.sampleFrame == transition &&
          ack.audibleRevision == audible, "incorrect application boundary");
  };
  const auto refuse = [&](const MixerChains &wanted, std::vector<MixerColdDescriptor> definitions) {
    const auto prior = calls;
    const auto result = prepare(next(), wanted, definitions);
    const auto state = mixer->status();
    check(result.outcome == MixerOutcome::Capacity &&
          result.capacityReason == MixerCapacityReason::ProcessorSlots && prior == calls &&
          state.activeChains == current && !state.coldReserved && state.audibleRevision == audible,
          "refusal was partial or charged the compiler");
  };
  perform(drain); // Bind initial sites.
  for (uint16_t first = 0; first < slots; first += 16) {
    auto full = current;
    std::vector<MixerColdDescriptor> definitions;
    for (uint16_t token = first; token < first + 16; ++token) {
      full.front().push_back(token);
      definitions.push_back(stage(token));
    }
    apply(full, definitions);
    settle();
    auto status = mixer->status();
    check(status.activeOwners == first + 16 && status.coldOwned == first + 16 &&
          status.highWater == first + 16 && status.activeChains == full, "incomplete bank");
    for (uint16_t token : full.front())
      check(physical[token] == token, "unexpected initial physical position");
    for (int n = 0; n < (measure ? 2048 : 8); ++n)
      perform(first ? steady32 : steady16);
  }

  const auto locate = [](MixerChains &chains, uint16_t token) {
    auto &chain = chains.front();
    auto position = std::find(chain.begin(), chain.end(), token);
    check(position != chain.end(), "missing token " + std::to_string(token));
    return position;
  };
  constexpr uint16_t bypassed = slots - 1;
  auto bypass = current;
  *locate(bypass, bypassed) |= MixerBypassFlag;
  apply(bypass);
  settle();
  check(mixer->status().activeOwners == slots - 1 && mixer->status().coldOwned == slots,
        "bypass released a rack");
  auto extra = current;
  extra.front().push_back(99);
  refuse(extra, {stage(99)});
  auto stale = next();
  --stale.baseRevision;
  check(prepare(stale, current, {}).outcome == MixerOutcome::StaleBase, "stale base accepted");

  for (uint16_t i = 0; i < 8; ++i) {
    auto remaining = current;
    // Alternate halves, including both startup delays (0 and 16) at 32.
    const uint16_t old = i / 2 + (i % 2) * (slots / 2);
    const int retiredRack = physical.at(old);
    check(retiredRack == old, "unexpected retiring rack");
    remaining.front().erase(locate(remaining, old));
    apply(remaining);
    const uint16_t token = recycled + i;
    auto wanted = remaining;
    wanted.front().push_back(token);
    check(mixer->status().draining == 1, "missing tail");
    refuse(wanted, {stage(token)});
    // The first block starting after the 480-frame fade retires the owner.
    // Keep both status reads and all reporting out of its timed interval.
    while (frame - transition < fade)
      perform(drain);
    const auto prior = mixer->status();
    check(frame - transition == 512 && prior.draining == 1 && prior.released == i &&
          prior.coldOwned == slots, "early rack release");
    const auto previousUs = expiry.total;
    perform(expiry);
    auto free = mixer->status();
    if (measure)
      std::cout << "expiry_rack=" << retiredRack << " released_before=" << prior.released
                << " released_after=" << free.released << " block_us=" << expiry.total - previousUs
                << '\n';
    check(!free.draining && free.coldOwned == slots - 1 && free.released == i + 1u, "wrong reclamation");
    auto both = wanted;
    both.front().push_back(256);
    refuse(both, {stage(token), stage(256)});
    auto abandoned = remaining;
    const uint16_t cancelled = 300 + i;
    abandoned.front().push_back(cancelled);
    const auto fence = next();
    auto prepared = prepare(fence, abandoned, {stage(cancelled)});
    check(prepared.outcome == MixerOutcome::Prepared && mixer->status().coldReserved == 1,
          "missing private reservation: " + prepared.detail);
    check(mixer->cancel(fence).outcome == MixerOutcome::Cancelled &&
          mixer->publish(fence).outcome == MixerOutcome::Cancelled &&
          !mixer->status().coldReserved, "cancelled installation became eligible");
    perform(drain);
    apply(wanted, {stage(token)});
    settle();
    check(physical[token] == retiredRack && physical[cancelled] == retiredRack &&
          old != token && mixer->status().coldOwned == slots, "wrong rack reuse");
  }
  auto restored = current;
  *locate(restored, bypassed | MixerBypassFlag) = bypassed;
  apply(restored);
  settle();
  auto status = mixer->status();
  check(status.activeOwners == slots && status.activeChains == restored && !status.coldReserved &&
        status.released == 8 && status.residentOwners == slots &&
        calls == slots + 16u && sourceBytes > 0, "incorrect final resource accounting");
  if (measure) {
    steady16.report("active16");
    steady32.report("active32");
    adoption.report("adoption");
    drain.report("transition");
    check(expiry.count == 8, "missing removal expiry samples");
    expiry.report("removal_expiry");
    std::cout << "peak_kib_end=" << peakKiB() << '\n';
  }
  std::cout << "Verified " << slots << " simultaneous owners, eight reuses, " << calls
            << " compiler calls, " << frame << " stereo frames. Fixed bank, serialized control.\n";
}
} // namespace

int main(int argc, char **argv) {
  const bool measure = argc == 2 && std::string_view(argv[1]) == "--measure";
  if (argc > 1 && !measure)
    return 2;
  if (!Loader::initialize() || !Loader::scoreHostApi() || !Loader::csoundGetSpout ||
      !blue::stockColdBankAvailable())
    return 77;
  try {
    run(measure);
  } catch (const std::exception &e) {
    std::cerr << e.what() << '\n';
    return 1;
  }
  return 0;
}
