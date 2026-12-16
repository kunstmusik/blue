#include "MixerRevisionProtocol.h"

#include <array>
#include <cmath>
#include <cstring>

namespace blue {
namespace {

class Reader {
public:
  explicit Reader(std::string_view bytes) : bytes_(bytes) {}

  template <typename T> bool integer(T &result) {
    if (bytes_.size() < sizeof(T))
      return false;
    uint64_t value = 0;
    for (size_t byte = 0; byte < sizeof(T); ++byte)
      value |= uint64_t{static_cast<uint8_t>(bytes_[byte])} << (8 * byte);
    result = static_cast<T>(value);
    bytes_.remove_prefix(sizeof(T));
    return true;
  }

  bool fence(MixerRevisionFence &result, bool allowStatusLookup) {
    uint16_t length = 0;
    if (!integer(length) || length > MixerMaxDocumentBytes || bytes_.size() < length ||
        !isMixerProtocolName(bytes_.substr(0, length)))
      return false;
    result.documentId = bytes_.substr(0, length);
    bytes_.remove_prefix(length);
    return integer(result.engineGeneration) && result.engineGeneration != 0 &&
           integer(result.requestId) && integer(result.baseRevision) &&
           integer(result.desiredRevision) &&
           (result.requestId != 0 ||
            (allowStatusLookup && result.baseRevision == 0 && result.desiredRevision == 0));
  }

  bool string(size_t length, std::string &result) {
    if (length == 0 || length > bytes_.size() || bytes_.substr(0, length).find('\0') != std::string_view::npos)
      return false;
    result = bytes_.substr(0, length);
    bytes_.remove_prefix(length);
    return true;
  }

  bool portName(std::string &name) {
    uint16_t length = 0;
    return integer(length) && length <= MixerMaxPortBytes && string(length, name) &&
           isMixerProtocolName(name);
  }

  bool portString(std::string &value) {
    uint16_t length = 0;
    if (!integer(length) || length > MixerMaxStringBytes)
      return false;
    if (length == 0) {
      value.clear();
      return true;
    }
    return string(length, value);
  }

  bool floating(double &value) {
    uint64_t bits = 0;
    if (!integer(bits))
      return false;
    std::memcpy(&value, &bits, sizeof(value));
    return std::isfinite(value);
  }

  bool empty() const { return bytes_.empty(); }

private:
  std::string_view bytes_;
};

template <typename T> void append(std::string &bytes, T value) {
  for (size_t byte = 0; byte < sizeof(T); ++byte)
    bytes.push_back(static_cast<char>((value >> (8 * byte)) & 0xff));
}

} // namespace

bool MixerRevisionFence::operator==(const MixerRevisionFence &other) const noexcept {
  return documentId == other.documentId && engineGeneration == other.engineGeneration &&
         requestId == other.requestId && baseRevision == other.baseRevision &&
         desiredRevision == other.desiredRevision;
}

bool isMixerProtocolName(std::string_view name) {
  if (name.empty() || name.size() > MixerMaxDocumentBytes)
    return false;
  for (const auto c : name) {
    if (!((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') ||
          (c >= '0' && c <= '9') || c == '_' || c == '.' || c == ':' || c == '-'))
      return false;
  }
  return true;
}

bool parseMixerFence(std::string_view bytes, MixerRevisionFence &fence, bool allowStatusLookup) {
  Reader reader(bytes);
  return reader.fence(fence, allowStatusLookup) && reader.empty();
}

bool parseMixerCandidate(std::string_view bytes, MixerRevisionCandidate &candidate) {
  Reader reader(bytes);
  uint16_t sites = 0;
  if (!reader.fence(candidate.fence, false) || !reader.integer(sites) || sites > MixerMaxSites)
    return false;
  candidate.chains.resize(sites);
  size_t entries = 0;
  std::array<bool, MixerMaxEntries> seen{};
  for (auto &chain : candidate.chains) {
    uint16_t count = 0;
    if (!reader.integer(count) || entries + count > MixerMaxEntries)
      return false;
    entries += count;
    chain.resize(count);
    for (auto &entry : chain) {
      if (!reader.integer(entry))
        return false;
      const auto token = static_cast<uint16_t>(entry & ~MixerBypassFlag);
      if (token >= seen.size() || seen[token] || (entry != token && token >= MixerSendOffset))
        return false;
      seen[token] = true;
    }
  }
  candidate.cold.clear();
  candidate.reportColdFailure = false;
  if (reader.empty())
    return true;
  uint8_t count = 0;
  if (!reader.integer(count) || count == 0 || count > MixerMaxColdStages)
    return false;
  std::array<bool, MixerSendOffset> staged{};
  candidate.cold.resize(count);
  for (auto &effect : candidate.cold) {
    uint8_t stereo = 0;
    uint16_t nameLength = 0;
    uint32_t sourceLength = 0;
    if (!reader.integer(effect.slot) || effect.slot >= staged.size() || staged[effect.slot] ||
        !seen[effect.slot] || !reader.integer(stereo) || stereo > 1 ||
        !reader.integer(nameLength) || nameLength > MixerMaxDocumentBytes ||
        !reader.string(nameLength, effect.opcode) || !isMixerProtocolName(effect.opcode) ||
        !reader.integer(sourceLength) || sourceLength > MixerMaxColdSourceBytes ||
        !reader.string(sourceLength, effect.definition))
      return false;
    staged[effect.slot] = true;
    effect.stereo = stereo != 0;
    uint16_t numericCount = 0, stringCount = 0;
    if (!reader.integer(numericCount) || numericCount > MixerMaxNumericPorts)
      return false;
    effect.numeric.resize(numericCount);
    for (auto &[name, initial] : effect.numeric) {
      if (!reader.portName(name) || !reader.floating(initial))
        return false;
    }
    if (!reader.integer(stringCount) || stringCount > MixerMaxStringPorts)
      return false;
    effect.strings.resize(stringCount);
    for (auto &[name, initial] : effect.strings) {
      if (!reader.portName(name) || !reader.portString(initial))
        return false;
    }
  }
  if (reader.empty())
    return true;
  uint8_t reportColdFailure = 0;
  if (!reader.integer(reportColdFailure) || (reportColdFailure != 1 && reportColdFailure != 3) ||
      !reader.empty())
    return false;
  candidate.reportColdFailure = true;
  candidate.reportCapacityReason = (reportColdFailure & 2) != 0;
  return true;
}

bool parseMixerScopedWrite(std::string_view bytes, MixerScopedWrite &write, bool string) {
  Reader reader(bytes);
  write.string = string;
  return reader.fence(write.fence, false) && reader.integer(write.slot) &&
         write.slot < MixerSendOffset && reader.portName(write.channel) &&
         (string ? reader.portString(write.text) : reader.floating(write.number)) &&
         reader.empty();
}

std::string serializeMixerReceipt(const MixerRevisionReceipt &receipt) {
  std::string bytes;
  append(bytes, static_cast<uint8_t>(receipt.outcome));
  append(bytes, receipt.engineGeneration);
  append(bytes, receipt.audibleRevision);
  append(bytes, receipt.requestId);
  append(bytes, receipt.desiredRevision);
  append(bytes, receipt.sampleFrame);
  // Only a Prepare that opted in uses the otherwise unused terminal order field.
  if (receipt.outcome == MixerOutcome::Applied)
    append(bytes, receipt.order);
  else
    append(bytes, (uint32_t(receipt.capacityReason) << 16) |
                  (receipt.failedColdSlot ? uint32_t(*receipt.failedColdSlot) + 1 : 0u));
  const auto detail = std::string_view(receipt.detail).substr(0, MixerMaxDetailBytes);
  append(bytes, static_cast<uint16_t>(detail.size()));
  bytes += detail;
  return bytes;
}

std::string serializeMixerStatus(const MixerRevisionStatus &status) {
  std::string bytes;
  append(bytes, status.flags);
  append(bytes, status.engineGeneration);
  append(bytes, status.audibleRevision);
  append(bytes, MixerMaxSites);
  append(bytes, MixerMaxEntries);
  append(bytes, MixerMaxReceipts);
  if (status.flags & (MixerCold | MixerResourceStatus)) {
    append(bytes, status.currentFrame);
    append(bytes, status.sampleRate);
    append(bytes, status.coldOwned);
    append(bytes, status.coldReserved);
    append(bytes, status.draining);
  }
  if (status.flags & MixerOwnerStatus) {
    append(bytes, status.activeOwners);
    append(bytes, status.highWater);
    append(bytes, status.residentOwners);
    append(bytes, status.released);
    append(bytes, static_cast<uint16_t>(status.documentId.size()));
    bytes += status.documentId;
    append(bytes, status.lastApplied.requestId);
    append(bytes, status.lastApplied.desiredRevision);
    append(bytes, status.lastApplied.sampleFrame);
    append(bytes, status.lastApplied.order);
    append(bytes, static_cast<uint16_t>(status.activeChains.size()));
    for (const auto &chain : status.activeChains) {
      append(bytes, static_cast<uint16_t>(chain.size()));
      for (const auto token : chain)
        append(bytes, token);
    }
    if (status.compileBudget.maxCompilerPrograms != 0) {
      append(bytes, status.compileBudget.compilerProgramsUsed);
      append(bytes, status.compileBudget.maxCompilerPrograms);
      append(bytes, status.compileBudget.compiledSourceBytes);
      append(bytes, status.compileBudget.maxCompiledSourceBytes);
    }
  }
  return bytes;
}

} // namespace blue
