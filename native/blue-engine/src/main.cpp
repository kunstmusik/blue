#include "csound/ConfinedRender.h"
#include "csound/CsoundLoader.h"
#include "csound/CsoundRuntimeServices.h"
#include "csound/OneShotMeters.h"
#include "engine/CsoundEngine.h"
#include "ipc/SharedMemory.h"
#include "ipc/ZmqHandler.h"
#include "process/OwnerMonitor.h"
#include "protocol/Capabilities.h"

#include <cerrno>
#include <csignal>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <iostream>
#include <optional>
#include <string>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#else
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

namespace {
blue::ZmqHandler *g_handler = nullptr;

enum class OneShotMode {
  NONE,
  PROBE,
  LIST_IO,
  RUN_UTILITY,
  RUN_CSOUND,
  RUN_CONFINED_RENDER,
  PUBLISH_CONFINED_RENDER,
  ALLOCATE_CONFINED_STAGING,
  CLEANUP_CONFINED_RENDER,
};

// One-shot stdout belongs to the caller. Drop a report if its pipe is full.
void writeProgress(uint64_t micros) {
  char line[64];
  const int length = std::snprintf(line, sizeof(line), "BLUE_PROGRESS %llu\n",
                                   static_cast<unsigned long long>(micros));
#ifdef _WIN32
  DWORD written;
  WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), line, length, &written, nullptr);
#else
  const auto written = write(STDOUT_FILENO, line, length);
  (void)written;
#endif
}

blue::CsoundProgressCallback progressOutput() {
  const char *enabled = std::getenv("BLUE_ENGINE_REPORT_PROGRESS");
  if (!enabled || std::strcmp(enabled, "1") != 0) return nullptr;
  const auto discard = [](uint64_t) {};
#ifdef _WIN32
  HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
  DWORD mode = PIPE_NOWAIT;
  if (GetFileType(output) == FILE_TYPE_PIPE &&
      !SetNamedPipeHandleState(output, &mode, nullptr, nullptr)) return discard;
#else
  struct stat status{};
  if (fstat(STDOUT_FILENO, &status) != 0) return discard;
  if (S_ISFIFO(status.st_mode) || S_ISSOCK(status.st_mode)) {
    const int flags = fcntl(STDOUT_FILENO, F_GETFL);
    if (flags < 0 || fcntl(STDOUT_FILENO, F_SETFL, flags | O_NONBLOCK) < 0)
      return discard;
    std::signal(SIGPIPE, SIG_IGN);
  }
#endif
  return writeProgress;
}

bool isAbsolutePath(const std::string &value) {
  return !value.empty() && std::filesystem::path(value).is_absolute();
}

bool isBoundedModuleName(const std::string &value) {
  return value.size() < 128 && value.find('\0') == std::string::npos;
}

class StdoutSilencer {
public:
  StdoutSilencer() {
    std::fflush(nullptr);
#ifdef _WIN32
    saved_ = _dup(_fileno(stdout));
    null_ = _open("NUL", _O_WRONLY);
    if (saved_ >= 0 && null_ >= 0) {
      _dup2(null_, _fileno(stdout));
    }
#else
    saved_ = dup(STDOUT_FILENO);
    null_ = open("/dev/null", O_WRONLY);
    if (saved_ >= 0 && null_ >= 0) {
      dup2(null_, STDOUT_FILENO);
    }
#endif
  }

  ~StdoutSilencer() {
    std::fflush(nullptr);
#ifdef _WIN32
    if (saved_ >= 0) {
      _dup2(saved_, _fileno(stdout));
    }
    if (null_ >= 0) {
      _close(null_);
    }
    if (saved_ >= 0) {
      _close(saved_);
    }
#else
    if (saved_ >= 0) {
      dup2(saved_, STDOUT_FILENO);
    }
    if (null_ >= 0) {
      close(null_);
    }
    if (saved_ >= 0) {
      close(saved_);
    }
#endif
  }

private:
  int saved_ = -1;
  int null_ = -1;
};

int runOneShot(OneShotMode mode, const std::string &csoundLibraryPath,
               const std::string &utilityName,
               const std::string &audioModule,
               const std::string &midiModule,
               const std::vector<std::string> &arguments,
               bool listOpcodes = false) {
  auto meters = mode == OneShotMode::RUN_CSOUND
                    ? blue::OneShotMeters::prepare(std::getenv("BLUE_ENGINE_METER_REQUEST"))
                    : nullptr;
  blue::CsoundLoader::unload();
  const bool loaded = blue::CsoundLoader::load(csoundLibraryPath);

  if (mode == OneShotMode::PROBE && listOpcodes) {
    std::vector<blue::CsoundOpcodeInfo> opcodes;
    std::string error;
    std::string json;
    bool queryOk = false;
    {
      StdoutSilencer silence;
      if (!loaded || !blue::CsoundLoader::initialize()) {
        error = blue::CsoundLoader::getReport().message;
      } else if (auto *csound =
                     blue::CsoundLoader::csoundCreate(nullptr, nullptr)) {
        blue::CsoundLoader::csoundCreateMessageBuffer(csound, 0);
        queryOk = blue::CsoundRuntimeServices::queryOpcodes(csound, opcodes, error);
        blue::CsoundLoader::csoundReset(csound);
        blue::CsoundLoader::csoundDestroyMessageBuffer(csound);
        blue::CsoundLoader::csoundDestroy(csound);
      } else {
        error = "Failed to create Csound instance";
      }
      // Capabilities read the loaded functions, so build the report first.
      json = blue::csoundProbeJson(blue::CsoundLoader::getReport(), &opcodes, error);
      blue::CsoundLoader::unload();
    }
    std::printf("%s\n", json.c_str());
    return queryOk ? 0 : (loaded ? 65 : 2);
  }

  if (mode == OneShotMode::PROBE) {
    std::printf("%s\n",
                blue::csoundProbeJson(blue::CsoundLoader::getReport()).c_str());
    blue::CsoundLoader::unload();
    return loaded ? 0 : 2;
  }

  if (mode == OneShotMode::LIST_IO) {
    blue::CsoundIoReport report;
    std::string error;
    blue::CsoundLoadReport loadReport;
    bool runtimeReady = false;
    bool queryOk = false;
    {
      StdoutSilencer silence;
      runtimeReady = loaded && blue::CsoundLoader::initialize();
      blue::csound::CSOUND *csound = nullptr;
      if (runtimeReady) {
        csound = blue::CsoundLoader::csoundCreate(nullptr, nullptr);
        runtimeReady = csound != nullptr;
        if (!runtimeReady) {
          error = "Failed to create Csound instance";
        }
      }
      if (runtimeReady) {
        blue::CsoundLoader::csoundCreateMessageBuffer(csound, 0);
        queryOk = blue::CsoundRuntimeServices::queryIo(
            csound, audioModule, midiModule, report, error);
        blue::CsoundRuntimeServices::drainMessages(
            csound, [&report](const std::string &message) {
              if (!message.empty()) report.diagnostics.push_back(message);
            });
        blue::CsoundLoader::csoundReset(csound);
        blue::CsoundLoader::csoundDestroyMessageBuffer(csound);
        blue::CsoundLoader::csoundDestroy(csound);
      }
      loadReport = blue::CsoundLoader::getReport();
      blue::CsoundLoader::unload();
    }
    std::printf("%s\n", blue::csoundIoJson(
                             loadReport, report, runtimeReady, error).c_str());
    return queryOk ? 0 : (loaded ? 65 : 2);
  }

  if (!loaded || !blue::CsoundLoader::initialize()) {
    std::fprintf(stderr, "%s\n", blue::CsoundLoader::getError().c_str());
    blue::CsoundLoader::unload();
    return 2;
  }

  blue::csound::CSOUND *csound = blue::CsoundLoader::csoundCreate(nullptr, nullptr);
  if (!csound) {
    std::fprintf(stderr, "Failed to create Csound instance\n");
    blue::CsoundLoader::unload();
    return 70;
  }

  blue::CsoundLoader::csoundCreateMessageBuffer(csound, 0);
  const auto onMessage = [](const std::string &message) {
    std::fwrite(message.data(), 1, message.size(), stderr);
    std::fflush(stderr);
  };
  int result = mode == OneShotMode::RUN_UTILITY
                   ? blue::CsoundRuntimeServices::runUtility(
                         csound, utilityName, arguments, onMessage)
                   : blue::CsoundRuntimeServices::runPerformance(
                         csound, arguments, onMessage, progressOutput(), meters.get());
  meters.reset();
  blue::CsoundLoader::csoundReset(csound);
  blue::CsoundLoader::csoundDestroyMessageBuffer(csound);
  blue::CsoundLoader::csoundDestroy(csound);
  blue::CsoundLoader::unload();
  return result == blue::csound::CSOUND_SUCCESS ? 0 : result;
}
}

void signalHandler(int sig) {
  (void)sig;
  if (g_handler) {
    g_handler->requestShutdown();
  }
}

void printUsage(const char *progname) {
  std::printf("Usage: %s [options]\n", progname);
  std::printf("Options:\n");
  std::printf("  --curve-stdin-v1  Required for TCP. Read 40 Z85 server secret bytes and 40 Z85 client public bytes, then EOF.\n");
  std::printf("  --port <port>   ZMQ port to listen on (default: 5555)\n");
  std::printf("  --pub-port <port>  ZMQ PUB port for engine state events (default: port + 1)\n");
  std::printf("  --control-endpoint <endpoint>  ZMQ control endpoint (instead of --port)\n");
  std::printf("  --pub-endpoint <endpoint>  ZMQ PUB endpoint (instead of --pub-port)\n");
  std::printf("  --shm <name>    Shared memory name (default: blue-engine)\n");
  std::printf("  --disable-channel-mirroring  Disable shared-memory channel mirroring\n");
  std::printf("  --disable-shared-memory  Disable shared-memory subsystem entirely\n");
  std::printf("  --disable-thread-priority-elevation  Disable perform-thread priority elevation\n");
  std::printf("  --owner-pid <pid>  Owner process PID to monitor for lifetime\n");
  std::printf("  --probe-csound --json  Print one compatibility report and exit\n");
  std::printf("  --opcodes       Add the Csound opcode list to --probe-csound\n");
  std::printf("  --list-io --json  List Csound modules and selected devices\n");
  std::printf("  --run-utility <name> -- [args...]  Run a Csound utility\n");
  std::printf("  --run-csound [--csound-owner-pid <pid>] -- [args...]  Run a Csound performance\n");
  std::printf("  --run-confined-render --root-dir <abs> --root-dev <u64> --root-ino <u64> --wav-dev <u64> --wav-ino <u64> -- [args...]  Run a descriptor-bound offline Csound performance\n");
  std::printf("  --publish-confined-render --root-dir <abs> --root-dev <u64> --root-ino <u64> --output-name <wav> --wav-dev <u64> --wav-ino <u64>  Publish an inherited WAV descriptor with no-replace semantics\n");
  std::printf("  --cleanup-confined-render [--root-dir <abs> --root-dev <u64> --root-ino <u64>] [--output-name <wav>] [--wav-dev <u64> --wav-ino <u64>]  Clean up an ownership-verified staging artifact or directory\n");
  std::printf("  --csound-library <absolute-path>  Select a specific Csound library\n");
  std::printf("  --audio-module <name>  Select an audio module for --list-io\n");
  std::printf("  --midi-module <name>  Select a MIDI module for --list-io\n");
  std::printf("  --help          Show this help message\n");
}

int main(int argc, char *argv[]) {
  int port = 5555;
  int pubPort = 0;
  bool hasPort = false;
  bool hasPubPort = false;
  bool curve = false;
  std::string shmName = "blue-engine";
  std::string controlEndpoint;
  std::string pubEndpoint;
  int64_t ownerPid = 0;
  bool csoundOwner = false;
  bool channelMirroringEnabled = true;
  bool sharedMemoryEnabled = true;
  const auto *disablePriority = std::getenv("BLUE_ENGINE_DISABLE_THREAD_PRIORITY_ELEVATION");
  bool threadPriorityElevationEnabled = !disablePriority || std::strcmp(disablePriority, "1") != 0;
  OneShotMode oneShotMode = OneShotMode::NONE;
  bool jsonOutput = false;
  bool listOpcodes = false;
  std::string csoundLibraryPath;
  std::string utilityName;
  std::string audioModule;
  std::string midiModule;
  blue::ConfinedRenderOptions confinedOptions;
  bool hasRootDir = false;
  bool hasRootDev = false;
  bool hasRootIno = false;
  bool hasWavDev = false;
  bool hasWavIno = false;
  std::vector<std::string> oneShotArguments;
  bool argumentSeparator = false;

  const auto parseUnsigned64 = [](const char *raw, uint64_t &out) -> bool {
    if (!raw || raw[0] == '\0' || raw[0] == '-') return false;
    char *endptr = nullptr;
    errno = 0;
    const unsigned long long parsed = std::strtoull(raw, &endptr, 10);
    if (errno != 0 || !endptr || *endptr != '\0') return false;
    out = static_cast<uint64_t>(parsed);
    return true;
  };

  const auto invalidTransport = [] {
    std::fprintf(stderr, "Invalid or repeated server transport option.\n");
    return 64;
  };

  // Parse arguments
  for (int i = 1; i < argc; i++) {
    if (std::strcmp(argv[i], "--") == 0) {
      argumentSeparator = true;
      continue;
    }
    if (argumentSeparator) {
      oneShotArguments.emplace_back(argv[i]);
      continue;
    }
    if (std::strcmp(argv[i], "--port") == 0 && i + 1 < argc) {
      if (hasPort || !blue::parsePort(argv[++i], port)) return invalidTransport();
      hasPort = true;
    } else if (std::strcmp(argv[i], "--pub-port") == 0 && i + 1 < argc) {
      if (hasPubPort || !blue::parsePort(argv[++i], pubPort)) return invalidTransport();
      hasPubPort = true;
    } else if (std::strcmp(argv[i], "--control-endpoint") == 0 && i + 1 < argc) {
      if (!controlEndpoint.empty() || !*argv[i + 1]) return invalidTransport();
      controlEndpoint = argv[++i];
    } else if (std::strcmp(argv[i], "--pub-endpoint") == 0 && i + 1 < argc) {
      if (!pubEndpoint.empty() || !*argv[i + 1]) return invalidTransport();
      pubEndpoint = argv[++i];
    } else if (std::strcmp(argv[i], "--curve-stdin-v1") == 0) {
      if (curve) return invalidTransport();
      curve = true;
    } else if (std::strcmp(argv[i], "--shm") == 0 && i + 1 < argc) {
      shmName = argv[++i];
    } else if ((std::strcmp(argv[i], "--owner-pid") == 0 ||
                std::strcmp(argv[i], "--csound-owner-pid") == 0) && i + 1 < argc) {
      const auto *option = argv[i];
      csoundOwner = std::strcmp(option, "--csound-owner-pid") == 0;
      uint64_t pid = 0;
      if (ownerPid || !parseUnsigned64(argv[++i], pid) || !pid || pid > UINT32_MAX) {
        std::fprintf(stderr, "Invalid or repeated %s value\n", option);
        return 64;
      }
      ownerPid = static_cast<int64_t>(pid);
    } else if (std::strcmp(argv[i], "--disable-channel-mirroring") == 0) {
      channelMirroringEnabled = false;
    } else if (std::strcmp(argv[i], "--disable-shared-memory") == 0) {
      sharedMemoryEnabled = false;
    } else if (std::strcmp(argv[i], "--disable-thread-priority-elevation") == 0) {
      threadPriorityElevationEnabled = false;
    } else if (std::strcmp(argv[i], "--probe-csound") == 0) {
      oneShotMode = OneShotMode::PROBE;
    } else if (std::strcmp(argv[i], "--opcodes") == 0) {
      listOpcodes = true;
    } else if (std::strcmp(argv[i], "--list-io") == 0) {
      oneShotMode = OneShotMode::LIST_IO;
    } else if (std::strcmp(argv[i], "--run-utility") == 0 && i + 1 < argc) {
      oneShotMode = OneShotMode::RUN_UTILITY;
      utilityName = argv[++i];
    } else if (std::strcmp(argv[i], "--run-csound") == 0) {
      oneShotMode = OneShotMode::RUN_CSOUND;
    } else if (std::strcmp(argv[i], "--run-confined-render") == 0) {
      oneShotMode = OneShotMode::RUN_CONFINED_RENDER;
    } else if (std::strcmp(argv[i], "--publish-confined-render") == 0) {
      oneShotMode = OneShotMode::PUBLISH_CONFINED_RENDER;
    } else if (std::strcmp(argv[i], "--allocate-confined-staging") == 0) {
      oneShotMode = OneShotMode::ALLOCATE_CONFINED_STAGING;
    } else if (std::strcmp(argv[i], "--cleanup-confined-render") == 0) {
      oneShotMode = OneShotMode::CLEANUP_CONFINED_RENDER;
    } else if (std::strcmp(argv[i], "--root-dir") == 0 && i + 1 < argc) {
      confinedOptions.rootDir = argv[++i];
      hasRootDir = true;
    } else if (std::strcmp(argv[i], "--root-dev") == 0 && i + 1 < argc) {
      if (!parseUnsigned64(argv[++i], confinedOptions.expectedDev)) {
        std::fprintf(stderr, "Invalid --root-dev value\n");
        return 64;
      }
      hasRootDev = true;
    } else if (std::strcmp(argv[i], "--root-ino") == 0 && i + 1 < argc) {
      if (!parseUnsigned64(argv[++i], confinedOptions.expectedIno)) {
        std::fprintf(stderr, "Invalid --root-ino value\n");
        return 64;
      }
      hasRootIno = true;
    } else if (std::strcmp(argv[i], "--wav-dev") == 0 && i + 1 < argc) {
      if (!parseUnsigned64(argv[++i], confinedOptions.wavDev)) {
        std::fprintf(stderr, "Invalid --wav-dev value\n");
        return 64;
      }
      hasWavDev = true;
    } else if (std::strcmp(argv[i], "--wav-ino") == 0 && i + 1 < argc) {
      if (!parseUnsigned64(argv[++i], confinedOptions.wavIno)) {
        std::fprintf(stderr, "Invalid --wav-ino value\n");
        return 64;
      }
      hasWavIno = true;
    } else if (std::strcmp(argv[i], "--output-name") == 0 && i + 1 < argc) {
      confinedOptions.outputName = argv[++i];
    } else if (std::strcmp(argv[i], "--json") == 0) {
      jsonOutput = true;
    } else if (std::strcmp(argv[i], "--csound-library") == 0 &&
               i + 1 < argc) {
      csoundLibraryPath = argv[++i];
    } else if (std::strcmp(argv[i], "--audio-module") == 0 && i + 1 < argc) {
      audioModule = argv[++i];
    } else if (std::strcmp(argv[i], "--midi-module") == 0 && i + 1 < argc) {
      midiModule = argv[++i];
    } else if (std::strcmp(argv[i], "--help") == 0) {
      printUsage(argv[0]);
      return 0;
    } else {
      std::fprintf(stderr, "Unknown option: %s\n", argv[i]);
      printUsage(argv[0]);
      return 64;
    }
  }

  const bool explicitEndpoints = !controlEndpoint.empty() || !pubEndpoint.empty();
  if (oneShotMode != OneShotMode::NONE && (curve || hasPort || hasPubPort || explicitEndpoints)) {
    std::fprintf(stderr, "Server transport options cannot be used in one-shot modes.\n");
    return 64;
  }

  if (csoundOwner && oneShotMode != OneShotMode::RUN_CSOUND) {
    std::fprintf(stderr, "--csound-owner-pid requires --run-csound\n");
    return 64;
  }

  if (listOpcodes && oneShotMode != OneShotMode::PROBE) {
    std::fprintf(stderr, "--opcodes requires --probe-csound\n");
    return 64;
  }

  if (oneShotMode == OneShotMode::PROBE || oneShotMode == OneShotMode::LIST_IO) {
    if (!jsonOutput || (!csoundLibraryPath.empty() &&
                        !isAbsolutePath(csoundLibraryPath))) {
      std::fprintf(stderr,
                   "JSON Csound modes require --json and any --csound-library "
                   "value must be absolute\n");
      return 64;
    }
    if (oneShotMode == OneShotMode::PROBE &&
        (!audioModule.empty() || !midiModule.empty() || !oneShotArguments.empty())) {
      std::fprintf(stderr, "--probe-csound cannot select modules or arguments\n");
      return 64;
    }
    if (oneShotMode == OneShotMode::LIST_IO && !oneShotArguments.empty()) {
      std::fprintf(stderr, "--list-io does not accept arguments after --\n");
      return 64;
    }
    if (oneShotMode == OneShotMode::LIST_IO &&
        ((!audioModule.empty() && !isBoundedModuleName(audioModule)) ||
         (!midiModule.empty() && !isBoundedModuleName(midiModule)))) {
      std::fprintf(stderr, "Selected Csound module name is too long or invalid\n");
      return 64;
    }
    return runOneShot(oneShotMode, csoundLibraryPath, utilityName, audioModule,
                      midiModule, oneShotArguments, listOpcodes);
  }

  if (oneShotMode == OneShotMode::RUN_UTILITY ||
      oneShotMode == OneShotMode::RUN_CSOUND) {
    if (jsonOutput || !audioModule.empty() || !midiModule.empty() ||
        (!csoundLibraryPath.empty() && !isAbsolutePath(csoundLibraryPath))) {
      std::fprintf(stderr,
                   "Execution modes reject --json/modules and require an "
                   "absolute --csound-library value\n");
      return 64;
    }
    if (oneShotMode == OneShotMode::RUN_UTILITY && utilityName.empty()) {
      std::fprintf(stderr, "--run-utility requires a utility name\n");
      return 64;
    }
    if (oneShotMode == OneShotMode::RUN_UTILITY &&
        (utilityName == "--" || !isBoundedModuleName(utilityName) || utilityName.find('/') != std::string::npos ||
         utilityName.find('\\') != std::string::npos)) {
      std::fprintf(stderr, "--run-utility name is invalid\n");
      return 64;
    }
    // No server loop can retire a blocked one-shot. Exit only this process
    // on owner loss, without entering Csound or touching files on the watcher.
    blue::OwnerMonitor owner;
    if (oneShotMode == OneShotMode::RUN_CSOUND && ownerPid &&
        !owner.start(ownerPid, [] { std::_Exit(1); }, blue::OwnerMonitor::Mode::OneShot)) {
      std::fprintf(stderr, "Cannot monitor the direct Csound owner\n");
      return 1;
    }
    return runOneShot(oneShotMode, csoundLibraryPath, utilityName, audioModule,
                      midiModule, oneShotArguments);
  }

  const bool anyRootFlag = hasRootDir || hasRootDev || hasRootIno;
  const bool completeRootFlags =
      isAbsolutePath(confinedOptions.rootDir) && hasRootDev && hasRootIno;
  const bool anyWavFlag = hasWavDev || hasWavIno;
  const bool completeWavFlags = hasWavDev && hasWavIno;
  confinedOptions.hasRoot = completeRootFlags;
  confinedOptions.hasWav = completeWavFlags;

  if (oneShotMode == OneShotMode::PUBLISH_CONFINED_RENDER) {
    if (jsonOutput || !audioModule.empty() || !midiModule.empty() ||
        !csoundLibraryPath.empty() || !oneShotArguments.empty() ||
        !completeRootFlags || !completeWavFlags ||
        confinedOptions.outputName.empty()) {
      std::fprintf(stderr, "Invalid confined WAV publication arguments\n");
      return 64;
    }
    return blue::publishConfinedRender(confinedOptions);
  }

  if (oneShotMode == OneShotMode::ALLOCATE_CONFINED_STAGING) {
    if (jsonOutput || !audioModule.empty() || !midiModule.empty() ||
        !csoundLibraryPath.empty() || !completeRootFlags || anyWavFlag ||
        oneShotArguments.size() > 1) {
      std::fprintf(stderr, "Invalid confined staging allocation arguments\n");
      return 64;
    }
    return blue::allocateConfinedStaging(
        confinedOptions, oneShotArguments.empty() ? "" : oneShotArguments.front());
  }

  if (oneShotMode == OneShotMode::CLEANUP_CONFINED_RENDER) {
    if (jsonOutput || !audioModule.empty() || !midiModule.empty() ||
        !csoundLibraryPath.empty() || !oneShotArguments.empty() ||
        (anyRootFlag && !completeRootFlags) ||
        (anyWavFlag && !completeWavFlags) ||
        (!completeRootFlags && !completeWavFlags)) {
      std::fprintf(stderr, "Invalid confined staging cleanup arguments\n");
      return 64;
    }
    return blue::cleanupConfinedRender(confinedOptions);
  }

  if (oneShotMode == OneShotMode::RUN_CONFINED_RENDER) {
    if (jsonOutput || !audioModule.empty() || !midiModule.empty() ||
        (!csoundLibraryPath.empty() && !isAbsolutePath(csoundLibraryPath)) ||
        !completeRootFlags || !completeWavFlags ||
        !confinedOptions.outputName.empty()) {
      std::fprintf(stderr,
                   "--run-confined-render requires absolute --root-dir, "
                   "--root-dev, --root-ino, --wav-dev, --wav-ino, and rejects --json/modules\n");
      return 64;
    }
    return blue::runConfinedRender(confinedOptions, csoundLibraryPath,
                                   oneShotArguments);
  }

  if (jsonOutput || !csoundLibraryPath.empty() || !audioModule.empty() ||
      !midiModule.empty() || !oneShotArguments.empty() || anyRootFlag ||
      anyWavFlag || !confinedOptions.outputName.empty()) {
    std::fprintf(stderr,
                 "--json, --csound-library, and confined-render flags are valid "
                 "only with their corresponding one-shot modes\n");
    return 64;
  }

  if (!explicitEndpoints) {
    controlEndpoint = "tcp://127.0.0.1:" + std::to_string(port);
    pubEndpoint = "tcp://127.0.0.1:" + std::to_string(hasPubPort ? pubPort : port + 1);
  }
  if ((explicitEndpoints && (hasPort || hasPubPort)) ||
      !blue::validServerEndpoints(controlEndpoint, pubEndpoint, curve)) {
    std::fprintf(stderr, "Use paired IPC endpoints or loopback TCP with --curve-stdin-v1.\n");
    return 64;
  }

  std::optional<blue::CurveCredentials> credentials;
  if (curve) {
    // A leaked copy of the pipe writer must not strand the child on owner
    // exit. No engine, shared memory or sockets exist during this read.
    blue::OwnerMonitor bootstrapOwner;
    if (ownerPid > 0 && !bootstrapOwner.start(ownerPid, [] { std::_Exit(1); })) {
      std::fprintf(stderr, "Failed to monitor owner during TCP authentication.\n");
      return 1;
    }
#ifdef _WIN32
    if (_setmode(_fileno(stdin), _O_BINARY) == -1) {
      std::fprintf(stderr, "Cannot open TCP authentication input in binary mode.\n");
      return 64;
    }
#endif
    if (!blue::readCurveCredentials(std::cin, credentials.emplace()) || std::ferror(stdin)) {
      std::fprintf(stderr, "Invalid TCP authentication input.\n");
      return 64;
    }
  }

  // Load Csound library
  if (!blue::CsoundLoader::load()) {
    std::fprintf(stderr, "%s\n", blue::CsoundLoader::getError().c_str());
    return 1;
  }
  std::printf("Csound loaded from: %s\n",
              blue::CsoundLoader::getLoadedPath().c_str());

  // Setup signal handlers
  std::signal(SIGINT, signalHandler);
  std::signal(SIGTERM, signalHandler);

  // Create shared memory
  blue::SharedMemory shm;
  if (sharedMemoryEnabled) {
    if (!shm.create(shmName)) {
      std::fprintf(stderr, "Failed to create shared memory\n");
      return 1;
    }
    std::printf("Shared memory created: %s\n", shm.getName().c_str());
  } else {
    std::printf("Shared memory disabled (baseline mode).\n");
  }

  // Create engine and handler
  blue::CsoundEngine engine;
  engine.setThreadPriorityElevationEnabled(threadPriorityElevationEnabled);
  if (sharedMemoryEnabled && channelMirroringEnabled) {
    engine.setSharedMemory(&shm); // Connect shared-memory read mirror
  } else {
    std::printf("Channel mirroring disabled (baseline mode).\n");
  }
  blue::ZmqHandler handler(engine, shm, shmName);
  g_handler = &handler;

  // Validate and start owner monitoring before opening IPC endpoints. The
  // monitor owns no ZeroMQ socket, so its callback can safely request shutdown
  // from its watcher thread.
  blue::OwnerMonitor ownerMonitor;
  if (ownerPid > 0) {
    if (!ownerMonitor.start(ownerPid, [&handler]() {
          handler.requestShutdown();
        })) {
      std::fprintf(stderr, "Failed to start owner process monitor for PID %lld\n",
                   static_cast<long long>(ownerPid));
      return 1;
    }
    std::printf("Monitoring owner process PID: %lld\n",
                static_cast<long long>(ownerPid));
  }

  const auto bound = handler.bind(controlEndpoint, pubEndpoint, credentials ? &*credentials : nullptr);
  credentials.reset();
  if (!bound) {
    // Let EngineSession distinguish contention even if exit arrives before stderr.
    return handler.bindAddressInUse() ? 73 : 1;
  }

  // Main loop
  std::printf("blue-engine ready. Press Ctrl+C to quit.\n");
  std::fflush(stdout);
  while (handler.processOne()) {
    // Continue processing
  }

  ownerMonitor.stop();
  if (!handler.isShutdownRequested()) {
    std::fprintf(stderr, "blue-engine server loop failed.\n");
    return 1;
  }

  std::printf("blue-engine shutdown complete.\n");
  return 0;
}
