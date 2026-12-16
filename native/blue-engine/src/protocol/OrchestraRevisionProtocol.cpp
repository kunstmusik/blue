#include "OrchestraRevisionProtocol.h"
#include "RuntimeScoreProtocol.h"

#include <utility>

namespace blue {
namespace {
template <typename T> T readLE(const std::string &s, size_t &offset) {
  T value = 0;
  for (size_t i = 0; i < sizeof(T); ++i)
    value |= static_cast<T>(static_cast<uint8_t>(s[offset++])) << (8 * i);
  return value;
}

template <typename T> void appendLE(std::string &s, T value) {
  for (size_t i = 0; i < sizeof(T); ++i)
    s.push_back(static_cast<char>((value >> (8 * i)) & 0xff));
}
} // namespace

bool decodeOrchestraRevision(Command command, const std::string &payload,
                             OrchestraRevisionRequest &request, std::string &error) {
  constexpr size_t prefix = 17, fence = prefix + 40, header = fence + 32;
  const bool status = command == Command::ORCHESTRA_REVISION_STATUS;
  const bool prepare = command == Command::ORCHESTRA_REVISION_PREPARE;
  error = "Invalid live Orchestra command or length";
  if (command < Command::ORCHESTRA_REVISION_STATUS || command > Command::ORCHESTRA_REVISION_INSPECT)
    return false;
  if (payload.empty()) return false;
  const bool structural = prepare && payload[0] == 2;
  const bool failureStatus = status && payload[0] == 2;
  if (structural) {
    // Count, at most one 13-byte withdrawal and one install (41 + source).
    if (payload.size() < fence + 1 + 13 ||
        payload.size() > fence + 1 + 13 + 41 + OrchestraMaxCompiledBytes)
      return false;
  } else if (failureStatus) {
    if (payload.size() != prefix + 8) return false;
  } else if (payload[0] != 1 ||
             (prepare ? (payload.size() <= header || payload.size() > header + OrchestraMaxCompiledBytes)
                      : payload.size() != (status ? prefix : fence))) return false;

  OrchestraRevisionRequest parsed;
  size_t offset = 1;
  const auto next = [&] { return readLE<uint64_t>(payload, offset); };
  parsed.sessionId = next();
  parsed.generation = next();
  error = "Invalid live Orchestra owner or revision";
  if (!parsed.sessionId || !parsed.generation) return false;
  if (failureStatus) parsed.initializationAfter = next();
  if (!status) {
    parsed.requestId = next();
    parsed.desiredRevision = next();
    parsed.baseRevision = next();
    parsed.scoreRevision = next();
    parsed.mixerRevision = next();
    if (!parsed.requestId || !parsed.scoreRevision || parsed.desiredRevision <= parsed.baseRevision)
      return false;
  }
  if (structural) {
    error = "Invalid live Orchestra owner operation";
    const auto count = static_cast<uint8_t>(payload[offset++]);
    if (count < 1 || count > 2) return false;
    for (uint8_t row = 0; row < count; ++row) {
      OrchestraRevisionOperation operation;
      if (payload.size() - offset < 13) return false;
      const auto kind = static_cast<uint8_t>(payload[offset++]);
      if (kind > static_cast<uint8_t>(OrchestraOperationKind::Withdraw)) return false;
      operation.kind = static_cast<OrchestraOperationKind>(kind);
      operation.target = readLE<uint32_t>(payload, offset);
      operation.ownerKey = next();
      if (operation.kind == OrchestraOperationKind::Install) {
        if (payload.size() - offset < 28) return false;
        operation.expectedOwnerKey = next();
        operation.definition = next();
        operation.route = next();
        const auto length = readLE<uint32_t>(payload, offset);
        if (!length || length > OrchestraMaxCompiledBytes || length > payload.size() - offset)
          return false;
        operation.source.assign(payload, offset, length);
        if (operation.source.find('\0') != std::string::npos || !isValidUtf8(operation.source))
          return false;
        offset += length;
      }
      parsed.operations.push_back(std::move(operation));
    }
    if (offset != payload.size() || !validOrchestraOperations(parsed.operations)) return false;
  } else if (prepare) {
    parsed.ownerKey = next();
    parsed.definition = next();
    parsed.route = next();
    parsed.target = readLE<uint32_t>(payload, offset);
    const auto length = readLE<uint32_t>(payload, offset);
    error = "Invalid live Orchestra target, route or body";
    if (!parsed.definition || !parsed.target || parsed.target > 32767 ||
        parsed.ownerKey != parsed.target || parsed.route != parsed.target ||
        length != payload.size() - offset || payload.find('\0', offset) != std::string::npos)
      return false;
    parsed.source.assign(payload, offset, length);
    if (!isValidUtf8(parsed.source)) return false;
  }
  error.clear();
  request = std::move(parsed);
  return true;
}

std::string encodeOrchestraRevision(const OrchestraRevisionReceipt &r) {
  std::string bytes(1, r.includesInitializationFailure ? '\2' : '\1');
  for (const auto field : {r.sessionId, r.generation, r.requestId, r.appliedRevision,
                           r.frame, r.scoreRevision, r.mixerRevision})
    appendLE(bytes, field);
  for (const auto field : {r.order, r.active, r.draining, r.available, r.programs, r.sourceBytes})
    appendLE(bytes, field);
  bytes.push_back(static_cast<char>(r.outcome));
  const bool valid = r.detail.size() <= OrchestraMaxDetailBytes &&
                     r.detail.find('\0') == std::string::npos && isValidUtf8(r.detail);
  const std::string detail = valid ? r.detail : "See Csound output for the diagnostic.";
  appendLE(bytes, static_cast<uint32_t>(detail.size()));
  bytes += detail;
  if (r.includesInitializationFailure) {
    bytes.push_back(r.initializationFailure ? '\1' : '\0');
    if (r.initializationFailure) {
      const auto &failure = *r.initializationFailure;
      appendLE(bytes, failure.sequence);
      appendLE(bytes, failure.requestId);
      appendLE(bytes, failure.frame);
      appendLE(bytes, failure.target);
    }
  }
  return bytes;
}

} // namespace blue
