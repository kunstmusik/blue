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
  if (prepare ? (payload.size() <= header || payload.size() > header + OrchestraMaxSourceBytes)
              : payload.size() != (status ? prefix : fence))
    return false;
  if (payload[0] != 1) return false;

  OrchestraRevisionRequest parsed;
  size_t offset = 1;
  const auto next = [&] { return readLE<uint64_t>(payload, offset); };
  parsed.sessionId = next();
  parsed.generation = next();
  error = "Invalid live Orchestra owner or revision";
  if (!parsed.sessionId || !parsed.generation) return false;
  if (!status) {
    parsed.requestId = next();
    parsed.desiredRevision = next();
    parsed.baseRevision = next();
    parsed.scoreRevision = next();
    parsed.mixerRevision = next();
    if (!parsed.requestId || !parsed.scoreRevision || parsed.desiredRevision <= parsed.baseRevision)
      return false;
  }
  if (prepare) {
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
  std::string bytes(1, '\1');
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
  return bytes;
}

} // namespace blue
