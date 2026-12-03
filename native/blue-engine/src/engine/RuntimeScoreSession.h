#pragma once

#include "RuntimeScorePublication.h"
#include "RuntimeScoreTransport.h"
#include "automation/AutomationManager.h"
#include "csound/CsoundTypes.h"
#include "protocol/RuntimeScoreProtocol.h"

#include <array>
#include <atomic>
#include <memory>
#include <string>
#include <unordered_set>
#include <vector>

namespace blue {

// One control thread and one performance thread. Only the control thread builds,
// reads status or destroys the session, and teardown joins performance first.
class RuntimeScoreSession {
public:
  enum class Boundary { Continue, Complete, Stopped, Failed };

  RuntimeScoreSession(RuntimeScoreOwner owner, double sampleRate, uint32_t quantum,
                      csound::CSOUND *csound, const csound::ScoreVoiceApi &host,
                      AutomationManager::ChannelResolver channelResolver,
                      AutomationManager::BindingGenerationProvider bindingGeneration);

  ~RuntimeScoreSession();

  bool prepareHost();
  bool bindInitialChannels(std::string &error);
  RuntimeScoreResult publish(RuntimeScoreCandidate candidate, uint64_t channelReceipt = 0);
  RuntimeScoreResult control(const RuntimeScoreControl &request);
  RuntimeScoreStatus status(const RuntimeScoreStatusQuery &query);

  Boundary boundary(uint64_t consumedChannelWrites = 0) noexcept;
  void didPerformBlock() noexcept;
  void finish() noexcept;

  RuntimeScoreOwner owner() const noexcept { return owner_; }
  bool isClosed() const noexcept { return closed_.load(std::memory_order_acquire); }
  bool isChannelAutomated(const std::string &name) const noexcept;

private:
  struct PreparedEvent {
    RuntimeScoreEvent event;
    long double startFrame;
    long double endFrame;
  };

  struct FixedChannel {
    std::string name;
    double value;
    double *binding = nullptr;
  };

  struct PreparedRevision {
    uint64_t revision;
    uint64_t predecessor;
    double endBeat;
    double tailSeconds;
    RuntimeScoreTempoMap tempo;
    std::vector<PreparedEvent> events;
    std::vector<size_t> byKey;
    std::unique_ptr<AutomationManager> automation;
    std::unordered_set<std::string> automatedChannels;

    std::optional<RuntimeScoreLoop> loop;
    std::optional<double> reanchorBeat;
    std::vector<FixedChannel> fixedChannels;
    std::optional<uint64_t> bindingGeneration;
    uint64_t channelReceipt = 0;

    using Iterator = std::vector<PreparedEvent>::const_iterator;
    Iterator firstAt(long double frame) const noexcept;
    Iterator firstAtBeat(double beat) const noexcept;
    std::pair<Iterator, Iterator> dueEvents(const RuntimeScoreTransport::Window &window) const noexcept;
    bool fitsLoop(std::optional<RuntimeScoreTransport::Loop> loop, double sampleRate,
                  uint32_t quantum) const noexcept;
    const PreparedEvent *find(uint64_t key) const noexcept;
  };

  struct Voice {
    uint64_t trigger;
    csound::ScoreActivation activation;
    uint64_t key;
    uint64_t pass;
    // Engine frame of the original logical endpoint. The host's finite
    // duration starts at dispatch and may finish a quantum later.
    long double originalScoreEnd;
    long double releaseFrame;
    bool releasing;
  };

  struct Replacement {
    const PreparedEvent *event;
    uint64_t pass;
    long double remaining;
  };

  struct ControlSlot {
    RuntimeScoreControl request;
    RuntimeScoreResult result;
  };

  struct TransportStatus {
    uint64_t frame = 0;
    double beat = 0;
    double seconds = 0;
    uint64_t revision = 0;
    uint64_t revisionFrame = 0;
    uint64_t pass = 0;
    RuntimeScoreWireTransport transport = RuntimeScoreWireTransport::STOPPED;
    uint64_t dispatchFailures = 0;
    uint64_t lastFailedTrigger = 0;
    int32_t lastDispatchError = 0;
  };

  const std::string *bindChannels(PreparedRevision &revision);
  std::unique_ptr<PreparedRevision> prepare(RuntimeScoreCandidate candidate, RuntimeScoreRejection &failure);
  void reclaim() noexcept;
  void remember(RuntimeScoreResult result) noexcept;
  RuntimeScoreResult lookup(uint64_t identity) const noexcept;
  RuntimeScoreResult resolveRevision(uint64_t revision, const TransportStatus &transport) noexcept;
  uint64_t processControls(uint64_t waitingRevision) noexcept;
  RuntimeScoreResultCode apply(const RuntimeScoreControl &request) noexcept;
  void captureTransport() noexcept;
  TransportStatus readTransport() noexcept;
  bool reserveStarts(const PreparedRevision &next, const PreparedRevision *previous,
                     RuntimeScoreTransport staged) noexcept;
  void reconcile(const PreparedRevision &next, const PreparedRevision &previous) noexcept;
  bool release(Voice &voice) noexcept;
  void releaseAll() noexcept;
  void releaseDueVoices() noexcept;
  void observeVoices() noexcept;
  void recordDispatchFailure(uint64_t trigger, int32_t error) noexcept;
  void dispatch(const PreparedEvent &event, uint64_t pass, long double remaining) noexcept;

  const RuntimeScoreOwner owner_;
  const double sampleRate_;
  const uint32_t quantum_;
  const uint32_t capacity_;
  csound::CSOUND *const csound_;
  const csound::ScoreVoiceApi &host_;
  const AutomationManager::ChannelResolver channelResolver_;
  const AutomationManager::BindingGenerationProvider bindingGeneration_;

  RuntimeScorePublication<PreparedRevision> publication_;
  uint64_t acceptedRevision_ = 0;
  uint64_t highestRevision_ = 0;
  uint64_t appliedRevision_ = 0;
  uint64_t appliedFrame_ = 0;
  RuntimeScoreResult rejectedRevision_{};
  std::atomic<RuntimeScoreRejectionKind> boundaryRejection_{RuntimeScoreRejectionKind::NONE};
  uint64_t abandonedRevision_ = 0;
  PreparedRevision *initialRevision_ = nullptr;
  std::atomic<const PreparedRevision *> activeRevision_{nullptr};

  std::array<ControlSlot, RUNTIME_SCORE_MAX_PENDING_CONTROLS> controls_{};
  std::atomic<uint64_t> controlWrite_{0};
  std::atomic<uint64_t> controlProcessed_{0};
  uint64_t controlReclaimed_ = 0;
  uint64_t lastCommandId_ = 0;
  std::array<RuntimeScoreResult, RUNTIME_SCORE_MAX_CONTROL_RESULTS> results_{};
  size_t nextResult_ = 0;

  // Three fixed snapshots keep the performance-side publication wait-free.
  // The exchange keeps the held read and write slots private to their owners.
  static constexpr uint32_t kReadyBit = 4;
  std::array<TransportStatus, 3> statusSlots_{};
  std::atomic<uint32_t> statusMiddle_{2};
  uint32_t statusWrite_ = 0;
  uint32_t statusRead_ = 1;
  std::atomic<bool> closed_{false};

  // Optional profiling storage is allocated before playback and drained after the
  // performance thread joins. The audio callback never allocates or writes logs.
  struct BlockProfile {
    uint64_t revision;
    int64_t adoptionNs;
    size_t dispatches;
    int64_t dispatchNs;
    int64_t initNs = -1;
  };
  std::unique_ptr<std::array<BlockProfile, 128>> blockProfile_;
  size_t profileCount_ = 0;
  BlockProfile *currentProfile_ = nullptr;

  RuntimeScoreTransport transport_;
  uint64_t activeRevisionFrame_ = 0;
  uint64_t nextTrigger_ = 1;
  uint64_t dispatchPass_ = 0;
  std::vector<Voice> voices_;
  std::vector<Replacement> replacements_;
  uint64_t dispatchFailures_ = 0;
  uint64_t lastFailedTrigger_ = 0;
  int32_t lastDispatchError_ = 0;
  bool faulted_ = false;
};

} // namespace blue
