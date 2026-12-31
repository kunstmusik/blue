#include "csound/CsoundLoader.h"
#include "csound/CsoundRuntimeServices.h"
#include "csound/OneShotMeters.h"

#ifndef _WIN32
#include <fcntl.h>
#include <unistd.h>
#include <chrono>
#include <thread>
#endif

#include <cassert>
#include <cstring>
#include <deque>
#include <iostream>

namespace {

char audioName[] = "Fake output";
char audioId[] = "fake-out";
char audioModule[] = "fake-audio";
char midiName[] = "Fake MIDI";
char midiInterface[] = "Fake interface";
char midiId[] = "fake-midi";
char midiModule[] = "fake-midi-module";
char moduleAudioName[] = "fake-audio";
char moduleAudioType[] = "audio";
char moduleMidiName[] = "fake-midi-module";
char moduleMidiType[] = "midi";
char utilityName[] = "sndinfo";
char *utilities[] = {utilityName, nullptr};
char *unloadedUtilities[] = {nullptr};
bool utilityModulesLoaded = false;
std::string message;
std::deque<std::string> messageQueue;
int performCalls = 0;
std::vector<uint64_t> progressTimes;
int audioCountOverride = 0;
int midiCountOverride = 0;
int utilityResultOverride = 0;

int32_t getModule(blue::csound::CSOUND *, int32_t index, char **name,
                  char **type) {
  if (index == 0) {
    *name = moduleAudioName;
    *type = moduleAudioType;
    return 0;
  }
  if (index == 1) {
    *name = moduleMidiName;
    *type = moduleMidiType;
    return 0;
  }
  return -1;
}

void setAudioModule(blue::csound::CSOUND *, const char *) {}
void setMidiModule(blue::csound::CSOUND *, const char *) {}

int32_t getAudioDevices(blue::csound::CSOUND *,
                        blue::csound::CS_AUDIODEVICE *list,
                        int32_t isOutput) {
  if (audioCountOverride != 0) return audioCountOverride;
  if (!isOutput) {
    return 0;
  }
  if (!list) {
    return 2;
  }
  std::strncpy(list[0].device_name, audioName,
               sizeof(list[0].device_name) - 1);
  std::strncpy(list[0].device_id, audioId,
               sizeof(list[0].device_id) - 1);
  std::strncpy(list[0].rt_module, audioModule,
               sizeof(list[0].rt_module) - 1);
  list[0].max_nchnls = 2;
  list[0].isOutput = 1;
  list[1] = list[0];
  return 2;
}

int32_t getMidiDevices(blue::csound::CSOUND *,
                       blue::csound::CS_MIDIDEVICE *list,
                       int32_t isOutput) {
  if (midiCountOverride != 0) return midiCountOverride;
  if (!isOutput) {
    return 0;
  }
  if (!list) {
    return 1;
  }
  std::strncpy(list[0].device_name, midiName,
               sizeof(list[0].device_name) - 1);
  std::strncpy(list[0].interface_name, midiInterface,
               sizeof(list[0].interface_name) - 1);
  std::strncpy(list[0].device_id, midiId,
               sizeof(list[0].device_id) - 1);
  std::strncpy(list[0].midi_module, midiModule,
               sizeof(list[0].midi_module) - 1);
  list[0].isOutput = 1;
  return 1;
}

char **listUtilities(blue::csound::CSOUND *) {
  return utilityModulesLoaded ? utilities : unloadedUtilities;
}
void deleteUtilityList(blue::csound::CSOUND *, char **) {}

int32_t runUtility(blue::csound::CSOUND *, const char *name, int32_t argc,
                   char **argv) {
  utilityModulesLoaded = true;
  assert(argc >= 1 && std::strcmp(name, argv[0]) == 0);
  if (std::strcmp(name, utilityName) != 0) {
    message = "utility not found\n";
    return -1;
  }
  assert(argc == 2);
  assert(std::strcmp(argv[1], "fixture with spaces.aif") == 0);
  message = "utility message\n";
  return utilityResultOverride;
}

void createMessageBuffer(blue::csound::CSOUND *, int32_t) {}
const char *firstMessage(blue::csound::CSOUND *) {
  if (!messageQueue.empty()) {
    return messageQueue.front().c_str();
  }
  return message.empty() ? "" : message.c_str();
}
void popMessage(blue::csound::CSOUND *) {
  if (!messageQueue.empty()) {
    messageQueue.pop_front();
  } else {
    message.clear();
  }
}
int32_t messageCount(blue::csound::CSOUND *) {
  if (!messageQueue.empty()) {
    return static_cast<int32_t>(messageQueue.size());
  }
  return message.empty() ? 0 : 1;
}
void destroyMessageBuffer(blue::csound::CSOUND *) {}

int32_t compile(blue::csound::CSOUND *, int32_t argc, const char **argv) {
  assert(argc == 2);
  assert(std::strcmp(argv[0], "csound") == 0);
  message = "compile message\n";
  return 0;
}
int start(blue::csound::CSOUND *) { return 0; }
int perform(blue::csound::CSOUND *) {
  message = "perform message\n";
  return performCalls++ == 0 ? 0 : 1;
}

void installFakeSymbols() {
  blue::CsoundLoader::csoundGetModule = getModule;
  blue::CsoundLoader::csoundSetRTAudioModule = setAudioModule;
  blue::CsoundLoader::csoundSetMIDIModule = setMidiModule;
  blue::CsoundLoader::csoundGetAudioDevList = getAudioDevices;
  blue::CsoundLoader::csoundGetMIDIDevList = getMidiDevices;
  blue::CsoundLoader::csoundListUtilities = listUtilities;
  blue::CsoundLoader::csoundDeleteUtilityList = deleteUtilityList;
  blue::CsoundLoader::csoundRunUtility = runUtility;
  blue::CsoundLoader::csoundCreateMessageBuffer = createMessageBuffer;
  blue::CsoundLoader::csoundGetFirstMessage = firstMessage;
  blue::CsoundLoader::csoundPopFirstMessage = popMessage;
  blue::CsoundLoader::csoundGetMessageCnt = messageCount;
  blue::CsoundLoader::csoundDestroyMessageBuffer = destroyMessageBuffer;
  blue::CsoundLoader::csoundCompile = compile;
  blue::CsoundLoader::csoundStart = start;
  blue::CsoundLoader::csoundPerformKsmps = perform;
}



int requestFailures = 0;
void check(bool condition, const char *message) {
  if (!condition) {
    std::cerr << message << '\n';
    ++requestFailures;
  }
}

std::string keys(size_t count, const std::string &prefix = {}) {
  std::string result;
  for (size_t i = 0; i < count; ++i) {
    if (i) result += ',';
    result += prefix + std::to_string(100 + i);
  }
  return result;
}

#ifndef _WIN32
// Hold the sender at the header, merge a one-window burst, then make all
// later observations invalid. The peak must reach the reader before teardown.
bool pendingPeakSurvivesInvalidInput(blue::csound::CSOUND *csound) {
  using Loader = blue::CsoundLoader;
  using Instance = blue::csound::CSOUND;
  static double amplitude = 0;
  Loader::csoundGetChannels = [](Instance *, int32_t) -> uint32_t { return 1; };
  Loader::csoundGet0dBFS = [](Instance *) { return 8.; };
  Loader::csoundGetChannelPtr = [](Instance *, void **ptr, const char *, int32_t type) -> int32_t {
    *ptr = &amplitude;
    return type ? 0 : blue::csound::CSOUND_CONTROL_CHANNEL | blue::csound::CSOUND_OUTPUT_CHANNEL;
  };
  const int saved = dup(STDIN_FILENO);
  int ends[2];
  if (saved < 0 || pipe(ends) || dup2(ends[1], STDIN_FILENO) < 0) return false;
  close(ends[1]);
  if (fcntl(ends[0], F_SETFL, O_NONBLOCK) < 0) return false;
  auto meters = blue::OneShotMeters::prepare("1:1:x");
  if (!meters) return false;
  char bytes[4096]{};
  size_t padding = 0;
  for (;;) {
    const auto written = write(STDIN_FILENO, bytes, sizeof(bytes));
    if (written <= 0) break;
    padding += static_cast<size_t>(written);
  }
  if (!padding) return false;
  // The installed fake 48 kHz / 480 samples uses four blocks per window.
  meters->start(csound);
  meters->onCompletedBlock(4);
  amplitude = 8.;
  meters->onCompletedBlock(8);
  amplitude = 0.;
  meters->onCompletedBlock(12);
  amplitude = -1.;
  std::string received;
  const std::string header = "1:1:x\n";
  const auto expected = padding + header.size() + 2 * 24;
  const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(3);
  for (uint64_t block = 16; received.size() < expected &&
       std::chrono::steady_clock::now() < deadline; block += 4) {
    meters->onCompletedBlock(block);
    const auto n = read(ends[0], bytes, sizeof(bytes));
    if (n > 0) received.append(bytes, static_cast<size_t>(n));
    else std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
  meters.reset();
  close(ends[0]);
  const int restored = dup2(saved, STDIN_FILENO);
  close(saved);
  // The second record is sequence 3, zero RMS, unit peak, in little-endian.
  const std::string second("\x03\0\0\0\0\0\0\0\0\0\0\0\0\0\x80\x3f", 16);
  return restored >= 0 && received.size() == expected &&
         received.compare(padding, header.size(), header) == 0 &&
         received.compare(padding + header.size() + 24, second.size(), second) == 0;
}
#endif

bool checkMeterRequests() {
  const auto parsed = blue::parseOneShotMeterRequest("1:2:sub_Master,0");
  check(parsed && parsed->outputs == 2 &&
            parsed->keys == std::vector<std::string>{"sub_Master", "0"},
        "request must preserve strip order and output count");

  for (const auto malformed : {"", "1", "1:", "1:2", "1:2:", "1:2:x,",
                                "2:2:key", "1:2:x,x", "1:2:,x", "1:2:x,,y",
                                "1:0:x", "1:02:x", "1:257:x", "1:+2:x",
                                "1:-2:x", "1:2.0:x", "1:2:x,y z", "1:2:x\ny",
                                "1:2:x-1", "1:2:über", "1:2:x:y",
                                "1:9000000000000000000000000000:x"}) {
    check(!blue::parseOneShotMeterRequest(malformed), malformed);
  }

  check(blue::parseOneShotMeterRequest("1:16:" + keys(256, std::string(39, 'a'))).has_value(),
        "maximum strip count, key length and total output pairs must be supported");
  check(blue::parseOneShotMeterRequest("1:256:" + keys(16)).has_value(),
        "maximum output count must be supported");
  check(!blue::parseOneShotMeterRequest("1:16:" + keys(257)),
        "strip limit must be enforced before appending");
  check(!blue::parseOneShotMeterRequest("1:256:" + keys(17)),
        "strip/output product limit must be enforced before appending");
  check(!blue::parseOneShotMeterRequest("1:1:" + keys(1, std::string(40, 'a'))),
        "reject overlong key");
  check(!blue::parseOneShotMeterRequest("1:1:" +
                                       std::string(blue::kMaxOneShotMeterRequestBytes, 'a')),
        "reject overlong request");
  return requestFailures == 0;
}

char opcodeName[] = "oscili";
char opcodeOutputs[] = "a";
char opcodeInputs[] = "kkjo";
int32_t opcodeCountOverride = 0;
int opcodeDisposals = 0;
blue::csound::OpcodeListEntry opcodeEntries[2];

int opcodeModuleQueries = 0;

int32_t queryOpcodeModule(blue::csound::CSOUND *, int32_t, char **, char **) {
  ++opcodeModuleQueries;
  return -1;
}

int32_t newOpcodeList(blue::csound::CSOUND *,
                      blue::csound::OpcodeListEntry **list) {
  assert(opcodeModuleQueries > 0); // Plugins load before the list is taken.
  if (opcodeCountOverride < 0) return opcodeCountOverride;
  opcodeEntries[0] = {opcodeName, opcodeOutputs, opcodeInputs, 0, 0};
  opcodeEntries[1] = {opcodeName, nullptr, nullptr, 0, 1};
  *list = opcodeEntries;
  return 2;
}

void disposeOpcodeList(blue::csound::CSOUND *,
                       blue::csound::OpcodeListEntry *) {
  ++opcodeDisposals;
}

void testOpcodeListing(blue::csound::CSOUND *csound) {
  std::vector<blue::CsoundOpcodeInfo> opcodes;
  std::string error;
  const auto previousGetModule = blue::CsoundLoader::csoundGetModule;
  blue::CsoundLoader::csoundGetModule = queryOpcodeModule;
  blue::CsoundLoader::csoundNewOpcodeList = newOpcodeList;
  blue::CsoundLoader::csoundDisposeOpcodeList = nullptr;
  assert(!blue::CsoundRuntimeServices::queryOpcodes(csound, opcodes, error));
  assert(error == "Csound opcode listing symbols are unavailable");
  blue::CsoundLoader::csoundDisposeOpcodeList = disposeOpcodeList;

  assert(blue::CsoundRuntimeServices::queryOpcodes(csound, opcodes, error));
  assert(opcodeDisposals == 1 && opcodes.size() == 2);
  assert(opcodes[0].name == "oscili" && opcodes[0].outputs == "a" &&
         opcodes[0].inputs == "kkjo" && !opcodes[0].deprecated);
  assert(opcodes[1].outputs.empty() && opcodes[1].inputs.empty() &&
         opcodes[1].deprecated);

  opcodeCountOverride = -1;
  assert(!blue::CsoundRuntimeServices::queryOpcodes(csound, opcodes, error));
  assert(opcodes.empty() && error == "Csound could not list its opcodes");
  blue::CsoundLoader::csoundNewOpcodeList = nullptr;
  blue::CsoundLoader::csoundDisposeOpcodeList = nullptr;
  blue::CsoundLoader::csoundGetModule = previousGetModule;
}

} // namespace

int main() {
  if (!checkMeterRequests()) return 1;
  installFakeSymbols();
  auto *csound = reinterpret_cast<blue::csound::CSOUND *>(0x1);

  blue::CsoundIoReport report;
  std::string error;
  assert(blue::CsoundRuntimeServices::queryIo(
      csound, "fake-audio", "fake-midi-module", report, error));
  assert(error.empty());
  assert(report.audioModules.size() == 1);
  assert(report.midiModules.size() == 1);
  assert(report.audioInputs.empty());
  assert(report.audioOutputs.size() == 1);
  assert(report.audioOutputs.front().deviceId == "fake-out");
  assert(report.midiOutputs.size() == 1);
  assert(report.midiOutputs.front().interfaceName == "Fake interface");

  audioCountOverride = -1;
  assert(!blue::CsoundRuntimeServices::queryIo(
      csound, "fake-audio", "", report, error));
  assert(error.find("audio device query failed") != std::string::npos);
  audioCountOverride = 0;
  midiCountOverride = -1;
  assert(!blue::CsoundRuntimeServices::queryIo(
      csound, "", "fake-midi-module", report, error));
  assert(error.find("MIDI device query failed") != std::string::npos);
  midiCountOverride = 0;

  assert(!blue::CsoundRuntimeServices::queryIo(
      csound, "missing", "", report, error));
  assert(error.find("unavailable") != std::string::npos);

  std::string output;
  const auto firstUtility = blue::CsoundRuntimeServices::runUtility(
      csound, "sndinfo", {"fixture with spaces.aif"},
      [&output](const std::string &value) { output += value; });
  if (firstUtility != 0 || !utilityModulesLoaded || output != "utility message\n") {
    std::cerr << "First utility request must be able to load its default modules\n";
    return 1;
  }

  output.clear();
  utilityResultOverride = 1;
  assert(blue::CsoundRuntimeServices::runUtility(
             csound, "sndinfo", {"fixture with spaces.aif"},
             [&output](const std::string &value) { output += value; }) == 1);
  utilityResultOverride = 0;

  output.clear();
  assert(blue::CsoundRuntimeServices::runUtility(
             csound, "missing-utility", {},
             [&output](const std::string &value) { output += value; }) == 65);
  assert(output.find("unavailable") != std::string::npos);

  output.clear();
  performCalls = 0;
  assert(blue::CsoundRuntimeServices::runPerformance(
             csound, {"fixture.csd"},
             [&output](const std::string &value) { output += value; }) == 0);
  assert(output.find("compile message") != std::string::npos);
  assert(output.find("perform message") != std::string::npos);

  blue::CsoundLoader::csoundGetSr = [](blue::csound::CSOUND *) { return 48000.0; };
  blue::CsoundLoader::csoundGetKsmps = [](blue::csound::CSOUND *) { return 480; };
  blue::CsoundLoader::csoundErrCnt = [](blue::csound::CSOUND *) { return 0; };
  const auto progress = [](uint64_t time) { progressTimes.push_back(time); };
  blue::CsoundLoader::csoundPerformKsmps = [](blue::csound::CSOUND *) {
    return performCalls++ < 9 ? 0 : 1;
  };
  performCalls = 0;
  const auto result = blue::CsoundRuntimeServices::runPerformance(
      csound, {"fixture.csd"}, {}, progress);
  if (result != 0 || progressTimes != std::vector<uint64_t>{0, 40000, 80000, 90000})
    return 1;
  // A deleted note can leave an error even when perform returns end-of-score.
  blue::CsoundLoader::csoundErrCnt = [](blue::csound::CSOUND *) { return 1; };
  if (blue::CsoundRuntimeServices::runPerformance(
          csound, {"fixture.csd"}, {}, progress) == 0 ||
      blue::CsoundRuntimeServices::runPerformance(csound, {"fixture.csd"}, {}) != 0)
    return 1;
  blue::CsoundLoader::csoundErrCnt = nullptr;
  if (blue::CsoundRuntimeServices::runPerformance(
          csound, {"fixture.csd"}, {}, progress) == 0)
    return 1;
  progressTimes.clear();
  blue::CsoundLoader::csoundStart = [](blue::csound::CSOUND *) { return -1; };
  if (blue::CsoundRuntimeServices::runPerformance(
          csound, {"fixture.csd"}, {}, progress) != -1 || !progressTimes.empty())
    return 1;
  installFakeSymbols();

  // Offline renders can produce far more than one k-cycle's worth of
  // diagnostics. Verify that the batched drain keeps every line instead of
  // truncating at the old per-call safety limit.
  output.clear();
  messageQueue.assign(100000, "bulk message\n");
  performCalls = 0;
  assert(blue::CsoundRuntimeServices::runPerformance(
             csound, {"fixture.csd"},
             [&output](const std::string &value) { output += value; }) == 0);
  size_t bulkLines = 0;
  for (size_t position = 0;
       (position = output.find("bulk message\n", position)) != std::string::npos;
       position += std::strlen("bulk message\n")) {
    ++bulkLines;
  }
  assert(bulkLines == 100000);

  // Test batched multi-message draining
  output.clear();
  messageQueue = {"line 1\n", "line 2\n", "line 3\n"};
  blue::CsoundRuntimeServices::drainMessages(
      csound, [&output](const std::string &value) { output += value; });
  assert(output == "line 1\nline 2\nline 3\n");

  testOpcodeListing(csound);

  // A caller may intentionally suppress diagnostics, but the Csound queue
  // must still be consumed so message-heavy offline work cannot retain an
  // unbounded backlog.
  messageQueue = {"discarded 1\n", "discarded 2\n"};
  blue::CsoundRuntimeServices::drainMessages(csound, {});
  assert(messageQueue.empty());

#ifndef _WIN32
  if (!pendingPeakSurvivesInvalidInput(csound)) {
    std::cerr << "meter peak not delivered after receiver recovered\n";
    return 1;
  }
#endif
  std::cout << "Csound runtime service tests passed\n";
  return 0;
}
