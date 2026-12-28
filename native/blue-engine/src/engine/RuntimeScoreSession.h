#pragma once

#include "RuntimeScorePublication.h"
#include "OrchestraRevisionPublication.h"
#include "RuntimeScoreTransport.h"
#include "automation/AutomationManager.h"
#include "csound/CsoundTypes.h"
#include "csound/RuntimeScorePreparedReader.h"
#include "csound/RuntimeScorePrivate.h"
#include "protocol/RuntimeScoreProtocol.h"

#include <array>
#include <atomic>
#include <map>
#include <memory>
#include <string>
#include <tuple>
#include <unordered_map>
#include <unordered_set>
#include <vector>

namespace blue {
class StockOrchestraRevision;

// One control thread and one performance thread. Only the control thread builds,
// reads status or destroys the session, and teardown joins performance first.
class RuntimeScoreSession {
public:
  enum class Boundary { Continue, WaitForScore, Complete, Stopped, Failed };

  RuntimeScoreSession(RuntimeScoreOwner owner, double sampleRate, uint32_t quantum,
                      csound::CSOUND *csound, const csound::ScoreVoiceApi &host,
                      AutomationManager::ChannelResolver channelResolver,
                      AutomationManager::BindingGenerationProvider bindingGeneration,
                      bool clips = false, bool shared = false, bool stockScore = false);

  ~RuntimeScoreSession();

  bool prepareHost();
  void bindOrchestraLayout(StockOrchestraRevision *layout) noexcept { orchestraLayout_ = layout; }
  void bindOrchestraPublication(OrchestraRevisionPublication *publication) noexcept { orchestra_ = publication; }
  StockOrchestraRevision *orchestraLayout() const noexcept { return orchestraLayout_; }
  uint64_t orchestraScoreFence() const noexcept;
  void beginOrchestraClock(uint64_t frame) noexcept;
  bool hasHostFault() const noexcept { return faulted_; } // Performer only.
  bool bindInitialChannels(std::string &error);
  bool refreshChannelsWhileParked(std::string &error);
  RuntimeScoreResult publish(RuntimeScoreCandidate candidate, uint64_t channelReceipt = 0);
  RuntimeScoreResult control(const RuntimeScoreControl &request);
  RuntimeScoreStatus status(const RuntimeScoreStatusQuery &query);
  RuntimeScoreSharedResult publishShared(RuntimeScoreSharedCandidate candidate, uint64_t channelReceipt = 0);
  RuntimeScoreSharedResult controlShared(const RuntimeScoreSharedControl &request);
  RuntimeScoreSharedSnapshot sharedSnapshot(const RuntimeScoreSharedRead &query);
  std::optional<SharedTransactionReceipt> checkSharedStage(const SharedTransactionStage &stage);
  bool isNewSharedTransactionCommand(uint64_t command) const noexcept;
  bool isNewSharedTransactionCandidate(uint64_t candidate) const noexcept;
  void observePrivateTransactionCommand(uint64_t command, uint64_t stagedCandidate = 0) noexcept;
  SharedTransactionReceipt stageSharedTransaction(SharedTransactionStage stage, RuntimeScorePrivateBindings bindings = {},
                                                    std::vector<RuntimeScorePrivateControlWrite> privateWrites = {},
                                                    std::vector<RuntimeScorePrivateRebinding> privateRebindings = {});
  SharedTransactionReceipt decideSharedTransaction(const SharedTransactionDecision &decision);
  SharedTransactionSnapshot sharedTransactionSnapshot(const SharedTransactionRead &query);
  RuntimeScoreClipsStatus clipsStatus() noexcept;
  RuntimeScoreClipsFeedback clipsFeedback() noexcept;

  Boundary boundary(uint64_t consumedChannelWrites = 0, OrchestraFences orchestraFences = {},
                    uint64_t orchestraFrame = 0) noexcept;
  void didPerformBlock() noexcept;
  void finish(bool hostFailed = false, bool naturalCompletion = false) noexcept;

  RuntimeScoreOwner owner() const noexcept { return owner_; }
  bool isClips() const noexcept { return clips_; }
  bool isShared() const noexcept { return shared_; }
  bool isStockScore() const noexcept { return stockScore_; }
  // Sampled by the mixer after the transport reconciles this block.
  double mixerAutomationBeat() const noexcept;
  // Valid on the perform thread until the next boundary.
  bool sharedNaturalCompletion() const noexcept { return sharedNaturalCompletion_; }
  bool isClosed() const noexcept { return closed_.load(std::memory_order_acquire); }
  bool isChannelAutomated(const std::string &name) const noexcept;

private:
  friend struct RuntimeScoreSessionTestAccess;

  struct PreparedEvent {
    RuntimeScoreEvent event;
    long double startFrame;
    long double endFrame;
    uint32_t trackKey = 0;
    uint32_t scoreOrder = 0;
    std::optional<RuntimeScoreSharedReaderEntry> reader;
    bool automation = false;
    std::shared_ptr<const RuntimeScorePreparedReader> preparedReader;
    uint64_t orchestraOwner = 0;
    double trackOverrideP1 = 0;
    uint64_t trackFallbackOwner = 0;
    std::shared_ptr<const RuntimeScorePrivateVoice> privateVoice;
  };

  struct OrchestraFallbacks {
    bool unresolved = false;
    std::vector<std::pair<uint32_t, uint64_t>> owners;
  };

  struct FixedChannel {
    std::string name;
    double value;
    mutable double *binding = nullptr;
  };

  struct PreparedClip {
    uint64_t id;
    long double duration;
    bool loop;
    std::vector<PreparedEvent> events;
    uint32_t trackKey = 0;
    bool audioReader = false;
    size_t peakVoices = 0;
    size_t startsPerBlock = 0, firstBlockStarts = 0, lastBlockStarts = 0;
    size_t voicesAtWrap = 0;
    uint64_t contentRevision = 0;
    double durationBeats = 0;
    std::map<uint32_t, double> orchestraP1;
    std::vector<std::pair<uint32_t, uint64_t>> orchestraOwners;
    uint32_t orchestraTrackTarget = 0;
    OrchestraFallbacks orchestraFallbacks;

    size_t peakStarts(uint32_t quantum) const noexcept;
    size_t peakVoiceRecords(uint32_t quantum) const;
    size_t peakStartsThroughWrapTo(const PreparedClip &next) const noexcept;
    size_t peakVoicesThroughWrapTo(const PreparedClip &next) const noexcept;
  };

  struct ClipCursor {
    std::shared_ptr<const PreparedClip> playing;
    long double origin = 0;
    uint64_t cycle = 0;
    size_t nextEvent = 0;
    bool complete = false;
    bool started = false;
    std::optional<long double> stopFrame;
    uint64_t stopRevision = 0;
    // Before activation, origin is the launch boundary. entryReference is a
    // project/clip position in frames; phaseSource resolves a still-playing Track at that boundary.
    long double entryReference = 0;
    uint64_t phaseSource = 0;
    long double positionAt(long double frame, const PreparedClip &nextCycle) const noexcept;
  };

  struct SharedTiming {
    RuntimeScoreTempoMap tempo;
    std::vector<ClipLaunchGridPoint> grid;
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
    mutable std::optional<uint64_t> bindingGeneration;
    uint64_t channelReceipt = 0;
    std::vector<std::shared_ptr<const PreparedClip>> clips;
    std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> clipStops{};
    struct GridSegment { long double startFrame, intervalFrames; };
    std::vector<GridSegment> clipGrid;
    ClipLaunchMode launchMode = ClipLaunchMode::FromStart;
    long double clipFramesPerBeat = 0;
    std::vector<uint32_t> sharedTracks;
    std::shared_ptr<const SharedTiming> sharedTiming;
    std::vector<RuntimeScoreSharedReaderEntry> sharedReaderEntries;
    std::vector<std::vector<const PreparedEvent *>> sharedAutomationLanes;
    struct SharedBudget { size_t starts = 0, voices = 0; };
    std::vector<SharedBudget> sharedBudgets; // Unscoped Score, then sorted Track inventory.
    std::map<uint32_t, double> orchestraP1;
    std::map<uint32_t, uint32_t> orchestraTrackTargets;
    std::map<uint32_t, OrchestraFallbacks> orchestraTrackFallbacks;

    // A transaction-owned Score uses the same publication as ordinary edits,
    // with a late claim after the existing transport and binding checks.
    mutable std::optional<SharedTransactionHeader> projectTransaction;
    mutable size_t projectTransactionSlot = 0;
    bool launcherAutomation = false;

    long double nextLaunchFrame(uint64_t now) const noexcept;
    size_t clipIndex(uint64_t id) const noexcept;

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
    uint64_t clipId;
    uint32_t trackKey = 0;
    bool scoreReader = false;
    uint64_t mediaRevision = 0;
    std::shared_ptr<const RuntimeScorePreparedReader> preparedReader;
    double orchestraP1 = 0, orchestraAddress = 0;
    uint64_t auditionCandidate = 0;
    std::shared_ptr<const RuntimeScorePrivateVoice> privateVoice;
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
    uint16_t activeClipCount = 0;
    std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> activeClipIds{};
    uint16_t queuedClipCount = 0;
    std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> queuedClipIds{};
    uint16_t clipFeedbackCount = 0;
    std::array<RuntimeScoreClipFeedbackRow, RUNTIME_SCORE_MAX_CLIPS> clipFeedback{};
  };

  // Shared commands are produced by control and consumed at the audio boundary.
  // Only audio writes current Tracks and receipts. Control reads a stable slot.
  struct SharedState;
  static SharedState *makeSharedState();
  static void destroySharedState(SharedState *) noexcept;
  void adoptSharedTracks(const PreparedRevision &next, const PreparedRevision *previous) noexcept;
  Boundary sharedBoundary(const PreparedRevision *active, bool revisionUnavailable,
                          OrchestraFences orchestraFences, uint64_t orchestraFrame) noexcept;
  uint64_t bindOrchestraEvent(const RuntimeScoreEvent &event, const PreparedEvent *previous) const noexcept;
  bool bindTrackOrchestraEvent(PreparedEvent &event, const PreparedEvent *previous, uint32_t target,
                               OrchestraFallbacks &fallbacks) const;
  double resolveOrchestraEvent(const PreparedEvent &event) const noexcept;
  bool validOrchestraFallbacks(const OrchestraFallbacks &fallbacks,
                               uint32_t withdrawing = 0) const noexcept;
  void rememberOrchestraP1(std::map<uint32_t, double> &minimum, double p1) const;
  StockOrchestraRevision *orchestraLayout_ = nullptr;
  bool orchestraClockStarted_ = false;
  OrchestraRevisionPublication *orchestra_ = nullptr;
  void sharedDidPerformBlock() noexcept;
  void finishShared() noexcept;
  bool auditionOwnsTransport() const noexcept;
  bool refreshAuditionChannelsWhileParked(std::string &error);
  void setSharedReturnLoop(const RuntimeScoreLoop &loop) noexcept;
  void retireUnusedAuditions() noexcept;
  void cancelSharedAuditionsAtBoundary() noexcept;
  bool claimSharedProjectTransaction(const PreparedRevision &next, OrchestraFences observed) noexcept;
  void finishSharedProjectTransaction(const PreparedRevision &next, SharedTransactionOutcome outcome,
                                      SharedTransactionReason reason) noexcept;
  void captureShared() noexcept;
  RuntimeScoreRejectionKind sharedPublicationBudget(const PreparedRevision &next) const noexcept;
  void recordSharedPublication(const PreparedRevision &next) noexcept;
  void recordSharedRelease(const Voice &voice) noexcept;
  void endSharedReleaseEvidence() noexcept;
  RuntimeScoreResult publishCandidate(RuntimeScoreCandidate candidate, uint64_t channelReceipt,
                                      RuntimeScoreSharedCandidate *shared);

  const std::string *bindChannels(const PreparedRevision &revision);
  std::unique_ptr<PreparedRevision> prepare(RuntimeScoreCandidate candidate, RuntimeScoreRejection &failure,
      RuntimeScoreSharedCandidate *shared, std::optional<RuntimeScoreSharedReaderDiagnostic> &readerDiagnostic,
      bool audition = false, RuntimeScorePrivateBindings *privateBindings = nullptr);
  void reclaim() noexcept;
  void remember(RuntimeScoreResult result) noexcept;
  RuntimeScoreResult lookup(uint64_t identity) const noexcept;
  RuntimeScoreResult resolveRevision(uint64_t revision, const TransportStatus &transport) noexcept;
  uint64_t processControls(uint64_t waitingRevision) noexcept;
  RuntimeScoreResultCode apply(const RuntimeScoreControl &request) noexcept;
  void captureTransport() noexcept;
  const TransportStatus &readTransport() noexcept;
  bool reserveStarts(const PreparedRevision &next, const PreparedRevision *previous,
                     RuntimeScoreTransport staged) noexcept;
  static bool hasSharedReaderFields(const RuntimeScoreEvent &event) noexcept;
  std::optional<RuntimeScoreReaderIssue> prepareSharedReader(PreparedEvent &event);
  bool preparedReaderEntry(const PreparedEvent &event, long double offset) const noexcept;
  bool prepareClips(std::vector<RuntimeScoreClip> clips, long double framesPerBeat, PreparedRevision &revision,
                    RuntimeScoreRejection &failure, std::optional<RuntimeScoreSharedReaderDiagnostic> &readerDiagnostic,
                    RuntimeScorePrivateBindings *privateBindings = nullptr);
  RuntimeScoreRejectionKind adoptClips(const PreparedRevision &next,
                                       const PreparedRevision *previous) noexcept;
  void dispatchClips(const PreparedRevision &active) noexcept;
  void reconcile(const PreparedRevision &next, const PreparedRevision &previous) noexcept;
  bool release(Voice &voice) noexcept;
  void releaseAll() noexcept;
  void releaseDueVoices() noexcept;
  void observeVoices() noexcept;
  void recordDispatchFailure(uint64_t trigger, int32_t error, bool recoverable = false) noexcept;
  void dispatch(const PreparedEvent &event, uint64_t pass, long double remaining,
                uint64_t clipId = 0, long double deadline = 0,
                double audibleStart = -1, long double readerOffset = 0,
                std::optional<double> audibleDuration = std::nullopt,
                std::optional<double> scheduledDuration = std::nullopt,
                std::optional<std::pair<double, double>> automationValues = std::nullopt,
                double resolvedP1 = 0) noexcept;

  const RuntimeScoreOwner owner_;
  const double sampleRate_;
  const uint32_t quantum_;
  const uint32_t capacity_;
  const bool clips_;
  const bool shared_;
  const bool stockScore_;
  // Control owns the final reference. The performer drops its exact voice lease at deinit.
  std::unordered_map<const RuntimeScorePrivateVoice *,
                     std::shared_ptr<const RuntimeScorePrivateVoice>> privateVoiceStorage_;
  uint64_t soundingAudition_ = 0; // Performer; copied onto exact sequenced activation records.
  bool stockScoreStarted_ = false;
  bool stockScoreCompleted_ = false;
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
  std::optional<RuntimeScoreSharedReaderDiagnostic> rejectedReaderDiagnostic_;
  std::atomic<RuntimeScoreRejectionKind> boundaryRejection_{RuntimeScoreRejectionKind::NONE};
  uint64_t abandonedRevision_ = 0;
  PreparedRevision *initialRevision_ = nullptr;
  std::atomic<const PreparedRevision *> activeRevision_{nullptr};
  // Control thread only. An undo may restore a startup Track after an
  // intervening revision omitted it. A newly created Track has a new key.
  std::map<uint32_t, uint32_t> startupOrchestraTrackTargets_;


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
  std::unique_ptr<SharedState, void (*)(SharedState *)> sharedState_;
  // The control thread keeps the last reference so no audio callback destroys event data.
  std::vector<std::shared_ptr<const PreparedClip>> clipStorage_;
  std::vector<std::shared_ptr<const SharedTiming>> sharedTimingStorage_;
  std::map<std::tuple<std::string, uint64_t, uint64_t, bool>, std::shared_ptr<const RuntimeScorePreparedReader>>
      preparedReaderStorage_;
  size_t reservedReaderSamples_ = 0;
  std::array<ClipCursor, RUNTIME_SCORE_MAX_CLIPS> clipCursors_{};
  bool clipsStopped_ = false;
  uint64_t activeRevisionFrame_ = 0;
  uint64_t nextTrigger_ = 1;
  uint64_t dispatchPass_ = 0;
  std::unique_ptr<std::array<double, RUNTIME_SCORE_MAX_PFIELDS>> sharedDispatchFields_;
  std::vector<Voice> voices_;
  std::vector<Replacement> replacements_;
  uint64_t dispatchFailures_ = 0;
  uint64_t lastFailedTrigger_ = 0;
  int32_t lastDispatchError_ = 0;
  bool faulted_ = false;
  bool sharedNaturalCompletion_ = false;
};

} // namespace blue
