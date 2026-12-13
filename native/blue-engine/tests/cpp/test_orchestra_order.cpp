#include "csound/CsoundLoader.h"
#include "csound/CsoundTypes.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/StockOrchestraRevision.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <fstream>
#include <iostream>
#include <iterator>
#include <memory>
#include <stdexcept>
#include <string>
#include <vector>

namespace {
using Loader = blue::CsoundLoader;
using Instance = blue::csound::CSOUND;
constexpr unsigned blockSize = 64;
constexpr unsigned sampleRate = 48000;
constexpr double blockTime = double(blockSize) / sampleRate;
using Stereo = std::array<double, 2>;

void require(bool condition, const char *description) {
  if (!condition)
    throw std::runtime_error(description);
}

class Performance {
public:
  explicit Performance(const std::string &instruments) {
    require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0,
            "Could not create the stock orchestra probe");
    compile("sr = 48000\nksmps = 64\nnchnls = 2\n0dbfs = 1\n"
            "gaBus init 0\n" + instruments);
    Loader::csoundEventString(cs.get(), "f 0 z", 0);
    require(Loader::csoundStart(cs.get()) == 0, "Could not start the stock orchestra probe");
  }

  void compile(const std::string &source) const {
    require(Loader::csoundCompileOrc(cs.get(), source.c_str(), 0) == 0,
            "Could not compile a probe definition");
  }

  int number(const char *name) const { return Loader::csoundGetInstrNumber(cs.get(), name); }

  void note(double target, unsigned blocks, double value = 0) const {
    const double fields[]{target, 0, blocks * blockTime, value};
    Loader::csoundEvent(cs.get(), 0, fields, 4, 0);
  }

  Stereo step() const {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Stock orchestra probe stopped early");
    const auto *samples = Loader::csoundGetSpout(cs.get());
    const Stereo first{samples[0], samples[1]};
    for (size_t frame = 1; frame < blockSize; ++frame)
      require(samples[frame * 2] == first[0] && samples[frame * 2 + 1] == first[1],
              "The constant probe changed within a control block");
    return first;
  }

private:
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
};

std::string writer(const char *target, const char *value, bool mixed) {
  const std::string setting = std::string("aSignal = ") + value + "\n";
  const char *output = mixed ? "gaBus += aSignal\n" : "outs aSignal, -aSignal\n";
  return std::string("instr ") + target + "\n" + setting + output + "endin\n";
}

std::string mixer(const char *target) {
  return std::string("instr ") + target + "\nouts gaBus, -gaBus\nclear gaBus\nendin\n";
}

std::vector<Stereo> publicReplacement(bool replace) {
  Performance performance(writer("1", "0.125", false));
  performance.note(1.25, 8);
  const auto first = performance.step();
  if (replace)
    performance.compile(writer("1", "0.25", false));
  performance.note(1.5, 2); // This onset precedes Blue's intended adoption.
  return {first, performance.step()};
}

std::vector<Stereo> namedWriter(bool late) {
  const auto writerNumber = late ? "BlueLate" : "2";
  Performance performance(writer("1", "0.125", true) + writer("100", "0", true) +
                          (late ? std::string{} : writer(writerNumber, "0.25", true)) +
                          mixer("BlueProbeMixer"));
  const int mixerAddress = performance.number("BlueProbeMixer");
  require(mixerAddress == (late ? 2 : 3), "Stock selected an unexpected sparse mixer position");
  performance.note(mixerAddress, 8);
  performance.note(1, 8);
  if (late)
    performance.compile(writer(writerNumber, "0.25", true));
  const int source = late ? performance.number(writerNumber) : 2;
  require(source == (late ? 3 : 2), "Stock selected an unexpected named writer position");
  performance.note(source, 8);
  return {performance.step(), performance.step()};
}

std::vector<Stereo> reservedWriter(bool mixed, bool warm, bool replace) {
  const auto initial = writer("16", "0.125", mixed) + writer("48", "0.0625", mixed);
  Performance performance(initial + (mixed ? mixer("64") : std::string{}));
  if (mixed)
    performance.note(64, 16);
  if (warm)
    performance.step();
  performance.note(16.25, 3);
  performance.note(48, 8);
  const auto original = performance.step();
  if (replace)
    performance.compile(writer("17", "0.25", mixed));
  const auto prepared = performance.step();
  performance.note(replace ? 17.5 : 16.5, 3);
  return {original, prepared, performance.step(), performance.step()};
}

Stereo uncorrectedP1(bool usePrivate) {
  const auto address = usePrivate ? "17" : "1";
  Performance performance(writer(address, "p1 * 0.03125", false));
  performance.note(usePrivate ? 17.25 : 1.25, 2);
  return performance.step();
}

constexpr double quiet = 0x1p-56;

Stereo accumulation(bool mixed, bool warm, bool privateVersion, bool crossing, bool equalTag) {
  const unsigned initial = privateVersion ? 16 : 1;
  const auto initialText = std::to_string(initial);
  Performance performance(writer(initialText.c_str(), "p4", mixed) +
                          (mixed ? mixer("64") : std::string{}));
  if (mixed) performance.note(64, 16);
  if (warm) performance.step();
  performance.note(initial + (equalTag ? .25 : .125), 8, .5);
  performance.note(initial + (crossing ? .375 : .25), 8, -.5);
  performance.step();
  if (privateVersion) performance.compile(writer("17", "p4", mixed));
  performance.note((privateVersion ? 17 : initial) + (crossing || equalTag ? .25 : .375),
                   3, quiet);
  return performance.step();
}

std::vector<Stereo> reuseRetired(bool mixed) {
  Performance performance(writer("16", "0.125", mixed) +
                          (mixed ? mixer("64") : std::string{}));
  if (mixed) performance.note(64, 16);
  performance.note(16.25, 1);
  const auto old = performance.step();
  const auto drained = performance.step();
  performance.compile(writer("16", "0.25", mixed));
  performance.note(16.25, 1);
  const auto reused = performance.step();
  return {old, drained, reused, performance.step()};
}

using Wave = std::array<double, blockSize * 2>;

std::string load(const char *file) {
  std::ifstream input(file);
  require(input.good(), "Could not read a generated layout fixture");
  return {std::istreambuf_iterator<char>(input), {}};
}

std::string section(const std::string &text, const std::string &name) {
  const auto begin = text.find("<" + name + ">");
  const auto end = text.find("</" + name + ">");
  require(begin != text.npos && end != text.npos && end > begin, "The generated CSD section is missing");
  return text.substr(begin + name.size() + 2, end - begin - name.size() - 2);
}

std::vector<Wave> generatedLayout(const std::string &csd, const std::string &source,
                                  uint32_t target, bool warm, bool replace) {
  const auto orc = section(csd, "CsInstruments");
  const auto score = section(csd, "CsScore");
  blue::MixerStartup startup;
  std::unique_ptr<blue::MixerRevisionPublication> mixer;
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0,
          "Could not create generated stock probe");
  if (blue::readMixerStartup(orc, startup) == blue::MixerStartupResult::Valid) {
    mixer = std::make_unique<blue::MixerRevisionPublication>(1, std::move(startup));
    size_t registered = 0;
    require(blue::installLiveMixerHost(cs.get(), mixer.get(), registered), "Could not install the cold mixer host");
  }
  require(blue::compileScoreOrchestra(cs.get(), orc) == 0, "Generated T016 layout failed native startup admission");
  auto *layout = blue::stockOrchestraRevision(cs.get());
  const auto *api = Loader::scoreHostApi();
  require(layout && api && layout->ready() && layout->binding(target) && layout->binding(target)->editable(),
          "The generated T016 layout was not qualified against stock Csound");
  Loader::csoundEventString(cs.get(), (score + "\nf 0 z\n").c_str(), 0);
  require(Loader::csoundStart(cs.get()) == 0 && api->prepare(cs.get(), 8) == 0,
          "Could not prepare the generated shared voice host");
  if (mixer) require(mixer->start(sampleRate, [&](const std::string &name) -> double * {
    void *channel = nullptr;
    const auto type = blue::csound::CSOUND_CONTROL_CHANNEL | blue::csound::CSOUND_INPUT_CHANNEL;
    if (Loader::csoundGetChannelPtr(cs.get(), &channel, name.c_str(), type) != 0) return nullptr;
    return static_cast<double *>(channel);
  }), "Could not start the generated mixer");
  unsigned frame = 0;
  const auto step = [&] {
    if (mixer) mixer->beginBlock(frame);
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Generated stock probe ended early");
    api->performed(cs.get());
    if (mixer) mixer->completeBlock(true);
    Wave result;
    std::copy_n(Loader::csoundGetSpout(cs.get()), result.size(), result.begin());
    frame += blockSize;
    return result;
  };
  if (warm) for (unsigned prelude = 0; prelude < 16; ++prelude) step();
  const auto attack = [&](uint64_t id) {
    const double fields[]{double(target) + .125, 0, .8, 220, .125};
    require(api->dispatchWithTiming(cs.get(), id, fields, 5, .8, .0125, .8) == 0,
            "The generated layout could not dispatch a fractional note");
  };
  attack(1);
  std::vector<Wave> output;
  for (unsigned block = 0; block < 16; ++block) output.push_back(step());
  if (replace) {
    blue::OrchestraRevisionRequest candidate;
    candidate.target = target;
    candidate.source = source;
    const auto prepared = layout->prepare(cs.get(), candidate);
    if (prepared.outcome != blue::OrchestraOutcome::Ready) throw std::runtime_error(prepared.detail);
    for (unsigned block = 0; block < 4; ++block) output.push_back(step());
    require(layout->canAdopt(target, prepared.address, target + .125), "The equal p1 overlap ordering was refused");
  } else {
    for (unsigned block = 0; block < 4; ++block) output.push_back(step());
  }
  attack(2);
  for (unsigned block = 0; block < 24; ++block) output.push_back(step());
  blue::csound::ScoreTriggerResult first, second;
  require(api->trigger(cs.get(), 1, &first) == 0 && api->trigger(cs.get(), 2, &second) == 0 &&
              first.state == 1 && second.state == 1,
          "The same authored p1 did not create two successful activations");
  uint32_t firstState = 0, secondState = 0;
  require(api->release(cs.get(), &first.activation, &firstState) == 0 && firstState == 2,
          "Could not release the older version by its activation identity");
  for (unsigned block = 0; block < 160; ++block) step();
  require(api->activation(cs.get(), &first.activation, &firstState) == 0 && firstState == 3 &&
              api->activation(cs.get(), &second.activation, &secondState) == 0 && secondState == 1,
          "Releasing the older version altered the other same-p1 activation");
  if (replace) {
    blue::OrchestraRevisionReceipt budget;
    layout->reportBudget(budget);
    require(budget.draining == 1 && api->acknowledge(cs.get(), 1) == 0,
            "The drained definition did not retain its lease until acknowledgement");
    require(api->activation(cs.get(), &first.activation, &firstState) != 0,
            "An acknowledged activation accepted its stale handle");
    budget = {};
    layout->reportBudget(budget);
    require(budget.draining == 0 && budget.active == 1,
            "The retired definition did not release its address after deinit and acknowledgement");
    if (!warm) {
      require(api->release(cs.get(), &second.activation, &secondState) == 0 && secondState == 2,
              "Could not finish the peer before testing reusable addresses");
      for (unsigned block = 0; block < 160; ++block) step();
      require(api->acknowledge(cs.get(), 2) == 0, "Could not retire the peer's deinitialized voice");
      blue::OrchestraRevisionRequest next;
      next.target = target;
      next.source = "schedule 2, 0, 1\n" + source;
      require(layout->prepare(cs.get(), next).outcome == blue::OrchestraOutcome::Invalid,
              "The preparer admitted an external event operation");
      next.source = "kProbe init 1\nxtratim kProbe\n" + source;
      require(layout->prepare(cs.get(), next).outcome == blue::OrchestraOutcome::CompileFailure,
              "A stock type error did not quarantine the candidate address");
      for (unsigned revision = 0; revision < 100; ++revision) {
        next.source = (revision % 2 ? "aProbe init 0.125\n" : "aProbe init 0.25\n") + source;
        const auto compiled = layout->prepare(cs.get(), next);
        require(compiled.outcome == blue::OrchestraOutcome::Ready &&
                    layout->canAdopt(target, compiled.address, target + .125),
                "The stock compiler or address pool failed a sequential reuse");
        step();
      }
      budget = {};
      layout->reportBudget(budget);
      require(budget.programs == 102 && budget.available > 0,
              "The compiler did not count attempted source programs independently of slot reuse");
    }
  }
  blue::discardScoreHost(cs.get());
  return output;
}

void pinnedSourceWithPrivateReplacement(unsigned quantum, unsigned rate) {
  using namespace blue;
  const auto *api = Loader::scoreHostApi();
  const std::string headers = "sr = " + std::to_string(rate) + "\nksmps = " + std::to_string(quantum) + R"(
    nchnls = 2
    0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-pinned 1
;@blue-live-orchestra-source 2 64 65 79
;@blue-live-orchestra-helper 3 80
giSharedTable ftgen 31, 0, 2, -2, 1, 1
opcode altFilter, a, a
aInput xin
xout aInput
endop
instr 1
)";
  const std::string source = headers + R"(iBlueSharedClock = p2
iBlueSharedDuration = p3
p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration
if p4 == 1 then
  event_i "i", int(p1) + 0.5, 0, 0.04, 2
endif
xtratim 0.02
kShared table 0, giSharedTable
aFixed = p1 * 0.0625 * kShared
aZero = 0
outc aFixed, aZero
p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration
endin
instr 64
)" + std::string(OrchestraVoicePrefix) +
      "asig = zdf_ladder(vco2(p5, p4), 800, 0.5)\nasig *= linen:a(1, 0, p3, .02)\n"
      "aZero = 0\noutc aZero, asig / 2\n" + std::string(OrchestraVoiceSuffix) + R"(endin
instr 80
endin
)";
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), source) == 0,
          "Could not qualify the variable-size layout with a pinned source and a numeric helper");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready() && layout->dispatchP1(1.5) == 1.5 && layout->dispatchP1(2.25) == 64.25,
          "Only the generic source should be relocated to a private range");
  Loader::csoundEventString(cs.get(), "i80 0 -1\nf 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && api->prepare(cs.get(), 8) == 0,
          "Could not prepare the shared host with the pinned address occupied");
  const double pinned[]{1, 0, .125, 1};
  require(api->dispatchWithTiming(cs.get(), 1, pinned, 4, .125, 0, .125) == 0,
          "Could not dispatch the fixed parent voice");
  const auto step = [&] {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "The pinned program stopped during playback");
    api->performed(cs.get());
    return Loader::csoundGetSpout(cs.get());
  };
  const double *samples = nullptr;
  for (unsigned block = 0; block < 3; ++block) samples = step();
  require(samples[0] == .15625,
          "The pinned source must start its own unmanaged fractional child using public p1");
  blue::csound::ScoreTriggerResult parent;
  require(api->trigger(cs.get(), 1, &parent) == 0 && parent.state == 1,
          "The pinned child consumed the shared parent's activation handshake");
  OrchestraRevisionRequest intent;
  intent.target = 2;
  for (const auto *invalid : {
      "asig = vco2(p5, p4)\nasig *= event:a(1, 0, p3, .02)\noutc asig, asig",
      "asig = vco2(p5, p4)\ngaSignal *= linen:a(1, 0, p3, .02)\noutc asig, asig",
      "asig = vco2(p5, p4)\np1 = 42\noutc asig, asig",
      "asig, p2 init 0, 0\noutc asig, asig",
      "aArray[0], p2 init 0, 0\noutc aArray[0], aArray[0]",
      "asig = vco2(p5, p4)\nouts asig, asig\noutc asig, asig",
      "asig = altFilter(vco2(p5, p4))\noutc asig, asig",
      "for aInput in in:A() do\n  asig = aInput\nod\noutc asig, asig",
      "asig = vco2(p5, p4)\noutc asig, asig, asig",
      "asig = vco2(p5, p4)\nendin\ninstr 1\noutc asig, asig",
      "asig = vco2(p5, p4)\n#define INJECT #stop#\noutc asig, asig",
      "iValues[] fillarray 0.25, 0.25\ncopya2ftab iValues, 31\naZero = 0\noutc aZero, aZero",
      "kValues[] fillarray 0.25, 0.25\ncopy2ftab kValues, 31\naZero = 0\noutc aZero, aZero",
      "ftset 31, 0.25\naZero = 0\noutc aZero, aZero",
  }) {
    intent.source = invalid;
    require(layout->prepare(cs.get(), intent).outcome == OrchestraOutcome::Invalid,
            "Native admitted source that crosses the private instrument boundary");
  }
  OrchestraRevisionReceipt budget;
  layout->reportBudget(budget);
  require(budget.programs == 0, "Incompatible source reached the stock compiler");
  require(step()[0] == .15625, "Refused shared table writes changed a held source");
  const auto available = budget.available;
  intent.source = "aLead = unfinished\noutc aLead, aLead";
  for (unsigned attempt = 0; attempt < 2; ++attempt) {
    require(layout->prepare(cs.get(), intent).outcome == OrchestraOutcome::CompileFailure,
            "The stock compiler should diagnose unknown local syntax");
    budget = {};
    layout->reportBudget(budget);
    require(budget.available == available, "Invalid local syntax exhausted the private address pool");
    require(step()[0] == .15625 && layout->dispatchP1(2.25) == 64.25,
            "A failed compile changed the current definition or disturbed the fixed source");
  }
  intent.source = "asig = vco2:a(p5 / 2, p4 + 110)\n"
                  "iCutoffs[] fillarray 800, 1200\n"
                  "iSum = 0\n"
                  "for iCutoff in iCutoffs do\n"
                  "  iSum += iCutoff\n"
                  "od\n"
                  "iIndex = 0\n"
                  "while iIndex < 1 do\n"
                  "  iIndex += 1\n"
                  "od\n"
                  "if iIndex == 1 then\n"
                  "  asig = moogladder(asig, iCutoffs[iIndex] + iSum / 2, 0.5)\n"
                  "endif\n"
                  "asig *= linen:a(1, 0, p3, .02)\n"
                  "aZero = 0\noutc aZero, asig / 2";
  const auto prepared = layout->prepare(cs.get(), intent);
  require(prepared.outcome == OrchestraOutcome::Ready && layout->canAdopt(2, prepared.address, 2.25),
          "The revised filter, arrays, control flow and envelope could not be changed privately");
  const double edited[]{2.25, 0, .5, 330, .125};
  require(api->dispatchWithTiming(cs.get(), 2, edited, 5, .5, 0, .5) == 0,
          "Could not dispatch the oscillator into its accepted definition");
  samples = step();
  bool oscillator = false;
  for (unsigned index = 0; index < quantum; ++index) {
    require(samples[index * 2] == .15625 && std::isfinite(samples[index * 2 + 1]),
            "The Generic edit disturbed the fixed source or produced a nonfinite sample");
    oscillator |= samples[index * 2 + 1] != 0;
  }
  require(oscillator, "The post-edit Generic note did not sound");
  uint32_t state = 0;
  require(api->release(cs.get(), &parent.activation, &state) == 0 && state == 2 && step()[0] == .15625,
          "Stopping the parent did not retain its release or its independent child");
  discardScoreHost(cs.get());
}

void fixedSourceWithoutRevision() {
  using namespace blue;
  const auto *api = Loader::scoreHostApi();
  const auto source = std::string(R"(sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-fixed 1 32
instr 32
)") + std::string(OrchestraVoicePrefix) + "aFixed = p1 / 8\noutc aFixed, aFixed\n" +
      std::string(OrchestraVoiceSuffix) + "endin\n";
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), source) == 0,
          "An all-fixed Orchestra should load in the shared scheduler");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->dispatchP1(1.5) == 32.5 && !layout->binding(1)->editable(),
          "A fixed source needs a playback address without a private revision bank");
  OrchestraRevisionRequest intent;
  intent.target = 1;
  intent.source = "aFixed = p1 / 4\noutc aFixed, aFixed";
  require(layout->prepare(cs.get(), intent).outcome == OrchestraOutcome::Unsupported,
          "A fixed source must refuse live replacement");
  Loader::csoundEventString(cs.get(), "f 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && api->prepare(cs.get(), 8) == 0,
          "Could not prepare the shared host for the all-fixed Orchestra");
  const double event[]{1.5, 0, .125};
  require(api->dispatchWithTiming(cs.get(), 1, event, 3, .125, 0, .125) == 0 &&
              Loader::csoundPerformKsmps(cs.get()) == 0,
          "Could not schedule the fixed source");
  api->performed(cs.get());
  require(Loader::csoundGetSpout(cs.get())[0] == .1875,
          "The fixed source did not observe its authored fractional p1");
  discardScoreHost(cs.get());
}

void coldOwnerWithHeldVoice(bool mixed) {
  using namespace blue;
  std::string source = R"(sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-cold 2 80 81 95
)";
  if (mixed) {
    source += R"(;@blue-live-orchestra-route 1 ga_bluemix_0_0 ga_bluemix_0_1
;@blue-live-orchestra-route 2 ga_bluemix_1_0 ga_bluemix_1_1
;@blue-live-orchestra-mixer 96 3
ga_bluemix_0_0 init 0
ga_bluemix_0_1 init 0
ga_bluemix_1_0 init 0
ga_bluemix_1_1 init 0
instr 96
outc ga_bluemix_0_0 + ga_bluemix_1_0, ga_bluemix_0_1 + ga_bluemix_1_1
clear ga_bluemix_0_0, ga_bluemix_0_1, ga_bluemix_1_0, ga_bluemix_1_1
endin
)";
  }
  const auto voice = [&](uint32_t route, const char *level) {
    const auto setting = std::string("aVoice = ") + level + "\n";
    if (!mixed) return setting + "outc aVoice, aVoice";
    const auto bus = "ga_bluemix_" + std::to_string(route - 1);
    return setting + bus + "_0 += aVoice\n" + bus + "_1 += aVoice";
  };
  const auto insert = [&](uint32_t address, const std::string &body) {
    source += "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix) +
        body + std::string(OrchestraVoiceSuffix) + "endin\n";
  };
  insert(64, voice(1, "0.125") + "\n");
  insert(80, voice(2, "0") + "\n");
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), source) == 0,
          "A dormant source layout did not start");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready() && layout->bindingOwner(1.25) == 1 &&
              layout->bindingOwner(2.25) == 2 && !layout->acceptsOwner(2.25, 2),
          "A vacant site must bind prospective events without exposing a dispatch target");
  const auto *api = Loader::scoreHostApi();
  Loader::csoundEventString(cs.get(), mixed ? "i 96 0 -1\nf 0 z" : "f 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && api->prepare(cs.get(), 8) == 0,
          "Could not prepare the dormant-source host");
  const auto dispatch = [&](uint64_t id, double p1) {
    const double fields[]{p1, 0, .125};
    require(api->dispatchWithTiming(cs.get(), id, fields, 3, .125, 0, .125) == 0,
            "Could not dispatch into a live source");
  };
  const auto step = [&] {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "The cold-source control stopped");
    api->performed(cs.get());
    return Loader::csoundGetSpout(cs.get())[0];
  };
  dispatch(1, 1.25);
  require(step() == .125, "The original note did not sound");
  csound::ScoreTriggerResult held;
  require(api->trigger(cs.get(), 1, &held) == 0 && held.state == 1, "Missing held activation");
  require(api->supportsTarget(cs.get(), 2.25), "The reserved target cannot be staged in a schedule");

  OrchestraRevisionRequest insertCold;
  const auto body = voice(2, "0.25");
  insertCold.operations = {{OrchestraOperationKind::Install, 2, 2, 0, 1, 2, body}};
  const auto prepared = layout->prepare(cs.get(), insertCold);
  require(prepared.outcome == OrchestraOutcome::Ready && step() == .125,
          "Compiling the cold definition changed the live mix before commit");
  require(layout->adoptOwnerChange({2, prepared.address, 0, 2, 0}, 2.25) &&
              layout->acceptsOwner(2.25, 2),
          "The first owner could not claim its reserved site");
  dispatch(2, 2.25);
  require(step() == .375, "A future note did not use the activated cold definition");
  require(layout->adoptOwnerChange({0, 0, 2, 2, 0}, 2.25) &&
              !layout->acceptsOwner(2.25, 2) && step() == .375,
          "A withdrawal changed an existing note or exposed an inactive owner");
  insertCold.operations[0].ownerKey = 40001;
  insertCold.operations[0].source = voice(2, "0.0625");
  const auto reused = layout->prepare(cs.get(), insertCold);
  require(reused.outcome == OrchestraOutcome::Ready &&
              layout->adoptOwnerChange({2, reused.address, 0, 40001, 0}, 2.25) &&
              !layout->acceptsOwner(2.25, 2) && layout->acceptsOwner(2.25, 40001),
          "Reusing the label changed the owner of old prepared attacks");
  dispatch(3, 2.25);
  require(step() == .4375, "The surviving and new owners did not sound independently");
  csound::ScoreTriggerResult older;
  uint32_t releasing = 0;
  require(api->trigger(cs.get(), 2, &older) == 0 && older.state == 1 &&
              api->release(cs.get(), &older.activation, &releasing) == 0 &&
              step() == .1875,
          "Releasing the previous owner found the wrong activation after numeric reuse");
  discardScoreHost(cs.get());
}

// Exercise stock's onset-dependent failure separately from compile errors.
void laterInitializationFailure() {
  using namespace blue;
  const auto *api = Loader::scoreHostApi();
  std::string orc = R"(sr = 48000
ksmps = 64
nchnls = 2
0dbfs = 1
;@blue-score-host-v1
;@blue-score-clips-v2
;@blue-clip-targets 1 2
;@blue-score-shared-v1
;@blue-live-orchestra-v1
;@blue-live-orchestra-source 1 64 65 79
;@blue-live-orchestra-source 2 80 81 95
)";
  for (const auto address : {64, 80})
    orc += "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix) +
        "aTone = p5\noutc aTone, aTone\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  std::unique_ptr<Instance, decltype(Loader::csoundDestroy)> cs{
      Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy};
  require(cs && Loader::csoundSetOption(cs.get(), "-n -d -m0") == 0 &&
              compileScoreOrchestra(cs.get(), orc) == 0,
          "Could not start the later-initialization fixture");
  auto *layout = stockOrchestraRevision(cs.get());
  require(layout && layout->ready(), "Could not qualify the later-initialization fixture");
  Loader::csoundEventString(cs.get(), "f 0 z", 0);
  require(Loader::csoundStart(cs.get()) == 0 && api->prepare(cs.get(), 8) == 0,
          "Could not prepare the later-initialization fixture");
  const auto dispatch = [&](uint64_t id, double p1, double mode) {
    const double fields[]{p1, 0, .125, 220, .125, mode};
    require(api->dispatchWithTiming(cs.get(), id, fields, 6, .125, 0, .125) == 0,
            "Could not dispatch the initialization probe");
  };
  const auto step = [&] {
    require(Loader::csoundPerformKsmps(cs.get()) == 0, "Csound itself terminated on note initialization failure");
    api->performed(cs.get());
    return Loader::csoundGetSpout(cs.get())[0];
  };
  dispatch(1, 1.25, 0);
  require(step() == .125, "The unrelated held note did not start");

  OrchestraRevisionRequest intent;
  intent.target = 2;
  intent.source = "aTone vco2 p5, p4, p6\noutc aTone, aTone";
  const auto prepared = layout->prepare(cs.get(), intent);
  require(prepared.outcome == OrchestraOutcome::Ready &&
              layout->canAdopt(2, prepared.address, 2.25) && step() == .125,
          "A syntactically valid definition could not be adopted before its first note");

  dispatch(2, 2.25, 2);
  require(step() == .125, "The late failed initialization changed the held note");
  csound::ScoreTriggerResult failed;
  require(api->trigger(cs.get(), 2, &failed) == 0 && failed.state == 2 &&
              api->acknowledge(cs.get(), 2) == 0,
          "Csound did not expose the delayed note initialization failure individually");
  require(step() == .125, "Csound did not continue with the peer voice after the failure");

  intent.source = "aTone = p5\noutc aTone, aTone";
  const auto target = intent.target;
  const auto top = layout->binding(target)->last;
  while (layout->dispatchP1(2.0) < top) {
    const auto next = layout->prepare(cs.get(), intent);
    require(next.outcome == OrchestraOutcome::Ready && layout->canAdopt(target, next.address, 2.25),
            "Could not reach the last address in the source bank");
  }
  const auto wrap = layout->prepare(cs.get(), intent);
  require(wrap.outcome == OrchestraOutcome::Ready && wrap.address < top,
          "A silent source must reuse an earlier private address");
  layout->hold(2.25, top + .25);
  bool blocked = false;
  require(!layout->adoptOwnerChange({target, wrap.address, 0, target, target}, 2.25, &blocked) && blocked,
          "A note that starts after preparation must fence an earlier-address claim");
  layout->releaseReservation(wrap.address, false);
  const auto waiting = layout->prepare(cs.get(), intent);
  require(waiting.outcome == OrchestraOutcome::Stale && waiting.detail == OrchestraLeaseBusy &&
              layout->dispatchP1(2.0) == top,
          "A temporary lease must be reported separately from exhaustion");
  layout->retire(2.25, top + .25);
  const auto next = layout->prepare(cs.get(), intent);
  require(next.outcome == OrchestraOutcome::Ready && layout->canAdopt(target, next.address, 2.25),
          "A released lease must make the bank reusable");

  std::vector<double> leased;
  leased.push_back(layout->dispatchP1(2.25));
  layout->hold(2.25, leased.back());
  while (true) {
    const auto next = layout->prepare(cs.get(), intent);
    if (next.outcome != OrchestraOutcome::Ready) {
      require(next.outcome == OrchestraOutcome::Capacity && leased.size() >= 15 &&
                  layout->dispatchP1(2.25) == leased.back(),
              "Permanent capacity and a temporary ordering refusal must remain distinct");
      break;
    }
    require(layout->canAdopt(target, next.address, 2.25), "Overlapping stock address leases lost stable ordering");
    leased.push_back(layout->dispatchP1(2.25));
    layout->hold(2.25, leased.back());
  }
  for (const auto address : leased) layout->retire(2.25, address);
  discardScoreHost(cs.get());
}

Stereo frame(double left) { return {left, -left}; }
} // namespace

int main(int argc, char **argv) {
  if (!Loader::load() || !Loader::initialize() ||
      Loader::csoundGetSizeOfMYFLT() != sizeof(double))
    return 77;
  try {
    if (argc == 2 && std::string_view(argv[1]) == "--pinned") {
      if (!Loader::scoreHostApi() || Loader::csoundGetVersion() != 7010 ||
          !blue::liveOrchestraQualificationEnabled()) return 77;
      pinnedSourceWithPrivateReplacement(16, 44100);
      pinnedSourceWithPrivateReplacement(32, 48000);
      pinnedSourceWithPrivateReplacement(128, 48000);
      fixedSourceWithoutRevision();
      coldOwnerWithHeldVoice(false);
      coldOwnerWithHeldVoice(true);
      laterInitializationFailure();
      return 0;
    }
    if (argc == 4) {
      const auto csd = load(argv[1]);
      const auto source = load(argv[2]);
      const auto target = static_cast<uint32_t>(std::stoul(argv[3]));
      for (const bool warm : {false, true}) {
        const auto ordinary = generatedLayout(csd, source, target, warm, false);
        const auto revised = generatedLayout(csd, source, target, warm, true);
        require(std::equal(ordinary.begin(), ordinary.begin() + 20, revised.begin()),
                "A private compiler change leaked into the generated layout's prefix");
        require(!std::equal(ordinary.begin() + 20, ordinary.end(), revised.begin() + 20),
                "The applied body did not change a later same-p1 attack");
      }
      return 0;
    }
    require(publicReplacement(false) == std::vector<Stereo>{frame(.125), frame(.25)},
            "The no-edit control did not sound two original voices");
    require(publicReplacement(true) == std::vector<Stereo>{frame(.125), frame(.375)},
            "Public recompilation did not reproduce early substitution with the old voice still active");
    require(namedWriter(false) == std::vector<Stereo>{frame(.375), frame(.375)},
            "The dense source control did not reach the mixer in the first block");
    require(namedWriter(true) == std::vector<Stereo>{frame(.125), frame(.375)},
            "The late named writer did not reproduce a one-block shift");
    require(uncorrectedP1(false) == frame(.0390625) && uncorrectedP1(true) == frame(.5390625),
            "The private stock address did not reproduce the uncorrected p1 difference");
    for (const bool mixed : {false, true}) {
      require(reuseRetired(mixed) == std::vector<Stereo>{frame(.125), frame(0), frame(.25), frame(0)},
              "Recompiling a retired and drained address did not replace its template");
      for (const bool warm : {false, true}) {
        require(accumulation(mixed, warm, false, false, false) == frame(quiet) &&
                    accumulation(mixed, warm, true, false, false) == frame(quiet),
                "Increasing p1 tags did not preserve non-associative accumulation");
        require(accumulation(mixed, warm, false, false, true) == frame(quiet) &&
                    accumulation(mixed, warm, true, false, true) == frame(quiet),
                "Equal p1 tags did not preserve onset order across definition versions");
        require(accumulation(mixed, warm, false, true, false) == frame(0) &&
                    accumulation(mixed, warm, true, true, false) == frame(quiet),
                "The crossing p1 control should expose different source summation");
        require(reservedWriter(mixed, warm, false) ==
                    std::vector<Stereo>{frame(.1875), frame(.1875), frame(.3125), frame(.1875)},
                "The reserved-layout no-edit control lost an original onset or overlap");
        require(reservedWriter(mixed, warm, true) ==
                    std::vector<Stereo>{frame(.1875), frame(.1875), frame(.4375), frame(.3125)},
                "The reserved replacement did not preserve preparation isolation and overlap");
      }
    }
    std::cout << "Stock orchestra order probes passed (direct/bus, cold/warm)\n";
    return 0;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
