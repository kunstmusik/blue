#include "OneShotMeters.h"

#include "CsoundLoader.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <charconv>
#include <chrono>
#include <cmath>
#include <cstring>
#include <limits>
#include <new>
#include <system_error>
#include <thread>
#include <unordered_set>
#include <utility>

#ifdef _WIN32
#include <windows.h>
#else
#include <cerrno>
#include <csignal>
#include <fcntl.h>
#include <pthread.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

namespace blue {
namespace {

constexpr size_t kMaxStrips = 256;
constexpr size_t kMaxOutputs = 256;
constexpr size_t kMaxLanes = 4096;
constexpr size_t kMaxKeyBytes = 42;
constexpr double kMeterWindowsPerSecond = 30;

bool keyByte(char byte) {
  return (byte >= '0' && byte <= '9') || (byte >= 'A' && byte <= 'Z') ||
         (byte >= 'a' && byte <= 'z') || byte == '_';
}

constexpr size_t kSequenceBytes = sizeof(uint64_t);
constexpr size_t kPairBytes = 2 * sizeof(float);
static_assert(sizeof(float) == 4 && std::numeric_limits<float>::is_iec559);

template <class T>
void encodeLittleEndian(T bits, char *out) {
  for (size_t i = 0; i < sizeof(bits); ++i) {
    out[i] = static_cast<char>(bits & 0xff);
    bits >>= 8;
  }
}

void encodeFloat(float value, char *out) {
  uint32_t bits;
  std::memcpy(&bits, &value, sizeof(bits));
  encodeLittleEndian(bits, out);
}

struct Lane {
  float rms = 0;
  float peak = 0;
};

struct Frame {
  uint64_t sequence = 0;
  std::vector<Lane> lanes;
};

struct ControlPointers {
  const double *rms;
  const double *peak;
};

const double *findOutputControl(csound::CSOUND *csound, const std::string &name) {
  void *pointer = nullptr;
  // Type 0 probes without creating a missing channel. Asking for an output
  // channel directly could fabricate a valid-looking, always-silent source.
  const int type = CsoundLoader::csoundGetChannelPtr(csound, &pointer, name.c_str(), 0);
  if (type <= 0 || (type & csound::CSOUND_CHANNEL_TYPE_MASK) != csound::CSOUND_CONTROL_CHANNEL ||
      (type & csound::CSOUND_OUTPUT_CHANNEL) == 0) {
    return nullptr;
  }
  if (CsoundLoader::csoundGetChannelPtr(csound, &pointer, name.c_str(), type) !=
      csound::CSOUND_SUCCESS) {
    return nullptr;
  }
  return static_cast<const double *>(pointer);
}

bool normalize(double raw, double fullScale, float &out) {
  const double value = raw / fullScale;
  if (!std::isfinite(value) || value < 0 || value > std::numeric_limits<float>::max()) {
    return false;
  }
  out = static_cast<float>(value);
  return true;
}

// The one-shot child reserves stdout for progress and diagnostics go to
// stderr. Its stdin slot optionally holds a private writable endpoint.
#ifdef _WIN32
using Endpoint = HANDLE;
#else
using Endpoint = int;
#endif

std::optional<Endpoint> prepareEndpoint() {
#ifdef _WIN32
  const HANDLE pipe = GetStdHandle(STD_INPUT_HANDLE);
  DWORD mode = PIPE_NOWAIT | PIPE_READMODE_BYTE;
  if (GetFileType(pipe) != FILE_TYPE_PIPE ||
      !SetHandleInformation(pipe, HANDLE_FLAG_INHERIT, 0) ||
      !SetNamedPipeHandleState(pipe, &mode, nullptr, nullptr)) {
    return std::nullopt;
  }
  return pipe;
#else
  const int fd = STDIN_FILENO;
  struct stat status {};
  if (fstat(fd, &status) != 0) return std::nullopt;
  const int flags = fcntl(fd, F_GETFL);
  if (flags < 0) return std::nullopt;
  if (S_ISFIFO(status.st_mode)) {
    if ((flags & O_ACCMODE) != O_WRONLY) return std::nullopt;
  } else if (S_ISSOCK(status.st_mode)) {
    sockaddr_storage peer{};
    socklen_t peerLength = sizeof(peer);
    int type = 0;
    socklen_t typeLength = sizeof(type);
    if (getpeername(fd, reinterpret_cast<sockaddr *>(&peer), &peerLength) != 0 ||
        peer.ss_family != AF_UNIX ||
        getsockopt(fd, SOL_SOCKET, SO_TYPE, &type, &typeLength) != 0 ||
        type != SOCK_STREAM) {
      return std::nullopt;
    }
  } else {
    return std::nullopt;
  }
  if (fcntl(fd, F_SETFD, FD_CLOEXEC) < 0 ||
      fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0) {
    return std::nullopt;
  }
  return fd;
#endif
}

bool preventSigpipeOnSender() {
#ifdef _WIN32
  return true;
#else
  sigset_t mask;
  sigemptyset(&mask);
  sigaddset(&mask, SIGPIPE);
  // The worker never unmasks the signal. A broken reader just yields EPIPE.
  return pthread_sigmask(SIG_BLOCK, &mask, nullptr) == 0;
#endif
}

// Positive counts advance the current frame, zero means retry later, and a
// negative return terminates the optional stream without affecting Csound.
std::ptrdiff_t writeMeterBytes(Endpoint endpoint, const char *data, size_t size) {
#ifdef _WIN32
  DWORD written = 0;
  if (WriteFile(endpoint, data, static_cast<DWORD>(size), &written, nullptr)) {
    return written;
  }
  return GetLastError() == ERROR_NO_DATA ? 0 : -1;
#else
  const auto written = write(endpoint, data, size);
  if (written < 0 && (errno == EINTR || errno == EAGAIN || errno == EWOULDBLOCK)) {
    return 0;
  }
  return written;
#endif
}

} // namespace

std::optional<OneShotMeterRequest> parseOneShotMeterRequest(std::string_view text) {
  if (text.size() > kMaxOneShotMeterRequestBytes || text.substr(0, 2) != "1:") {
    return std::nullopt;
  }
  text.remove_prefix(2);
  const auto separator = text.find(':');
  if (separator == std::string_view::npos || separator == 0 || text.front() == '0') {
    return std::nullopt;
  }
  const char *end = text.data() + separator;
  OneShotMeterRequest result;
  const auto parsed = std::from_chars(text.data(), end, result.outputs);
  if (parsed.ec != std::errc{} || parsed.ptr != end || result.outputs > kMaxOutputs) {
    return std::nullopt;
  }
  text.remove_prefix(separator + 1);
  std::unordered_set<std::string_view> seen;
  for (;;) {
    const auto comma = text.find(',');
    const auto key = text.substr(0, comma);
    if (key.empty() || key.size() > kMaxKeyBytes ||
        !std::all_of(key.begin(), key.end(), keyByte) ||
        result.keys.size() >= kMaxStrips ||
        result.keys.size() >= kMaxLanes / result.outputs ||
        !seen.insert(key).second) {
      return std::nullopt;
    }
    result.keys.emplace_back(key);
    if (comma == std::string_view::npos) return result;
    text.remove_prefix(comma + 1);
  }
}

struct OneShotMeters::State {
  State(Endpoint endpoint, OneShotMeterRequest request, std::string header)
      : endpoint(endpoint), request(std::move(request)), header(std::move(header)) {}

  Endpoint endpoint;
  OneShotMeterRequest request;
  std::string header;
  double fullScale = 0;
  uint64_t blocksPerWindow = 0;
  uint64_t sequence = 0;

  std::vector<ControlPointers> bindings;
  std::vector<Lane> observation;
  std::array<Frame, 2> frames;
  std::vector<char> wire;
  int pending = 0;

  // Only the performer writes the pending slot. Publishing makes the previous
  // pending slot immutable until the sender releases it. Under congestion the
  // performer keeps merging into its own slot without acquiring a lock.
  static constexpr int kNoPublishedFrame = -1;
  static_assert(std::atomic<int>::is_always_lock_free && std::atomic<bool>::is_always_lock_free);
  std::atomic<int> ready{kNoPublishedFrame};
  std::atomic<bool> finished{false};
  std::atomic<bool> senderExited{false};
  std::thread sender;

  // Called only by the performer. A bad subsequent observation must never
  // strand a previously accepted peak after the sender becomes available.
  void publishPending() {
    if (frames[pending].sequence &&
        ready.load(std::memory_order_acquire) == kNoPublishedFrame) {
      ready.store(pending, std::memory_order_release);
      pending ^= 1;
      frames[pending].sequence = 0;
    }
  }

  void encode(const Frame &frame) {
    encodeLittleEndian(frame.sequence, wire.data());
    auto *out = wire.data() + kSequenceBytes;
    for (const auto &lane : frame.lanes) {
      encodeFloat(lane.rms, out);
      encodeFloat(lane.peak, out + sizeof(float));
      out += kPairBytes;
    }
    encodeLittleEndian(~frame.sequence, out);
  }

  void send() {
    if (!preventSigpipeOnSender()) return;
    std::string_view bytes(header);
    size_t offset = 0;
    for (;;) {
      if (offset == bytes.size()) {
        const bool ending = finished.load(std::memory_order_acquire);
        const int index = ready.load(std::memory_order_acquire);
        if (index != kNoPublishedFrame) {
          encode(frames[index]);
          ready.store(kNoPublishedFrame, std::memory_order_release);
        } else if (ending) {
          // Producer is stopped and no published slot remains. Its pending
          // frame may still contain the highest peak of a congested period.
          if (!frames[pending].sequence) return;
          encode(frames[pending]);
          frames[pending].sequence = 0;
        } else {
          std::this_thread::sleep_for(std::chrono::milliseconds(1));
          continue;
        }
        bytes = std::string_view(wire.data(), wire.size());
        offset = 0;
      }
      const auto written = writeMeterBytes(endpoint, bytes.data() + offset, bytes.size() - offset);
      if (written < 0) return;
      if (written == 0) {
        // An incomplete trailing header or frame is discarded by the reader.
        // Finishing never waits for additional space on the endpoint.
        if (finished.load(std::memory_order_acquire)) return;
        std::this_thread::sleep_for(std::chrono::milliseconds(1));
      } else {
        offset += static_cast<size_t>(written);
      }
    }
  }
};

OneShotMeters::OneShotMeters(std::unique_ptr<State> state) : state_(std::move(state)) {}

OneShotMeters::~OneShotMeters() {
  if (state_->sender.joinable()) {
    state_->finished.store(true, std::memory_order_release);
    state_->sender.join();
  }
}

std::unique_ptr<OneShotMeters> OneShotMeters::prepare(const char *request) {
  if (!request) return {};
  size_t size = 0;
  while (size <= kMaxOneShotMeterRequestBytes && request[size]) ++size;
  if (size > kMaxOneShotMeterRequestBytes) return {};
  try {
    auto parsed = parseOneShotMeterRequest(std::string_view(request, size));
    if (!parsed) return {};
    const auto endpoint = prepareEndpoint();
    if (!endpoint) return {};
    std::string header(request, size);
    header += '\n';
    return std::unique_ptr<OneShotMeters>(new OneShotMeters(
        std::make_unique<State>(*endpoint, std::move(*parsed), std::move(header))));
  } catch (const std::bad_alloc &) {
    return {};
  }
}

void OneShotMeters::start(csound::CSOUND *csound) {
  auto &state = *state_;
  if (!CsoundLoader::csoundGet0dBFS || !CsoundLoader::csoundGetChannels ||
      CsoundLoader::csoundGetChannels(csound, 0) != state.request.outputs) {
    return;
  }
  state.fullScale = CsoundLoader::csoundGet0dBFS(csound);
  const double rate = CsoundLoader::csoundGetSr(csound);
  const int blockSize = CsoundLoader::csoundGetKsmps(csound);
  if (!std::isfinite(state.fullScale) || state.fullScale <= 0 ||
      !std::isfinite(rate) || rate <= 0 || blockSize <= 0) {
    return;
  }
  const double interval = std::ceil(rate / (kMeterWindowsPerSecond * blockSize));
  if (interval < 1 || interval >= static_cast<double>(std::numeric_limits<uint64_t>::max())) {
    return;
  }
  try {
    const size_t lanes = state.request.keys.size() * state.request.outputs;
    state.bindings.reserve(lanes);
    for (const auto &key : state.request.keys) {
      for (size_t lane = 0; lane < state.request.outputs; ++lane) {
        const auto suffix = key + "_" + std::to_string(lane);
        const auto rms = findOutputControl(csound, "bm_meter_rms_" + suffix);
        const auto peak = findOutputControl(csound, "bm_meter_peak_" + suffix);
        if (!rms || !peak) return;
        state.bindings.push_back({rms, peak});
      }
    }
    state.observation.resize(lanes);
    for (auto &frame : state.frames) frame.lanes.resize(lanes);
    state.wire.resize(2 * kSequenceBytes + lanes * kPairBytes);
    state.sender = std::thread([workerState = state_.get()] {
      workerState->send();
      workerState->senderExited.store(true, std::memory_order_relaxed);
    });
    state.blocksPerWindow = static_cast<uint64_t>(interval);
  } catch (const std::bad_alloc &) {
    // Acquisition is optional when preparation cannot allocate.
  } catch (const std::system_error &) {
    // Thread creation failure also leaves the performance unmetered.
  }
}

void OneShotMeters::onCompletedBlock(uint64_t block) {
  auto &state = *state_;
  if (!state.blocksPerWindow || state.senderExited.load(std::memory_order_relaxed)) return;
  state.publishPending();
  if (block % state.blocksPerWindow != 0 ||
      state.sequence == std::numeric_limits<uint64_t>::max()) {
    return;
  }
  ++state.sequence;
  for (size_t i = 0; i < state.bindings.size(); ++i) {
    const auto &binding = state.bindings[i];
    auto &observation = state.observation[i];
    if (!normalize(*binding.rms, state.fullScale, observation.rms) ||
        !normalize(*binding.peak, state.fullScale, observation.peak)) {
      return;
    }
  }
  auto &frame = state.frames[state.pending];
  for (size_t i = 0; i < state.bindings.size(); ++i) {
    auto &value = frame.lanes[i];
    value.rms = state.observation[i].rms;
    value.peak = frame.sequence ? std::max(value.peak, state.observation[i].peak)
                               : state.observation[i].peak;
  }
  frame.sequence = state.sequence;
  state.publishPending();
}

} // namespace blue
