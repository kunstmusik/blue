#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

namespace blue {

constexpr uint16_t MixerMaxSites = 512;
constexpr uint16_t MixerSendOffset = 1024;
// v2 keeps bypassed processors in their authored chain with paused DSP state.
constexpr uint16_t MixerBypassFlag = 0x8000;
constexpr uint16_t MixerMaxEntries = 2048;
constexpr uint16_t MixerMaxReceipts = 128;
constexpr size_t MixerMaxDocumentBytes = 128;
constexpr size_t MixerMaxDetailBytes = 1024;
constexpr uint8_t MixerMaxColdStages = 16;
constexpr uint32_t MixerMaxColdSourceBytes = 65'536;
constexpr uint16_t MixerMaxNumericPorts = 128;
constexpr uint16_t MixerMaxStringPorts = 64;
constexpr uint16_t MixerMaxPortBytes = 63;
constexpr uint16_t MixerMaxStringBytes = 4096;

enum class MixerOutcome : uint8_t {
  Unknown, Prepared, Pending, Applied, Cancelled, StaleBase,
  Unsupported, Failed, Capacity, SessionEnded
};

enum class MixerCapacityReason : uint8_t { None, ProcessorSlots, CompilerBudget };

enum MixerStatusFlag : uint8_t {
  MixerConfigured = 1,
  MixerReady = 2,
  MixerTails = 4,
  MixerCold = 8,
  MixerColdControls = 16,
  MixerResourceStatus = 32,
  MixerOwnerStatus = 64,
  MixerScopedControls = 128
};

struct MixerRevisionFence {
  std::string documentId;
  uint64_t engineGeneration = 0;
  uint64_t requestId = 0;
  uint64_t baseRevision = 0;
  uint64_t desiredRevision = 0;

  bool operator==(const MixerRevisionFence &other) const noexcept;
};

using MixerChains = std::vector<std::vector<uint16_t>>;

struct MixerColdDescriptor {
  uint16_t slot = 0;
  bool stereo = false;
  std::string opcode;
  std::string definition;
  std::vector<std::pair<std::string, double>> numeric;
  std::vector<std::pair<std::string, std::string>> strings;
};

struct MixerRevisionCandidate {
  MixerRevisionFence fence;
  MixerChains chains;
  std::vector<MixerColdDescriptor> cold;
  bool reportColdFailure = false;
  bool reportCapacityReason = false;
};

struct MixerRevisionReceipt {
  MixerOutcome outcome = MixerOutcome::Unknown;
  uint64_t engineGeneration = 0;
  uint64_t audibleRevision = 0;
  uint64_t requestId = 0;
  uint64_t desiredRevision = 0;
  uint64_t sampleFrame = 0;
  uint32_t order = 0;
  std::string detail;
  std::optional<uint16_t> failedColdSlot;
  MixerCapacityReason capacityReason = MixerCapacityReason::None;
};

struct MixerScopedWrite {
  MixerRevisionFence fence;
  uint16_t slot = 0;
  std::string channel;
  bool string = false;
  std::string text;
  double number = 0;
};

struct MixerCompileBudget {
  uint32_t compilerProgramsUsed = 0;
  uint32_t maxCompilerPrograms = 0;
  uint32_t compiledSourceBytes = 0;
  uint32_t maxCompiledSourceBytes = 0;
};

struct MixerRevisionStatus {
  uint8_t flags = 0;
  uint64_t engineGeneration = 0;
  uint64_t audibleRevision = 0;
  uint64_t currentFrame = 0;
  uint32_t sampleRate = 0;
  uint16_t coldOwned = 0;
  uint16_t coldReserved = 0;
  uint16_t draining = 0;
  uint16_t activeOwners = 0;
  uint16_t highWater = 0;
  uint16_t residentOwners = 0;
  uint64_t released = 0;
  std::string documentId;
  MixerRevisionReceipt lastApplied;
  MixerChains activeChains;
  MixerCompileBudget compileBudget;
};

bool isMixerProtocolName(std::string_view name);
bool parseMixerFence(std::string_view bytes, MixerRevisionFence &fence,
                     bool allowStatusLookup = false);
bool parseMixerCandidate(std::string_view bytes, MixerRevisionCandidate &candidate);
bool parseMixerScopedWrite(std::string_view bytes, MixerScopedWrite &write, bool string);
std::string serializeMixerReceipt(const MixerRevisionReceipt &receipt);
std::string serializeMixerStatus(const MixerRevisionStatus &status);

} // namespace blue
