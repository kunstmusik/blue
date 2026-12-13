#pragma once

#include "Protocol.h"
#include <cstdint>
#include <string>
#include <optional>
#include <vector>

namespace blue {

constexpr uint32_t OrchestraMaxDetailBytes = 1024;
constexpr uint32_t OrchestraMaxPrograms = 1024;
// The complete compiler input for one revision must fit the session budget.
// Use the same ceiling before allocating or copying an incoming source body.
constexpr uint32_t OrchestraMaxCompiledBytes = 16 * 1024 * 1024;
constexpr uint32_t OrchestraMaxReceipts = 128;

enum class OrchestraOutcome : uint8_t {
  Pending, Ready, Submitted, Applied, Unchanged, Cancelled, Superseded, Stale,
  Invalid, Unsupported, Capacity, CompileFailure, PreparationFailure, SessionEnded, Fault, Gap
};

enum class OrchestraOperationKind : uint8_t { Install, Withdraw };

struct OrchestraRevisionOperation {
  OrchestraOperationKind kind = OrchestraOperationKind::Install;
  uint32_t target = 0;
  uint64_t ownerKey = 0, expectedOwnerKey = 0, definition = 0, route = 0;
  std::string source;

  bool operator==(const OrchestraRevisionOperation &other) const noexcept {
    return kind == other.kind && target == other.target && ownerKey == other.ownerKey &&
        expectedOwnerKey == other.expectedOwnerKey && definition == other.definition &&
        route == other.route && source == other.source;
  }
};

struct OrchestraRevisionRequest {
  uint64_t sessionId = 0, generation = 0;
  uint64_t requestId = 0, desiredRevision = 0, baseRevision = 0;
  uint64_t scoreRevision = 0, mixerRevision = 0;
  uint64_t ownerKey = 0, definition = 0, route = 0;
  uint32_t target = 0;
  std::string source;
  std::vector<OrchestraRevisionOperation> operations;
  std::optional<uint64_t> initializationAfter;
};

// One install, one withdrawal, or a withdrawal and install of the same owner.
inline bool validOrchestraOperations(const std::vector<OrchestraRevisionOperation> &operations) noexcept {
  using Kind = OrchestraOperationKind;
  if (operations.empty() || operations.size() > 2) return false;
  if (operations.size() == 2) {
    const auto &from = operations[0], &to = operations[1];
    if (from.kind != Kind::Withdraw || to.kind != Kind::Install ||
        from.ownerKey != to.ownerKey || from.target == to.target || to.expectedOwnerKey != 0)
      return false;
  }
  for (const auto &operation : operations) {
    if (operation.target == 0 || operation.target > 32767 || operation.ownerKey == 0)
      return false;
    if (operation.kind == Kind::Install) {
      if (operation.route != operation.target || operation.definition == 0 ||
          operation.source.empty() || operation.source.size() > OrchestraMaxCompiledBytes)
        return false;
    } else if (operation.kind != Kind::Withdraw || operation.expectedOwnerKey || operation.definition ||
               operation.route || !operation.source.empty()) return false;
  }
  return true;
}

struct OrchestraInitializationFailure {
  uint64_t sequence = 0, requestId = 0, frame = 0;
  uint32_t target = 0;
};

struct OrchestraRevisionReceipt {
  uint64_t sessionId = 0, generation = 0, requestId = 0, appliedRevision = 0, frame = 0;
  uint64_t scoreRevision = 0, mixerRevision = 0;
  uint32_t order = 0, active = 0, draining = 0, available = 0, programs = 0, sourceBytes = 0;
  OrchestraOutcome outcome = OrchestraOutcome::Invalid;
  std::string detail;
  bool includesInitializationFailure = false;
  std::optional<OrchestraInitializationFailure> initializationFailure;
};

bool decodeOrchestraRevision(Command command, const std::string &payload,
                             OrchestraRevisionRequest &request, std::string &error);
std::string encodeOrchestraRevision(const OrchestraRevisionReceipt &receipt);

} // namespace blue
