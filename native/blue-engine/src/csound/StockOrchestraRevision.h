#pragma once

#include "CsoundTypes.h"
#include "LiveSourceCompiler.h"
#include "RuntimeScorePrivate.h"
#include "../engine/OrchestraRevisionPublication.h"

#include <memory>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace blue {

inline constexpr std::string_view OrchestraVoicePrefix =
    "iBlueSharedTarget = p1\niBlueSharedClock = p2\niBlueSharedDuration = p3\n"
    "p1, p2, p3 blueOrchestraVoice iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n";
inline constexpr std::string_view OrchestraVoiceSuffix =
    "p1, p2, p3 blueOrchestraTime iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n";

struct OrchestraTargetBinding {
  uint32_t target;
  uint32_t address;
  uint32_t last;
  std::vector<std::string> mixerRoute;
  bool pinned = false;
  bool dormant = false;
  bool editable() const noexcept { return last > address; }
};

class StockOrchestraRevision {
public:
  enum class Declaration { Absent, Invalid, Valid };
  static Declaration readStartup(std::string &orchestra, std::unique_ptr<StockOrchestraRevision> &plan);
  ~StockOrchestraRevision();

  const OrchestraTargetBinding *binding(uint32_t target) const noexcept;
  bool confirm(csound::CSOUND *cs);
  bool ready() const noexcept { return ready_; }
  uint32_t mixerAddress() const noexcept { return mixerAddress_; }
  size_t bindingCount() const noexcept { return count_; }
  bool occupies(uint32_t address) const noexcept;
  void setClockOrigin(uint64_t frame) noexcept { clockOriginFrames_ = frame; }
  uint64_t clockOrigin() const noexcept { return clockOriginFrames_; }
  bool hasStartupHelpers() const noexcept { return !helpers_.empty(); }
  void startHelpers(csound::CSOUND *cs) noexcept;
  void acknowledgeHelperStartup(uint32_t address) noexcept;
  bool finishHelperStartup() noexcept;
  OrchestraPreparation prepare(csound::CSOUND *cs, const OrchestraRevisionRequest &intent,
      const LiveSourceCompiler &compile = {});
  std::optional<RuntimeScorePrivateBindings> preparePrivate(csound::CSOUND *cs, SharedPrivateBundle bundle,
                                                            const LiveSourceCompiler &compile = {});
  std::optional<std::vector<RuntimeScorePrivateControlWrite>> preparePrivateControlWrites(
      const RuntimeScorePrivateBindings &bindings, const std::vector<SharedPrivateValue> &authored = {});
  void releaseReservation(uint32_t address, bool quarantine) noexcept;
  void reportBudget(OrchestraRevisionReceipt &status) const noexcept;

  // Only the performer changes current dispatch and leases. The compiler reads
  // the published lease counts, and never touches a current or leased template.
  double dispatchP1(double authoredP1) const noexcept;
  bool captureInputBinding(double authoredP1, double &dispatch, uint64_t &revision) const noexcept;
  bool admitsP1(double authoredP1) const noexcept;
  // Preparing events remember the last owner at a site, or the bootstrap
  // owner of a reserved site that has yet to sound.
  uint64_t bindingOwner(double authoredP1) const noexcept;
  bool acceptsOwner(double authoredP1, uint64_t ownerKey) const noexcept;
  uint64_t bindingEpoch() const noexcept { return bindingEpoch_.load(std::memory_order_acquire); }
  bool adoptOwnerChange(const OrchestraRevisionPublication::Claim &claim, double lowestPossibleP1) noexcept;
  // Return the failing edit token only for an adopted body replacement that
  // can restore its pinned predecessor without moving a surviving voice.
  uint64_t recoverInitializationFailure(double authoredP1, double dispatchedP1) noexcept;
  void hold(double authoredP1, double dispatchedP1) noexcept;
  void retire(double authoredP1, double dispatchedP1) noexcept;
  void holdPrivate(uint32_t bank, uint32_t address) noexcept;
  void retirePrivate(uint32_t bank, uint32_t address) noexcept;
  std::vector<RuntimeScorePrivateRebinding> preparePrivateRebindings(
      const RuntimeScorePrivateBindings &bindings);
  bool canUse(uint32_t target, uint32_t address, double lowestPossibleP1) const noexcept;
  bool canAdopt(uint32_t target, uint32_t address, double lowestPossibleP1) noexcept;

private:
  struct Target;
  struct StartupDependencies;
  explicit StockOrchestraRevision(std::vector<OrchestraTargetBinding> bindings, uint32_t mixerAddress,
                                   std::vector<uint32_t> helpers, std::vector<std::string> coldHelpers,
                                   std::unordered_set<std::string> declaredOpcodes);
  Target *find(uint32_t target) const noexcept;
  std::unique_ptr<Target[]> targets_;
  size_t count_ = 0;
  uint32_t mixerAddress_ = 0;
  std::vector<uint32_t> helpers_;
  std::vector<uint8_t> helperReady_;
  bool helperStartupArmed_ = false; // Performer only.
  std::vector<std::string> coldHelpers_;
  std::unordered_set<std::string> declaredOpcodes_;
  std::unique_ptr<StartupDependencies> dependencies_;
  std::vector<std::weak_ptr<const RuntimeScorePrivateVoice>> privateVoices_; // Compiler lock only.
  std::atomic<uint32_t> programs_{0}, bytes_{0};
  std::atomic<uint32_t> reserved_{0};
  std::atomic<uint64_t> bindingEpoch_{0};
  bool ready_ = false;
  uint64_t clockOriginFrames_ = 0; // Performance thread only.
};

} // namespace blue
