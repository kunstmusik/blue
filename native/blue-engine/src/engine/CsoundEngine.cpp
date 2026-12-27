#include "CsoundEngine.h"
#include "AudioThreadScheduling.h"
#include "ProjectPerformance.h"
#include "RuntimeScoreSession.h"
#include "csound/RuntimeScoreHost.h"
#include "csound/OrdinaryScore.h"
#include "csound/LiveMixerHost.h"
#include "csound/StockColdMixer.h"
#include "csound/StockOrchestraRevision.h"
#include "../automation/AutomationManager.h"
#include "../automation/AutomationStore.h"
#include "../csound/CsoundLoader.h"
#include "../ipc/SharedMemory.h"

#include <algorithm>
#include <charconv>
#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
#include <array>
#include <chrono>
#include <cstddef>
#include <cstdint>
#endif
#include <cstdio>
#include <cmath>
#include <cstring>
#include <exception>
#include <cstdlib>
#include <random>
#include <functional>
#include <filesystem>
#include <fstream>
#include <iomanip>
#include <limits>
#include <locale>
#include <map>
#include <optional>
#include <string_view>
#include <unordered_set>
#include <utility>
#include <vector>

#if defined(_WIN32)
#include <windows.h>
#else
#include <time.h>
#endif

namespace blue {

namespace {
// Csound's public CSOUND_EXITJMP_SUCCESS flag distinguishes explicit jumps
// such as exitnow 0 from a natural end-of-score return value.
constexpr int kCsoundExitJumpFlag = 0x100;

bool fatalCompilerResult(int result) {
  return result != csound::CSOUND_SUCCESS && result != csound::CSOUND_ERROR;
}

std::filesystem::path sendObservationPath(std::filesystem::path masterPath) {
  masterPath += ".send.tsv";
  return masterPath;
}
} // namespace

struct CsoundEngine::PerformThreadCpuObservation {
  std::string path;
  std::array<int64_t, 2> frames{};
  std::array<uint64_t, 2> cpuNs{};
  size_t count = 0;

  static std::unique_ptr<PerformThreadCpuObservation> open(int quantum) {
    const auto *path = std::getenv("BLUE_LIVE_MIXER_CPU_PATH");
    if (!path || !*path)
      return {};
    const auto *window = std::getenv("BLUE_LIVE_MIXER_CPU_WINDOW");
    const std::string_view range = window ? window : "";
    const auto separator = range.find(':');
    std::array<int64_t, 2> frames{};
    const auto parseFrame = [&](std::string_view text, int64_t &frame) {
      const auto end = text.data() + text.size();
      const auto parsed = std::from_chars(text.data(), end, frame);
      return parsed.ec == std::errc{} && parsed.ptr == end &&
             frame >= 0 && frame % quantum == 0;
    };
    if (quantum <= 0 || separator == std::string_view::npos ||
        !parseFrame(range.substr(0, separator), frames[0]) ||
        !parseFrame(range.substr(separator + 1), frames[1]) || frames[0] >= frames[1]) {
      std::fputs("BLUE_LIVE_MIXER_CPU_WINDOW requires two increasing, block-aligned frame numbers\n", stderr);
      return {};
    }
    auto observation = std::make_unique<PerformThreadCpuObservation>();
    observation->path = path;
    observation->frames = frames;
    return observation;
  }

  static std::optional<uint64_t> readCpuNs() noexcept {
#if defined(_WIN32)
    FILETIME created{}, ended{}, kernel{}, user{};
    if (!GetThreadTimes(GetCurrentThread(), &created, &ended, &kernel, &user))
      return std::nullopt;
    const auto ticks = [](const FILETIME &time) {
      return (static_cast<uint64_t>(time.dwHighDateTime) << 32) | time.dwLowDateTime;
    };
    return (ticks(kernel) + ticks(user)) * 100;
#elif defined(CLOCK_THREAD_CPUTIME_ID)
    timespec time{};
    if (clock_gettime(CLOCK_THREAD_CPUTIME_ID, &time) != 0)
      return std::nullopt;
    return static_cast<uint64_t>(time.tv_sec) * 1'000'000'000 + time.tv_nsec;
#else
    return std::nullopt;
#endif
  }

  int64_t sample() noexcept {
    const auto ns = readCpuNs();
    if (!ns || (count && *ns <= cpuNs[0]))
      return -1;
    cpuNs[count++] = *ns;
    return count == frames.size() ? -1 : frames[count];
  }

  void save(double sampleRate, int quantum) const {
    std::ofstream file(std::filesystem::u8path(path), std::ios::trunc);
#if defined(_WIN32)
    constexpr const char *clock = "GetThreadTimes";
#else
    constexpr const char *clock = "CLOCK_THREAD_CPUTIME_ID";
#endif
    file << "{\"clock\":\"" << clock << "\",\"sampleRate\":" << sampleRate
         << ",\"ksmps\":" << quantum << ",\"requestedStartFrame\":" << frames[0]
         << ",\"requestedEndFrame\":" << frames[1]
         << ",\"complete\":" << (count == frames.size() ? "true" : "false") << ",\"samples\":[";
    for (size_t i = 0; i < count; ++i) {
      if (i)
        file << ',';
      file << "{\"frame\":" << frames[i] << ",\"threadCpuNs\":\"" << cpuNs[i] << "\"}";
    }
    file << "]}\n";
  }
};

namespace {
uint64_t allocateRuntimeScoreGeneration() {
  static std::atomic<uint64_t> next{[] {
    std::random_device random;
    return ((static_cast<uint64_t>(random()) << 32 | random()) & 0x7FFFFFFFFFFFFFFFULL) + 1;
  }()};
  return next.fetch_add(1, std::memory_order_relaxed);
}
#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
class PerformanceSampleWindow {
public:
  explicit PerformanceSampleWindow(size_t capacity) : capacity_(capacity) {
    samples_.reserve(capacity_);
  }

  void add(uint64_t valueNs) {
    const auto boundedValue = static_cast<uint32_t>(
        std::min<uint64_t>(valueNs, UINT32_MAX));

    if (samples_.size() < capacity_) {
      samples_.push_back(boundedValue);
      return;
    }

    samples_[nextIndex_] = boundedValue;
    nextIndex_ = (nextIndex_ + 1) % capacity_;
  }

  double percentile(double percentileValue) const {
    if (samples_.empty()) {
      return 0.0;
    }

    auto values = samples_;
    const double clamped = std::clamp(percentileValue, 0.0, 1.0);
    const size_t index =
        static_cast<size_t>(clamped * static_cast<double>(values.size() - 1));
    std::nth_element(
        values.begin(), values.begin() + static_cast<std::ptrdiff_t>(index),
        values.end());
    return static_cast<double>(values[index]);
  }

  size_t size() const {
    return samples_.size();
  }

private:
  size_t capacity_;
  size_t nextIndex_ = 0;
  std::vector<uint32_t> samples_;
};
#endif
} // namespace

CsoundEngine::CsoundEngine()
    : automationStore_(std::make_shared<AutomationStore>()),
      channelMailbox_(std::make_unique<RealtimeChannelMailbox>()) {}

CsoundEngine::~CsoundEngine() { destroy(); }

std::string CsoundEngine::getLastError() const {
  std::lock_guard<std::mutex> lock(stateMutex_);
  return lastError_;
}

EngineStateSnapshot CsoundEngine::getStateSnapshot() const {
  std::lock_guard<std::mutex> lock(stateMutex_);
  return EngineStateSnapshot{
      state_,
      stopReason_,
      csound_ != nullptr,
      running_.load(),
      sampleNumber_.load(),
      sampleRate_,
      ksmps_,
      stateSequence_,
      lastError_,
      passId_,
      csoundErrors_,
      failureReason_,
  };
}

EnginePerformanceSummary CsoundEngine::getLastPerformanceSummary() const {
  std::lock_guard<std::mutex> lock(performanceMutex_);
  return lastPerformanceSummary_;
}

EngineNativeGapSummary CsoundEngine::getLastNativeGapSummary() const {
  NativeGapAccumulator snapshot;
  {
    std::lock_guard<std::mutex> lock(performanceMutex_);
    snapshot = nativeGapAccumulatorSnapshot_;
  }
  // Ordering and top-N selection happen here on the calling thread, never in
  // the perform loop.
  return snapshot.buildSummary();
}

void CsoundEngine::setStateChangeCallback(StateChangeCallback callback) {
  std::lock_guard<std::mutex> lock(callbackMutex_);
  stateChangeCallback_ = std::move(callback);
}

void CsoundEngine::setLastError(const std::string &message) {
  std::lock_guard<std::mutex> lock(stateMutex_);
  lastError_ = message;
}

void CsoundEngine::clearLastError() {
  std::lock_guard<std::mutex> lock(stateMutex_);
  lastError_.clear();
}

void CsoundEngine::transitionState(EngineLifecycleState state,
                                   EngineStopReason stopReason,
                                   const std::string &lastError,
                                   bool newPass,
                                   std::optional<int32_t> csoundErrors,
                                   EngineFailureReason failureReason) {
  EngineStateSnapshot snapshot;
  {
    std::lock_guard<std::mutex> lock(stateMutex_);
    state_ = state;
    stopReason_ = stopReason;
    failureReason_ = stopReason == EngineStopReason::FAILED ? failureReason : EngineFailureReason::OTHER;
    if (state == EngineLifecycleState::RUNNING || state == EngineLifecycleState::STOPPED)
      running_.store(state == EngineLifecycleState::RUNNING, std::memory_order_release);
    if (!lastError.empty() || stopReason == EngineStopReason::FAILED) {
      lastError_ = lastError;
    } else if (state == EngineLifecycleState::RUNNING ||
               state == EngineLifecycleState::READY ||
               state == EngineLifecycleState::EMPTY) {
      lastError_.clear();
    }
    stateSequence_ += 1;
    if (newPass) {
      passId_ = stateSequence_;
      csoundErrors_.reset();
    } else if (state == EngineLifecycleState::EMPTY || state == EngineLifecycleState::READY) {
      passId_ = 0;
      csoundErrors_.reset();
    } else if (state == EngineLifecycleState::STOPPED) {
      csoundErrors_ = csoundErrors;
    }
    snapshot = EngineStateSnapshot{
        state_,
        stopReason_,
        csound_ != nullptr,
        running_.load(),
        sampleNumber_.load(),
        sampleRate_,
        ksmps_,
        stateSequence_,
        lastError_,
        passId_,
        csoundErrors_,
        failureReason_,
    };
  }

  publishStateSnapshot(snapshot);
}

void CsoundEngine::publishStateSnapshot(const EngineStateSnapshot &snapshot) {
  StateChangeCallback callback;
  {
    std::lock_guard<std::mutex> lock(callbackMutex_);
    callback = stateChangeCallback_;
  }

  if (callback) {
    callback(snapshot);
  }
}

bool CsoundEngine::create() {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);

  if (csound_ || runtimeScore_) {
    setLastError("Engine already created");
    return false;
  }

  if (!CsoundLoader::initialize()) {
    setLastError(CsoundLoader::getError());
    return false;
  }

  csound_ = CsoundLoader::csoundCreate(nullptr, nullptr);
  if (!csound_) {
    setLastError("Failed to create Csound instance");
    return false;
  }

  runtimeScoreGeneration_ = allocateRuntimeScoreGeneration();
  automationManager_ = std::make_unique<AutomationManager>(
      automationStore_,
      AutomationManager::ChannelWriter{},
      [this](const std::string &name) {
        // Runtime Score owns its existing project curves. The host store may
        // stage new mixer owners before their structural receipt arrives.
        auto *cold = liveMixer_ ? liveMixer_->findColdControl(name) : nullptr;
        const bool detachedScore = runtimeScore_ && !runtimeScore_->isStockScore();
        return (cold || detachedScore || name.compare(0, 11, "blue_route_") == 0) ? cold : findControlChannelPointer(name);
      },
      [this]() {
        return getChannelBindingGeneration() + (liveMixer_ ? liveMixer_->bindingEpoch() : 0);
      });

  sampleNumber_.store(0);
  {
    std::lock_guard<std::mutex> lock(stateMutex_);
    sampleRate_ = 0.0;
    ksmps_ = 0;
  }
  transitionState(EngineLifecycleState::READY, EngineStopReason::NONE);

  return true;
}

void CsoundEngine::destroyCsoundInstance() {
  if (!csound_) return;
  // The Score session can outlive STOP so callers can read final receipts.
  // Remove its references to objects owned by Csound before discarding them.
  if (runtimeScore_) {
    runtimeScore_->bindOrchestraPublication(nullptr);
    runtimeScore_->bindOrchestraLayout(nullptr);
  }
  orchestra_.reset();
  discardScoreHost(csound_);
  clearLiveMixerHost(csound_);
  CsoundLoader::csoundDestroy(csound_);
  std::lock_guard<std::mutex> lock(stateMutex_);
  csound_ = nullptr;
}

void CsoundEngine::destroy() {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  destroyLocked();
}

void CsoundEngine::destroyLocked(const std::string &startupError) {
  joinPerformThread(false);
  saveMasterObservationLocked();
  requestedMeterWindows_.reset();
  meterWindows_.reset();
  qualifiedScoreRejected_ = false;
  orchestra_.reset();
  projectPerformance_.reset();
  runtimeScore_.reset();
  runtimeScoreStartupAvailable_ = false;
  runtimeScoreGeneration_ = 0;
  liveMixerOpcodes_ = 0;

  destroyCsoundInstance();
  liveMixer_.reset();
  liveMixerMacros_.reset();
  compiledOrchestra_ = false;
  clearControlChannelCache();
  automationManager_.reset();
  automationStore_->clear();
  compiledRoutedMixer_ = false;
  sampleNumber_.store(0);
  pendingChannelValues_.clear();
  runtimeChannelReceipts_.clear();
  channelMailbox_->reset();
  {
    std::lock_guard<std::mutex> lock(meterReaderMutex_);
    cachedReaderSnapshot_ = nullptr;
  }
  meterChannelsPresent_.store(false, std::memory_order_release);
  captureHotPathAllocationCount_.store(0, std::memory_order_relaxed);

  {
    std::lock_guard<std::mutex> lock(channelMutex_);
    terminalChannelWrites_ = {};
  }
  {
    std::lock_guard<std::mutex> lock(stateMutex_);
    sampleRate_ = 0.0;
    ksmps_ = 0;
  }
  if (!startupError.empty()) masterCapture_.reset();
  transitionState(EngineLifecycleState::EMPTY, EngineStopReason::DESTROYED, startupError);
}

bool CsoundEngine::setOption(const std::string &option) {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  if (runtimeScore_) {
    setLastError("Runtime Score options are fixed for the prepared performance");
    return false;
  }
  if (!csound_) {
    setLastError("Engine not created");
    return false;
  }

  int result = CsoundLoader::csoundSetOption(csound_, option.c_str());
  if (result != csound::CSOUND_SUCCESS) {
    setLastError("Failed to set option: " + option);
    return false;
  }

  clearLastError();

  return true;
}

bool CsoundEngine::compileOrc(const std::string &orc, ChannelWriteReceipt *recompiledWrites) {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  if (recompiledWrites)
    *recompiledWrites = {};

  if (!csound_) {
    setLastError("Engine not created");
    return false;
  }

  if (runtimeScore_) {
    setLastError("Runtime Score requires a fresh orchestra");
    return false;
  }
  const bool wasRunning = running_.load(std::memory_order_acquire);
  if (wasRunning && meterWindows_) {
    setLastError("Metered ordinary playback requires a stable orchestra");
    return false;
  }
  MixerStartup mixerStartup;
  const auto mixerDeclaration = readMixerStartup(orc, mixerStartup);
  if (mixerDeclaration == MixerStartupResult::Invalid) {
    setLastError("Invalid live mixer startup manifest");
    return false;
  }
  if (mixerStartup.routeChannels && !liveMixerHostBuilt()) {
    setLastError("Live mixer routing is unavailable for this session");
    return false;
  }
  if (wasRunning && (liveMixer_ || mixerDeclaration == MixerStartupResult::Valid)) {
    setLastError("Live mixer orchestras require a fresh performance");
    return false;
  }
  // Route names contain a token and incarnation, but no engine generation.
  // Reject replacement before retiring the current owner, even for disabled
  // definitions that could be enabled later. Ordinary global curves survive.
  if (mixerStartup.routeChannels && compiledRoutedMixer_) {
    const auto list = automationStore_->getList();
    if (list && std::any_of(list->automations.begin(), list->automations.end(),
                            [](const auto &entry) { return entry.first.compare(0, 11, "blue_route_") == 0; })) {
      setLastError("Clear Mixer route automation or create a fresh engine before recompiling a routed Mixer");
      return false;
    }
  }
  if (performThread_.joinable()) {
    // Csound may replace control-channel storage during compilation. Stop
    // the perform thread at a k-cycle boundary before rebuilding pointers.
    // A naturally completed thread can still be joinable after publishing
    // STOPPED, so join it even when running_ is already false.
    joinPerformThread(wasRunning);
    if (!csound_) {
      setLastError("The failed performance requires a new Csound instance");
      return false;
    }
    if (recompiledWrites && wasRunning)
      *recompiledWrites = terminalChannelWrites_;
  }

  // Even failed compilation can have changed Csound's symbol table.
  runtimeScoreGeneration_ = allocateRuntimeScoreGeneration();
  runtimeScoreStartupAvailable_ = false;
  if (liveMixer_) {
    clearLiveMixerHost(csound_);
    liveMixer_.reset();
  }
  liveMixerMacros_.reset();
  if (mixerDeclaration == MixerStartupResult::Valid) {
    auto mixer = std::make_unique<MixerRevisionPublication>(
        allocateRuntimeScoreGeneration(), std::move(mixerStartup));
    if (!installLiveMixerHost(csound_, mixer.get(), liveMixerOpcodes_)) {
      setLastError("Live mixer requires a compatible double-precision Csound 7 runtime");
      return false;
    }
    if (mixer->hasColdBank() && !compiledOrchestra_)
      liveMixerMacros_ = readStockMixerMacros(csound_, orc);
    compiledRoutedMixer_ |= mixer->hasRouting();
    liveMixer_ = std::move(mixer);
  }
  compiledOrchestra_ = true;
  const int result = compileScoreOrchestra(csound_, orc);
  const bool compiled = result == csound::CSOUND_SUCCESS;
  if (!compiled && liveMixer_) {
    clearLiveMixerHost(csound_);
    liveMixer_.reset();
  }
  const bool rebuilt = rebuildControlChannelCache();

  if (rebuilt) {
    applyPendingChannelValues();
    syncSharedMemoryFromChannels();
  }

  if (wasRunning && rebuilt) {
    resumePerformThread();
  } else if (wasRunning) {
    transitionState(EngineLifecycleState::STOPPED, EngineStopReason::FAILED,
                    getLastError());
  }

  if (!compiled) {
    setLastError("Failed to compile orchestra");
    return false;
  }
  if (!rebuilt) {
    return false;
  }

  runtimeScoreStartupAvailable_ = !wasRunning;
  clearLastError();
  return true;
}

bool CsoundEngine::createChannel(const std::string &name, double initialValue) {
  return setChannel(name, initialValue);
}

bool CsoundEngine::setChannel(const std::string &name, double value) {
  return setChannels({{name, value}});
}

CsoundEngine::ChannelWriteProgress CsoundEngine::channelWriteProgress() const {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  std::lock_guard<std::mutex> channelLock(channelMutex_);
  if (terminalChannelWrites_.generation) return {terminalChannelWrites_, true};
  return {{getChannelBindingGeneration(), channelMailbox_->lastConsumed()}, false};
}

bool CsoundEngine::setChannels(
    std::vector<std::pair<std::string, double>> entries, ChannelWriteReceipt *receipt) {
  const auto result = writeChannels(std::move(entries), false);
  if (result.status != ChannelWriteStatus::Accepted) return false;
  if (receipt) *receipt = result.receipt;
  return true;
}

CsoundEngine::ChannelWriteResult CsoundEngine::writeChannels(
    std::vector<std::pair<std::string, double>> entries, bool requirePerforming) {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  std::lock_guard<std::mutex> channelLock(channelMutex_);

  const auto reject = [this](std::string error) {
    setLastError(error);
    return ChannelWriteResult{ChannelWriteStatus::Rejected, {}, std::move(error)};
  };
  const bool running = running_.load(std::memory_order_acquire);
  const bool closing = terminalChannelWrites_.generation != 0;
  if (requirePerforming && (!running || closing)) {
    return {ChannelWriteStatus::Unavailable, {}, {}};
  }
  if (!csound_) {
    return reject("Engine not created");
  }
  if (running && closing) {
    return reject("Channel writes are unavailable while the performance closes");
  }
  if (entries.empty()) {
    return reject("Batch channel set cannot be empty");
  }

  constexpr size_t kLinearDuplicateLimit = 16;
  const auto automationList =
      (running && automationStore_) ? automationStore_->getList() : nullptr;
  std::unordered_set<std::string_view> seenNames;
  if (entries.size() > kLinearDuplicateLimit) {
    seenNames.reserve(entries.size());
  }
  for (size_t index = 0; index < entries.size(); ++index) {
    const auto &[name, value] = entries[index];
    if (name.empty()) {
      return reject("Channel name cannot be empty");
    }
    if (!std::isfinite(value)) {
      return reject("Channel value must be finite");
    }
    if (entries.size() <= kLinearDuplicateLimit) {
      for (size_t previous = 0; previous < index; ++previous) {
        if (entries[previous].first == name) {
          return reject("Batch payload contains duplicate channel name");
        }
      }
    } else if (!seenNames.insert(name).second) {
      return reject("Batch payload contains duplicate channel name");
    }
    if (automationList) {
      const auto it = automationList->automations.find(name);
      if (it != automationList->automations.end() && it->second->enabled) {
        return reject("Cannot set automated channel during playback: " + name);
      }
    }
    if (running && runtimeScore_ && runtimeScore_->isChannelAutomated(name)) {
      return reject("Cannot set automated channel during playback: " + name);
    }
  }

  // All validation, including live-channel applicability and automation
  // authority, completes before the first value is applied or enqueued.
  const auto bindings = getChannelBindings();
  settlePendingChannelBatches(!running);
  ChannelWriteReceipt receipt{getChannelBindingGeneration(), 0};
  if (running) {
    if (!bindings) {
      return reject("Runtime channel bindings are unavailable");
    }
    std::vector<ResolvedChannelValue> resolvedEntries;
    resolvedEntries.reserve(entries.size());
    for (const auto &[name, value] : entries) {
      const auto binding = bindings->controlChannels.find(name);
      if (binding == bindings->controlChannels.end() || !binding->second.pointer) {
        return reject("Channel not found: " + name);
      }
      resolvedEntries.push_back(ResolvedChannelValue{binding->second.pointer, value});
    }

    pendingChannelBatches_.push_back({std::move(entries), 0, !requirePerforming});
    const auto enqueueResult = channelMailbox_->enqueue(
        bindings->bindingGeneration, resolvedEntries);
    if (enqueueResult != RealtimeChannelMailbox::EnqueueResult::Accepted) {
      pendingChannelBatches_.pop_back();
      if (enqueueResult == RealtimeChannelMailbox::EnqueueResult::Full) {
        return reject("Channel batch queue is full; retry at the next control boundary");
      }
      return reject("Channel batch could not be queued");
    }
    const auto position = channelMailbox_->lastEnqueued();
    auto &batch = pendingChannelBatches_.back();
    batch.position = position;
    receipt = {bindings->bindingGeneration, position};
    if (runtimeScore_) {
      for (const auto &entry : batch.entries) runtimeChannelReceipts_[entry.first] = position;
      if (runtimeScore_->isStockScore()) wakeStockScore();
    }
  } else {
    for (const auto &[name, value] : entries) {
      pendingChannelValues_[name] = value;
      ChannelEntry *sharedMemoryEntry = nullptr;
      if (bindings) {
        const auto binding = bindings->controlChannels.find(name);
        if (binding != bindings->controlChannels.end()) {
          CsoundLoader::csoundSetControlChannel(csound_, name.c_str(), value);
          sharedMemoryEntry = binding->second.sharedMemoryEntry;
        }
      }
      mirrorChannelValueWithEntry(name, value, sharedMemoryEntry);
    }
  }

  clearLastError();
  return {ChannelWriteStatus::Accepted, receipt, {}};
}

bool CsoundEngine::getChannel(const std::string &name, double &value) {
  std::vector<double> values;
  if (!getChannels({name}, values)) {
    return false;
  }
  value = values.front();
  return true;
}

bool CsoundEngine::getChannels(const std::vector<std::string> &names,
                               std::vector<double> &values) {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  std::lock_guard<std::mutex> channelLock(channelMutex_);

  if (!csound_) {
    setLastError("Engine not created");
    return false;
  }
  if (names.empty()) {
    setLastError("Batch channel get cannot be empty");
    return false;
  }

  settlePendingChannelBatches(terminalChannelWrites_.generation != 0);
  const auto bindings = getChannelBindings();
  std::vector<double> nextValues;
  nextValues.reserve(names.size());
  for (const auto &name : names) {
    if (bindings) {
      const auto binding = bindings->controlChannels.find(name);
      if (binding != bindings->controlChannels.end()) {
        if (binding->second.sharedMemoryEntry) {
          nextValues.push_back(
              binding->second.sharedMemoryEntry->value.load(std::memory_order_relaxed));
          continue;
        }

        int32_t err = csound::CSOUND_SUCCESS;
        const double value =
            CsoundLoader::csoundGetControlChannel(csound_, name.c_str(), &err);
        if (err == csound::CSOUND_SUCCESS) {
          nextValues.push_back(value);
          continue;
        }
      }
    }

    const auto pending = pendingChannelValues_.find(name);
    if (pending != pendingChannelValues_.end()) {
      nextValues.push_back(pending->second);
      continue;
    }

    setLastError("Channel not found: " + name);
    return false;
  }

  values = std::move(nextValues);
  clearLastError();
  return true;
}

#ifdef BLUE_ENGINE_TESTING
bool CsoundEngine::prepareStoppedBoundChannelsForTesting() {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  if (!csound_ || running_.load()) {
    return false;
  }
  if (CsoundLoader::csoundStart(csound_) != csound::CSOUND_SUCCESS) {
    return false;
  }
  return rebuildControlChannelCache();
}

bool CsoundEngine::readCsoundControlChannelForTesting(const std::string &name,
                                                      double &value) const {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  if (!csound_) {
    return false;
  }
  int32_t err = csound::CSOUND_SUCCESS;
  const double rawValue =
      CsoundLoader::csoundGetControlChannel(csound_, name.c_str(), &err);
  if (err != csound::CSOUND_SUCCESS) {
    return false;
  }
  value = rawValue;
  return true;
}
#endif

RuntimeScoreReadiness CsoundEngine::runtimeScoreReadinessLocked(bool clips) const {
  if (!csound_) {
    return RuntimeScoreReadiness::NO_ENGINE;
  }
  switch (CsoundLoader::getReport().scoreHostStatus) {
  case RuntimeScoreHostStatus::NOT_PRESENT:
    return RuntimeScoreReadiness::NO_EXTENSION;
  case RuntimeScoreHostStatus::INCOMPATIBLE_ABI:
    return RuntimeScoreReadiness::INCOMPATIBLE_EXTENSION;
  case RuntimeScoreHostStatus::UNSUPPORTED_MODE:
    return RuntimeScoreReadiness::UNSUPPORTED_SESSION;
  case RuntimeScoreHostStatus::AVAILABLE:
    break;
  }

  const auto *api = CsoundLoader::scoreHostApi();
  if (!api || api->info.maxRecords == 0 || api->info.maxRecords > 4096) {
    return RuntimeScoreReadiness::UNSUPPORTED_SESSION;
  }

  const auto *profile = std::getenv("BLUE_RUNTIME_SCORE_TEST_PROFILE");
#if defined(__APPLE__) && defined(__aarch64__)
  const bool profileQualified = !profile || std::strcmp(profile, "0") != 0;
#else
  const bool profileQualified = profile && std::strcmp(profile, "1") == 0;
#endif
  const auto *backend = CsoundLoader::csoundQueryGlobalVariable
      ? static_cast<const char *>(CsoundLoader::csoundQueryGlobalVariable(csound_, "_RTAUDIO"))
      : nullptr;
  const auto *output = CsoundLoader::csoundGetOutputName
      ? CsoundLoader::csoundGetOutputName(csound_) : nullptr;
  const double rate = CsoundLoader::csoundGetSr(csound_);
  const auto channels = CsoundLoader::csoundGetChannels(csound_, 0);
  const auto quantum = CsoundLoader::csoundGetKsmps(csound_);
  if (clips) {
    // Let the user's configured Csound realtime backend open the DAC at start.
    const bool dac = output && (std::strcmp(output, "dac") == 0 ||
                               std::strncmp(output, "dac:", 4) == 0 ||
                               (std::strncmp(output, "dac", 3) == 0 &&
                                output[3] >= '0' && output[3] <= '9'));
    if (!std::isfinite(rate) || rate <= 0 || !supportsRuntimeScoreOutput(channels, quantum) ||
        !dac) return RuntimeScoreReadiness::UNQUALIFIED;
  } else if (!profileQualified ||
             rate != 48000 || quantum != 64 || channels != 2 ||
             !backend || std::strcmp(backend, "null") != 0 || !output || std::strcmp(output, "dac") != 0) {
    return RuntimeScoreReadiness::UNQUALIFIED;
  }
  return runtimeScoreStartupAvailable_ && hasScoreHost(csound_) && !hasSharedPlaybackHost(csound_) &&
             hasScoreClipsHost(csound_) == clips
      ? RuntimeScoreReadiness::READY : RuntimeScoreReadiness::UNSUPPORTED_SESSION;
}

RuntimeScoreStatus CsoundEngine::runtimeScoreStatus(const RuntimeScoreStatusQuery &query) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && !runtimeScore_->isShared()) {
    return runtimeScore_->status(query);
  }

  RuntimeScoreStatus status;
  status.readiness = runtimeScoreReadinessLocked();
  status.owner.generation = runtimeScoreGeneration_;
  if (csound_ && status.readiness == RuntimeScoreReadiness::READY) {
    status.sampleRate = CsoundLoader::csoundGetSr(csound_);
    const int rawKsmps = CsoundLoader::csoundGetKsmps(csound_);
    status.ksmps = rawKsmps > 0 ? static_cast<uint32_t>(rawKsmps) : 0;
    const auto *api = CsoundLoader::scoreHostApi();
    status.limits.voiceRecords = api->info.maxRecords;
    status.limits.terminalRecords = api->info.maxRecords;
  }
  if (query.owner.sessionId != 0 || query.revision != 0) {
    status.result = {query.revision != 0 ? query.revision : query.commandId,
                     RuntimeScoreResultCode::STALE_OWNER};
  }
  return status;
}

RuntimeScoreClipsStatus CsoundEngine::runtimeScoreClipsStatus(const RuntimeScoreOwner &owner) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && runtimeScore_->isClips() &&
      (owner.sessionId == 0 || owner == runtimeScore_->owner())) {
    return runtimeScore_->clipsStatus();
  }
  RuntimeScoreClipsStatus result;
  result.readiness = owner.sessionId == 0
      ? runtimeScoreReadinessLocked(true) : RuntimeScoreReadiness::UNSUPPORTED_SESSION;
  result.owner.generation = runtimeScoreGeneration_;
  return result;
}

RuntimeScoreClipsFeedback CsoundEngine::runtimeScoreClipsFeedback(const RuntimeScoreOwner &owner) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && runtimeScore_->isClips() &&
      (owner.sessionId == 0 || owner == runtimeScore_->owner())) {
    return runtimeScore_->clipsFeedback();
  }
  RuntimeScoreClipsFeedback result;
  result.readiness = owner.sessionId == 0
      ? runtimeScoreReadinessLocked(true) : RuntimeScoreReadiness::UNSUPPORTED_SESSION;
  result.owner.generation = runtimeScoreGeneration_;
  return result;
}

RuntimeScoreResult CsoundEngine::publishRuntimeScore(RuntimeScoreCandidate candidate) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (candidate.owner.generation != runtimeScoreGeneration_ || candidate.owner.sessionId == 0) {
    return {candidate.revision, RuntimeScoreResultCode::STALE_OWNER};
  }
  if (runtimeScore_) {
    if (runtimeScore_->isShared()) return {candidate.revision, RuntimeScoreResultCode::UNAVAILABLE};
    uint64_t receipt = 0;
    const auto includeChannel = [&](const std::string &name) {
      const auto it = runtimeChannelReceipts_.find(name);
      if (it != runtimeChannelReceipts_.end()) receipt = std::max(receipt, it->second);
    };
    for (const auto &fixed : candidate.fixedChannels) includeChannel(fixed.first);
    for (const auto &automation : candidate.automations) includeChannel(automation.channelName);
    return runtimeScore_->publish(std::move(candidate), receipt);
  }
  if (runtimeScoreReadinessLocked(candidate.clips.has_value()) != RuntimeScoreReadiness::READY) {
    return {candidate.revision, RuntimeScoreResultCode::UNAVAILABLE};
  }
  if (candidate.revision == 0 || candidate.expectedAppliedRevision != 0) {
    return {candidate.revision, RuntimeScoreResultCode::DEPENDENCY};
  }
  const double sampleRate = CsoundLoader::csoundGetSr(csound_);
  const int rawKsmps = CsoundLoader::csoundGetKsmps(csound_);
  if (!std::isfinite(sampleRate) || sampleRate <= 0 || rawKsmps <= 0) {
    return {candidate.revision, RuntimeScoreResultCode::UNAVAILABLE};
  }
  const uint32_t quantum = static_cast<uint32_t>(rawKsmps);
  auto session = std::make_unique<RuntimeScoreSession>(
      candidate.owner, sampleRate, quantum, csound_, *CsoundLoader::scoreHostApi(),
      [this](const std::string &name) { return findControlChannelPointer(name); },
      [this] { return getChannelBindingGeneration(); }, candidate.clips.has_value());
  const auto result = session->publish(std::move(candidate));
  if (result.code == RuntimeScoreResultCode::ADMITTED) {
    runtimeScore_ = std::move(session);
  }
  return result;
}

RuntimeScoreResult CsoundEngine::controlRuntimeScore(const RuntimeScoreControl &request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return runtimeScore_ && !runtimeScore_->isShared() ? runtimeScore_->control(request)
                       : RuntimeScoreResult{request.commandId, RuntimeScoreResultCode::STALE_OWNER};
}

RuntimeScoreResult CsoundEngine::retireRuntimeScore(const RuntimeScoreOwner &owner) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!runtimeScore_ || runtimeScore_->isShared() || runtimeScore_->owner() != owner) {
    return {0, RuntimeScoreResultCode::STALE_OWNER};
  }
  joinPerformThread(false);
  runtimeScore_.reset();
  runtimeScoreStartupAvailable_ = false;
  runtimeScoreGeneration_ = allocateRuntimeScoreGeneration();
  return {0, RuntimeScoreResultCode::APPLIED};
}

RuntimeScoreSharedResult CsoundEngine::publishRuntimeScoreShared(RuntimeScoreSharedCandidate candidate) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  RuntimeScoreSharedResult unavailable;
  unavailable.identity = candidate.score.revision;
  const auto owner = candidate.score.owner;
  if (!owner.sessionId || owner.generation != runtimeScoreGeneration_) {
    unavailable.code = RuntimeScoreSharedResultCode::STALE;
    unavailable.reason = RuntimeScoreSharedReason::STALE_OWNER;
    return unavailable;
  }
  if (runtimeScore_) {
    if (!runtimeScore_->isShared()) return unavailable;
    uint64_t receipt = 0;
    const auto includeChannel = [&](const std::string &name) {
      const auto current = runtimeChannelReceipts_.find(name);
      if (current != runtimeChannelReceipts_.end()) receipt = std::max(receipt, current->second);
    };
    for (const auto &channel : candidate.score.fixedChannels) includeChannel(channel.first);
    for (const auto &automation : candidate.score.automations) includeChannel(automation.channelName);
    auto result = runtimeScore_->publishShared(std::move(candidate), receipt);
    if (runtimeScore_->isStockScore()) wakeStockScore();
    return result;
  }
  if (sharedPlaybackReadinessLocked() != RuntimeScoreSharedReadiness::READY ||
      running_.load(std::memory_order_acquire)) return unavailable;
  auto session = std::make_unique<RuntimeScoreSession>(
      owner, CsoundLoader::csoundGetSr(csound_), CsoundLoader::csoundGetKsmps(csound_),
      csound_, *CsoundLoader::scoreHostApi(),
      [this](const std::string &name) { return findControlChannelPointer(name); },
      [this] { return getChannelBindingGeneration(); }, false, true,
      hasSharedStockScore(csound_));
  session->bindOrchestraLayout(stockOrchestraRevision(csound_));
  auto result = session->publishShared(std::move(candidate));
  if (result.code == RuntimeScoreSharedResultCode::READY || result.code == RuntimeScoreSharedResultCode::RESERVED) {
    runtimeScore_ = std::move(session);
  }
  return result;
}

RuntimeScoreSharedResult CsoundEngine::controlRuntimeScoreShared(const RuntimeScoreSharedControl &request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && runtimeScore_->isShared()) {
    auto result = runtimeScore_->controlShared(request);
    if (runtimeScore_->isStockScore()) wakeStockScore();
    return result;
  }
  RuntimeScoreSharedResult result;
  result.identity = request.commandId;
  result.kind = request.kind;
  result.targetCommandId = request.targetCommandId;
  return result;
}

RuntimeScoreSharedReadiness CsoundEngine::sharedPlaybackReadinessLocked() const {
  using Ready = RuntimeScoreSharedReadiness;
  if (!csound_) return Ready::NO_ENGINE;
  const auto *api = CsoundLoader::scoreHostApi();
  if (!api || !api->dispatchWithTiming ||
      !CsoundLoader::csoundGetSizeOfMYFLT || CsoundLoader::csoundGetSizeOfMYFLT() != sizeof(double) ||
      !CsoundLoader::csoundGetSpout) return Ready::INCOMPATIBLE_RUNTIME;
  if (!runtimeScoreStartupAvailable_ || !hasSharedPlaybackHost(csound_)) return Ready::UNSUPPORTED_PROGRAM;
  const auto rate = CsoundLoader::csoundGetSr(csound_);
  const auto channels = CsoundLoader::csoundGetChannels(csound_, 0);
  const auto quantum = CsoundLoader::csoundGetKsmps(csound_);
  if (!std::isfinite(rate) || rate <= 0 ||
      !supportsRuntimeScoreOutput(channels, quantum)) return Ready::PROFILE_MISMATCH;
  const auto *backend = CsoundLoader::csoundQueryGlobalVariable
      ? static_cast<const char *>(CsoundLoader::csoundQueryGlobalVariable(csound_, "_RTAUDIO")) : nullptr;
  const auto *output = CsoundLoader::csoundGetOutputName ? CsoundLoader::csoundGetOutputName(csound_) : nullptr;
  const bool dac = output && (std::strcmp(output, "dac") == 0 ||
      std::strncmp(output, "dac:", 4) == 0 ||
      (std::strncmp(output, "dac", 3) == 0 && output[3] >= '0' && output[3] <= '9'));
  if (!backend || !*backend || !dac) return Ready::UNAVAILABLE_DEVICE;
  // Native owns device admission. The null backend is reserved for qualification.
  const auto *testing = std::getenv("BLUE_SHARED_PLAYBACK_TEST_PROFILE");
  const bool nullOutput = std::strcmp(backend, "null") == 0;
  return !nullOutput || (testing && std::strcmp(testing, "1") == 0)
             ? Ready::READY : Ready::UNAVAILABLE_DEVICE;
}

RuntimeScoreSharedSnapshot CsoundEngine::runtimeScoreSharedSnapshot(const RuntimeScoreSharedRead &request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && runtimeScore_->isShared()) return runtimeScore_->sharedSnapshot(request);
  RuntimeScoreSharedSnapshot result;
  if (!csound_) return result;
  result.owner.generation = runtimeScoreGeneration_;
  if (request.owner.sessionId != 0 && (!runtimeScore_ || request.owner != runtimeScore_->owner())) {
    result.readiness = RuntimeScoreSharedReadiness::STALE_OWNER;
    return result;
  }
  result.readiness = sharedPlaybackReadinessLocked();
  if (result.readiness == RuntimeScoreSharedReadiness::READY) {
    result.retirement.emplace().scoreReaders.emplace();
    const auto *api = CsoundLoader::scoreHostApi();
    result.limits.voiceRecords = api->info.maxRecords;
    result.limits.terminalRecords = api->info.maxRecords;
  }
  result.sampleRate = CsoundLoader::csoundGetSr(csound_);
  const auto quantum = CsoundLoader::csoundGetKsmps(csound_);
  if (quantum > 0) result.ksmps = static_cast<uint32_t>(quantum);
  return result;
}

SharedTransactionReceipt CsoundEngine::decideSharedPlaybackTransaction(const SharedTransactionDecision &decision) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (auto live = decidePrivateLive(decision)) return *live;
  if (runtimeScore_ && runtimeScore_->isShared()) return runtimeScore_->decideSharedTransaction(decision);
  return {SharedTransactionOutcome::Unavailable, SharedTransactionReason::Unsupported,
          decision.header.command, decision.header.candidate};
}

SharedTransactionSnapshot CsoundEngine::sharedPlaybackTransactionSnapshot(const SharedTransactionRead &request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (runtimeScore_ && runtimeScore_->isShared()) return runtimeScore_->sharedTransactionSnapshot(request);
  if (csound_ && request.owner.generation != runtimeScoreGeneration_) return {SharedTransactionOutcome::Stale};
  return {};
}

namespace {
ProjectPerformanceReceipt projectInputUnavailable(const ProjectPerformanceIdentity &identity) {
  return {identity, ProjectPerformanceDisposition::Rejected, {}, {},
          "This session does not have an active managed project input host"};
}

MixerRevisionReceipt missingMixer(const MixerRevisionFence &fence) {
  return {MixerOutcome::SessionEnded, fence.engineGeneration, 0, fence.requestId,
          fence.desiredRevision, 0, 0, ""};
}
} // namespace

ProjectPerformanceReceipt CsoundEngine::submitProjectInput(const ProjectInputBatch &batch) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!projectPerformance_ || !runtimeScore_ || !running_.load(std::memory_order_acquire))
    return projectInputUnavailable(batch.identity);
  const auto revision = runtimeScore_->orchestraScoreFence();
  if (!revision) return projectInputUnavailable(batch.identity);
  return projectPerformance_->submit(batch, revision, orchestra_ ? orchestra_->appliedRevision() : 0);
}

ProjectPerformanceReceipt CsoundEngine::releaseProjectInput(const ProjectInputRelease &request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return projectPerformance_ ? projectPerformance_->release(request) : projectInputUnavailable(request.identity);
}

ProjectPerformanceReceipt CsoundEngine::panicProjectInput(const ProjectPerformanceIdentity &identity) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return projectPerformance_ ? projectPerformance_->panic(identity) : projectInputUnavailable(identity);
}

std::vector<ProjectPerformanceReceipt> CsoundEngine::readProjectInput(const ProjectPerformanceIdentity &identity) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return projectPerformance_ ? projectPerformance_->read(identity)
                             : std::vector<ProjectPerformanceReceipt>{projectInputUnavailable(identity)};
}

// Requesters serialize under coldInstallMutex_ on shared playback and
// lifecycleMutex_ alone on ordinary playback. The performer either
// acknowledges a fresh block boundary or announces shutdown before joining
// the Orchestra worker. Never acquire lifecycleMutex_ from that worker.
class CsoundEngine::ProjectBoundary {
public:
  enum Operation { Evaluate, LiveCompile };

  ProjectBoundary(CsoundEngine &engine, Operation operation)
      : engine_(engine), lock_(engine.projectEvaluationMutex_) {
    // A previous caller may have resumed the player before it woke up.
    engine.projectEvaluationReady_.wait(lock_, [&] { return !engine.projectEvaluationParked_; });
    if (engine.projectEvaluationEnded_ || engine.shouldStop_.load() ||
        !engine.projectEvaluationFault_.empty()) return;
    engine.drainChannelsBeforePark_ = operation == Evaluate;
    engine.projectEvaluationRequested_.store(true, std::memory_order_release);
    if (engine.runtimeScore_ && engine.runtimeScore_->isStockScore()) engine.wakeStockScore();
    engine.projectEvaluationReady_.wait(lock_, [&] {
      return engine.projectEvaluationParked_ || engine.projectEvaluationEnded_;
    });
  }

  bool parked() const { return engine_.projectEvaluationParked_; }

  void endOnCaller() {
    // A global initializer jumped past the 7.0 API unlock. Fence queued work
    // before releasing coldInstallMutex_ and skip reset on the performer.
    engine_.projectEvaluationDestroyOnCaller_ = true;
    engine_.shouldStop_.store(true, std::memory_order_release);
  }

  ~ProjectBoundary() {
    engine_.projectEvaluationRequested_.store(false, std::memory_order_release);
    lock_.unlock();
    engine_.projectEvaluationReady_.notify_one();
  }

private:
  CsoundEngine &engine_;
  std::unique_lock<std::mutex> lock_;
};

bool CsoundEngine::readScore(const std::string &sco, bool qualifiedStartup) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!csound_) {
    setLastError("Engine not created");
    return false;
  }

  if (runtimeScore_ && (runtimeScore_->isClips() || runtimeScore_->isShared()) && !runtimeScoreStartupAvailable_) {
    setLastError("Clips owns the active Csound note input");
    return false;
  }

  if (qualifiedStartup && runtimeScoreStartupAvailable_ && !runtimeScore_ &&
      !running_.load(std::memory_order_acquire) && canObserveOrdinaryScoreSubmission()) {
    if (qualifiedScoreRejected_) {
      setLastError("The rejected Score requires a fresh Csound instance");
      return false;
    }
    OrdinaryScoreDiagnosticScope diagnostics(csound_);
    CsoundLoader::csoundEventString(csound_, sco.c_str(), 0);
    if (diagnostics.rejected()) {
      qualifiedScoreRejected_ = true;
      setLastError("Csound rejected the Score before playback. See Output for details.");
      return false;
    }
    clearLastError();
    return true;
  }

  // Both whole-CSD and non-shared Runtime Score can exit with the 7.0
  // cold mixer's API lock held. Confirm a live boundary before submitting
  // text. Startup has no performer and must remain synchronous.
  const bool guardScore = performThread_.joinable() && liveMixer_ &&
      liveMixer_->hasColdBank() && CsoundLoader::csoundGetVersion() == 7000;
  std::optional<ProjectBoundary> boundary;
  if (guardScore) {
    // Ordinary playback has no Orchestra worker. lifecycleMutex_ excludes
    // the only other boundary requester (cold mixer installation).
    boundary.emplace(*this, ProjectBoundary::Evaluate);
    if (!boundary->parked()) {
      setLastError("The mixer performance ended before Score input");
      return false;
    }
  }

  // Keep live parsing on the performer that owns Csound's score state
  // and error jump target. Submission cannot confirm future execution.
  const bool enqueue = guardScore || (runtimeScore_ && running_.load(std::memory_order_acquire));
  CsoundLoader::csoundEventString(csound_, sco.c_str(), enqueue ? 1 : 0);
  clearLastError();
  return true;
}

// Evaluate and cold mixer initialization hold lifecycleMutex_ through
// diagnostics. If the compiler exited Csound, release the compiler lock
// before joining the worker, then destroy on the thread that owns API_lock.
class CsoundEngine::ProjectCompiler {
public:
  ProjectCompiler(CsoundEngine &engine, bool needed)
      : engine_(engine), compiler_(engine.coldInstallMutex_, std::defer_lock) {
    if (needed) compiler_.lock();
  }

  ~ProjectCompiler() {
    if (!engine_.projectEvaluationDestroyOnCaller_) return;
    compiler_.unlock();
    engine_.joinPerformThread(false);
    engine_.projectEvaluationDestroyOnCaller_ = false;
    engine_.destroyCsoundInstance();
  }

private:
  CsoundEngine &engine_;
  std::unique_lock<std::mutex> compiler_;
};

std::optional<int> CsoundEngine::compileLiveSource(const char *source, bool mixer) {
  if (CsoundLoader::csoundGetVersion() != 7000)
    return CsoundLoader::csoundCompileOrc(csound_, source, 0);

  // The 7.0 performer can jump out holding API_lock. Waiting for the worker
  // after that jump is too late if it has already entered csoundCompileOrc.
  // Only park for the API call: cold rack retirement needs running blocks.
  ProjectBoundary boundary(*this, ProjectBoundary::LiveCompile);
  if (!boundary.parked()) return std::nullopt;
  const int result = CsoundLoader::csoundCompileOrc(csound_, source, 0);
  // Cold effects initialize authored code immediately on the lifecycle caller.
  if (mixer && fatalCompilerResult(result)) {
    projectEvaluationFault_ = "Csound ended mixer initialization with code " + std::to_string(result);
    clearControlChannelCache();
    boundary.endOnCaller();
  }
  return result;
}

std::optional<int> CsoundEngine::compileSharedPrivateSource(const char *source, SharedTransactionReceipt &failure) {
  // Keep both the API call and pointer refresh inside the same block boundary.
  // A failed compile can move channel storage too.
  ProjectBoundary boundary(*this, ProjectBoundary::Evaluate);
  if (!boundary.parked()) {
    failure.outcome = SharedTransactionOutcome::Ended;
    failure.reason = SharedTransactionReason::None;
    return std::nullopt;
  }
  settlePendingChannelBatches(false);
  const int result = CsoundLoader::csoundCompileOrc(csound_, source, 0);
  std::string diagnostic;
  if (fatalCompilerResult(result)) {
    diagnostic = "Csound ended private instrument preparation with code " + std::to_string(result);
    if (CsoundLoader::csoundGetVersion() == 7000) boundary.endOnCaller();
  } else if (!rebuildControlChannelCache()) {
    diagnostic = getLastError();
  } else if (runtimeScore_->refreshChannelsWhileParked(diagnostic)) {
    return result;
  }

  projectEvaluationFault_ = diagnostic.empty() ? "The private compiler changed a required channel binding"
                                                : std::move(diagnostic);
  clearControlChannelCache();
  failure.outcome = SharedTransactionOutcome::RuntimeFault;
  failure.reason = SharedTransactionReason::Dependency;
  return std::nullopt;
}

SharedTransactionReceipt CsoundEngine::stageSharedPlaybackTransaction(SharedTransactionStage stage) {
  if (stage.purpose == SharedTransactionPurpose::Live) return stagePrivateLive(std::move(stage));
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  const auto header = stage.header;
  using Outcome = SharedTransactionOutcome;
  using Reason = SharedTransactionReason;
  const auto receipt = [&](Outcome outcome, Reason reason) {
    return SharedTransactionReceipt{outcome, reason, header.command, header.candidate};
  };
  if (!runtimeScore_ || !runtimeScore_->isShared() || runtimeScore_->isStockScore())
    return receipt(Outcome::Unavailable, Reason::Unsupported);
  if (runtimeScore_->owner() != header.owner)
    return receipt(Outcome::Stale, Reason::Owner);
  if (auto replay = runtimeScore_->checkSharedStage(stage)) return *replay;
  if (header.orchestra != (orchestra_ ? orchestra_->appliedRevision() : 0) ||
      header.mixer != (liveMixer_ ? liveMixer_->completedRevision() : 0))
    return receipt(Outcome::Stale, Reason::Dependency);
  if (!stage.privateBundle && stage.privateValues.empty())
    return runtimeScore_->stageSharedTransaction(std::move(stage));
  auto *layout = runtimeScore_->orchestraLayout();
  if (!layout || !layout->ready() || !running_.load(std::memory_order_acquire))
    return receipt(Outcome::Unavailable, Reason::Unsupported);
  ProjectCompiler compiler(*this, true);
  if (auto replay = runtimeScore_->checkSharedStage(stage)) return *replay;
  RuntimeScorePrivateBindings prepared;
  if (stage.privateBundle) {
    auto failure = receipt(Outcome::Rejected, Reason::Unsupported);
    auto bindings = layout->preparePrivate(csound_, std::move(*stage.privateBundle),
        [this, &failure](const char *source) { return compileSharedPrivateSource(source, failure); });
    if (!bindings) return failure;
    prepared = std::move(*bindings);
  }
  std::vector<RuntimeScorePrivateControlWrite> writes;
  std::vector<RuntimeScorePrivateRebinding> rebindings;
  if (stage.purpose != SharedTransactionPurpose::Audition) {
    auto compatible = layout->preparePrivateControlWrites(prepared, stage.privateValues);
    if (!compatible) return receipt(Outcome::Rejected, Reason::Capacity);
    writes = std::move(*compatible);
    if (!prepared.empty()) rebindings = layout->preparePrivateRebindings(prepared);
  }
  return runtimeScore_->stageSharedTransaction(
      std::move(stage), std::move(prepared), std::move(writes), std::move(rebindings));
}

SharedTransactionReceipt CsoundEngine::stagePrivateLive(SharedTransactionStage stage) {
  std::lock_guard<std::mutex> lifecycle(lifecycleMutex_);
  const auto &header = stage.header;
  using Outcome = SharedTransactionOutcome;
  using Reason = SharedTransactionReason;
  const auto receipt = [&](Outcome outcome, Reason reason) {
    return SharedTransactionReceipt{outcome, reason, header.command, header.candidate};
  };
  if (!csound_ || !runtimeScore_ || !projectPerformance_ || !runtimeScore_->isShared() ||
      runtimeScore_->isStockScore() || !running_.load(std::memory_order_acquire))
    return receipt(Outcome::Unavailable, Reason::Unsupported);
  if (header.owner != runtimeScore_->owner()) return receipt(Outcome::Stale, Reason::Owner);
  if (auto replay = projectPerformance_->replayPrivateStage(header, stage.inputWire, stage.privateWire))
    return *replay;
  if (!runtimeScore_->isNewSharedTransactionCommand(header.command) ||
      !runtimeScore_->isNewSharedTransactionCandidate(header.candidate))
    return receipt(Outcome::Expired, Reason::None);
  ProjectInputBatch batch;
  std::string diagnostic;
  if (!stage.privateBundle || !decodeProjectInputBatch(stage.inputWire, batch, diagnostic))
    return receipt(Outcome::Rejected, Reason::Unsupported);

  // Blue Live has no Track output stage. A private Live attack uses the same
  // unscoped route as its ordinary render.
  for (const auto &definition : stage.privateBundle->definitions)
    if (definition.routeTarget) return receipt(Outcome::Rejected, Reason::Dependency);
  for (const auto &binding : stage.privateBundle->events)
    if (binding.clipInstance || !binding.event || binding.event > batch.rows.size())
      return receipt(Outcome::Rejected, Reason::Dependency);

  auto *layout = stockOrchestraRevision(csound_);
  if (!layout) return receipt(Outcome::Unavailable, Reason::Unsupported);
  const auto current = [&] {
    return header.project != 0 && header.project == runtimeScore_->orchestraScoreFence() &&
        header.orchestra == (orchestra_ ? orchestra_->appliedRevision() : 0) &&
        header.mixer == (liveMixer_ ? liveMixer_->completedRevision() : 0) &&
        !header.dependency && projectPerformance_->acceptsPrivateStage(header, batch);
  };
  if (!current()) return receipt(Outcome::Stale, Reason::Dependency);

  ProjectCompiler compiler(*this, true);
  if (!current()) return receipt(Outcome::Stale, Reason::Dependency);
  auto failure = receipt(Outcome::Rejected, Reason::Unsupported);
  auto bindings = layout->preparePrivate(csound_, std::move(*stage.privateBundle),
      [this, &failure](const char *source) { return compileSharedPrivateSource(source, failure); });
  if (!bindings) return failure;
  if (!current()) return receipt(Outcome::Stale, Reason::Dependency);
  auto staged = projectPerformance_->stagePrivate(header, std::move(batch), std::move(*bindings),
                                                  std::move(stage.inputWire), std::move(stage.privateWire));
  if (staged.outcome == Outcome::Staged)
    runtimeScore_->observePrivateTransactionCommand(header.command, header.candidate);
  return staged;
}

std::optional<SharedTransactionReceipt> CsoundEngine::decidePrivateLive(
    const SharedTransactionDecision &decision) {
  if (!runtimeScore_ || !runtimeScore_->isShared() || !projectPerformance_) return std::nullopt;
  const auto project = running_.load(std::memory_order_acquire) ? runtimeScore_->orchestraScoreFence() : 0;
  auto receipt = projectPerformance_->decidePrivate(decision, project,
      orchestra_ ? orchestra_->appliedRevision() : 0, liveMixer_ ? liveMixer_->completedRevision() : 0,
      runtimeScore_->isNewSharedTransactionCommand(decision.header.command));
  if (receipt) runtimeScore_->observePrivateTransactionCommand(decision.header.command);
  return receipt;
}

ProjectPerformanceReceipt CsoundEngine::evaluateProject(
    const ProjectEvaluate &request, ChannelWriteReceipt *previousWrites) {
  std::lock_guard<std::mutex> lifecycle(lifecycleMutex_);
  if (previousWrites) *previousWrites = {};
  using Disposition = ProjectPerformanceDisposition;
  ProjectPerformanceReceipt receipt{request.identity, Disposition::Rejected, {}, {}, {}};
  if (!csound_ || !runtimeScore_ || !runtimeScore_->isShared() ||
      !running_.load(std::memory_order_acquire)) {
    receipt.diagnostic = "Project Audio is not ready for evaluation";
    return receipt;
  }
  const auto owner = runtimeScore_->owner();
  if (owner != RuntimeScoreOwner{request.identity.session, request.identity.generation} ||
      request.identity.request <= lastProjectEvaluationRequest_) {
    receipt.diagnostic = "Project Audio or the evaluation request changed";
    return receipt;
  }

  // Wait for an earlier instrument preparation before requesting our own block boundary.
  ProjectCompiler compiler(*this, true);
  ProjectBoundary boundary(*this, ProjectBoundary::Evaluate);
  if (!boundary.parked()) {
    receipt.diagnostic = "Project Audio ended before evaluation began";
    return receipt;
  }

  lastProjectEvaluationRequest_ = request.identity.request;
  receipt.frame = static_cast<uint64_t>(sampleNumber_.load(std::memory_order_relaxed));
  bool destroyOnCaller = false;
  std::string fatal;
  try {
    if (request.language == ProjectEvaluateLanguage::Score) {
      // The API queues this source text for Csound to interpret. Diagnostics
      // can arrive later, so a receipt confirms submission only.
      CsoundLoader::csoundEventString(csound_, request.text.c_str(), 0);
      receipt.disposition = Disposition::Submitted;
    } else {
      if (previousWrites)
        *previousWrites = {getChannelBindingGeneration(), channelMailbox_->lastConsumed()};
      settlePendingChannelBatches(false);

      const auto channels = CsoundLoader::csoundGetChannels(csound_, 0);
      const auto inputChannels = CsoundLoader::csoundGetChannels(csound_, 1);
      const auto evaluated = evaluateProjectOrchestra(csound_, request.text);
      receipt.disposition = Disposition::RuntimeFailure;
      if (fatalCompilerResult(evaluated.compilerResult)) {
        destroyOnCaller = CsoundLoader::csoundGetVersion() == 7000;
        fatal = "Csound ended evaluation with code " + std::to_string(evaluated.compilerResult);
      } else if (sampleRate_ != CsoundLoader::csoundGetSr(csound_) ||
                 ksmps_ != CsoundLoader::csoundGetKsmps(csound_) ||
                 channels != CsoundLoader::csoundGetChannels(csound_, 0) ||
                 inputChannels != CsoundLoader::csoundGetChannels(csound_, 1)) {
        fatal = "Evaluation changed the active audio profile";
      } else if (!rebuildControlChannelCache()) {
        fatal = getLastError();
      } else if (runtimeScore_->refreshChannelsWhileParked(fatal)) {
        syncSharedMemoryFromChannels();
        if (evaluated.compilerResult == csound::CSOUND_SUCCESS && !evaluated.initializerError)
          receipt.disposition = Disposition::Evaluated;
        else
          receipt.diagnostic = "Csound could not evaluate the orchestra. See Output for details.";
      }
    }
  } catch (const std::exception &error) {
    fatal = error.what();
  }

  if (!fatal.empty()) {
    // The old pointers may already have changed. Leave the player fenced and
    // let the perform thread publish the normal host failure and end ownership.
    projectEvaluationFault_ = std::move(fatal);
    clearControlChannelCache();
    receipt.disposition = Disposition::RuntimeFailure;
    receipt.diagnostic = projectEvaluationFault_;
  }

  if (destroyOnCaller) boundary.endOnCaller();
  return receipt;
}

std::string CsoundEngine::waitForProjectEvaluation(bool &destroyOnCaller) {
  std::unique_lock<std::mutex> lock(projectEvaluationMutex_);
  // Only Evaluate excludes channel producers and needs their earlier writes.
  if (drainChannelsBeforePark_) {
    while (consumePendingChannelBatch()) {}
  }
  projectEvaluationParked_ = true;
  projectEvaluationReady_.notify_one();
  projectEvaluationReady_.wait(lock, [this] {
    return !projectEvaluationRequested_.load(std::memory_order_acquire);
  });
  projectEvaluationParked_ = false;
  projectEvaluationReady_.notify_one();
  destroyOnCaller = projectEvaluationDestroyOnCaller_;
  return std::exchange(projectEvaluationFault_, {});
}

MixerRevisionStatus CsoundEngine::mixerRevisionStatus() const {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ ? liveMixer_->status() : MixerRevisionStatus{};
}

MixerRevisionReceipt CsoundEngine::prepareMixerRevision(MixerRevisionCandidate candidate) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!liveMixer_)
    return missingMixer(candidate.fence);
  ProjectCompiler compiler(*this, !candidate.cold.empty() && liveMixer_->hasColdBank());
  return liveMixer_->prepare(std::move(candidate));
}

MixerRevisionReceipt CsoundEngine::publishMixerRevision(const MixerRevisionFence &fence, bool routing) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ && liveMixer_->hasRouting() == routing ? liveMixer_->publish(fence) : missingMixer(fence);
}

MixerRevisionReceipt CsoundEngine::cancelMixerRevision(const MixerRevisionFence &fence, bool routing) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ && liveMixer_->hasRouting() == routing ? liveMixer_->cancel(fence) : missingMixer(fence);
}

MixerRevisionReceipt CsoundEngine::inspectMixerRevision(const MixerRevisionFence &fence, bool routing) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ && liveMixer_->hasRouting() == routing ? liveMixer_->inspect(fence) : missingMixer(fence);
}

MixerRoutingStatus CsoundEngine::mixerRoutingStatus() const {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ ? liveMixer_->routingStatus() : MixerRoutingStatus{};
}

MixerRevisionReceipt CsoundEngine::prepareMixerRouting(MixerRoutingCandidate candidate, std::string_view bytes) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!liveMixer_)
    return missingMixer(candidate.mixer.fence);
  ProjectCompiler compiler(*this, !candidate.mixer.cold.empty() && liveMixer_->hasColdBank());
  return liveMixer_->prepareRouting(std::move(candidate), bytes);
}

MixerRevisionReceipt CsoundEngine::writeMixerRoutingControl(const MixerRoutingWrite &write) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  return liveMixer_ ? liveMixer_->writeRoutingControl(write) : missingMixer(write.fence);
}

MixerRevisionReceipt CsoundEngine::writeScopedMixerControl(const MixerScopedWrite &write) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!liveMixer_)
    return missingMixer(write.fence);
  const auto automated = !write.string && (hasActiveAutomation(write.channel) ||
                                           (runtimeScore_ && runtimeScore_->isChannelAutomated(write.channel)));
  return liveMixer_->writeControl(write, automated);
}

OrchestraRevisionReceipt CsoundEngine::orchestraRevision(Command command, OrchestraRevisionRequest request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  OrchestraRevisionReceipt result;
  result.sessionId = request.sessionId;
  result.generation = request.generation;
  result.requestId = request.requestId;
  result.includesInitializationFailure = request.initializationAfter.has_value();
  if (!runtimeScore_ || runtimeScore_->owner() != RuntimeScoreOwner{request.sessionId, request.generation}) {
    result.outcome = OrchestraOutcome::Stale;
    result.detail = "The shared playback owner changed";
    return result;
  }
  if (!orchestra_) {
    result.outcome = runtimeScore_->isClosed() ? OrchestraOutcome::SessionEnded : OrchestraOutcome::Unsupported;
    result.detail = runtimeScore_->isClosed() ? "The Orchestra session ended" :
        "The active performance has no qualified live Orchestra layout";
    return result;
  }
  const OrchestraFences observed{runtimeScore_->orchestraScoreFence(),
      liveMixer_ ? liveMixer_->orchestraMixerFence() : 0};
  switch (command) {
  case Command::ORCHESTRA_REVISION_STATUS: result = orchestra_->status(observed, request.initializationAfter); break;
  case Command::ORCHESTRA_REVISION_PREPARE: result = orchestra_->prepare(std::move(request), observed); break;
  case Command::ORCHESTRA_REVISION_PUBLISH: result = orchestra_->submit(request, observed); break;
  case Command::ORCHESTRA_REVISION_CANCEL: result = orchestra_->cancel(request, observed); break;
  case Command::ORCHESTRA_REVISION_INSPECT: result = orchestra_->inspect(request, observed); break;
  default: break;
  }
  if (auto *layout = runtimeScore_->orchestraLayout()) layout->reportBudget(result);
  return result;
}

bool CsoundEngine::observeMaster(size_t maxFrames) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!csound_ || running_.load() || performThread_.joinable() ||
      !CsoundLoader::csoundGetSizeOfMYFLT || !CsoundLoader::csoundGetSpout ||
      !CsoundLoader::csoundGetChannels || CsoundLoader::csoundGetSizeOfMYFLT() != sizeof(double)) return false;
  const auto quantum = CsoundLoader::csoundGetKsmps(csound_);
  const auto channels = CsoundLoader::csoundGetChannels(csound_, 0);
  constexpr size_t sampleCapacity = (128 * 1024 * 1024) / sizeof(double);
  if (quantum <= 0 || channels == 0 || maxFrames > sampleCapacity / channels ||
      maxFrames < static_cast<size_t>(quantum) || maxFrames % quantum != 0) return false;
  masterCapture_ = std::make_unique<SharedPlaybackCapture>(quantum, channels, maxFrames / quantum);
  masterCaptureChannels_ = channels;
  return true;
}

SharedPlaybackCapture::Snapshot CsoundEngine::readMaster(size_t afterBlock, size_t afterReceipt) const {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (masterCapture_) return masterCapture_->read(afterBlock, afterReceipt);
  SharedPlaybackCapture::Snapshot unavailable;
  unavailable.overflow = true;
  unavailable.closed = true;
  return unavailable;
}

bool CsoundEngine::seedQualifiedControls(
    const std::vector<std::pair<std::string, double>> &controls) {
  // Csound 7 runs global chnexport declarations during csoundStart. A
  // pre-start channel read can see a staged value, or even create a channel.
  // Resolve the entire set against the fresh native cache under lifecycle
  // ownership, before publishing the performer or changing a single value.
  const auto bindings = getChannelBindings();
  std::unordered_set<std::string_view> names;
  names.reserve(controls.size());
  for (const auto &[name, value] : controls) {
    if (!std::isfinite(value) || name.empty() || !names.insert(name).second ||
        name.compare(0, 11, "blue_route_") == 0) {
      setLastError("Invalid ordinary control: " + name);
      return false;
    }
    const auto channel = bindings->controlChannels.find(name);
    if (channel == bindings->controlChannels.end() || !channel->second.pointer ||
        !(channel->second.type & csound::CSOUND_INPUT_CHANNEL)) {
      setLastError("Missing writable control export: " + name);
      return false;
    }
  }

  size_t count = 0;
  if (const auto list = automationStore_->getList()) {
    for (const auto &[name, definition] : list->automations) {
      if (!definition->enabled) continue;
      if (definition->points.empty() || !names.count(name)) {
        setLastError("Unqualified automation: " + name);
        return false;
      }
      if (++count > AutomationManager::kMaxActiveAutomations) {
        setLastError("Too many active automations for ordinary playback");
        return false;
      }
    }
  }
  for (const auto &[name, value] : controls) {
    *bindings->controlChannels.at(name).pointer = value;
  }
  return true;
}

bool CsoundEngine::prepareMeterWindows(std::string_view request) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!csound_ || running_.load() || !runtimeScoreStartupAvailable_ || runtimeScore_) {
    setLastError("Meter windows require a fresh ordinary orchestra");
    return false;
  }
  if (!CsoundLoader::csoundGet0dBFS || !CsoundLoader::csoundGetChannels) {
    setLastError("The selected Csound runtime cannot report meter full scale");
    return false;
  }
  auto layout = parseOneShotMeterRequest(request);
  if (!layout) {
    setLastError("Invalid meter window layout");
    return false;
  }
  requestedMeterWindows_ = std::move(layout);
  return true;
}

std::optional<MeterWindows::Frame> CsoundEngine::readMeterWindows(uint64_t passId, uint64_t ack) {
  std::lock_guard<std::mutex> lock(lifecycleMutex_);
  if (!meterWindows_ || passId == 0 || passId != getStateSnapshot().passId) return std::nullopt;
  const auto *frame = meterWindows_->read(ack);
  if (!frame) return std::nullopt;
  return frame->sequence ? *frame : MeterWindows::Frame{};
}

bool CsoundEngine::start(
    const std::vector<std::pair<std::string, double>> *qualifiedControls) {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);

  if (!csound_) {
    setLastError("Engine not created");
    return false;
  }

  if (running_.load()) {
    setLastError("Engine already running");
    return false;
  }

  // A naturally completed performance leaves a joinable std::thread even
  // though running_ is already false. Reap it before creating the next
  // perform thread; assigning over a joinable thread would terminate the
  // process during restart stress.
  if (performThread_.joinable()) {
    joinPerformThread(false);
    if (!csound_) {
      setLastError("The failed performance requires a new Csound instance");
      return false;
    }
  }

  if (qualifiedScoreRejected_) {
    setLastError("The rejected Score requires a fresh Csound instance");
    return false;
  }
  if (requestedMeterWindows_ && !qualifiedControls) {
    setLastError("Prepared meter windows require qualified ordinary startup");
    return false;
  }
  if (qualifiedControls && (!runtimeScoreStartupAvailable_ || runtimeScore_ ||
                            !pendingChannelValues_.empty() || !pendingChannelBatches_.empty())) {
    setLastError("Qualified startup requires a fresh ordinary orchestra without staged writes");
    return false;
  }
  if (runtimeScore_ && !runtimeScoreStartupAvailable_) {
    setLastError("Runtime Score requires a new performance");
    return false;
  }

  // Csound indexes fixed-size per-channel statistics and uses a signed
  // count for samples in each interleaved block.
  if (CsoundLoader::csoundGetChannels) {
    const auto channels = CsoundLoader::csoundGetChannels(csound_, 0);
    const auto quantum = CsoundLoader::csoundGetKsmps(csound_);
    if (channels && !supportsRuntimeScoreOutput(channels, quantum)) {
      setLastError("The Csound output layout exceeds the supported channel or block size");
      return false;
    }
  }

  if (qualifiedControls && (!CsoundLoader::csoundGetSizeOfMYFLT ||
                            CsoundLoader::csoundGetSizeOfMYFLT() != sizeof(double))) {
    setLastError("Qualified startup requires double-precision Csound");
    return false;
  }
  const auto *examplePath = std::getenv("BLUE_EXAMPLE_MASTER_CAPTURE_PATH");
  const bool requestedCapture = examplePath && *examplePath;
  const auto *testProfile = std::getenv("BLUE_SHARED_PLAYBACK_TEST_PROFILE");
  if (examplePath && *examplePath && testProfile && std::strcmp(testProfile, "1") == 0 &&
      (!runtimeScore_ || runtimeScore_->isShared()) && CsoundLoader::csoundQueryGlobalVariable &&
      CsoundLoader::csoundGetSpout && CsoundLoader::csoundGetChannels &&
      CsoundLoader::csoundGetSizeOfMYFLT && CsoundLoader::csoundGetSizeOfMYFLT() == sizeof(double)) {
    const auto *backend = static_cast<const char *>(
        CsoundLoader::csoundQueryGlobalVariable(csound_, "_RTAUDIO"));
    if (!backend || std::strcmp(backend, "null") != 0) examplePath = nullptr;
  } else {
    examplePath = nullptr;
  }
  if (qualifiedControls && requestedCapture && !examplePath) {
    setLastError("Qualified capture requires the verified null backend and master observation");
    return false;
  }
  // The explicit paced profile keeps the verified null backend's clock so
  // a client can exercise channel changes between captured blocks.
  const auto *paced = std::getenv("BLUE_EXAMPLE_MASTER_CAPTURE_PACED");
  if (examplePath && !(paced && std::strcmp(paced, "1") == 0) &&
      CsoundLoader::csoundSetOption(csound_, "-n") != csound::CSOUND_SUCCESS) {
    setLastError("Could not disable device output for example master verification");
    return false;
  }

  meterWindows_.reset();
  auto meterRequest = std::exchange(requestedMeterWindows_, std::nullopt);
  runtimeScoreStartupAvailable_ = false;
  int result = CsoundLoader::csoundStart(csound_);
  if (result != csound::CSOUND_SUCCESS) {
    setLastError("Failed to start Csound");
    return false;
  }

  shouldStop_.store(false, std::memory_order_release);
  preservePerformanceState_.store(false, std::memory_order_release);
  sampleNumber_.store(0);
  {
    std::lock_guard<std::mutex> lock(performanceMutex_);
    lastPerformanceSummary_ = EnginePerformanceSummary{};
    nativeGapAccumulatorSnapshot_ = NativeGapAccumulator{};
  }

  {
    std::lock_guard<std::mutex> lock(stateMutex_);
    sampleRate_ = CsoundLoader::csoundGetSr(csound_);
    ksmps_ = CsoundLoader::csoundGetKsmps(csound_);
  }
  performThreadCpuObservation_ = PerformThreadCpuObservation::open(ksmps_);

  // A qualified verification harness may observe the actual master. Its
  // storage is fixed before the first block, and export follows thread join.
  const char *capturePath = std::getenv("BLUE_LIVE_MIXER_CAPTURE_PATH");
  if ((!capturePath || !*capturePath) && runtimeScore_ && runtimeScore_->isShared())
    capturePath = std::getenv("BLUE_SHARED_PLAYBACK_CAPTURE_PATH");
  if (capturePath && *capturePath && CsoundLoader::csoundGetSpout &&
      CsoundLoader::csoundGetChannels) {
    const auto captureChannels = CsoundLoader::csoundGetChannels(csound_, 0);
    constexpr size_t captureSamples = 2'097'152 * 2;
    if (supportsRuntimeScoreOutput(captureChannels, ksmps_)) {
      std::optional<uint16_t> sendToken;
      if (const auto *text = std::getenv("BLUE_LIVE_MIXER_SEND_CAPTURE_TOKEN"); text && *text) {
        const auto end = text + std::strlen(text);
        uint16_t token = 0;
        const auto parsed = std::from_chars(text, end, token);
        if (parsed.ec == std::errc{} && parsed.ptr == end && token >= MixerSendOffset &&
            token < MixerMaxEntries && liveMixer_ && liveMixer_->hasRouting()) {
          std::error_code error;
          std::filesystem::remove(sendObservationPath(std::filesystem::u8path(capturePath)), error);
          if (error) {
            setLastError("Could not clear the previous Send verification capture");
            return false;
          }
          sendToken = token;
        } else {
          setLastError("Send capture requires a dynamic Send token in a routing session");
          return false;
        }
      }
      masterCapture_ = std::make_unique<SharedPlaybackCapture>(
          ksmps_, captureChannels, captureSamples / captureChannels / ksmps_, sendToken);
      masterCaptureChannels_ = captureChannels;
      masterCapturePath_ = capturePath;
    }
  }

  if (examplePath) {
    auto stream = std::make_unique<std::ofstream>(
        std::filesystem::u8path(examplePath), std::ios::binary | std::ios::trunc);
    if (!*stream) {
      setLastError("Could not open the example master verification capture");
      return false;
    }
    constexpr char tag[] = "BLUEMAST";
    const uint32_t format[]{static_cast<uint32_t>(sampleRate_),
                            CsoundLoader::csoundGetChannels(csound_, 0)};
    stream->write(tag, sizeof(tag) - 1);
    stream->write(reinterpret_cast<const char *>(format), sizeof(format));
    masterCaptureChannels_ = format[1];
    exampleMasterCapture_ = std::move(stream);
  }

  if (liveMixer_ && liveMixer_->hasRouting() &&
      !liveMixer_->bindRouteAudio(CsoundLoader::csoundGetChannels(csound_, 0), ksmps_)) {
    running_.store(false);
    setLastError("The mixer routing layout does not fit the compiled Csound audio buffers");
    return false;
  }

  if (!rebuildControlChannelCache()) {
    running_.store(false);
    return false;
  }

  if (qualifiedControls && !seedQualifiedControls(*qualifiedControls)) {
    // No block has run. A new owner may create another instance on this
    // server, so discard the curve store and observations with the instance.
    destroyLocked(getLastError());
    return false;
  }

  if (meterRequest) {
    auto windows = std::make_unique<MeterWindows>();
    if (!windows->prepare(csound_, *meterRequest)) {
      destroyLocked("Cannot qualify meter windows: check Csound full scale, output count and meter exports");
      return false;
    }
    meterWindows_ = std::move(windows);
  }

  std::string runtimeBindingError;
  if (runtimeScore_ && (!runtimeScore_->prepareHost() || !runtimeScore_->bindInitialChannels(runtimeBindingError))) {
    runtimeScoreGeneration_ = allocateRuntimeScoreGeneration();
    runtimeScore_.reset();
    rebuildMeterLayout(nullptr);
    clearControlChannelCache();
    if (CsoundLoader::csoundReset) {
      discardScoreHost(csound_);
      CsoundLoader::csoundReset(csound_);
      compiledOrchestra_ = false;
      liveMixerMacros_.reset();
      liveMixerOpcodes_ = 0;
      liveMixer_.reset();
    }
    setLastError(runtimeBindingError.empty()
                     ? "Selected Csound performance could not prepare the Blue Score voice host"
                     : runtimeBindingError);
    return false;
  }

  applyPendingChannelValues();
  const std::function<MixerStringChannel(const std::string &)> mixerStringResolver =
      CsoundLoader::csoundSetStringChannel
          ? std::function<MixerStringChannel(const std::string &)>{[this](const auto &name) {
              return reserveMixerString(csound_, name);
            }}
          : std::function<MixerStringChannel(const std::string &)>{};
  const auto compileMixer = [this](const char *source) { return compileLiveSource(source, true); };
  if (liveMixer_ && !liveMixer_->start(sampleRate_, [this](const auto &name) {
        return findControlChannelPointer(name);
      }, mixerStringResolver, liveMixer_->hasColdBank()
                                 ? openStockColdBank(csound_, liveMixer_.get(), liveMixerMacros_, compileMixer)
                                 : MixerRevisionPublication::PrepareCold{})) {
    if (qualifiedControls) {
      destroyLocked("Cannot initialize the live mixer before qualified startup");
      return false;
    }
    // Legacy startup can still render with the authored mix.
    liveMixer_->end();
  }

  if (auto *layout = runtimeScore_ ? runtimeScore_->orchestraLayout() : nullptr;
      layout && layout->ready() && runtimeScore_->isShared() &&
      !runtimeScore_->isStockScore()) {
    const auto owner = runtimeScore_->owner();
    orchestra_ = std::make_unique<OrchestraRevisionPublication>(owner.sessionId, owner.generation,
        [this, layout](const auto &intent) {
          std::lock_guard<std::mutex> compiler(coldInstallMutex_);
          if (shouldStop_.load(std::memory_order_acquire))
            return OrchestraPreparation{OrchestraOutcome::SessionEnded, 0, {}};
          return layout->prepare(csound_, intent, [this](const char *source) {
            return compileLiveSource(source, false);
          });
        }, [layout](uint32_t address) { layout->releaseReservation(address, false); });
    runtimeScore_->bindOrchestraPublication(orchestra_.get());
  }

  if (runtimeScore_ && runtimeScore_->isShared() && hasProjectInputHost(csound_)) {
    const auto owner = runtimeScore_->owner();
    projectPerformance_ = std::make_unique<ProjectPerformance>(
        ProjectPerformanceIdentity{owner.sessionId, owner.generation, 0}, sampleRate_, ksmps_,
        csound_, *CsoundLoader::scoreHostApi());
  }

  if (automationManager_) {
    automationManager_->reset();
  }

  if (runtimeScore_ && runtimeScore_->isShared())
    installProjectEvaluationMessages(csound_);
  lastProjectEvaluationRequest_ = 0;
  syncSharedMemoryFromChannels();
  qualifiedPass_ = qualifiedControls != nullptr;
  resumePerformThread(true);
  return true;
}

void CsoundEngine::stop() {
  std::lock_guard<std::mutex> lifecycleLock(lifecycleMutex_);
  joinPerformThread(false);
  requestedMeterWindows_.reset();
  saveMasterObservationLocked();
}

void CsoundEngine::saveMasterObservationLocked() {
  exampleMasterCapture_.reset();
  if (performThreadCpuObservation_) {
    performThreadCpuObservation_->save(sampleRate_, ksmps_);
    performThreadCpuObservation_.reset();
  }
  if (masterCapturePath_.empty()) return;
  const auto destination = std::filesystem::u8path(std::move(masterCapturePath_));
  masterCapturePath_.clear();
  if (!masterCapture_) return;
  const auto observed = masterCapture_->read(0, 0);
  if (!observed.closed || observed.overflow || observed.samples.empty()) return;
  std::ofstream file(destination, std::ios::binary | std::ios::trunc);
  constexpr char tag[] = "BLUEMAST";
  const uint32_t format[]{static_cast<uint32_t>(sampleRate_), masterCaptureChannels_};
  file.write(tag, sizeof(tag) - 1);
  file.write(reinterpret_cast<const char *>(format), sizeof(format));
  file.write(reinterpret_cast<const char *>(observed.samples.data()), observed.samples.size() * sizeof(double));
  file.close();
  if (!file || observed.sendChanges.empty()) return;

  // Export the optional Send trace only after the complete master was saved.
  // Rename after closing successfully so a partial trace cannot look valid.
  const auto sendPath = sendObservationPath(destination);
  auto pendingPath = sendPath;
  pendingPath += ".tmp";
  std::ofstream sendFile(pendingPath, std::ios::binary | std::ios::trunc);
  sendFile.imbue(std::locale::classic());
  sendFile << std::setprecision(std::numeric_limits<double>::max_digits10);
  for (const auto &change : observed.sendChanges)
    sendFile << change.frame << '\t' << change.incarnation << '\t' << change.amount << '\n';
  sendFile.close();
  std::error_code error;
  if (sendFile) {
    std::filesystem::rename(pendingPath, sendPath, error);
    if (!error) return;
  }
  std::filesystem::remove(pendingPath, error);
}

void CsoundEngine::resumePerformThread(bool newPass) {
  {
    std::lock_guard<std::mutex> channelLock(channelMutex_);
    terminalChannelWrites_ = {};
  }
  shouldStop_.store(false, std::memory_order_release);
  preservePerformanceState_.store(false, std::memory_order_release);
  {
    std::lock_guard<std::mutex> lock(projectEvaluationMutex_);
    projectEvaluationEnded_ = false;
  }
  transitionState(EngineLifecycleState::RUNNING, EngineStopReason::NONE, {}, newPass);
  performThread_ = std::thread(&CsoundEngine::performThread, this);
}

void CsoundEngine::joinPerformThread(bool preservePerformanceState) {
  preservePerformanceState_.store(preservePerformanceState,
                                   std::memory_order_release);
  {
    std::lock_guard<std::mutex> lock(projectEvaluationMutex_);
    shouldStop_.store(true, std::memory_order_release);
  }
  projectEvaluationReady_.notify_all();
  if (runtimeScore_ && runtimeScore_->isStockScore()) wakeStockScore();

  if (performThread_.joinable()) {
    performThread_.join();
  } else {
    running_.store(false, std::memory_order_release);
    preservePerformanceState_.store(false, std::memory_order_release);
  }

  meterChannelsPresent_.store(false, std::memory_order_release);
  meterLayout_.clear();

  // Settle staged values before discarding the old mailbox receipts and pointers.
  settlePendingChannelBatches(true);
  runtimeChannelReceipts_.clear();
  channelMailbox_->reset();
}

void CsoundEngine::performThread() {
  const double sampleRate = CsoundLoader::csoundGetSr(csound_);
  const int ksmps = CsoundLoader::csoundGetKsmps(csound_);
  EngineStopReason stopReason = EngineStopReason::STOP_REQUESTED;
  bool destroyOnPerformer = false;
  bool destroyOnEvaluationCaller = false;
  std::string terminalError;
  std::optional<int32_t> csoundErrors;
  uint64_t meterBlock = 0;
  int64_t localSample = sampleNumber_.load(std::memory_order_relaxed);
  auto *cpuObservation = performThreadCpuObservation_.get();
  // A restart must never subtract counters from two different threads.
  auto nextCpuFrame = cpuObservation && cpuObservation->count == 0 ? cpuObservation->frames[0] : -1;
  if (localSample == nextCpuFrame)
    nextCpuFrame = cpuObservation->sample();
  std::shared_ptr<const RuntimeChannelBindingSnapshot> cachedBindings;
  uint64_t cachedBindingGeneration = 0;

  // Meter layout and pacing are perform-thread-owned; reset both so a fresh
  // performance rebuilds pointers from the current channel bindings.
  meterLayout_.clear();
  meterLayoutNchnls_ = 0;
  lastMeterCaptureSampleFrames_ = -1;
  lastMeterLayoutGeneration_ = 0;

#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
  using Clock = std::chrono::steady_clock;
  using Nanos = std::chrono::nanoseconds;

  constexpr uint64_t kSlowHostCycleThresholdNs = 50000; // 50us
  constexpr uint64_t kAutoSpikeThresholdNs = 500000;    // 0.5ms
  constexpr uint64_t kPerformSpikeThresholdNs = 1000000; // 1.0ms
  constexpr uint64_t kShmSpikeThresholdNs = 500000;      // 0.5ms
  constexpr uint64_t kHostSpikeThresholdNs = 1000000;    // 1.0ms
  constexpr size_t kTopSpikeCycles = 8;
  constexpr int64_t kBurstWindowNeighborCycles = 8;
  constexpr uint64_t kSchedulerDeltaThresholdNs = 1000000; // 1.0ms
  constexpr size_t kSampleWindowCapacity = 4096;
  constexpr size_t kMaxBurstWindows = 16;

  // Budget-relative scheduling-gap diagnostics: recording is O(1) with a
  // fixed-capacity ring; aggregation happens at read time, off this thread.
  NativeGapAccumulator nativeGaps;
  nativeGaps.reset(NativeGapAccumulator::kPeriodBudgetNs(ksmps, sampleRate));

  uint64_t cycleCount = 0;
  uint64_t totalCycleCount = 0;
  uint64_t slowHostCycleCount = 0;
  uint64_t autoSpikeCount = 0;
  uint64_t performSpikeCount = 0;
  uint64_t shmSpikeCount = 0;
  uint64_t hostSpikeCount = 0;
  uint64_t loopDeltaSpikeCount = 0;
  uint64_t schedulerLikelySpikeCount = 0;
  uint64_t computeLikelySpikeCount = 0;
  Nanos automationDuration{0};
  Nanos performKsmpsDuration{0};
  Nanos sharedMemorySyncDuration{0};
  Nanos loopDeltaDuration{0};

  uint64_t loopDeltaMaxNs = 0;

  uint64_t automationMaxNs = 0;
  uint64_t performKsmpsMaxNs = 0;
  uint64_t sharedMemorySyncMaxNs = 0;
  uint64_t hostCycleMaxNs = 0;

  PerformanceSampleWindow automationSamplesNs(kSampleWindowCapacity);
  PerformanceSampleWindow performSamplesNs(kSampleWindowCapacity);
  PerformanceSampleWindow shmSamplesNs(kSampleWindowCapacity);
  PerformanceSampleWindow hostCycleSamplesNs(kSampleWindowCapacity);
  PerformanceSampleWindow loopDeltaSamplesNs(kSampleWindowCapacity);

  std::array<uint64_t, 6> hostHistogram{};
  std::array<uint64_t, 6> performHistogram{};

  struct CycleSpike {
    int64_t sampleFrame;
    uint64_t autoNs;
    uint64_t performNs;
    uint64_t shmNs;
    uint64_t hostNs;
  };
  std::vector<CycleSpike> topSpikes;
  topSpikes.reserve(kTopSpikeCycles);

  struct AutoSpikeDetail {
    int64_t sampleFrame;
    uint64_t autoNs;
    bool snapshotChanged;
    uint32_t resetTimeBackwardsCount;
    uint32_t resetIndexOutOfRangeCount;
    uint32_t resetBeforeSegmentCount;
    uint32_t resetCompletedRewindCount;
    size_t activeAutomationCount;
    size_t activePointCount;
  };

  std::vector<AutoSpikeDetail> topAutoSpikes;
  topAutoSpikes.reserve(6);

  uint64_t autoSpikeWithSnapshotChangeCount = 0;
  uint64_t autoSpikeWithAnyResetCount = 0;
  uint64_t autoSpikeResetTimeBackwardsTotal = 0;
  uint64_t autoSpikeResetIndexOutOfRangeTotal = 0;
  uint64_t autoSpikeResetBeforeSegmentTotal = 0;
  uint64_t autoSpikeResetCompletedRewindTotal = 0;
  size_t autoSpikeMaxActiveAutomationCount = 0;
  size_t autoSpikeMaxActivePointCount = 0;
  uint64_t autoSpikeActiveAutomationCountSum = 0;
  uint64_t autoSpikeActivePointCountSum = 0;

  struct BurstWindow {
    int64_t centerSampleFrame;
    int64_t startSampleFrame;
    int64_t endSampleFrame;
    uint64_t maxHostNs;
    uint64_t maxPerformNs;
    uint64_t maxAutoNs;
    uint64_t maxShmNs;
    uint64_t maxLoopDeltaNs;
    uint64_t contributingCycles;
  };
  std::vector<BurstWindow> burstWindows;
  burstWindows.reserve(kMaxBurstWindows);

  bool hasLastLoopStart = false;
  Clock::time_point lastLoopStart{};

  uint64_t spikeClusterCount = 0;
  uint64_t maxSpikeClusterLength = 0;
  uint64_t currentSpikeClusterLength = 0;
  uint64_t spikeClusterInterGapSum = 0;
  uint64_t spikeClusterInterGapCount = 0;
  int64_t lastHostSpikeSampleFrame = -1;

  auto recordHistogramBucket = [](std::array<uint64_t, 6> &hist, uint64_t ns) {
    // Buckets in microseconds: [0-25), [25-50), [50-100), [100-500), [500-1000), [1000+)
    if (ns < 25000) {
      hist[0] += 1;
    } else if (ns < 50000) {
      hist[1] += 1;
    } else if (ns < 100000) {
      hist[2] += 1;
    } else if (ns < 500000) {
      hist[3] += 1;
    } else if (ns < 1000000) {
      hist[4] += 1;
    } else {
      hist[5] += 1;
    }
  };

  auto recordTopSpike = [&](int64_t sampleFrame,
                            uint64_t autoNs,
                            uint64_t performNs,
                            uint64_t shmNs,
                            uint64_t hostNs) {
    CycleSpike candidate{sampleFrame, autoNs, performNs, shmNs, hostNs};

    if (topSpikes.size() < kTopSpikeCycles) {
      topSpikes.push_back(candidate);
    } else if (hostNs > topSpikes.back().hostNs) {
      topSpikes.back() = candidate;
    } else {
      return;
    }

    std::sort(topSpikes.begin(), topSpikes.end(), [](const CycleSpike &left, const CycleSpike &right) {
      return left.hostNs > right.hostNs;
    });
  };

  auto updateBurstWindow = [&](int64_t sampleFrame,
                               uint64_t autoNs,
                               uint64_t performNs,
                               uint64_t shmNs,
                               uint64_t hostNs,
                               uint64_t loopDeltaNs) {
    const int64_t windowStart = sampleFrame - (kBurstWindowNeighborCycles * static_cast<int64_t>(ksmps));
    const int64_t windowEnd = sampleFrame + (kBurstWindowNeighborCycles * static_cast<int64_t>(ksmps));

    for (auto &window : burstWindows) {
      if (sampleFrame >= window.startSampleFrame && sampleFrame <= window.endSampleFrame) {
        window.startSampleFrame = std::min(window.startSampleFrame, windowStart);
        window.endSampleFrame = std::max(window.endSampleFrame, windowEnd);
        window.maxHostNs = std::max(window.maxHostNs, hostNs);
        window.maxPerformNs = std::max(window.maxPerformNs, performNs);
        window.maxAutoNs = std::max(window.maxAutoNs, autoNs);
        window.maxShmNs = std::max(window.maxShmNs, shmNs);
        window.maxLoopDeltaNs = std::max(window.maxLoopDeltaNs, loopDeltaNs);
        window.contributingCycles += 1;
        return;
      }
    }

    const BurstWindow newWindow{
        sampleFrame,
        windowStart,
        windowEnd,
        hostNs,
        performNs,
        autoNs,
        shmNs,
        loopDeltaNs,
        1};

    if (burstWindows.size() < kMaxBurstWindows) {
      burstWindows.push_back(newWindow);
      return;
    }

    auto smallestWindow = std::min_element(
        burstWindows.begin(), burstWindows.end(),
        [](const BurstWindow &left, const BurstWindow &right) {
          return left.maxHostNs < right.maxHostNs;
        });
    if (smallestWindow != burstWindows.end() &&
        hostNs > smallestWindow->maxHostNs) {
      *smallestWindow = newWindow;
    }
  };

  auto recordTopAutoSpike = [&](const AutoSpikeDetail &candidate) {
    if (topAutoSpikes.size() < 6) {
      topAutoSpikes.push_back(candidate);
    } else if (candidate.autoNs > topAutoSpikes.back().autoNs) {
      topAutoSpikes.back() = candidate;
    } else {
      return;
    }

    std::sort(topAutoSpikes.begin(), topAutoSpikes.end(), [](const AutoSpikeDetail &left, const AutoSpikeDetail &right) {
      return left.autoNs > right.autoNs;
    });
  };
#endif

  AudioThreadScheduling scheduling(csound_, sampleRate, threadPriorityElevationEnabled_);
  while (!shouldStop_.load(std::memory_order_relaxed)) {
#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
    const uint64_t currentCycle = totalCycleCount++;
    const bool measureCycle =
        currentCycle >= performanceWarmupCycles_ &&
        (performanceMeasuredCycles_ == 0 ||
         cycleCount < performanceMeasuredCycles_);
    const auto loopStart = Clock::now();
    uint64_t loopDeltaNs = 0;
    if (hasLastLoopStart) {
      loopDeltaNs = static_cast<uint64_t>(
          std::chrono::duration_cast<Nanos>(loopStart - lastLoopStart).count());
      if (measureCycle) {
        loopDeltaDuration += Nanos(loopDeltaNs);
        loopDeltaMaxNs = std::max(loopDeltaMaxNs, loopDeltaNs);
        loopDeltaSamplesNs.add(loopDeltaNs);
        if (loopDeltaNs >= kSchedulerDeltaThresholdNs) {
          loopDeltaSpikeCount += 1;
        }
        nativeGaps.observeCycle(localSample, true, loopDeltaNs);
      }
    }
    hasLastLoopStart = true;
    lastLoopStart = loopStart;
#endif

    const bool stockScore = runtimeScore_ && runtimeScore_->isStockScore();
    // Observe the wake counter before checking for evaluation work. A
    // request arriving after this check also interrupts the stock wait.
    const auto stockWork = stockScore ? stockScoreWork_.load(std::memory_order_acquire) : 0;
    if (projectEvaluationRequested_.load(std::memory_order_acquire)) {
      terminalError = waitForProjectEvaluation(destroyOnEvaluationCaller);
      if (!terminalError.empty()) {
        stopReason = EngineStopReason::FAILED;
        break;
      }
    }
    const auto stockBoundary = stockScore ? runtimeScore_->boundary(channelMailbox_->lastConsumed())
                                          : RuntimeScoreSession::Boundary::Continue;
    if (stockBoundary == RuntimeScoreSession::Boundary::WaitForScore) {
#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
      hasLastLoopStart = false;
#endif
      // A revision can depend on a channel write. Recheck the boundary after
      // each drained batch before sleeping, including after the last write.
      if (consumePendingChannelBatch()) continue;
      std::unique_lock<std::mutex> lock(stockScoreWaitMutex_);
      stockScoreWake_.wait(lock, [&] {
        return shouldStop_.load(std::memory_order_acquire) ||
            projectEvaluationRequested_.load(std::memory_order_acquire) ||
            stockScoreWork_.load(std::memory_order_acquire) != stockWork;
      });
      continue;
    }
    if (liveMixer_)
      liveMixer_->beginBlock(static_cast<uint64_t>(localSample));
    if (runtimeScore_) {
      const OrchestraFences fences{0, liveMixer_ ? liveMixer_->orchestraMixerFence() : 0,
                                    liveMixer_ && liveMixer_->changingThisBlock(),
                                    liveMixer_ ? liveMixer_->completedRevision() : 0};
      const auto boundary = stockScore ? stockBoundary : runtimeScore_->boundary(
          channelMailbox_->lastConsumed(), fences, static_cast<uint64_t>(localSample));
      if (boundary != RuntimeScoreSession::Boundary::Continue) {
        if (orchestra_) orchestra_->completeBlock(false);
        if (liveMixer_)
          liveMixer_->completeBlock(false);
        if (boundary == RuntimeScoreSession::Boundary::Failed) {
          stopReason = EngineStopReason::FAILED;
          terminalError = runtimeScore_->isClips()
              ? "Csound could not continue playback of the active Clips voices"
              : "Runtime Score could not reconcile tracked activations";
        } else if (boundary == RuntimeScoreSession::Boundary::Stopped) {
          stopReason = EngineStopReason::STOP_REQUESTED;
        } else {
          stopReason = EngineStopReason::COMPLETED;
        }
        break;
      }
      if (automationManager_) {
        if (stockScore) automationManager_->process(localSample, sampleRate);
        else if (liveMixer_ && liveMixer_->hasColdControls())
          automationManager_->processAtProjectBeat(runtimeScore_->mixerAutomationBeat());
      }
      if (projectPerformance_ && projectPerformance_->boundary(static_cast<uint64_t>(localSample),
              runtimeScore_->orchestraScoreFence(), orchestra_ ? orchestra_->appliedRevision() : 0,
              orchestra_ && orchestra_->changingBlock()))
        runtimeScore_->beginOrchestraClock(static_cast<uint64_t>(localSample));
    } else if (automationManager_) {
      automationManager_->process(localSample, sampleRate);
    }

#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
    const auto automationDiagnostics =
        automationManager_ ? automationManager_->getLastProcessDiagnostics()
                           : AutomationManager::ProcessDiagnostics{};

    const auto afterAutomation = Clock::now();
#endif

    const int result = CsoundLoader::csoundPerformKsmps(csound_);
    const auto mixerReceipt = liveMixer_ ? liveMixer_->completeBlock(result == 0) : 0;

    // Accepted live channel batches become visible only at this boundary:
    // Csound has completed the previous k-cycle, and the next automation /
    // performance cycle will observe every entry from a batch together. A
    // failed/completed perform must not apply a batch after Csound has stopped.
    if (result == 0) {
      consumePendingChannelBatch();
    }

#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
    const auto afterPerformKsmps = Clock::now();
#endif

    syncSharedMemoryFromChannels(cachedBindings, cachedBindingGeneration);

    // Sample meter taps on this thread (the same thread that executes the
    // Csound k-cycle) and hand an immutable value snapshot to the
    // publication threads. Bounded by the capture-rate gate inside. The
    // capture cost lands in the shared-memory-sync window so metering
    // overhead stays visible in the perform diagnostics.
    captureMeterValuesIfDue(localSample, sampleRate, cachedBindings,
                            cachedBindingGeneration);
    if (meterWindows_ && result == 0)
      meterWindows_->onCompletedBlock(++meterBlock);

#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
    const auto afterSharedMemorySync = Clock::now();
    const auto autoNs = static_cast<uint64_t>(
        std::chrono::duration_cast<Nanos>(afterAutomation - loopStart).count());
    const auto performNs = static_cast<uint64_t>(
        std::chrono::duration_cast<Nanos>(
            afterPerformKsmps - afterAutomation).count());
    const auto shmNs = static_cast<uint64_t>(
        std::chrono::duration_cast<Nanos>(
            afterSharedMemorySync - afterPerformKsmps).count());
    const auto hostCycleNs = autoNs + performNs + shmNs;

    if (measureCycle) {

    automationDuration += Nanos(autoNs);
    performKsmpsDuration += Nanos(performNs);
    sharedMemorySyncDuration += Nanos(shmNs);

    automationMaxNs = std::max(automationMaxNs, autoNs);
    performKsmpsMaxNs = std::max(performKsmpsMaxNs, performNs);
    sharedMemorySyncMaxNs = std::max(sharedMemorySyncMaxNs, shmNs);
    hostCycleMaxNs = std::max(hostCycleMaxNs, hostCycleNs);

    automationSamplesNs.add(autoNs);
    performSamplesNs.add(performNs);
    shmSamplesNs.add(shmNs);
    hostCycleSamplesNs.add(hostCycleNs);

    recordHistogramBucket(hostHistogram, hostCycleNs);
    recordHistogramBucket(performHistogram, performNs);

    if (autoNs >= kAutoSpikeThresholdNs) {
      autoSpikeCount += 1;

      if (automationDiagnostics.snapshotChanged) {
        autoSpikeWithSnapshotChangeCount += 1;
      }

      const bool anyReset =
          automationDiagnostics.resetTimeBackwardsCount > 0 ||
          automationDiagnostics.resetIndexOutOfRangeCount > 0 ||
          automationDiagnostics.resetBeforeSegmentCount > 0 ||
          automationDiagnostics.resetCompletedRewindCount > 0;
      if (anyReset) {
        autoSpikeWithAnyResetCount += 1;
      }

      autoSpikeResetTimeBackwardsTotal += automationDiagnostics.resetTimeBackwardsCount;
      autoSpikeResetIndexOutOfRangeTotal += automationDiagnostics.resetIndexOutOfRangeCount;
      autoSpikeResetBeforeSegmentTotal += automationDiagnostics.resetBeforeSegmentCount;
      autoSpikeResetCompletedRewindTotal += automationDiagnostics.resetCompletedRewindCount;

      autoSpikeMaxActiveAutomationCount =
          std::max(autoSpikeMaxActiveAutomationCount, automationDiagnostics.activeAutomationCount);
      autoSpikeMaxActivePointCount =
          std::max(autoSpikeMaxActivePointCount, automationDiagnostics.activePointCount);
      autoSpikeActiveAutomationCountSum += automationDiagnostics.activeAutomationCount;
      autoSpikeActivePointCountSum += automationDiagnostics.activePointCount;

      recordTopAutoSpike(AutoSpikeDetail{
          localSample,
          autoNs,
          automationDiagnostics.snapshotChanged,
          automationDiagnostics.resetTimeBackwardsCount,
          automationDiagnostics.resetIndexOutOfRangeCount,
          automationDiagnostics.resetBeforeSegmentCount,
          automationDiagnostics.resetCompletedRewindCount,
          automationDiagnostics.activeAutomationCount,
          automationDiagnostics.activePointCount});
    }
    if (performNs >= kPerformSpikeThresholdNs) {
      performSpikeCount += 1;
    }
    if (shmNs >= kShmSpikeThresholdNs) {
      shmSpikeCount += 1;
    }
    if (hostCycleNs >= kHostSpikeThresholdNs) {
      hostSpikeCount += 1;

      if (performNs >= kPerformSpikeThresholdNs) {
        computeLikelySpikeCount += 1;
      }

      if (loopDeltaNs >= kSchedulerDeltaThresholdNs && performNs < kPerformSpikeThresholdNs) {
        schedulerLikelySpikeCount += 1;
      }

      updateBurstWindow(localSample, autoNs, performNs, shmNs, hostCycleNs, loopDeltaNs);

      if (lastHostSpikeSampleFrame >= 0 &&
          localSample == lastHostSpikeSampleFrame + static_cast<int64_t>(ksmps)) {
        currentSpikeClusterLength += 1;
      } else {
        if (currentSpikeClusterLength > 0) {
          spikeClusterCount += 1;
          maxSpikeClusterLength = std::max(maxSpikeClusterLength, currentSpikeClusterLength);
        }
        currentSpikeClusterLength = 1;

        if (lastHostSpikeSampleFrame >= 0) {
          const int64_t gapSamples = localSample - lastHostSpikeSampleFrame;
          if (gapSamples > 0) {
            spikeClusterInterGapSum += static_cast<uint64_t>(gapSamples / static_cast<int64_t>(ksmps));
            spikeClusterInterGapCount += 1;
          }
        }
      }
      lastHostSpikeSampleFrame = localSample;
    }

    recordTopSpike(localSample, autoNs, performNs, shmNs, hostCycleNs);

    if (hostCycleNs > kSlowHostCycleThresholdNs) {
      slowHostCycleCount += 1;
    }

    cycleCount += 1;
    }
#endif

    if (result != 0) {
      if (orchestra_) orchestra_->completeBlock(false);
      const bool shared = runtimeScore_ && runtimeScore_->isShared();
      const bool coldMixer = liveMixer_ && liveMixer_->hasColdBank();
      const bool stock70 = CsoundLoader::csoundGetVersion() == 7000;
      const bool guardExit = shared || qualifiedPass_ || (coldMixer && stock70);
      const bool explicitProjectExit = guardExit && result > 0 && (result & kCsoundExitJumpFlag);
      // A jump with a nonzero exit code can arrive as a negative perform
      // result. A whole-CSD mixer can own the same lock as shared audio.
      destroyOnPerformer = guardExit && stock70 && (result < 0 || explicitProjectExit);
      if (result < 0 || explicitProjectExit) {
        stopReason = EngineStopReason::FAILED;
        terminalError = "Csound performance failed";
        if (explicitProjectExit)
          terminalError = qualifiedPass_ ? "Csound explicitly ended the performance"
                                         : "Csound explicitly ended Project Audio";
      } else {
        stopReason = EngineStopReason::COMPLETED;
      }
      break;
    }

    if (runtimeScore_) {
      runtimeScore_->didPerformBlock();
    }
    if (projectPerformance_) projectPerformance_->performed(static_cast<uint64_t>(localSample));
    const auto orchestraReceipt = orchestra_ ? orchestra_->completeBlock(!runtimeScore_->hasHostFault()) : 0;
    if (masterCapture_) {
      const auto frame = static_cast<uint64_t>(localSample);
      if (runtimeScore_ && runtimeScore_->sharedNaturalCompletion()) masterCapture_->close();
      else {
        SharedPlaybackCapture::SendAmount sendAmount;
        if (const auto token = masterCapture_->sendToken(); token && liveMixer_) {
          const auto send = liveMixer_->performedDynamicSend(*token);
          sendAmount = {send.incarnation, send.amount};
        }
        masterCapture_->observeBlock(frame, CsoundLoader::csoundGetSpout(csound_), sendAmount);
        masterCapture_->observeReceipt({frame, 0, mixerReceipt});
        if (orchestraReceipt) masterCapture_->observeReceipt({frame, 1, orchestraReceipt,
            SharedPlaybackCapture::ReceiptKind::Orchestra});
      }
    }
    if (exampleMasterCapture_ && (!runtimeScore_ || !runtimeScore_->sharedNaturalCompletion())) {
      exampleMasterCapture_->write(
          reinterpret_cast<const char *>(CsoundLoader::csoundGetSpout(csound_)),
          static_cast<std::streamsize>(ksmps * masterCaptureChannels_ * sizeof(double)));
    }
    localSample += ksmps;
    if (localSample == nextCpuFrame)
      nextCpuFrame = cpuObservation->sample();
    sampleNumber_.store(localSample, std::memory_order_relaxed);
  }
  // Leave the audio scheduling policy before final publication, locks or reset.
  scheduling.restore();
  if (meterWindows_) meterWindows_->finish();
  if (CsoundLoader::csoundErrCnt) {
    const auto count = CsoundLoader::csoundErrCnt(csound_);
    if (count >= 0) csoundErrors = count;
  }
  // A positive perform result can include a note that Csound deleted after
  // an init/performance error. Only ordinary qualified playback requires a
  // clean whole pass. Shared playback has per-operation failure receipts.
  EngineFailureReason failureReason = EngineFailureReason::OTHER;
  if (qualifiedPass_ && stopReason == EngineStopReason::COMPLETED && csoundErrors.value_or(0) > 0) {
    failureReason = EngineFailureReason::CSOUND_ERRORS;
    stopReason = EngineStopReason::FAILED;
    terminalError = "Csound reported " + std::to_string(*csoundErrors) + " performance error(s)";
  }
  // Close publication before a declined compile can report a source error.
  // The Orchestra worker may itself be waiting for the boundary notification.
  const bool preservePerformanceState = preservePerformanceState_.load(std::memory_order_acquire);
  if (!preservePerformanceState && liveMixer_) liveMixer_->end();
  if (orchestra_) orchestra_->end();
  {
    std::lock_guard<std::mutex> lock(projectEvaluationMutex_);
    projectEvaluationEnded_ = true;
  }
  projectEvaluationReady_.notify_one();
  if (orchestra_) orchestra_->joinCompiler();

  if (shouldStop_.load(std::memory_order_relaxed) && !destroyOnPerformer && !destroyOnEvaluationCaller) {
    stopReason = EngineStopReason::STOP_REQUESTED;
  }

  if (projectPerformance_)
    projectPerformance_->end(static_cast<uint64_t>(localSample), stopReason == EngineStopReason::FAILED);

  if (runtimeScore_) {
    runtimeScore_->finish(stopReason == EngineStopReason::FAILED,
                          stopReason == EngineStopReason::COMPLETED);
  }
  if (masterCapture_) masterCapture_->close();

  // Flush one final snapshot so observers catch the latest values before reset.
  syncSharedMemoryFromChannels(cachedBindings, cachedBindingGeneration);

  // Drop meter channel pointers before Csound resets; publication threads
  // keep reading the last immutable value snapshot, never these pointers.
  meterLayout_.clear();
  meterLayoutNchnls_ = 0;
  lastMeterCaptureSampleFrames_ = -1;
  meterChannelsPresent_.store(false, std::memory_order_release);

  {
    std::lock_guard<std::mutex> channelLock(channelMutex_);
    // Close admission and retain the final FIFO edge before retiring the
    // bindings. A live orchestra compile settles that generation before resume.
    terminalChannelWrites_ = {getChannelBindingGeneration(), channelMailbox_->lastConsumed()};
    clearControlChannelCache();
  }
  if (!preservePerformanceState && !destroyOnPerformer && !destroyOnEvaluationCaller &&
      csound_ && CsoundLoader::csoundReset) {
    std::unique_lock<std::mutex> coldLock(coldInstallMutex_, std::defer_lock);
    if (liveMixer_ && liveMixer_->hasColdBank())
      coldLock.lock();
    CsoundLoader::csoundReset(csound_);
    liveMixerOpcodes_ = 0;
    resetScoreHost(csound_);
  }

  if (preservePerformanceState) {
    running_.store(false, std::memory_order_release);
  } else {
    transitionState(EngineLifecycleState::STOPPED, stopReason, terminalError, false, csoundErrors,
                    failureReason);
  }

  // Csound 7.0 leaves its recursive API lock held on an exitnow jump (fixed
  // upstream in a21d398e1). Only this thread can destroy the stopped instance.
  // Wait for the lifecycle owner to exclude other callers and request a join.
  if (destroyOnPerformer) {
    std::unique_lock<std::mutex> lock(projectEvaluationMutex_);
    projectEvaluationReady_.wait(lock, [this] { return shouldStop_.load(); });
    lock.unlock();
    destroyCsoundInstance();
  }

#if BLUE_ENGINE_USE_PERFORMANCE_TRACKING
  if (cycleCount > 0) {
    const auto automationAvgNs =
        static_cast<double>(automationDuration.count()) / static_cast<double>(cycleCount);
    const auto performAvgNs =
        static_cast<double>(performKsmpsDuration.count()) / static_cast<double>(cycleCount);
    const auto shmSyncAvgNs =
        static_cast<double>(sharedMemorySyncDuration.count()) / static_cast<double>(cycleCount);
    const auto hostAvgNs = automationAvgNs + performAvgNs + shmSyncAvgNs;

    const auto automationP95Ns = automationSamplesNs.percentile(0.95);
    const auto performP95Ns = performSamplesNs.percentile(0.95);
    const auto shmP95Ns = shmSamplesNs.percentile(0.95);
    const auto hostP95Ns = hostCycleSamplesNs.percentile(0.95);
    const auto loopDeltaAvgNs =
        hasLastLoopStart
            ? static_cast<double>(loopDeltaDuration.count()) /
                  static_cast<double>(std::max<uint64_t>(1, cycleCount - 1))
            : 0.0;
    const auto loopDeltaP95Ns = loopDeltaSamplesNs.percentile(0.95);

    if (currentSpikeClusterLength > 0) {
      spikeClusterCount += 1;
      maxSpikeClusterLength = std::max(maxSpikeClusterLength, currentSpikeClusterLength);
    }

    const auto avgSpikeClusterGapCycles =
        spikeClusterInterGapCount > 0
            ? static_cast<double>(spikeClusterInterGapSum) /
                  static_cast<double>(spikeClusterInterGapCount)
            : 0.0;

    const auto slowPct =
        100.0 * (static_cast<double>(slowHostCycleCount) / static_cast<double>(cycleCount));

    {
      std::lock_guard<std::mutex> lock(performanceMutex_);
      lastPerformanceSummary_ = EnginePerformanceSummary{
          true,
          cycleCount,
          automationAvgNs / 1.0e3,
          automationP95Ns / 1.0e3,
          static_cast<double>(automationMaxNs) / 1.0e3,
          performAvgNs / 1.0e3,
          performP95Ns / 1.0e3,
          static_cast<double>(performKsmpsMaxNs) / 1.0e3,
          shmSyncAvgNs / 1.0e3,
          shmP95Ns / 1.0e3,
          static_cast<double>(sharedMemorySyncMaxNs) / 1.0e3,
          hostAvgNs / 1.0e3,
          hostP95Ns / 1.0e3,
          static_cast<double>(hostCycleMaxNs) / 1.0e3,
          autoSpikeCount,
          performSpikeCount,
          shmSpikeCount,
          hostSpikeCount};
    }

    std::fprintf(
        stderr,
        "[Counters] cycles=%llu "
        "p95_window_samples=%zu "
        "auto_total_ms=%.3f auto_avg_us=%.3f auto_max_us=%.3f auto_p95_us=%.3f "
        "perform_total_ms=%.3f perform_avg_us=%.3f perform_max_us=%.3f perform_p95_us=%.3f "
        "shm_total_ms=%.3f shm_avg_us=%.3f shm_max_us=%.3f shm_p95_us=%.3f "
        "host_avg_us=%.3f host_max_us=%.3f host_p95_us=%.3f slow_host_cycles=%llu slow_host_pct=%.3f\n",
        static_cast<unsigned long long>(cycleCount),
        hostCycleSamplesNs.size(),
        static_cast<double>(automationDuration.count()) / 1.0e6,
        automationAvgNs / 1.0e3,
        static_cast<double>(automationMaxNs) / 1.0e3,
        automationP95Ns / 1.0e3,
        static_cast<double>(performKsmpsDuration.count()) / 1.0e6,
        performAvgNs / 1.0e3,
        static_cast<double>(performKsmpsMaxNs) / 1.0e3,
        performP95Ns / 1.0e3,
        static_cast<double>(sharedMemorySyncDuration.count()) / 1.0e6,
        shmSyncAvgNs / 1.0e3,
        static_cast<double>(sharedMemorySyncMaxNs) / 1.0e3,
        shmP95Ns / 1.0e3,
        hostAvgNs / 1.0e3,
        static_cast<double>(hostCycleMaxNs) / 1.0e3,
        hostP95Ns / 1.0e3,
        static_cast<unsigned long long>(slowHostCycleCount),
        slowPct);

    const auto autoSpikePct =
        100.0 * (static_cast<double>(autoSpikeCount) / static_cast<double>(cycleCount));
    const auto performSpikePct =
        100.0 * (static_cast<double>(performSpikeCount) / static_cast<double>(cycleCount));
    const auto shmSpikePct =
        100.0 * (static_cast<double>(shmSpikeCount) / static_cast<double>(cycleCount));
    const auto hostSpikePct =
        100.0 * (static_cast<double>(hostSpikeCount) / static_cast<double>(cycleCount));

    std::fprintf(
        stderr,
        "[CountersSpikes] auto_ge_0.5ms=%llu auto_ge_0.5ms_pct=%.3f "
        "perform_ge_1ms=%llu perform_ge_1ms_pct=%.3f "
        "shm_ge_0.5ms=%llu shm_ge_0.5ms_pct=%.3f "
        "host_ge_1ms=%llu host_ge_1ms_pct=%.3f\n",
        static_cast<unsigned long long>(autoSpikeCount),
        autoSpikePct,
        static_cast<unsigned long long>(performSpikeCount),
        performSpikePct,
        static_cast<unsigned long long>(shmSpikeCount),
        shmSpikePct,
        static_cast<unsigned long long>(hostSpikeCount),
        hostSpikePct);

    if (autoSpikeCount > 0) {
      const auto autoSpikeWithSnapshotChangePct =
          100.0 * (static_cast<double>(autoSpikeWithSnapshotChangeCount) /
                   static_cast<double>(autoSpikeCount));
      const auto autoSpikeWithAnyResetPct =
          100.0 * (static_cast<double>(autoSpikeWithAnyResetCount) /
                   static_cast<double>(autoSpikeCount));
      const auto autoSpikeAvgActiveAutomationCount =
          static_cast<double>(autoSpikeActiveAutomationCountSum) /
          static_cast<double>(autoSpikeCount);
      const auto autoSpikeAvgActivePointCount =
          static_cast<double>(autoSpikeActivePointCountSum) /
          static_cast<double>(autoSpikeCount);

      std::fprintf(
          stderr,
          "[CountersAutoCorr] spikes=%llu with_snapshot_change=%llu with_snapshot_change_pct=%.3f "
          "with_any_reset=%llu with_any_reset_pct=%.3f resets_tb=%llu resets_idx=%llu "
          "resets_seg=%llu resets_rewind=%llu active_auto_avg=%.3f active_auto_max=%zu "
          "active_points_avg=%.3f active_points_max=%zu\n",
          static_cast<unsigned long long>(autoSpikeCount),
          static_cast<unsigned long long>(autoSpikeWithSnapshotChangeCount),
          autoSpikeWithSnapshotChangePct,
          static_cast<unsigned long long>(autoSpikeWithAnyResetCount),
          autoSpikeWithAnyResetPct,
          static_cast<unsigned long long>(autoSpikeResetTimeBackwardsTotal),
          static_cast<unsigned long long>(autoSpikeResetIndexOutOfRangeTotal),
          static_cast<unsigned long long>(autoSpikeResetBeforeSegmentTotal),
          static_cast<unsigned long long>(autoSpikeResetCompletedRewindTotal),
          autoSpikeAvgActiveAutomationCount,
          autoSpikeMaxActiveAutomationCount,
          autoSpikeAvgActivePointCount,
          autoSpikeMaxActivePointCount);

      for (size_t i = 0; i < topAutoSpikes.size(); ++i) {
        const auto &spike = topAutoSpikes[i];
        std::fprintf(
          stderr,
          "[CountersAutoTop] rank=%zu sample=%lld auto_us=%.3f snapshot_changed=%u "
          "reset_tb=%u reset_idx=%u reset_seg=%u reset_rewind=%u active_auto=%zu active_points=%zu\n",
          i + 1,
          static_cast<long long>(spike.sampleFrame),
          static_cast<double>(spike.autoNs) / 1.0e3,
          spike.snapshotChanged ? 1u : 0u,
          spike.resetTimeBackwardsCount,
          spike.resetIndexOutOfRangeCount,
          spike.resetBeforeSegmentCount,
          spike.resetCompletedRewindCount,
          spike.activeAutomationCount,
          spike.activePointCount);
      }
    }

    std::fprintf(
        stderr,
        "[CountersScheduler] loop_delta_avg_us=%.3f loop_delta_max_us=%.3f loop_delta_p95_us=%.3f "
        "loop_delta_ge_1ms=%llu scheduler_likely=%llu compute_likely=%llu\n",
        loopDeltaAvgNs / 1.0e3,
        static_cast<double>(loopDeltaMaxNs) / 1.0e3,
        loopDeltaP95Ns / 1.0e3,
        static_cast<unsigned long long>(loopDeltaSpikeCount),
        static_cast<unsigned long long>(schedulerLikelySpikeCount),
        static_cast<unsigned long long>(computeLikelySpikeCount));

    std::fprintf(
        stderr,
        "[CountersClusters] clusters=%llu max_cluster_len=%llu avg_inter_cluster_gap_cycles=%.3f\n",
        static_cast<unsigned long long>(spikeClusterCount),
        static_cast<unsigned long long>(maxSpikeClusterLength),
        avgSpikeClusterGapCycles);

    std::fprintf(
        stderr,
        "[CountersHistHost] lt25us=%llu lt50us=%llu lt100us=%llu lt500us=%llu lt1ms=%llu ge1ms=%llu\n",
        static_cast<unsigned long long>(hostHistogram[0]),
        static_cast<unsigned long long>(hostHistogram[1]),
        static_cast<unsigned long long>(hostHistogram[2]),
        static_cast<unsigned long long>(hostHistogram[3]),
        static_cast<unsigned long long>(hostHistogram[4]),
        static_cast<unsigned long long>(hostHistogram[5]));

    std::fprintf(
        stderr,
        "[CountersHistPerform] lt25us=%llu lt50us=%llu lt100us=%llu lt500us=%llu lt1ms=%llu ge1ms=%llu\n",
        static_cast<unsigned long long>(performHistogram[0]),
        static_cast<unsigned long long>(performHistogram[1]),
        static_cast<unsigned long long>(performHistogram[2]),
        static_cast<unsigned long long>(performHistogram[3]),
        static_cast<unsigned long long>(performHistogram[4]),
        static_cast<unsigned long long>(performHistogram[5]));

    for (size_t i = 0; i < topSpikes.size(); ++i) {
      const auto &spike = topSpikes[i];
      std::fprintf(
          stderr,
          "[CountersTop] rank=%zu sample=%lld host_us=%.3f perform_us=%.3f auto_us=%.3f shm_us=%.3f\n",
          i + 1,
          static_cast<long long>(spike.sampleFrame),
          static_cast<double>(spike.hostNs) / 1.0e3,
          static_cast<double>(spike.performNs) / 1.0e3,
          static_cast<double>(spike.autoNs) / 1.0e3,
          static_cast<double>(spike.shmNs) / 1.0e3);
    }

    std::sort(
        burstWindows.begin(), burstWindows.end(),
        [](const BurstWindow &left, const BurstWindow &right) {
          return left.maxHostNs > right.maxHostNs;
        });

    const size_t burstReportCount = std::min<size_t>(burstWindows.size(), 6);
    for (size_t i = 0; i < burstReportCount; ++i) {
      const auto &window = burstWindows[i];
      std::fprintf(
          stderr,
          "[CountersBurst] rank=%zu center_sample=%lld window=[%lld,%lld] cycles=%llu "
          "host_max_us=%.3f perform_max_us=%.3f auto_max_us=%.3f shm_max_us=%.3f loop_delta_max_us=%.3f\n",
          i + 1,
          static_cast<long long>(window.centerSampleFrame),
          static_cast<long long>(window.startSampleFrame),
          static_cast<long long>(window.endSampleFrame),
          static_cast<unsigned long long>(window.contributingCycles),
          static_cast<double>(window.maxHostNs) / 1.0e3,
          static_cast<double>(window.maxPerformNs) / 1.0e3,
          static_cast<double>(window.maxAutoNs) / 1.0e3,
          static_cast<double>(window.maxShmNs) / 1.0e3,
          static_cast<double>(window.maxLoopDeltaNs) / 1.0e3);
    }
  }

  // Performance stop: hand the raw gap observations over for off-thread
  // aggregation. This always emits, even when no cycles were measured.
  nativeGaps.finalize();
  {
    std::lock_guard<std::mutex> lock(performanceMutex_);
    nativeGapAccumulatorSnapshot_ = nativeGaps;
  }
#endif
}

bool CsoundEngine::rebuildControlChannelCache() {
  csound::controlChannelInfo_t *channelList = nullptr;
  const int32_t count =
      CsoundLoader::csoundListChannels(csound_, &channelList);

  if (count < 0) {
    setLastError("Failed to list Csound channels");
    return false;
  }

  std::unordered_map<std::string, ControlChannelState> newChannels;
  std::vector<ShmMirrorBinding> newMirrorBindings;

  for (int32_t index = 0; index < count; ++index) {
    const auto &channel = channelList[index];
    if (!channel.name) {
      continue;
    }

    if ((channel.type & csound::CSOUND_CHANNEL_TYPE_MASK) !=
        csound::CSOUND_CONTROL_CHANNEL) {
      continue;
    }

    void *pointer = nullptr;
    if (CsoundLoader::csoundGetChannelPtr(csound_, &pointer, channel.name,
                                          channel.type) !=
            csound::CSOUND_SUCCESS ||
        pointer == nullptr) {
      continue;
    }

    const bool isMeter = isMeterChannelName(channel.name);
    ChannelEntry *sharedMemoryEntry = nullptr;
    if (shm_ && !isMeter) {
      sharedMemoryEntry = shm_->getOrCreateChannelEntry(
          channel.name, *static_cast<double *>(pointer));
    }

    newChannels.emplace(channel.name,
                        ControlChannelState{channel.type,
                                            static_cast<double *>(pointer),
                                            sharedMemoryEntry});

    if (sharedMemoryEntry) {
      newMirrorBindings.push_back(
          ShmMirrorBinding{static_cast<double *>(pointer), sharedMemoryEntry});
    }
  }

  if (channelList) {
    CsoundLoader::csoundDeleteChannelList(csound_, channelList);
  }

  const uint64_t nextGen = channelBindingGeneration_.load(std::memory_order_relaxed) + 1;
  auto snapshot = std::make_shared<RuntimeChannelBindingSnapshot>(nextGen);
  snapshot->mirrorBindings = std::move(newMirrorBindings);

  snapshot->controlChannels = std::move(newChannels);

  rebuildMeterLayout(snapshot.get());
  lastMeterLayoutGeneration_ = nextGen;

  std::atomic_store_explicit(
      &runtimeChannelBindings_,
      std::shared_ptr<const RuntimeChannelBindingSnapshot>(std::move(snapshot)),
      std::memory_order_release);

  channelBindingGeneration_.store(nextGen, std::memory_order_release);

  return true;
}

void CsoundEngine::clearControlChannelCache() {
  const uint64_t nextGen = channelBindingGeneration_.load(std::memory_order_relaxed) + 1;
  auto emptySnapshot = std::make_shared<RuntimeChannelBindingSnapshot>(nextGen);

  std::atomic_store_explicit(
      &runtimeChannelBindings_,
      std::shared_ptr<const RuntimeChannelBindingSnapshot>(std::move(emptySnapshot)),
      std::memory_order_release);

  channelBindingGeneration_.store(nextGen, std::memory_order_release);
}

void CsoundEngine::settlePendingChannelBatches(bool ended) {
  if (pendingChannelBatches_.empty()) return;
  const auto consumed = channelMailbox_->lastConsumed();
  while (!pendingChannelBatches_.empty()) {
    const auto &batch = pendingChannelBatches_.front();
    const bool drained = batch.position <= consumed;
    if (!drained && !ended) break;
    if (drained || batch.retainIfUndrained) {
      for (const auto &[name, value] : batch.entries) pendingChannelValues_[name] = value;
    }
    pendingChannelBatches_.pop_front();
  }
}

void CsoundEngine::applyPendingChannelValues() {
  std::vector<std::pair<std::string, double>> valuesToApply;
  const auto bindings = getChannelBindings();
  valuesToApply.reserve(pendingChannelValues_.size());
  for (const auto &[name, value] : pendingChannelValues_) {
    if (bindings && bindings->controlChannels.find(name) !=
                        bindings->controlChannels.end()) {
      valuesToApply.emplace_back(name, value);
    }
  }

  for (const auto &[name, value] : valuesToApply) {
    CsoundLoader::csoundSetControlChannel(csound_, name.c_str(), value);
    mirrorChannelValue(name, value);
  }
}

bool CsoundEngine::consumePendingChannelBatch() {
  return channelMailbox_->consumeOne(channelBindingGeneration_.load(std::memory_order_acquire)) !=
      RealtimeChannelMailbox::ConsumeResult::Empty;
}

void CsoundEngine::wakeStockScore() {
  {
    std::lock_guard<std::mutex> lock(stockScoreWaitMutex_);
    stockScoreWork_.fetch_add(1, std::memory_order_release);
  }
  stockScoreWake_.notify_one();
}

void CsoundEngine::syncSharedMemoryFromChannels() {
  if (!shm_) {
    return;
  }

  auto bindings = std::atomic_load_explicit(
      &runtimeChannelBindings_, std::memory_order_acquire);
  syncSharedMemoryFromBindings(bindings.get());
}

void CsoundEngine::syncSharedMemoryFromChannels(
    std::shared_ptr<const RuntimeChannelBindingSnapshot> &cachedBindings,
    uint64_t &cachedGeneration) {
  if (!shm_) {
    return;
  }

  const uint64_t currentGeneration =
      channelBindingGeneration_.load(std::memory_order_acquire);
  if (cachedGeneration != currentGeneration) {
    cachedBindings = std::atomic_load_explicit(
        &runtimeChannelBindings_, std::memory_order_acquire);
    cachedGeneration = currentGeneration;
  }

  syncSharedMemoryFromBindings(cachedBindings.get());
}

void CsoundEngine::syncSharedMemoryFromBindings(
    const RuntimeChannelBindingSnapshot *bindings) {
  if (!bindings) {
    return;
  }

  for (const auto &binding : bindings->mirrorBindings) {
    if (!binding.pointer || !binding.sharedMemoryEntry) {
      continue;
    }

    const double newValue = *binding.pointer;
    const double currentValue =
        binding.sharedMemoryEntry->value.load(std::memory_order_relaxed);

    uint64_t newBits = 0;
    uint64_t currentBits = 0;
    std::memcpy(&newBits, &newValue, sizeof(double));
    std::memcpy(&currentBits, &currentValue, sizeof(double));

    if (newBits != currentBits) {
      binding.sharedMemoryEntry->value.store(newValue, std::memory_order_relaxed);
    }
  }
}

void CsoundEngine::rebuildMeterLayout(
    const RuntimeChannelBindingSnapshot *bindings) {
  meterLayout_.clear();
  meterLayoutNchnls_ = 0;
  meterChannelsPresent_.store(false, std::memory_order_release);
  if (!bindings) {
    return;
  }

  static constexpr const char *RMS_PREFIX = "bm_meter_rms_";
  static constexpr const char *PEAK_PREFIX = "bm_meter_peak_";
  static constexpr size_t RMS_LEN = 13;
  static constexpr size_t PEAK_LEN = 14;

  struct ChannelSlot {
    bool isPeak = false;
    int ch = 0;
    double *pointer = nullptr;
  };
  std::map<std::string, std::vector<ChannelSlot>> groups;
  int maxCh = 0;

  for (const auto &[name, state] : bindings->controlChannels) {
    if (!state.pointer) {
      continue;
    }

    bool isPeak = false;
    size_t prefixLen = 0;
    if (name.rfind(RMS_PREFIX, 0) == 0) {
      isPeak = false;
      prefixLen = RMS_LEN;
    } else if (name.rfind(PEAK_PREFIX, 0) == 0) {
      isPeak = true;
      prefixLen = PEAK_LEN;
    } else {
      continue;
    }

    const size_t lastUnderscore = name.rfind('_');
    if (lastUnderscore == std::string::npos || lastUnderscore <= prefixLen) {
      continue;
    }

    const std::string csdKey = name.substr(prefixLen, lastUnderscore - prefixLen);
    int ch = 0;
    try {
      ch = std::stoi(name.substr(lastUnderscore + 1));
    } catch (...) {
      continue;
    }
    if (ch < 0 || static_cast<uint32_t>(ch) >= CsoundMaxAudioChannels) {
      continue;
    }

    if (ch > maxCh) {
      maxCh = ch;
    }

    groups[csdKey].push_back(ChannelSlot{isPeak, ch, state.pointer});
  }

  const size_t routeSlots = liveMixer_ ? liveMixer_->routeMeterSlots() : 0;
  if (groups.empty() && routeSlots == 0) {
    return;
  }

  meterLayoutNchnls_ = std::max(maxCh + 1,
      routeSlots ? static_cast<int>(liveMixer_->routeMeterChannels()) : 0);
  meterLayout_.reserve(groups.size() + routeSlots);

  for (auto &[csdKey, slots] : groups) {
    MeterChannelPointerGroup group;
    group.csdKey = csdKey;
    group.rmsPointers.assign(meterLayoutNchnls_, nullptr);
    group.peakPointers.assign(meterLayoutNchnls_, nullptr);

    for (const auto &slot : slots) {
      if (slot.ch < meterLayoutNchnls_) {
        if (slot.isPeak) {
          group.peakPointers[slot.ch] = slot.pointer;
        } else {
          group.rmsPointers[slot.ch] = slot.pointer;
        }
      }
    }
    meterLayout_.push_back(std::move(group));
  }
  for (size_t slot = 0; slot < routeSlots; ++slot) {
    MeterChannelPointerGroup group;
    group.csdKey = "route_" + std::to_string(slot);
    group.routeSlot = static_cast<int>(slot);
    meterLayout_.push_back(std::move(group));
  }

  // Preallocate bounded triple-buffer slots with sized vectors and keys (FR-014, T050)
  for (size_t i = 0; i < kMeterBufferSlots; ++i) {
    meterBufferSlots_[i].captureCount = 0;
    meterBufferSlots_[i].sampleFrames = -1;
    meterBufferSlots_[i].nchnls = meterLayoutNchnls_;
    meterBufferSlots_[i].channels.resize(meterLayout_.size());
    for (size_t g = 0; g < meterLayout_.size(); ++g) {
      meterBufferSlots_[i].channels[g].csdKey = meterLayout_[g].csdKey;
      meterBufferSlots_[i].channels[g].routeMeter = meterLayout_[g].routeSlot >= 0;
      meterBufferSlots_[i].channels[g].rms.assign(static_cast<size_t>(meterLayoutNchnls_), 0.0);
      meterBufferSlots_[i].channels[g].peak.assign(static_cast<size_t>(meterLayoutNchnls_), 0.0);
    }
  }
  meterWriteSlot_ = 0;
  meterReadSlot_ = 1;
  meterBufferState_.store(2, std::memory_order_release); // middle = 2, hasNew = 0
  meterCaptureCount_ = 0;
  {
    std::lock_guard<std::mutex> lock(meterReaderMutex_);
    cachedReaderSnapshot_ = nullptr;
  }

  meterChannelsPresent_.store(true, std::memory_order_release);
}

void CsoundEngine::captureMeterValuesIfDue(
    int64_t localSample, double sampleRate,
    std::shared_ptr<const RuntimeChannelBindingSnapshot> &cachedBindings,
    uint64_t &cachedGeneration) {
  const uint64_t currentGeneration =
      channelBindingGeneration_.load(std::memory_order_acquire);
  if (cachedGeneration != currentGeneration || !cachedBindings) {
    cachedBindings = std::atomic_load_explicit(
        &runtimeChannelBindings_, std::memory_order_acquire);
    cachedGeneration = currentGeneration;
  }
  const RuntimeChannelBindingSnapshot *bindings = cachedBindings.get();
  if (!bindings) {
    return;
  }

  if (bindings->bindingGeneration != lastMeterLayoutGeneration_) {
    rebuildMeterLayout(bindings);
    lastMeterLayoutGeneration_ = bindings->bindingGeneration;
  }

  if (meterLayout_.empty() || meterLayoutNchnls_ <= 0) {
    return;
  }

  // Capture at twice the ~35 Hz publication rate so the publication thread
  // always finds a fresh snapshot at its audio-time boundary; the bounded
  // rate keeps processing minimal on the perform thread.
  static constexpr double kCaptureRateHz = 72.0;
  const int64_t minInterval =
      static_cast<int64_t>(sampleRate / kCaptureRateHz);
  if (lastMeterCaptureSampleFrames_ >= 0 &&
      localSample - lastMeterCaptureSampleFrames_ < minInterval) {
    return;
  }
  lastMeterCaptureSampleFrames_ = localSample;

  // Preallocated bounded lock-free meter-value handoff (FR-014, T050):
  // Zero heap allocation, zero string/vector copying, zero mutex locking,
  // zero atomic shared-pointer operations, and zero snapshot destruction.
  t_trapCaptureAllocations = true;
  t_trappedCaptureAllocations = 0;

  MeterValuesSnapshot &slot = meterBufferSlots_[meterWriteSlot_];
  slot.sampleFrames = localSample;
  slot.captureCount = ++meterCaptureCount_;
  slot.nchnls = meterLayoutNchnls_;

  const size_t numGroups = meterLayout_.size();
  const int nchnls = meterLayoutNchnls_;
  for (size_t g = 0; g < numGroups; ++g) {
    const auto &group = meterLayout_[g];
    auto &channel = slot.channels[g];
    if (channel.routeMeter) {
      channel.routeIncarnation = liveMixer_->readRouteMeter(
          static_cast<size_t>(group.routeSlot), channel.rms.data(), channel.peak.data());
      continue;
    }
    for (int c = 0; c < nchnls; ++c) {
      double r = group.rmsPointers[c] ? *group.rmsPointers[c] : 0.0;
      if (!std::isfinite(r) || r < 0.0) {
        r = 0.0;
      }
      channel.rms[c] = r;
      double p = group.peakPointers[c] ? *group.peakPointers[c] : 0.0;
      if (!std::isfinite(p) || p < 0.0) {
        p = 0.0;
      }
      channel.peak[c] = p;
    }
  }

  // Atomic release-swap of write slot into middle slot with hasNew = 1
  uint32_t current = meterBufferState_.load(std::memory_order_relaxed);
  uint32_t desired = 0;
  do {
    desired = (meterWriteSlot_ & 0x3) | 0x4;
  } while (!meterBufferState_.compare_exchange_weak(
               current, desired,
               std::memory_order_release,
               std::memory_order_relaxed));
  meterWriteSlot_ = current & 0x3;

  t_trapCaptureAllocations = false;
  if (t_trappedCaptureAllocations > 0) {
    captureHotPathAllocationCount_.fetch_add(t_trappedCaptureAllocations, std::memory_order_relaxed);
  }
}

std::shared_ptr<const MeterValuesSnapshot> CsoundEngine::getMeterValuesSnapshot() const {
  std::lock_guard<std::mutex> lock(meterReaderMutex_);
  uint32_t current = meterBufferState_.load(std::memory_order_acquire);
  if (current & 0x4) {
    while (current & 0x4) {
      uint32_t middle = current & 0x3;
      uint32_t desired = meterReadSlot_ & 0x3; // hasNew = 0, old readSlot becomes middle
      if (meterBufferState_.compare_exchange_weak(
              current, desired,
              std::memory_order_acq_rel,
              std::memory_order_acquire)) {
        meterReadSlot_ = middle;
        break;
      }
    }
    const auto &captured = meterBufferSlots_[meterReadSlot_];
    auto filtered = std::make_shared<MeterValuesSnapshot>();
    filtered->captureCount = captured.captureCount;
    filtered->sampleFrames = captured.sampleFrames;
    filtered->nchnls = captured.nchnls;
    for (const auto &channel : captured.channels) {
      if (channel.routeMeter && !channel.routeIncarnation)
        continue;
      auto &copy = filtered->channels.emplace_back(channel);
      if (channel.routeMeter)
        copy.csdKey += "_" + std::to_string(channel.routeIncarnation);
    }
    cachedReaderSnapshot_ = std::move(filtered);
  }
  return cachedReaderSnapshot_;
}

void CsoundEngine::mirrorChannelValue(const std::string &name, double value) {
  if (!shm_) {
    return;
  }

  ChannelEntry *sharedMemoryEntry = nullptr;
  const auto bindings = getChannelBindings();
  if (bindings) {
    const auto it = bindings->controlChannels.find(name);
    if (it != bindings->controlChannels.end()) {
      sharedMemoryEntry = it->second.sharedMemoryEntry;
    }
  }

  mirrorChannelValueWithEntry(name, value, sharedMemoryEntry);
}

void CsoundEngine::mirrorChannelValueWithEntry(const std::string &name,
                                               double value,
                                               ChannelEntry *sharedMemoryEntry) {
  if (!shm_) {
    return;
  }

  if (sharedMemoryEntry) {
    const double currentValue =
        sharedMemoryEntry->value.load(std::memory_order_relaxed);
    uint64_t newBits = 0;
    uint64_t currentBits = 0;
    std::memcpy(&newBits, &value, sizeof(double));
    std::memcpy(&currentBits, &currentValue, sizeof(double));

    if (newBits != currentBits) {
      sharedMemoryEntry->value.store(value, std::memory_order_relaxed);
    }
    return;
  }

  if (!shm_->setChannel(name, value)) {
    shm_->createChannel(name, value);
  }
}

double *CsoundEngine::findControlChannelPointer(const std::string &name) {
  auto bindings = std::atomic_load_explicit(&runtimeChannelBindings_, std::memory_order_acquire);
  if (!bindings) {
    return nullptr;
  }
  auto it = bindings->controlChannels.find(name);
  if (it == bindings->controlChannels.end()) {
    return nullptr;
  }

  return it->second.pointer;
}

bool CsoundEngine::hasActiveAutomation(const std::string &name) const {
  if (!automationStore_) {
    return false;
  }
  auto list = automationStore_->getList();
  if (!list) {
    return false;
  }

  auto it = list->automations.find(name);
  return it != list->automations.end() && it->second->enabled;
}

} // namespace blue
