#pragma once

#include "MixerRevisionProtocol.h"

namespace blue {

constexpr uint8_t MixerRoutingVersion = 1;
constexpr uint16_t MixerMaxStrips = MixerMaxSites / 2;
constexpr uint16_t MixerNoDestination = UINT16_MAX;

enum class MixerRouteRole : uint8_t { Source, Return, Master };
enum class MixerRouteControl : uint8_t { Send, Level, Pan, Gate, SendGate };

struct MixerRouteStrip {
  uint16_t slot = 0;
  MixerRouteRole role = MixerRouteRole::Source;
  uint16_t output = MixerNoDestination;
  uint64_t incarnation = 0;
  double levelDb = 0;
  double pan = 0;
  double gate = 1;
};

struct MixerRouteSend {
  uint16_t token = 0;
  uint16_t destination = 0;
  uint64_t incarnation = 0;
  bool enabled = true;
  double amount = 1;
  double gate = 1;
};

struct MixerRouteGraph {
  // Return order in this list is authored display order.
  std::vector<MixerRouteStrip> strips;
  std::vector<MixerRouteSend> sends;
};

struct MixerRoutingCandidate {
  uint64_t ingressEpoch = 0;
  MixerRevisionCandidate mixer;
  MixerRouteGraph graph;
};

struct MixerRoutingWrite {
  MixerRevisionFence fence;
  uint16_t token = 0;
  uint64_t incarnation = 0;
  uint64_t sequence = 0;
  MixerRouteControl kind = MixerRouteControl::Send;
  double value = 0;
};

struct MixerRoutingStatus {
  uint64_t ingressEpoch = 0;
  uint16_t maxStrips = 0;
  uint16_t maxSends = 0;
  MixerRevisionStatus mixer;
  MixerRouteGraph graph;
};

bool validMixerRouteLevel(double value) noexcept;
bool parseMixerRoutingCandidate(std::string_view bytes, MixerRoutingCandidate &candidate);
bool parseMixerRoutingWrite(std::string_view bytes, MixerRoutingWrite &write);
std::string serializeMixerRoutingStatus(const MixerRoutingStatus &status);

} // namespace blue
