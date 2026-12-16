#include "MixerRoutingProtocol.h"

#include <array>
#include <cmath>
#include <cstring>
#include <limits>

namespace blue {
namespace {

class Reader {
public:
  explicit Reader(std::string_view bytes) : bytes_(bytes) {}

  template <typename T> bool integer(T &result) {
    if (bytes_.size() < sizeof(T))
      return false;
    uint64_t value = 0;
    for (size_t index = 0; index < sizeof(T); ++index)
      value |= uint64_t{static_cast<uint8_t>(bytes_[index])} << (8 * index);
    result = static_cast<T>(value);
    bytes_.remove_prefix(sizeof(T));
    return true;
  }

  bool floating(double &result) {
    uint64_t bits = 0;
    if (!integer(bits))
      return false;
    std::memcpy(&result, &bits, sizeof(result));
    return true;
  }

  bool read(size_t size, std::string_view &result) {
    if (size > bytes_.size())
      return false;
    result = bytes_.substr(0, size);
    bytes_.remove_prefix(size);
    return true;
  }

  size_t size() const noexcept { return bytes_.size(); }

private:
  std::string_view bytes_;
};

template <typename T> void append(std::string &bytes, T value) {
  for (size_t index = 0; index < sizeof(T); ++index)
    bytes.push_back(static_cast<char>((value >> (8 * index)) & 0xff));
}

void appendDouble(std::string &bytes, double value) {
  uint64_t bits = 0;
  std::memcpy(&bits, &value, sizeof(bits));
  append(bytes, bits);
}

bool unit(double value) noexcept { return value >= 0 && value <= 1; }
bool pan(double value) noexcept { return value >= -1 && value <= 1; }

bool parseGraph(Reader &reader, MixerRouteGraph &graph) {
  uint16_t count = 0;
  constexpr size_t stripBytes = 2 + 1 + 2 + 8 + 8 * 3;
  constexpr size_t sendBytes = 2 + 8 + 2 + 1 + 8 * 2;
  if (!reader.integer(count) || count == 0 || count > MixerMaxStrips ||
      count > reader.size() / stripBytes)
    return false;
  std::array<bool, MixerMaxStrips> stripSeen{};
  graph.strips.reserve(count);
  for (uint16_t ordinal = 0; ordinal < count; ++ordinal) {
    MixerRouteStrip strip;
    uint8_t role = 0;
    if (!reader.integer(strip.slot) || strip.slot >= MixerMaxStrips || stripSeen[strip.slot] ||
        !reader.integer(role) || role > static_cast<uint8_t>(MixerRouteRole::Master) ||
        !reader.integer(strip.output) ||
        (strip.output >= MixerMaxStrips && strip.output != MixerNoDestination) ||
        !reader.integer(strip.incarnation) || strip.incarnation == 0 ||
        !reader.floating(strip.levelDb) || !validMixerRouteLevel(strip.levelDb) ||
        !reader.floating(strip.pan) || !pan(strip.pan) ||
        !reader.floating(strip.gate) || !unit(strip.gate))
      return false;
    strip.role = static_cast<MixerRouteRole>(role);
    stripSeen[strip.slot] = true;
    graph.strips.push_back(strip);
  }

  if (!reader.integer(count) || count > MixerSendOffset || reader.size() != count * sendBytes)
    return false;
  std::array<bool, MixerSendOffset> sendSeen{};
  graph.sends.reserve(count);
  for (uint16_t ordinal = 0; ordinal < count; ++ordinal) {
    MixerRouteSend send;
    uint8_t enabled = 0;
    if (!reader.integer(send.token) || send.token < MixerSendOffset || send.token >= MixerMaxEntries ||
        sendSeen[send.token - MixerSendOffset] ||
        !reader.integer(send.incarnation) || send.incarnation == 0 ||
        !reader.integer(send.destination) || send.destination >= MixerMaxStrips ||
        !reader.integer(enabled) || enabled > 1 ||
        !reader.floating(send.amount) || !unit(send.amount) ||
        !reader.floating(send.gate) || !unit(send.gate))
      return false;
    send.enabled = enabled != 0;
    sendSeen[send.token - MixerSendOffset] = true;
    graph.sends.push_back(send);
  }
  return true;
}

void appendGraph(std::string &bytes, const MixerRouteGraph &graph) {
  append(bytes, static_cast<uint16_t>(graph.strips.size()));
  for (const auto &strip : graph.strips) {
    append(bytes, strip.slot);
    append(bytes, static_cast<uint8_t>(strip.role));
    append(bytes, strip.output);
    append(bytes, strip.incarnation);
    appendDouble(bytes, strip.levelDb);
    appendDouble(bytes, strip.pan);
    appendDouble(bytes, strip.gate);
  }
  append(bytes, static_cast<uint16_t>(graph.sends.size()));
  for (const auto &send : graph.sends) {
    append(bytes, send.token);
    append(bytes, send.incarnation);
    append(bytes, send.destination);
    append(bytes, static_cast<uint8_t>(send.enabled));
    appendDouble(bytes, send.amount);
    appendDouble(bytes, send.gate);
  }
}

} // namespace

bool validMixerRouteLevel(double value) noexcept {
  // -infinity is the exact zero-gain fader position.
  constexpr auto largestGain = std::numeric_limits<double>::max();
  const auto largestDb = 20 * std::log10(largestGain);
  return (std::isfinite(value) && value < largestDb) ||
      value == -std::numeric_limits<double>::infinity();
}

bool parseMixerRoutingCandidate(std::string_view bytes, MixerRoutingCandidate &candidate) {
  Reader reader(bytes);
  uint8_t version = 0;
  uint32_t length = 0;
  std::string_view mixerBytes;
  MixerRoutingCandidate decoded;
  if (!reader.integer(version) || version != MixerRoutingVersion ||
      !reader.integer(decoded.ingressEpoch) || decoded.ingressEpoch == 0 ||
      !reader.integer(length) || !reader.read(length, mixerBytes) ||
      !parseMixerCandidate(mixerBytes, decoded.mixer) || !parseGraph(reader, decoded.graph))
    return false;
  // This protocol version understands the existing diagnostic extension
  // even when the graph contains no cold processor descriptors.
  decoded.mixer.reportColdFailure = true;
  decoded.mixer.reportCapacityReason = true;
  candidate = std::move(decoded);
  return true;
}

bool parseMixerRoutingWrite(std::string_view bytes, MixerRoutingWrite &write) {
  constexpr size_t fieldsBytes = 2 + 8 + 8 + 1 + 8;
  if (bytes.size() < fieldsBytes)
    return false;
  const auto fenceBytes = bytes.substr(0, bytes.size() - fieldsBytes);
  MixerRoutingWrite decoded;
  if (!parseMixerFence(fenceBytes, decoded.fence))
    return false;
  Reader reader(bytes.substr(fenceBytes.size()));
  uint8_t kind = 0;
  if (!reader.integer(decoded.token) ||
      !reader.integer(decoded.incarnation) || decoded.incarnation == 0 ||
      !reader.integer(decoded.sequence) || decoded.sequence == 0 ||
      !reader.integer(kind) || kind > static_cast<uint8_t>(MixerRouteControl::SendGate) ||
      !reader.floating(decoded.value))
    return false;
  decoded.kind = static_cast<MixerRouteControl>(kind);
  const bool send = decoded.kind == MixerRouteControl::Send || decoded.kind == MixerRouteControl::SendGate;
  if ((send && (decoded.token < MixerSendOffset || decoded.token >= MixerMaxEntries)) ||
      (!send && decoded.token >= MixerMaxStrips))
    return false;
  switch (decoded.kind) {
    case MixerRouteControl::Send:
    case MixerRouteControl::Gate:
    case MixerRouteControl::SendGate:
      if (!unit(decoded.value)) return false;
      break;
    case MixerRouteControl::Level:
      if (!validMixerRouteLevel(decoded.value)) return false;
      break;
    case MixerRouteControl::Pan:
      if (!pan(decoded.value)) return false;
      break;
  }
  write = std::move(decoded);
  return true;
}

std::string serializeMixerRoutingStatus(const MixerRoutingStatus &status) {
  std::string bytes;
  const auto mixerBytes = serializeMixerStatus(status.mixer);
  append(bytes, MixerRoutingVersion);
  append(bytes, status.ingressEpoch);
  append(bytes, status.maxStrips);
  append(bytes, status.maxSends);
  append(bytes, static_cast<uint32_t>(mixerBytes.size()));
  bytes += mixerBytes;
  appendGraph(bytes, status.graph);
  return bytes;
}

} // namespace blue
