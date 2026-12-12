#pragma once

#include "CsoundTypes.h"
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
  std::string left, right;
  bool pinned = false;
  bool editable() const noexcept { return last > address; }
};

class StockOrchestraRevision {
public:
  enum class Declaration { Absent, Invalid, Valid };
  static Declaration readStartup(std::string &orchestra, std::unique_ptr<StockOrchestraRevision> &plan);
  ~StockOrchestraRevision();

  const OrchestraTargetBinding *binding(uint32_t target) const noexcept;
  bool confirm(csound::CSOUND *cs) noexcept;
  bool ready() const noexcept { return ready_; }
  uint32_t mixerAddress() const noexcept { return mixerAddress_; }
  size_t bindingCount() const noexcept { return count_; }
  bool occupies(uint32_t address) const noexcept;
  void setClockOrigin(uint64_t frame) noexcept { clockOriginFrames_ = frame; }
  uint64_t clockOrigin() const noexcept { return clockOriginFrames_; }
  bool hasStartupHelpers() const noexcept { return !helpers_.empty(); }
  int32_t startHelpers(csound::CSOUND *cs) const noexcept;
  bool helpersStartedWithoutError(csound::CSOUND *cs, int32_t previousErrors) const noexcept;
  OrchestraPreparation prepare(csound::CSOUND *cs, const OrchestraRevisionRequest &intent);
  void releaseReservation(uint32_t address, bool quarantine) noexcept;
  void reportBudget(OrchestraRevisionReceipt &status) const noexcept;

  // Only the performer changes current dispatch and leases. The compiler reads
  // the published lease counts, and never touches a current or leased template.
  double dispatchP1(double authoredP1) const noexcept;
  bool admitsP1(double authoredP1) const noexcept;
  void hold(double authoredP1, double dispatchedP1) noexcept;
  void retire(double authoredP1, double dispatchedP1) noexcept;
  bool canUse(uint32_t target, uint32_t address, double lowestPossibleP1) const noexcept;
  bool canAdopt(uint32_t target, uint32_t address, double lowestPossibleP1) noexcept;

private:
  struct Target;
  explicit StockOrchestraRevision(std::vector<OrchestraTargetBinding> bindings, uint32_t mixerAddress,
                                   std::vector<uint32_t> helpers, std::vector<std::string> coldHelpers,
                                   std::unordered_set<std::string> declaredOpcodes);
  Target *find(uint32_t target) const noexcept;
  std::unique_ptr<Target[]> targets_;
  size_t count_ = 0;
  uint32_t mixerAddress_ = 0;
  std::vector<uint32_t> helpers_;
  std::vector<std::string> coldHelpers_;
  std::unordered_set<std::string> declaredOpcodes_;
  std::atomic<uint32_t> programs_{0}, bytes_{0};
  std::atomic<uint32_t> reserved_{0};
  bool ready_ = false;
  uint64_t clockOriginFrames_ = 0; // Performance thread only.
};

bool liveOrchestraQualificationEnabled() noexcept;

} // namespace blue
