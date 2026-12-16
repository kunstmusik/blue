#include "MixerRoutingPlan.h"

#include <algorithm>

namespace blue {

const MixerRouteStrip *MixerRoutingPlan::strip(size_t slot) const noexcept {
  return slot < stripIndex.size() && stripIndex[slot] >= 0 ? &graph.strips[stripIndex[slot]] : nullptr;
}

const MixerRouteSend *MixerRoutingPlan::send(size_t token) const noexcept {
  if (token < MixerSendOffset || token >= MixerMaxEntries)
    return nullptr;
  const auto index = sendIndex[token - MixerSendOffset];
  return index >= 0 ? &graph.sends[index] : nullptr;
}

std::unique_ptr<MixerRoutingPlan> prepareMixerRoutingPlan(
    MixerRouteGraph graph, const MixerChains &chains, uint16_t capacity,
    const MixerRouteGraph *startup, std::string &diagnostic) {
  const auto reject = [&](const char *reason) {
    diagnostic = reason;
    return std::unique_ptr<MixerRoutingPlan>{};
  };
  if (capacity > MixerMaxStrips || graph.strips.empty() || graph.strips.size() > capacity ||
      graph.sends.size() > MixerSendOffset || chains.size() != MixerMaxSites)
    return reject("The routing graph exceeds the available strip or site capacity");

  auto plan = std::make_unique<MixerRoutingPlan>();
  plan->graph = std::move(graph);
  plan->stripIndex.fill(-1);
  plan->sendIndex.fill(-1);
  plan->schedule.reserve(plan->graph.strips.size());
  uint16_t master = MixerNoDestination;

  for (size_t index = 0; index < plan->graph.strips.size(); ++index) {
    const auto &strip = plan->graph.strips[index];
    if (strip.slot >= capacity || strip.incarnation == 0 || plan->strip(strip.slot) ||
        !validMixerRouteLevel(strip.levelDb) || !(strip.pan >= -1 && strip.pan <= 1) ||
        !(strip.gate >= 0 && strip.gate <= 1))
      return reject("A mixer strip has an invalid or duplicate owner");
    plan->stripIndex[strip.slot] = static_cast<int16_t>(index);
    switch (strip.role) {
      case MixerRouteRole::Source: plan->schedule.push_back(strip.slot); break;
      case MixerRouteRole::Return: break;
      case MixerRouteRole::Master:
        if (master != MixerNoDestination || strip.output != MixerNoDestination)
          return reject("The route graph must have one terminal Master");
        master = strip.slot;
        break;
      default: return reject("A mixer strip role is invalid");
    }
  }
  if (master == MixerNoDestination)
    return reject("The route graph is missing Master");

  if (startup) {
    for (const auto &fixed : startup->strips) {
      const auto *current = plan->strip(fixed.slot);
      if (fixed.role == MixerRouteRole::Return) {
        // A returned startup strip keeps the compiled strip slot. The project
        // host guards named ingress dependencies before removing a return.
        if (!current || current->role == fixed.role)
          continue;
      } else if (current && current->incarnation == fixed.incarnation && current->role == fixed.role) {
        continue;
      }
      return reject("The change would replace compiled mixer ingress or its output");
    }
    // Source order is fixed by the compiled startup orchestra.
    std::vector<uint16_t> authoredSources;
    for (const auto &fixed : startup->strips) {
      if (fixed.role == MixerRouteRole::Source)
        authoredSources.push_back(fixed.slot);
    }
    if (authoredSources != plan->schedule)
      return reject("The change would replace or reorder compiled source ingress");
  }

  const auto destination = [&](uint16_t slot, uint16_t origin) {
    const auto *target = plan->strip(slot);
    return target && target->role != MixerRouteRole::Source && slot != origin;
  };
  for (size_t index = 0; index < plan->graph.sends.size(); ++index) {
    const auto &send = plan->graph.sends[index];
    if (send.token < MixerSendOffset || send.token >= MixerMaxEntries ||
        send.incarnation == 0 || plan->send(send.token) ||
        !(send.amount >= 0 && send.amount <= 1) || !(send.gate >= 0 && send.gate <= 1))
      return reject("A mixer Send has an invalid or duplicate owner");
    plan->sendIndex[send.token - MixerSendOffset] = static_cast<int16_t>(index);
  }

  std::array<std::vector<uint16_t>, MixerMaxStrips> edges;
  std::array<bool, MixerMaxEntries> used{};
  for (size_t site = 0; site < chains.size(); ++site) {
    if (chains[site].empty())
      continue;
    const auto *strip = plan->strip(site / 2);
    if (!strip)
      return reject("A chain belongs to a missing mixer strip");
    for (const auto token : chains[site]) {
      if (token >= MixerMaxEntries || used[token])
        return reject("A processor or Send appears twice");
      used[token] = true;
      if (token < MixerSendOffset)
        continue;
      const auto *send = plan->send(token);
      if (!send || strip->role == MixerRouteRole::Master ||
          !destination(send->destination, strip->slot))
        return reject("A Send targets a missing or invalid destination");
      // Disabled taps participate in topology, exactly like enabled taps.
      edges[strip->slot].push_back(send->destination);
    }
  }
  for (const auto &send : plan->graph.sends) {
    if (!used[send.token])
      return reject("A Send has no owning mixer chain");
  }
  for (const auto &strip : plan->graph.strips) {
    if (strip.role != MixerRouteRole::Master && !destination(strip.output, strip.slot))
      return reject("A strip targets a missing or invalid output");
  }

  enum class Visit : uint8_t { New, Visiting, Complete };
  std::array<Visit, MixerMaxStrips> visited{};
  const auto visit = [&](const auto &visit, uint16_t slot) -> bool {
    if (slot == master || visited[slot] == Visit::Complete)
      return true;
    if (visited[slot] == Visit::Visiting)
      return false;
    visited[slot] = Visit::Visiting;
    // Visiting outputs before Sends and reversing postorder preserves Java's
    // and Blue's canonical summation order.
    if (!visit(visit, plan->strip(slot)->output))
      return false;
    for (const auto target : edges[slot]) {
      if (!visit(visit, target))
        return false;
    }
    visited[slot] = Visit::Complete;
    plan->schedule.push_back(slot);
    return true;
  };

  const auto firstReturn = plan->schedule.size();
  for (const auto &strip : plan->graph.strips) {
    if (strip.role == MixerRouteRole::Return && !visit(visit, strip.slot))
      return reject("Mixer outputs and Sends contain a cycle");
  }
  std::reverse(plan->schedule.begin() + firstReturn, plan->schedule.end());
  plan->schedule.push_back(master);
  return plan;
}

} // namespace blue
