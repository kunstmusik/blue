// Exercise the same inherited endpoints and CLI as the desktop Player.
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <optional>
#include <sstream>
#include <stdexcept>
#include <string>
#include <string_view>
#include <thread>
#include <vector>

namespace {

using namespace std::chrono_literals;
namespace fs = std::filesystem;

const std::string kPrefix = "sub_twelve_thirty_four_fifty_sixty_sevent";
const std::string kFirst = kPrefix + "1";
const std::string kSecond = kPrefix + "2";
static_assert(sizeof(float) == 4);
const std::string kRequest = "1:2:" + kSecond + "," + kFirst;

enum class Endpoint { Socket, Pipe, ClosedReader, StalledReader, RetainedWriter, RegularFile };

std::vector<std::string> pressureKeys() {
  std::vector<std::string> keys;
  for (int i = 100; i < 356; ++i) {
    keys.push_back(std::string(39, 't') + std::to_string(i));
  }
  return keys;
}

void require(bool condition, const std::string &message) {
  if (!condition) throw std::runtime_error(message);
}

struct RunResult {
  int status;
  std::string meters;
  std::string progress;
  std::string diagnostics;
};

struct TempDir {
  TempDir() {
    auto base = (fs::temp_directory_path() / "blue-engine-meters-XXXXXX").string();
    const auto dir = mkdtemp(base.data());
    require(dir != nullptr, "create test directory");
    path = dir;
  }

  ~TempDir() {
    std::error_code error;
    fs::remove_all(path, error);
  }

  fs::path path;
};

std::string readFile(const fs::path &path) {
  std::ifstream file(path, std::ios::binary);
  require(file.is_open(), "open " + path.string());
  std::ostringstream buffer;
  buffer << file.rdbuf();
  return buffer.str();
}

RunResult run(const fs::path &directory, const std::string &engine,
              std::vector<std::string> arguments, Endpoint endpoint,
              const std::optional<std::string> &request) {
  int stream[2]{-1, -1};
  switch (endpoint) {
  case Endpoint::Socket:
  case Endpoint::ClosedReader:
  case Endpoint::StalledReader:
    require(socketpair(AF_UNIX, SOCK_STREAM, 0, stream) == 0, "make socketpair");
    if (endpoint == Endpoint::StalledReader) {
      int capacity = 1024;
      require(setsockopt(stream[1], SOL_SOCKET, SO_SNDBUF, &capacity, sizeof(capacity)) == 0,
              "constrain socket capacity");
    }
    break;
  case Endpoint::Pipe:
  case Endpoint::RetainedWriter:
    require(pipe(stream) == 0, "make pipe");
    break;
  case Endpoint::RegularFile:
    break;
  }

  const auto progress = directory / "stdout";
  const auto diagnostics = directory / "stderr";
  const auto badEndpoint = directory / "bad-endpoint";
  if (endpoint == Endpoint::RegularFile) {
    stream[1] = open(badEndpoint.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
    require(stream[1] >= 0, "open unrelated stdin file");
  }
  const auto pid = fork();
  require(pid >= 0, "fork engine");
  if (pid == 0) {
    const auto output = open(progress.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
    const auto error = open(diagnostics.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
    if (output < 0 || error < 0 || dup2(output, STDOUT_FILENO) < 0 ||
        dup2(error, STDERR_FILENO) < 0 || dup2(stream[1], STDIN_FILENO) < 0) {
      _exit(126);
    }
    close(output);
    close(error);
    close(stream[1]);
    if (stream[0] >= 0) close(stream[0]);
    setenv("BLUE_ENGINE_REPORT_PROGRESS", "1", 1);
    if (request) {
      setenv("BLUE_ENGINE_METER_REQUEST", request->c_str(), 1);
    } else {
      unsetenv("BLUE_ENGINE_METER_REQUEST");
    }
    std::vector<char *> argv;
    argv.push_back(const_cast<char *>(engine.c_str()));
    for (auto &argument : arguments) argv.push_back(argument.data());
    argv.push_back(nullptr);
    execv(engine.c_str(), argv.data());
    _exit(127);
  }

  // A separate owner can retain a copy of the writer. No engine shutdown step
  // or read here depends on EOF arriving from that descriptor.
  if (endpoint != Endpoint::RetainedWriter) close(stream[1]);
  if (endpoint == Endpoint::ClosedReader) {
    close(stream[0]);
    stream[0] = -1;
  }
  if (stream[0] >= 0 && fcntl(stream[0], F_SETFL, O_NONBLOCK) != 0) {
    kill(pid, SIGKILL);
    waitpid(pid, nullptr, 0);
    throw std::runtime_error("set nonblocking receiver");
  }
  std::string meters;
  const auto deadline = std::chrono::steady_clock::now() + 10s;
  const auto readAvailable = [&] {
    if (stream[0] < 0) return;
    char buffer[4096];
    for (;;) {
      const auto n = read(stream[0], buffer, sizeof(buffer));
      if (n <= 0) return;
      meters.append(buffer, static_cast<size_t>(n));
    }
  };
  int status = 0;
  pid_t returned = 0;
  do {
    if (endpoint != Endpoint::StalledReader) readAvailable();
    returned = waitpid(pid, &status, WNOHANG);
    if (returned == 0) std::this_thread::sleep_for(1ms);
  } while (returned == 0 && std::chrono::steady_clock::now() < deadline);
  if (returned == 0) {
    kill(pid, SIGKILL);
    waitpid(pid, &status, 0);
  }

  readAvailable();
  if (stream[0] >= 0) close(stream[0]);
  if (endpoint == Endpoint::RetainedWriter) close(stream[1]);
  require(returned == pid && WIFEXITED(status), "engine must exit independently of endpoint state");
  if (endpoint == Endpoint::RegularFile) {
    require(readFile(badEndpoint).empty(), "engine wrote through a non-pipe stdin");
  }
  return {WEXITSTATUS(status), std::move(meters), readFile(progress), readFile(diagnostics)};
}

std::string fixture(const std::string &fullScale, int seconds, bool fail,
                    const std::vector<std::string> &extraKeys = {}) {
  std::ostringstream csd;
  csd << R"(<CsoundSynthesizer>
<CsOptions>
-d -m0
</CsOptions>
<CsInstruments>
sr = 12000
ksmps = 10
nchnls = 2
)" << fullScale << '\n';
  std::vector<std::string> keys{kFirst, kSecond};
  keys.insert(keys.end(), extraKeys.begin(), extraKeys.end());
  for (const auto &key : keys) {
    for (int lane = 0; lane < 2; ++lane) {
      csd << "chn_k \"bm_meter_rms_" << key << '_' << lane << "\", 2\n"
          << "chn_k \"bm_meter_peak_" << key << '_' << lane << "\", 2\n";
    }
  }
  csd << R"(instr 1
iWanted ampdbfs 0
kBlock timeinstk
kLeft = (kBlock <= 40 ? iWanted * 0.5 : 0)
kRight = (kBlock <= 40 ? iWanted * 1.25 : 0)
kReturnL = 0
kReturnR = (kBlock <= 40 ? iWanted : 0)
aLeft upsamp kLeft
aRight upsamp kRight
aReturnL upsamp kReturnL
aReturnR upsamp kReturnR
outs aLeft, aRight
kSamples init 0
kSamples += ksmps
kTrig = (kSamples >= sr / 30 ? 1 : 0)
)";
  const std::vector<std::string> signals{"aLeft", "aRight", "aReturnL", "aReturnR"};
  for (size_t lane = 0; lane < signals.size(); ++lane) {
    const auto tag = std::to_string(lane);
    const auto &signal = signals[lane];
    const auto channel = (lane < 2 ? kFirst : kSecond) + "_" + std::to_string(lane % 2);
    csd << "kSum" << tag << " init 0\n"
        << "kPower" << tag << " downsamp " << signal << " * " << signal << ", ksmps\n"
        << "kSum" << tag << " += kPower" << tag << '\n'
        << "kPeak" << tag << " maxk " << signal << ", kTrig, 1\n"
        << "if kTrig == 1 then\n"
        << "  kRms" << tag << " = sqrt(kSum" << tag << " / (kSamples / ksmps))\n"
        << "  kSum" << tag << " = 0\n"
        << "  chnset kRms" << tag << ", \"bm_meter_rms_" << channel << "\"\n"
        << "  chnset kPeak" << tag << ", \"bm_meter_peak_" << channel << "\"\n"
        << "endif\n";
  }
  csd << "if kTrig == 1 then\n  kSamples = 0\nendif\n";
  if (fail) csd << "undefinedOpcode\n";
  csd << "endin\n</CsInstruments>\n<CsScore>\ni 1 0 " << seconds
      << "\ne\n</CsScore>\n</CsoundSynthesizer>\n";
  return csd.str();
}

uint64_t littleEndian(std::string_view bytes) {
  uint64_t bits = 0;
  for (auto it = bytes.rbegin(); it != bytes.rend(); ++it) {
    bits = (bits << 8) | static_cast<unsigned char>(*it);
  }
  return bits;
}

float decodeFloat(std::string_view bytes) {
  const auto bits = static_cast<uint32_t>(littleEndian(bytes));
  float value = 0;
  std::memcpy(&value, &bits, sizeof(value));
  return value;
}

void checkFrames(const std::string &body) {
  const std::string header = kRequest + '\n';
  require(body.compare(0, header.size(), header) == 0, "missing echoed meter request");
  std::string_view frames(body.data() + header.size(), body.size() - header.size());
  constexpr size_t frameSize = 48;
  require(frames.size() >= 2 * frameSize && frames.size() % frameSize == 0,
          "complete startup and final frames");
  uint64_t sequence = 0;
  std::vector<float> first;
  std::vector<float> last;
  while (!frames.empty()) {
    const auto next = littleEndian(frames.substr(0, 8));
    require(next > sequence, "meter sequence must advance");
    sequence = next;
    require(littleEndian(frames.substr(frameSize - 8, 8)) == ~sequence, "meter sequence trailer");
    last.clear();
    for (size_t i = 8; i < frameSize - 8; i += 4) {
      const auto value = decodeFloat(frames.substr(i, 4));
      require(std::isfinite(value) && value >= 0, "invalid amplitude");
      last.push_back(value);
    }
    if (first.empty()) {
      require(sequence == 1, "first observed window starts at sequence 1");
      first = last;
    }
    frames.remove_prefix(frameSize);
  }
  // The request deliberately reverses two almost identical Csound keys.
  const std::vector<float> expected{0, 0, 1, 1, 0.5, 0.5, 1.25, 1.25};
  require(first == expected, "stereo strip attribution or effective 0dBFS mismatch");
  // The coalesced final record can retain a peak. All final RMS lanes are silent.
  require(last[0] == 0 && last[2] == 0 && last[4] == 0 && last[6] == 0,
          "expected a final silent window");
}

void checkProgress(const RunResult &run) {
  std::istringstream lines(run.progress);
  std::string line;
  std::string_view prefix = "BLUE_PROGRESS ";
  uint64_t last = 0;
  size_t count = 0;
  for (; std::getline(lines, line); ++count) {
    require(line.compare(0, prefix.size(), prefix) == 0, "corrupt progress channel");
    const auto value = std::stoull(line.substr(prefix.size()));
    require(count == 0 ? value == 0 : value > last, "non-monotonic progress");
    last = value;
  }
  require(count > 5 && !run.diagnostics.empty(), "missing progress or diagnostics");
}

// Keep the progress reader alive in the grandparent. EOF must come from
// the engine exiting, not from a failed write when the owner dies.
void loseOwner(const std::string &engine, const fs::path &csd, const fs::path &wav) {
  int progress[2];
  require(pipe(progress) == 0, "progress pipe");
  const auto owner = fork();
  require(owner >= 0, "fork desktop owner");
  if (owner == 0) {
    close(progress[0]);
    const auto pid = std::to_string(getpid());
    const auto child = fork();
    if (child < 0) _exit(125);
    if (child == 0) {
      if (dup2(progress[1], STDOUT_FILENO) < 0) _exit(126);
      close(progress[1]);
      setenv("BLUE_ENGINE_REPORT_PROGRESS", "1", 1);
      unsetenv("BLUE_ENGINE_METER_REQUEST");
      setenv("CSOUND7RC", "", 1);
      const auto output = wav.empty() ? "-n" : "-o" + wav.string();
      execl(engine.c_str(), engine.c_str(), "--run-csound", "--csound-owner-pid",
            pid.c_str(), "--", "-W", "-s", output.c_str(), csd.c_str(),
            static_cast<char *>(nullptr));
      _exit(127);
    }
    close(progress[1]);
    int status;
    waitpid(child, &status, 0);
    _exit(124); // The performance must still be running at owner loss.
  }
  close(progress[1]);
  pollfd reader{progress[0], POLLIN, 0};
  char buffer[4096];
  std::string started;
  while (started.size() < 4096 && started.find("BLUE_PROGRESS 40000\n") == std::string::npos &&
         poll(&reader, 1, 5000) > 0) {
    const auto count = read(reader.fd, buffer, sizeof buffer);
    if (count <= 0) break;
    started.append(buffer, static_cast<size_t>(count));
  }
  // Our unreaped child is the only process we terminate.
  kill(owner, SIGKILL);
  int status = 0;
  require(waitpid(owner, &status, 0) == owner && WIFSIGNALED(status) &&
              WTERMSIG(status) == SIGKILL, "desktop exited before simulated crash");
  require(started.find("BLUE_PROGRESS 40000\n") != std::string::npos,
          "no completed Csound blocks before crash");
  const auto deadline = std::chrono::steady_clock::now() + 3s;
  while (std::chrono::steady_clock::now() < deadline && poll(&reader, 1, 3000) > 0) {
    const auto count = read(reader.fd, buffer, sizeof buffer);
    require(count >= 0, "read progress after crash");
    if (count == 0) {
      close(reader.fd);
      // EOF alone also occurs on natural completion. The two-second
      // fixture emits only 51 short lines, fitting in the pipe even if
      // the reader is descheduled. Reject a completed playback pass.
      require(started.find("BLUE_PROGRESS 1000000\n") == std::string::npos,
              "engine reached the second half of the score after owner loss");
      return;
    }
    started.append(buffer, static_cast<size_t>(count));
  }
  throw std::runtime_error("one-shot survived its owner");
}

} // namespace

int main(int argc, char **argv) {
  try {
    require(argc == 2, "engine binary argument required");
    TempDir temporary;
    const auto &dir = temporary.path;
    const std::string engine = argv[1];
    const auto probe = run(dir, engine, {"--probe-csound", "--json"}, Endpoint::Pipe, std::nullopt);
    if (probe.status == 2) {
      std::cout << "Skipping one-shot meters: Csound runtime unavailable\n";
      return 77;
    }
    require(probe.status == 0, "Csound probe failed");
    const auto csd = dir / "stereo.csd";
    const auto wav = dir / "stereo.wav";
    const std::vector<std::string> options{"--run-csound", "--", "-W", "-s",
                                           "-o", wav.string(), csd.string()};
    const std::string owner = std::to_string(getpid());
    auto owned = options;
    owned.insert(owned.begin() + 1, {"--csound-owner-pid", owner});
    std::ofstream(csd) << fixture("0dbfs = 1", 1, false);
    auto invalid = owned;
    invalid[2] = std::to_string(getppid()); // live, but not the engine's parent
    const auto rejected = run(dir, engine, invalid, Endpoint::Pipe, std::nullopt);
    require(rejected.status == 1 && !fs::exists(wav) &&
                rejected.diagnostics.find("direct Csound owner") != std::string::npos,
            "wrong owner must fail before rendering");
    const auto standalone = run(dir, engine, {"--run-csound", "--csound-owner-pid",
                                             owner, "--", "-n", csd.string()},
                                Endpoint::Pipe, std::nullopt);
    require(standalone.status == 0, standalone.diagnostics);
    checkProgress(standalone);
    // Bound output even on regression. A long control loop keeps the
    // performance busy while the test observes the first progress record.
    auto longScore = fixture("0dbfs = 1", 2, false);
    longScore.insert(longScore.find("kBlock timeinstk"),
                     "kN = 0\nwhile kN < 10000 do\nkN += 1\nod\n");
    std::ofstream(csd) << longScore;
    loseOwner(engine, csd, {});
    loseOwner(engine, csd, dir / "staged.wav");
    require(fs::exists(dir / "staged.wav") && !fs::exists(wav) &&
                readFile(csd) == longScore, "unexpected file changes after owner loss");

    for (const std::string fullScale : {"0dbfs = 1", "0dbfs = 8", ""}) {
      std::ofstream(csd) << fixture(fullScale, 1, false);
      const auto baseline = run(dir, engine, options, Endpoint::Pipe, std::nullopt);
      require(baseline.status == 0 && baseline.meters.empty(), baseline.diagnostics);
      const auto audio = readFile(wav);
      require(audio.size() > 1024, "expected real WAV output");
      const auto measured = run(dir, engine, owned, Endpoint::Socket, kRequest);
      require(measured.status == 0, measured.diagnostics);
      checkFrames(measured.meters);
      checkProgress(measured);
      require(measured.progress == baseline.progress, "metering changed progress");
      require(readFile(wav) == audio, "metering changed the WAV");
    }

    for (const auto &invalid : std::vector<std::string>{
             "2:2:" + kFirst, "1:2:unknown", "1:1:" + kFirst, "1:2:bad-key"}) {
      const auto rejected = run(dir, engine, options, Endpoint::Pipe, invalid);
      require(rejected.status == 0 && rejected.meters.empty(), "invalid request affected playback");
      checkProgress(rejected);
    }
    const auto badEndpoint = run(dir, engine, options, Endpoint::RegularFile, kRequest);
    require(badEndpoint.status == 0, "invalid endpoint affected playback");
    checkProgress(badEndpoint);

    std::vector<std::string> pressures{"--run-csound", "--", "-n", csd.string()};
    std::ofstream(csd) << fixture("0dbfs = 8", 120, false);
    for (const auto endpoint : {Endpoint::ClosedReader, Endpoint::RetainedWriter}) {
      const auto pressure = run(dir, engine, pressures, endpoint, kRequest);
      require(pressure.status == 0, "optional meter stream changed child success");
      checkProgress(pressure);
      if (endpoint == Endpoint::RetainedWriter) checkFrames(pressure.meters);
    }
    // The 11 KB header alone exceeds the deliberately small socket buffer.
    // The closing process must never wait for room to complete that header.
    const auto keys = pressureKeys();
    std::string longRequest = "1:2:";
    for (const auto &key : keys) {
      if (longRequest.back() != ':') longRequest += ',';
      longRequest += key;
    }
    std::ofstream(csd) << fixture("0dbfs = 8", 120, false, keys);
    const auto stalled = run(dir, engine, pressures, Endpoint::StalledReader, longRequest);
    require(stalled.status == 0, "stalled receiver affected Csound exit");
    checkProgress(stalled);
    const auto header = longRequest + '\n';
    require(!stalled.meters.empty() &&
                stalled.meters.size() < header.size() &&
                header.compare(0, stalled.meters.size(), stalled.meters) == 0,
            "expected only a partial header from the full socket");
    std::ofstream(csd) << fixture("0dbfs = 1", 1, true);
    const auto invalidCsd = run(dir, engine, options, Endpoint::Socket, kRequest);
    require(invalidCsd.status != 0 && invalidCsd.meters.empty() && !invalidCsd.diagnostics.empty(),
            "metering masked a Csound compile error");
    std::cout << "One-shot meters passed with default, unit and non-unit full scale\n";
    return 0;
  } catch (const std::exception &error) {
    std::cerr << error.what() << '\n';
    return 1;
  }
}
