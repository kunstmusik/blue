#include "csound/CsoundLoader.h"

#include <csdl.h>

#include <array>
#include <cmath>
#include <iostream>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>

namespace {
using Loader = blue::CsoundLoader;
using Instance = blue::csound::CSOUND;
using Csound = std::unique_ptr<Instance, blue::csound::csoundDestroy_t>;

void require(bool condition, const char *message) {
  if (!condition) throw std::runtime_error(message);
}

constexpr char header[] = "sr = 48000\nksmps = 16\nnchnls = 2\n0dbfs = 1\n";

Csound makeCsound() {
  Csound cs(Loader::csoundCreate(nullptr, nullptr), Loader::csoundDestroy);
  require(cs && Loader::csoundSetOption(cs.get(), "-n") == 0 &&
              Loader::csoundSetOption(cs.get(), "-d") == 0, "Csound fixture setup failed");
  return cs;
}

void compile(Instance *cs, const char *body) {
  const std::string source = std::string(header) + body;
  require(Loader::csoundCompileOrc(cs, source.c_str(), 0) == 0, "Orchestra compilation failed");
}

double *control(Instance *cs, const char *name) {
  void *address = nullptr;
  constexpr int flags = blue::csound::CSOUND_CONTROL_CHANNEL |
      blue::csound::CSOUND_INPUT_CHANNEL | blue::csound::CSOUND_OUTPUT_CHANNEL;
  require(Loader::csoundGetChannelPtr(cs, &address, name, flags) == 0 && address, "No control binding");
  return static_cast<double *>(address);
}

void perform(Instance *cs, int blocks = 1) {
  for (int block = 0; block < blocks; ++block)
    require(Loader::csoundPerformKsmps(cs) == 0, "Performance stopped unexpectedly");
}

// The line parser, numeric event API and public plugin ABI are intentionally
// probed separately. Each CTest invocation owns exactly one process.
void parkedAndNamed() {
  auto cs = makeCsound();
  auto *instance = cs.get();
  compile(instance, R"(
chn_k "count", 3
chn_k "observed", 3
instr ProbeVoice
  Sfirst strget p4
  Ssecond strget p5
  iMatch = (strcmp(Sfirst, "first value") == 0 && strcmp(Ssecond, "second value") == 0 ? 1 : 0)
  chnset iMatch + p1 + p3, "observed"
  kCount init 0
  kCount += 1
  chnset kCount, "count"
endin
)");
  Loader::csoundEventString(instance, "i \"ProbeVoice\" 0 0.1 \"first value\" \"second value\"\nf 0 z", 0);
  require(Loader::csoundStart(instance) == 0, "Stock Score failed to start");
  auto *count = control(instance, "count");
  auto *observed = control(instance, "observed");
  require(*count == 0 && *observed == 0, "Parked Score consumed an authored event");
  perform(instance);
  const auto number = Loader::csoundGetInstrNumber(instance, "ProbeVoice");
  require(number > 0 && *count == 1 && std::abs(*observed - (1.1 + number)) < 1e-12,
          "Named instrument or two score strings changed");
  std::cout << "Parked stock does not advance. Named p1 maps to instrument " << number
            << " and two string p-fields reached init.\n";
}

struct ProbeArguments {
  OPDS head;
  double *slot;
};

struct ProbeReference {
  OPDS head;
  INSTANCEREF *reference;
  double *slot;
};
using ProbeVoices = std::array<INSDS *, 2>;

int32_t captureProbeVoice(Instance *cs, void *opaque) {
  auto *op = static_cast<ProbeArguments *>(opaque);
  (*static_cast<ProbeVoices *>(Loader::csoundGetHostData(cs)))[static_cast<size_t>(*op->slot - 1)] = op->head.insdshead;
  return 0;
}

int32_t exactReference(Instance *cs, void *opaque) {
  auto *op = static_cast<ProbeReference *>(opaque);
  op->reference->instance =
      (*static_cast<ProbeVoices *>(Loader::csoundGetHostData(cs)))[static_cast<size_t>(*op->slot - 1)];
  return 0;
}

void exactRelease() {
  ProbeVoices voices{};
  auto cs = makeCsound();
  auto *instance = cs.get();
  Loader::csoundSetHostData(instance, &voices);
  require(Loader::csoundAppendOpcode(instance, "blueProbeCapture", sizeof(ProbeArguments), 0, "", "i",
                                    captureProbeVoice, nullptr, nullptr) == 0 &&
              Loader::csoundAppendOpcode(instance, "blueProbeExact", sizeof(ProbeReference), 0, ":Instr;", "i",
                                        exactReference, nullptr, nullptr) == 0,
          "Unable to register the string fixture opcode");
  compile(instance, R"(
chn_k "left", 3
chn_k "right", 3
chn_k "initial-duration", 3
chn_k "field-string", 3
instr 1
  iDuration = p3
  p3 = -3
  chnset p3, "initial-duration"
  blueProbeCapture p6
  SFirst strget p4
  SSecond strget p5
  iExamine = (strlen(SFirst) == 19 && strcmp(SSecond, "two words") == 0 ? 1 : 0)
  chnset iExamine, "field-string"
  xtratim 0.001
  kReleased release
  if p6 == 1 then
    chnset kReleased + 1, "left"
  else
    chnset kReleased + 1, "right"
  endif
  p3 = iDuration
endin
instr 2
  voice:Instr blueProbeExact p4
  turnoff(voice)
endin
)");
  require(Loader::csoundStart(instance) == 0, "Realtime fixture failed to start");
  auto *sdk = reinterpret_cast<CSOUND *>(instance);
  sdk->InputMessage(sdk, R"(i 1.25 0 100 "one \"quote\"\literal" "two words" 1
i 1.25 0 100 "one \"quote\"\literal" "two words" 2
)");
  perform(instance);
  require(*control(instance, "left") == 1 && *control(instance, "right") == 1 &&
              *control(instance, "initial-duration") == -3 && *control(instance, "field-string") == 1,
          "Independent same-p1 voices or typed string arguments were lost");
  const double release[]{2, 0, 0, 1};
  Loader::csoundEvent(instance, 0, release, 4, 0);
  perform(instance);
  require(*control(instance, "left") == 2 && *control(instance, "right") == 1,
          "The exact release did not leave the other same-p1 activation sounding");
  perform(instance, 8);
  require(*control(instance, "right") == 1, "The surviving voice stopped during the release tail");
  std::cout << "The SDK input queue retains two typed strings. Separate same-p1 voices use exact release.\n";
}

void collectMessage(Instance *cs, int32_t, const char *message) {
  static_cast<std::string *>(Loader::csoundGetHostData(cs))->append(message);
}

void diagnosticsAndBindings() {
  std::string messages;
  auto cs = makeCsound();
  auto *instance = cs.get();
  Loader::csoundSetHostData(instance, &messages);
  Loader::csoundSetMessageStringCallback(instance, collectMessage);
  compile(instance, "chn_k \"before\", 3\n");
  require(Loader::csoundStart(instance) == 0, "Can't start the live compiler fixture");
  perform(instance);
  *control(instance, "before") = 23;
  require(Loader::csoundCompileOrc(instance, "chn_k \"after\", 3\n", 0) == 0,
          "Live compilation did not add a channel");
  require(*control(instance, "before") == 23 && control(instance, "after"), "Refreshed channel binding is unusable");
  messages.clear();
  require(Loader::csoundCompileOrc(instance, "malformed\\\n", 0) != 0 && !messages.empty(),
          "Compiler failure did not use the message callback");
  messages.clear();
  Loader::csoundEventString(instance, "i \"UndefinedBlueProbe\" 0 1\n", 0);
  perform(instance);
  require(messages.find("UndefinedBlueProbe") != std::string::npos, "Score diagnostic did not reach the callback");
  // Destruction may emit diagnostics, so keep storage alive until after it.
  cs.reset();
  std::cout << "Live compiler binding refresh works. Both compiler and score diagnostics reach the callback.\n";
}

void explicitExit() {
  auto cs = makeCsound();
  auto *instance = cs.get();
  compile(instance, "instr 1\n  exitnow -17\nendin\n");
  require(Loader::csoundStart(instance) == 0, "Can't start the explicit-exit fixture");
  const double event[]{1, 0, 0.1};
  Loader::csoundEvent(instance, 0, event, 3, 0);
  require(Loader::csoundPerformKsmps(instance) != 0, "An explicit Csound exit left performance active");
}
} // namespace

int main(int argc, char **argv) {
  if (!Loader::initialize() || !Loader::scoreHostApi() || !Loader::csoundSetMessageStringCallback) return 77;
  std::cout << "Csound " << Loader::csoundGetVersion() << " at " << Loader::getLoadedPath() << '\n';
  try {
    const std::string_view mode = argc == 2 ? argv[1] : "";
    if (mode == "parked-named") parkedAndNamed();
    else if (mode == "exact-release") exactRelease();
    else if (mode == "diagnostics-bindings") diagnosticsAndBindings();
    else if (mode == "child-exit") explicitExit();
    else throw std::runtime_error("Specify a probe mode");
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
