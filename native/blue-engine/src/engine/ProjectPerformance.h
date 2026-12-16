#pragma once

#include "../csound/CsoundTypes.h"
#include "../csound/RuntimeScorePrivate.h"
#include "../protocol/ProjectPerformanceProtocol.h"
#include "../protocol/RuntimeScoreProtocol.h"
#include "SharedPlaybackTransaction.h"

#include <array>
#include <atomic>

namespace blue {

// Control owns reservation, request ordering and receipt storage. One audio
// performer activates reserved rows and retires the exact handles. A single
// release-store publishes the complete batch; each slot is recycled only after
// control has read its terminal receipt. Cancellation has independent storage.
class ProjectPerformance {
public:
  static constexpr size_t capacity = csound::PROJECT_INPUT_VOICE_RECORDS;

  ProjectPerformance(ProjectPerformanceIdentity session, double sampleRate, uint32_t quantum,
                     csound::CSOUND *csound, const csound::ScoreVoiceApi &host);

  bool owns(const ProjectPerformanceIdentity &identity) const noexcept;
  ProjectPerformanceReceipt submit(const ProjectInputBatch &batch, uint64_t revision,
                                   uint64_t orchestra,
                                   const RuntimeScorePrivateBindings &bindings = {});
  bool acceptsPrivateStage(const SharedTransactionHeader &header, const ProjectInputBatch &batch) const noexcept;
  std::optional<SharedTransactionReceipt> replayPrivateStage(
      const SharedTransactionHeader &header, const std::string &inputWire, const std::string &privateWire) const;
  SharedTransactionReceipt stagePrivate(const SharedTransactionHeader &header, ProjectInputBatch batch,
      RuntimeScorePrivateBindings bindings, std::string inputWire = {}, std::string privateWire = {});
  std::optional<SharedTransactionReceipt> decidePrivate(
      const SharedTransactionDecision &decision, uint64_t revision, uint64_t orchestra, uint64_t mixer,
      bool newCommand = true);
  ProjectPerformanceReceipt release(const ProjectInputRelease &release);
  ProjectPerformanceReceipt panic(const ProjectPerformanceIdentity &identity);
  std::vector<ProjectPerformanceReceipt> read(const ProjectPerformanceIdentity &identity);

  // Called after sequenced work for this block has been scheduled. Returns
  // whether a new managed activation requires the project's startup helpers.
  bool boundary(uint64_t frame, uint64_t revision, uint64_t orchestra, bool changing = false) noexcept;
  void performed(uint64_t frame) noexcept;
  void end(uint64_t frame, bool failed) noexcept;

private:
  enum class Phase { Unused, Waiting, Starting, Sounding, Releasing };
  struct Mark {
    ProjectPerformanceDisposition disposition;
    uint64_t frame, order;
    const char *diagnostic;
  };
  struct Prepared {
    ProjectPerformanceIdentity request;
    uint64_t owner, token, revision, orchestra, delay, order;
    csound::ScoreOwnedTarget target;
    double audibleStart, audibleDuration;
    std::string scoreLine;
    std::shared_ptr<const RuntimeScorePrivateVoice> privateVoice;
  };
  struct PrivateStage {
    SharedTransactionHeader header;
    ProjectInputBatch batch;
    RuntimeScorePrivateBindings bindings;
    std::string inputWire, privateWire;
  };
  struct Slot {
    Prepared prepared;
    uint64_t due = 0;
    csound::ScoreActivation activation{};
    std::array<Mark, 3> marks;
    std::atomic<uint64_t> cancellation{0};
    std::atomic<size_t> publishedMarks{0};
    // The performer alone writes phase. Control alone writes these counters.
    Phase phase = Phase::Unused;
    bool inUse = false;
    size_t readMarks = 0;
  };

  bool claimRequest(const ProjectPerformanceIdentity &identity) noexcept;
  void cancel(uint64_t owner, std::optional<uint64_t> token) noexcept;
  void report(Slot &slot, ProjectPerformanceDisposition disposition, uint64_t frame,
              const char *diagnostic = nullptr) noexcept;

  const ProjectPerformanceIdentity session_;
  const double sampleRate_;
  const uint32_t quantum_;
  csound::CSOUND *const csound_;
  const csound::ScoreVoiceApi host_;
  std::array<Slot, capacity> slots_{};
  std::array<size_t, capacity> pending_{};
  std::atomic<uint64_t> write_{0}, cancelledThrough_{0};
  uint64_t observed_ = 0, reportOrder_ = 0;
  size_t active_ = 0;
  uint64_t requestHighWater_ = 0, epochHighWater_ = 0;
  std::optional<uint64_t> discardedThroughEpoch_;
  uint64_t lastRead_ = 0;
  std::vector<ProjectPerformanceReceipt> lastReadReceipts_;
  size_t reservedBytes_ = 0;
  std::optional<PrivateStage> privateStage_;
  std::array<std::pair<SharedTransactionDecision, SharedTransactionReceipt>, SharedTransactionReceiptCount>
      privateDecisions_{};
  size_t nextPrivateDecision_ = 0;
  uint64_t privateCandidateHighWater_ = 0;
};

} // namespace blue
