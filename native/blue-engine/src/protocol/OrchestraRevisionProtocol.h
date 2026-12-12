#pragma once

#include "Protocol.h"
#include <cstdint>
#include <string>

namespace blue {

constexpr uint32_t OrchestraMaxSourceBytes = 65536;
constexpr uint32_t OrchestraMaxDetailBytes = 1024;
constexpr uint32_t OrchestraMaxPrograms = 1024;
constexpr uint32_t OrchestraMaxCompiledBytes = 16 * 1024 * 1024;
constexpr uint32_t OrchestraMaxReceipts = 128;

enum class OrchestraOutcome : uint8_t {
  Pending, Ready, Submitted, Applied, Unchanged, Cancelled, Superseded, Stale,
  Invalid, Unsupported, Capacity, CompileFailure, PreparationFailure, SessionEnded, Fault, Gap
};

struct OrchestraRevisionRequest {
  uint64_t sessionId = 0, generation = 0;
  uint64_t requestId = 0, desiredRevision = 0, baseRevision = 0;
  uint64_t scoreRevision = 0, mixerRevision = 0;
  uint64_t ownerKey = 0, definition = 0, route = 0;
  uint32_t target = 0;
  std::string source;
};

struct OrchestraRevisionReceipt {
  uint64_t sessionId = 0, generation = 0, requestId = 0, appliedRevision = 0, frame = 0;
  uint64_t scoreRevision = 0, mixerRevision = 0;
  uint32_t order = 0, active = 0, draining = 0, available = 0, programs = 0, sourceBytes = 0;
  OrchestraOutcome outcome = OrchestraOutcome::Invalid;
  std::string detail;
};

bool decodeOrchestraRevision(Command command, const std::string &payload,
                             OrchestraRevisionRequest &request, std::string &error);
std::string encodeOrchestraRevision(const OrchestraRevisionReceipt &receipt);

} // namespace blue
