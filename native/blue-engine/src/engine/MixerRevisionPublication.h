#pragma once

#include "../protocol/MixerRevisionProtocol.h"

#include <array>
#include <atomic>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

namespace blue {

static_assert(std::atomic<uint16_t>::is_always_lock_free);

struct MixerStartup {
  MixerChains chains;
  bool coldBank = false;
  bool coldInstruments = false;
  std::array<bool, MixerSendOffset> stereo{};
  std::array<bool, MixerSendOffset> historyFree{};
  std::array<std::vector<std::string>, MixerSendOffset> controls;
  std::array<std::vector<std::string>, MixerSendOffset> strings;
};

struct MixerStringChannel {
  char **data = nullptr;
  const size_t *capacity = nullptr;
  explicit operator bool() const noexcept { return data && capacity; }
};

struct MixerColdPorts {
  bool instrument = false;
  std::vector<std::pair<std::string, double *>> numeric;
  std::vector<std::pair<std::string, MixerStringChannel>> strings;
};

struct MixerRenderEntry {
  int slot = -1;
  // Active, zero-input release, or dry-to-wet restoration.
  uint8_t mode = 0;
  uint64_t elapsed = 0;
  double initialGain = 1;
};

// The engine's lifecycle lock serializes control callers. Only the performing
// thread claims Pending and writes the active pointer and DSP owner states.
// Control retains the old allocation until the post-block terminal receipt.
class MixerRevisionPublication {
public:
  MixerRevisionPublication(uint64_t generation, MixerStartup startup);
  using PrepareCold = std::function<MixerOutcome(
      uint16_t, const MixerColdDescriptor &, MixerColdPorts &, std::string &)>;
  MixerRevisionStatus status();
  bool hasColdBank() const noexcept { return startup_.coldBank; }
  bool hasColdInstruments() const noexcept { return startup_.coldInstruments; }
  bool ended() const noexcept { return ended_.load(std::memory_order_acquire); }
  uint64_t completedFrame() const noexcept { return boundaryFrame_.load(std::memory_order_acquire); }
  uint64_t orchestraMixerFence() const noexcept { return audibleRevision_.load(std::memory_order_acquire); }
  bool changingThisBlock() const noexcept { return adopting_; } // Performer only.
  void markColdReleased(size_t rack) noexcept {
    coldReleases_[rack].fetch_add(1, std::memory_order_release);
  }
  uint64_t coldReleaseCount(size_t rack) const noexcept {
    return coldReleases_[rack].load(std::memory_order_acquire);
  }
  void setCompileBudget(MixerCompileBudget budget) noexcept { compileBudget_ = budget; }
  uint64_t bindingEpoch() const noexcept { return bindingEpoch_.load(std::memory_order_acquire); }
  bool hasColdControls() const noexcept {
    return !automationPlan_.load(std::memory_order_acquire)->automationPorts.empty();
  }
  double *findColdControl(const std::string &name) const noexcept;
  MixerRevisionReceipt prepare(MixerRevisionCandidate candidate);
  MixerRevisionReceipt publish(const MixerRevisionFence &fence);
  MixerRevisionReceipt cancel(const MixerRevisionFence &fence);
  MixerRevisionReceipt inspect(const MixerRevisionFence &fence);
  MixerRevisionReceipt writeControl(const MixerScopedWrite &write, bool automated = false);

  bool start(double sampleRate, const std::function<double *(const std::string &)> &findChannel,
             const std::function<MixerStringChannel(const std::string &)> &findString = {},
             PrepareCold prepareCold = {});
  void beginBlock(uint64_t frame) noexcept;
  void prepareControls() noexcept;
  uint64_t completeBlock(bool performed) noexcept;
  void end() noexcept;
  bool bind() noexcept;

  void markMixerComplete() noexcept;
  size_t count(size_t site) const noexcept;
  MixerRenderEntry entry(size_t site, size_t index) const noexcept;
  bool stereo(size_t pre, size_t post) const noexcept;
  double gain(uint8_t mode, uint64_t elapsed, double initialGain) const noexcept;
  size_t siteCount() const noexcept { return startup_.chains.size(); }

private:
  enum class Stage : uint8_t { Idle, Prepared, Pending, Processing, Applied, Failed, Ended };
  enum class Mode : uint8_t { Active, Tail, Restore, Retired };

  struct Operation {
    uint16_t token;
    bool tail;
  };
  struct Tail {
    uint16_t token;
    size_t site;
    std::vector<uint16_t> successors;
    uint64_t frame;
    bool starting = false;
  };
  static constexpr size_t scopedCapacity = 32;
  struct ScopedValue {
    uint64_t incarnation = 0;
    uint64_t request = 0;
    uint16_t slot = 0;
    uint16_t index = 0;
    int8_t rack = -1;
    uint16_t size = 0;
    bool string = false;
    double number = 0;
    std::array<char, MixerMaxStringBytes + 1> text{};
  };
  struct RenderPlan {
    MixerChains authored;
    uint16_t audibleOwners = 0;
    std::array<bool, MixerSendOffset> activeTokens{};
    // A move keeps control custody. Detachment invalidates the old live
    // incarnation even if Undo later reattaches that processor's DSP state.
    std::array<uint64_t, MixerSendOffset> incarnations{};
    std::vector<ScopedValue> initialControls;
    std::array<int8_t, MixerSendOffset> coldRack;
    std::array<bool, MixerSendOffset> coldStereo{};
    std::array<bool, MixerSendOffset> coldInstrument{};
    std::vector<uint16_t> coldFresh;
    std::vector<std::pair<std::string, double *>> automationPorts;
    std::vector<std::vector<Operation>> sites;
    std::vector<Tail> tails;
    std::vector<uint16_t> detach;
    std::vector<uint16_t> attach;
    std::vector<uint16_t> reactivate;
  };
  struct Owner {
    Mode mode = Mode::Active;
    uint64_t frame = 0;
    double initialGain = 1;
  };
  struct ControlPort {
    std::string name;
    double *pointer;
    double latest;
    double frozen;
    double desired;
    uint16_t token;
    bool overridden = false;
  };
  struct StringPort {
    std::string name;
    MixerStringChannel channel;
    uint16_t token;
    std::array<char, MixerMaxStringBytes + 1> latest{}, desired{};
    uint16_t latestSize = 0;
    uint16_t desiredSize = 0;
  };
  struct ColdOwnerPorts {
    uint16_t token = 0;
    std::vector<ControlPort> numeric;
    std::vector<StringPort> strings;
  };
  struct HistoricalReceipt {
    MixerRevisionFence fence;
    MixerRevisionReceipt receipt;
  };

  MixerRevisionReceipt current(const MixerRevisionFence &fence) const;
  MixerRevisionReceipt result(const MixerRevisionFence &fence, MixerOutcome outcome,
                              const char *detail = "") const;
  bool owns(const MixerRevisionFence &fence) const noexcept;
  void remember(const MixerRevisionFence &fence, MixerRevisionReceipt receipt);
  void collect();
  std::unique_ptr<RenderPlan> makePlan(MixerRevisionCandidate candidate, MixerOutcome &failure,
                                       std::string &detail, MixerRevisionReceipt &diagnostic);
  bool reserveCold(RenderPlan &next, const std::vector<MixerColdDescriptor> &effects,
                   MixerOutcome &failure, std::string &detail, MixerRevisionReceipt &diagnostic);
  void adopt() noexcept;
  void consumeScopedWrite() noexcept;
  void applyScoped(const ScopedValue &value, ScopedValue *prior = nullptr) noexcept;
  template <typename Visitor> void visitControls(Visitor visit) noexcept;
  void preparePort(ControlPort &port) noexcept;
  void preparePort(StringPort &port) noexcept;
  void completePort(ControlPort &port, bool heard) noexcept;
  void completePort(StringPort &port, bool heard) noexcept;
  void refreshDrains() noexcept;
  void recordBoundary(uint64_t revision) noexcept;
  bool expired(const Owner &owner) const noexcept;

  const uint64_t generation_;
  const MixerStartup startup_;
  std::array<int, MixerMaxEntries> startupSite_;
  std::array<bool, MixerSendOffset> retired_{};
  std::string document_;
  uint64_t highestRequest_ = 0;
  std::array<HistoricalReceipt, MixerMaxReceipts> history_;
  size_t historyWrite_ = 0;
  uint64_t committedRevision_ = 0;
  MixerRevisionReceipt lastApplied_;
  uint32_t sampleRate_ = 0;
  uint16_t residentOwners_ = 0;
  std::array<ScopedValue, scopedCapacity> scopedWrites_;
  std::array<ScopedValue, scopedCapacity> priorControls_;
  std::atomic<uint64_t> scopedWrite_{0};
  std::atomic<uint64_t> scopedRead_{0};
  uint64_t highestScopedRequest_ = 0;
  MixerRevisionFence lastScopedFence_;
  std::vector<StringPort> strings_;
  bool scopedControls_ = false;
  PrepareCold prepareCold_;
  MixerCompileBudget compileBudget_;
  std::array<std::atomic<uint64_t>, MixerMaxColdStages> coldReleases_{};
  std::array<bool, MixerMaxColdStages> rackInstalled_{};
  std::array<ColdOwnerPorts, MixerMaxColdStages> coldPorts_;
  MixerRevisionFence pendingFence_;
  std::unique_ptr<RenderPlan> committed_, pending_;
  std::atomic<Stage> stage_{Stage::Idle};
  std::atomic<bool> ready_{false};
  std::atomic<bool> ended_{false};
  std::atomic<uint64_t> audibleRevision_{0};
  std::atomic<uint64_t> observedFrame_{0};
  uint64_t preparedFrame_ = 0;
  uint64_t appliedFrame_ = 0;
  const char *applyFailure_ = "";
  uint64_t drainFrames_ = 0;
  uint64_t fadeFrames_ = 0;

  // A lock-free post-block snapshot, separate from current in-flight state.
  // Control reads the immutable graph for the same completed revision.
  std::atomic<uint64_t> boundarySequence_{0};
  std::atomic<uint64_t> boundaryFrame_{0};
  std::atomic<uint64_t> boundaryRevision_{0};
  std::atomic<uint64_t> boundaryReleased_{0};
  std::atomic<uint16_t> boundaryDraining_{0};
  std::atomic<uint16_t> boundaryHighWater_{0};

  const RenderPlan *active_ = nullptr;
  std::atomic<const RenderPlan *> automationPlan_{nullptr};
  std::atomic<uint64_t> bindingEpoch_{0};
  std::array<int, MixerMaxColdStages> activeRackTokens_;
  const RenderPlan *beforeAdoption_ = nullptr;
  std::array<Owner, MixerSendOffset> owners_, previousOwners_;
  std::vector<ControlPort> controls_;
  uint64_t frame_ = 0;
  uint64_t nextExpiry_ = UINT64_MAX;
  uint64_t released_ = 0;
  uint16_t draining_ = 0;
  uint16_t highWater_ = 0;
  bool mixerBound_ = false;
  bool mixerVisited_ = false;
  bool controlsPrepared_ = false;
  bool adopting_ = false;
};

} // namespace blue
