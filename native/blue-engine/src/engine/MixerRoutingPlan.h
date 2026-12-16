#pragma once

#include "../protocol/MixerRoutingProtocol.h"

#include <array>
#include <memory>

namespace blue {

struct MixerRoutingPlan {
  MixerRouteGraph graph;
  std::vector<uint16_t> schedule;
  std::array<int16_t, MixerMaxStrips> stripIndex;
  std::array<int16_t, MixerSendOffset> sendIndex;

  const MixerRouteStrip *strip(size_t slot) const noexcept;
  const MixerRouteSend *send(size_t token) const noexcept;
};

/**
 * Build an immutable render schedule. Compiled source, Master and named return
 * ingress are fixed for the life of this session. The wire carries logical
 * strip slots and authored order, so native can independently sort the graph.
 */
std::unique_ptr<MixerRoutingPlan> prepareMixerRoutingPlan(
    MixerRouteGraph graph, const MixerChains &chains, uint16_t capacity,
    const MixerRouteGraph *startup, std::string &diagnostic);

} // namespace blue
