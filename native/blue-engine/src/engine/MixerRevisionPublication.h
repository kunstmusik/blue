#pragma once

#include "MixerRoutingPlan.h"

#include <array>
#include <atomic>
#include <cstdint>
#include <functional>
#include <deque>
#include <memory>
#include <limits>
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
  uint16_t routeChannels = 0;
  MixerRouteGraph routes;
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
  // Active, wet-to-dry fade, or dry-to-wet fade.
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
  uint64_t completedRevision() const noexcept { return boundaryRevision_.load(std::memory_order_acquire); }
  uint64_t completedFrame() const noexcept { return boundaryFrame_.load(std::memory_order_acquire); }
  uint64_t orchestraMixerFence() const noexcept {
    // Routing admission proves all compiled ingress bindings are stable.
    return hasRouting() ? ingressEpoch : audibleRevision_.load(std::memory_order_acquire);
  }
  bool changingThisBlock() const noexcept { return adopting_ && !hasRouting(); } // Performer only.
  bool smoothTopology() const noexcept { return adopting_ && smoothTopology_; } // Performer only.
  bool hasRouting() const noexcept { return startup_.routeChannels != 0; }
  MixerRoutingStatus routingStatus();
  MixerRevisionReceipt prepareRouting(MixerRoutingCandidate candidate, std::string_view wireBytes);
  MixerRevisionReceipt writeRoutingControl(const MixerRoutingWrite &write);
  bool bindRouteAudio(uint32_t channelCount, uint32_t quantum);
  size_t routeMeterSlots() const noexcept { return routeSlots_; }
  uint32_t routeMeterChannels() const noexcept { return startup_.routeChannels; }
  uint64_t readRouteMeter(size_t slot, double *rms, double *peak) const noexcept;
  bool routeBegin() noexcept;
  size_t routeCount() const noexcept;
  int routeSlot(size_t ordinal) const noexcept;
  MixerRouteStrip routeControls(size_t slot, bool target = false) const noexcept;
  MixerRouteSend routeSend(size_t token, bool target = false) const noexcept;
  // Only for the opt-in performance observation after completing this block.
  MixerRouteSend performedDynamicSend(size_t token) const noexcept;
  void routeSeed(size_t slot, size_t lane, const double *audio, size_t samples) noexcept;
  void routeRead(size_t slot, size_t lane, double *audio, size_t samples) noexcept;
  void routeAdd(size_t slot, size_t lane, const double *audio, size_t samples) noexcept;
  void routeMeter(size_t slot, size_t lane, const double *audio, size_t samples, bool trigger) noexcept;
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
  enum class Mode : uint8_t { Active, FadeOut, FadeIn, Bypassed, Retired };

  struct Operation {
    uint16_t token;
    bool fadingOut;
  };
  struct FadeOut {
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
    std::unique_ptr<MixerRoutingPlan> routes;
    uint16_t audibleOwners = 0;
    bool smoothTopology = false;
    std::array<bool, MixerSendOffset> activeTokens{};
    std::array<bool, MixerSendOffset> bypassedTokens{};
    bool ownsProcessor(size_t token) const noexcept {
      return token < MixerSendOffset && (activeTokens[token] || bypassedTokens[token]);
    }
    // A move keeps control custody. Detachment invalidates the old live
    // incarnation even when bypass retains the processor's DSP state.
    std::array<uint64_t, MixerSendOffset> incarnations{};
    std::vector<ScopedValue> initialControls;
    std::array<int8_t, MixerSendOffset> coldRack;
    std::array<bool, MixerSendOffset> coldStereo{};
    std::array<bool, MixerSendOffset> coldInstrument{};
    std::vector<uint16_t> coldFresh;
    // Values belong to this publication. Only the performance thread writes
    // them, including when a fixed-value write takes back an automated lane.
    struct RouteLane { double value = std::numeric_limits<double>::quiet_NaN(); };
    mutable std::array<std::array<RouteLane, 2>, MixerMaxStrips> stripAutomation;
    mutable std::array<RouteLane, MixerSendOffset> sendAutomation;
    std::vector<std::pair<std::string, double *>> automationPorts;
    void finishAutomationPorts();
    std::vector<std::vector<Operation>> sites;
    std::vector<FadeOut> fadeOuts;
    std::vector<uint16_t> detach;
    std::vector<uint16_t> attach;
    std::vector<uint16_t> discard;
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
    uint64_t stagedRequest = 0;
  };
  struct StringPort {
    std::string name;
    MixerStringChannel channel;
    uint16_t token;
    std::array<char, MixerMaxStringBytes + 1> latest{}, desired{};
    uint16_t latestSize = 0;
    uint16_t desiredSize = 0;
    uint64_t stagedRequest = 0;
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

  MixerRevisionReceipt prepareCandidate(MixerRevisionCandidate candidate,
                                         std::optional<MixerRouteGraph> routes);
  void consumeRoutingWrites() noexcept;
  uint64_t routeBlockRevision() const noexcept;
  double *routeLane(size_t slot, size_t lane, size_t samples) noexcept;
  MixerRevisionReceipt current(const MixerRevisionFence &fence) const;
  MixerRevisionReceipt result(const MixerRevisionFence &fence, MixerOutcome outcome,
                              const char *detail = "") const;
  bool owns(const MixerRevisionFence &fence) const noexcept;
  void remember(const MixerRevisionFence &fence, MixerRevisionReceipt receipt);
  void collect();
  std::unique_ptr<RenderPlan> makePlan(MixerRevisionCandidate candidate,
                                       std::optional<MixerRouteGraph> routes, MixerOutcome &failure,
                                       std::string &detail, MixerRevisionReceipt &diagnostic);
  static bool movedSurvivingEntry(const RenderPlan &before, const RenderPlan &after);
  bool reserveCold(RenderPlan &next, const std::vector<MixerColdDescriptor> &effects, uint64_t now,
                   MixerOutcome &failure, std::string &detail, MixerRevisionReceipt &diagnostic);
  void adopt() noexcept;
  uint64_t &stagedRequest(const ScopedValue &value) noexcept;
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

  static constexpr uint64_t ingressEpoch = 1;
  struct RouteWrite {
    uint64_t revision = 0;
    uint64_t incarnation = 0;
    uint64_t sequence = 0;
    uint16_t token = 0;
    MixerRouteControl kind = MixerRouteControl::Send;
    double value = 0;
  };
  struct RouteOverride {
    uint64_t revision = UINT64_MAX;
    double value = 0;
  };
  struct RouteGate {
    uint64_t incarnation = 0;
    double current = 1;
  };
  struct RouteMeter {
    double rms = 0;
    double peak = 0;
    uint64_t incarnation = 0;
    uint64_t samples = 0;
    double squares = 0;
    double maximum = 0;
  };
  struct RetainedRouteRequest {
    uint64_t request = 0;
    std::string payload;
  };
  std::deque<RetainedRouteRequest> routeRequests_;
  size_t routeRequestBytes_ = 0;
  static constexpr size_t routeQueueCapacity = 128;
  std::array<RouteWrite, routeQueueCapacity> routeWrites_;
  std::atomic<uint64_t> routeWrite_{0};
  std::atomic<uint64_t> routeRead_{0};
  std::array<std::array<uint64_t, 2>, MixerSendOffset> lastSendSequence_{};
  std::array<std::array<uint64_t, 3>, MixerMaxStrips> lastStripSequence_{};
  std::array<std::array<RouteOverride, 2>, MixerSendOffset> sendOverrides_{};
  std::array<std::array<RouteOverride, 3>, MixerMaxStrips> stripOverrides_{};
  std::array<bool, MixerMaxStrips> compiledRouteSlots_{};
  std::array<RouteGate, MixerMaxStrips> routeStripGates_{};
  std::array<RouteGate, MixerSendOffset> routeSendGates_{};
  double routeGateStep_ = 0;
  std::array<uint64_t, MixerMaxStrips> stripIncarnations_{};
  std::array<uint64_t, MixerSendOffset> sendIncarnations_{};
  std::vector<double> routeAudio_;
  std::vector<RouteMeter> routeMeters_;
  uint16_t routeSlots_ = 0;
  uint32_t routeQuantum_ = 0;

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
  bool discardScopedOnCommit_ = false;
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
  bool smoothTopology_ = false;
};

} // namespace blue
