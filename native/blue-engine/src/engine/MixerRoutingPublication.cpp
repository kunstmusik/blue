#include "MixerRevisionPublication.h"

#include <algorithm>
#include <cmath>

namespace blue {

MixerRoutingStatus MixerRevisionPublication::routingStatus() {
  auto mixer = status();
  if (!hasRouting() || !committed_->routes)
    return {};
  return {ingressEpoch, routeSlots_, MixerSendOffset, std::move(mixer), committed_->routes->graph};
}

MixerRevisionReceipt MixerRevisionPublication::prepareRouting(MixerRoutingCandidate candidate,
                                                               std::string_view wireBytes) {
  const auto &fence = candidate.mixer.fence;
  if (!hasRouting() || !routeSlots_)
    return result(fence, MixerOutcome::Unsupported, "This performance has no prepared routing layout");
  if (!owns(fence) || ended())
    return result(fence, MixerOutcome::SessionEnded);
  if (candidate.ingressEpoch != ingressEpoch)
    return result(fence, MixerOutcome::StaleBase, "The compiled mixer ingress changed");
  if (fence.requestId <= highestRequest_) {
    collect();
    const auto request = std::find_if(routeRequests_.begin(), routeRequests_.end(), [&](const auto &entry) {
      return entry.request == fence.requestId;
    });
    if (request == routeRequests_.end())
      return result(fence, MixerOutcome::StaleBase, "The routing request is no longer retained");
    if (request->payload != wireBytes)
      return result(fence, MixerOutcome::Failed, "Routing request identity has different bytes");
    return current(fence);
  }
  constexpr size_t receiptBudget = 16 * 1024 * 1024;
  if (wireBytes.size() > receiptBudget)
    return result(fence, MixerOutcome::Capacity, "The routing request exceeds the receipt storage budget");
  const auto requestId = fence.requestId;
  auto receipt = prepareCandidate(std::move(candidate.mixer), std::move(candidate.graph));
  if (highestRequest_ == requestId) {
    // Exact duplicate verification, bounded by bytes as cold programs can be large.
    while (!routeRequests_.empty() && (routeRequests_.size() >= MixerMaxReceipts ||
             routeRequestBytes_ > receiptBudget - wireBytes.size())) {
      routeRequestBytes_ -= routeRequests_.front().payload.size();
      routeRequests_.pop_front();
    }
    routeRequests_.push_back({requestId, std::string(wireBytes)});
    routeRequestBytes_ += wireBytes.size();
  }
  return receipt;
}

MixerRevisionReceipt MixerRevisionPublication::writeRoutingControl(const MixerRoutingWrite &write) {
  collect();
  const auto &fence = write.fence;
  if (!owns(fence) || ended())
    return result(fence, MixerOutcome::SessionEnded);
  if (!committed_->routes || !routeSlots_ || !ready_.load(std::memory_order_acquire))
    return result(fence, MixerOutcome::Unsupported, "The running mixer has no routing controls");
  if (fence.baseRevision != committedRevision_)
    return result(fence, MixerOutcome::StaleBase);
  const bool isSend = write.kind == MixerRouteControl::Send || write.kind == MixerRouteControl::SendGate;
  uint64_t *lastSequence = nullptr;
  if (isSend) {
    const auto *send = committed_->routes->send(write.token);
    if (send && send->incarnation == write.incarnation && write.value >= 0 && write.value <= 1)
      lastSequence = &lastSendSequence_[write.token - MixerSendOffset][write.kind == MixerRouteControl::SendGate];
  } else {
    const auto *strip = committed_->routes->strip(write.token);
    const bool validValue = write.kind == MixerRouteControl::Level
        ? validMixerRouteLevel(write.value)
        : write.kind == MixerRouteControl::Pan
            ? write.value >= -1 && write.value <= 1
            : write.kind == MixerRouteControl::Gate && write.value >= 0 && write.value <= 1;
    if (strip && strip->incarnation == write.incarnation && validValue)
      lastSequence = &lastStripSequence_[write.token][static_cast<size_t>(write.kind) - 1];
  }
  if (!lastSequence)
    return result(fence, MixerOutcome::Unsupported, "The routing control owner or value is invalid");
  if (write.sequence <= *lastSequence)
    return result(fence, MixerOutcome::StaleBase, "The routing control sequence is stale");
  const auto position = routeWrite_.load(std::memory_order_relaxed);
  if (position - routeRead_.load(std::memory_order_acquire) >= routeQueueCapacity)
    return result(fence, MixerOutcome::Capacity, "The routing control queue is full");
  if (document_.empty())
    document_ = fence.documentId;
  routeWrites_[position % routeQueueCapacity] = {fence.baseRevision, write.incarnation, write.sequence,
                                                 write.token, write.kind, write.value};
  *lastSequence = write.sequence;
  routeWrite_.store(position + 1, std::memory_order_release);
  return result(fence, MixerOutcome::Pending);
}

void MixerRevisionPublication::consumeRoutingWrites() noexcept {
  auto read = routeRead_.load(std::memory_order_relaxed);
  const auto end = routeWrite_.load(std::memory_order_acquire);
  if (read == end)
    return;
  const auto revision = routeBlockRevision();
  bool clearedAutomation = false;
  const auto clearLane = [&](RenderPlan::RouteLane &lane) {
    if (!std::isnan(lane.value)) {
      lane = {};
      clearedAutomation = true;
    }
  };
  while (read < end) {
    const auto &write = routeWrites_[read++ % routeQueueCapacity];
    // A claimed revision owns this block and supersedes writes for its old base.
    if (write.revision != revision || !active_->routes)
      continue;
    if (write.kind == MixerRouteControl::Send || write.kind == MixerRouteControl::SendGate) {
      const auto *send = active_->routes->send(write.token);
      if (send && send->incarnation == write.incarnation) {
        if (write.kind == MixerRouteControl::Send)
          clearLane(active_->sendAutomation[send->token - MixerSendOffset]);
        sendOverrides_[send->token - MixerSendOffset][write.kind == MixerRouteControl::SendGate] =
            {revision, write.value};
      }
    } else {
      const auto *strip = active_->routes->strip(write.token);
      if (strip && strip->incarnation == write.incarnation) {
        const auto index = static_cast<size_t>(write.kind) - 1;
        if (index < 2)
          clearLane(active_->stripAutomation[strip->slot][index]);
        stripOverrides_[strip->slot][index] = {revision, write.value};
      }
    }
  }
  // A queued write can predate a curve installed later in the same block.
  // Rebind once so still-installed curves reassert even completed values.
  // Deleted curves leave their fixed overrides in control.
  if (clearedAutomation)
    bindingEpoch_.fetch_add(1, std::memory_order_release);
  routeRead_.store(end, std::memory_order_release);
}

uint64_t MixerRevisionPublication::routeBlockRevision() const noexcept {
  return audibleRevision_.load(std::memory_order_relaxed) + (adopting_ ? 1 : 0);
}

bool MixerRevisionPublication::bindRouteAudio(uint32_t channelCount, uint32_t quantum) {
  constexpr size_t sampleCapacity = 128 * 1024 * 1024 / sizeof(double);
  if (!hasRouting() || !committed_->routes || !quantum || channelCount != startup_.routeChannels ||
      quantum > sampleCapacity / channelCount)
    return false;
  const auto stripSamples = static_cast<size_t>(quantum) * channelCount;
  const auto slots = std::min<size_t>(MixerMaxStrips, sampleCapacity / stripSamples);
  const auto &strips = committed_->routes->graph.strips;
  if (std::any_of(strips.begin(), strips.end(), [slots](const auto &strip) { return strip.slot >= slots; }))
    return false;
  routeAudio_.resize(slots * stripSamples);
  // Dynamic meter lanes are native values. Only authored Csound taps need
  // control channels and channel-cache bindings.
  routeMeters_.resize(slots * channelCount);
  routeSlots_ = static_cast<uint16_t>(slots);
  routeQuantum_ = quantum;
  return true;
}

bool MixerRevisionPublication::routeBegin() noexcept {
  if (active_->routes) {
    const auto width = static_cast<size_t>(routeQuantum_) * startup_.routeChannels;
    const auto updateGate = [this](RouteGate &gate, uint64_t incarnation, double target) {
      if (gate.incarnation != incarnation) {
        gate = {incarnation, target};
      } else {
        gate.current += std::clamp(target - gate.current, -routeGateStep_, routeGateStep_);
      }
    };
    for (const auto slot : active_->routes->schedule) {
      if (width)
        std::fill_n(routeAudio_.data() + slot * width, width, 0.0);
      if (!compiledRouteSlots_[slot]) {
        const auto controls = routeControls(slot, true);
        updateGate(routeStripGates_[slot], controls.incarnation, controls.gate);
      }
    }
    for (const auto &send : active_->routes->graph.sends) {
      if (startupSite_[send.token] < 0) {
        const auto controls = routeSend(send.token, true);
        auto &gate = routeSendGates_[send.token - MixerSendOffset];
        // A newly installed parallel path starts from silence. Existing
        // taps retain their ramp position, including through bypass.
        if (gate.incarnation != send.incarnation) gate = {send.incarnation, 0};
        updateGate(gate, send.incarnation, controls.gate);
      }
    }
  }
  return routeBlockRevision() != 0;
}

size_t MixerRevisionPublication::routeCount() const noexcept {
  return active_->routes ? active_->routes->schedule.size() : 0;
}

int MixerRevisionPublication::routeSlot(size_t ordinal) const noexcept {
  return ordinal < routeCount() ? active_->routes->schedule[ordinal] : -1;
}

MixerRouteStrip MixerRevisionPublication::routeControls(size_t slot, bool target) const noexcept {
  const auto *strip = active_->routes ? active_->routes->strip(slot) : nullptr;
  if (!strip)
    return {};
  auto result = *strip;
  const auto revision = routeBlockRevision();
  const auto &values = stripOverrides_[slot];
  if (values[0].revision == revision)
    result.levelDb = values[0].value;
  if (values[1].revision == revision)
    result.pan = values[1].value;
  if (values[2].revision == revision)
    result.gate = values[2].value;
  const auto &lanes = active_->stripAutomation[slot];
  if (validMixerRouteLevel(lanes[0].value))
    result.levelDb = lanes[0].value;
  if (lanes[1].value >= -1 && lanes[1].value <= 1)
    result.pan = lanes[1].value;
  const auto &gate = routeStripGates_[slot];
  if (!target && gate.incarnation == strip->incarnation)
    result.gate = gate.current;
  return result;
}

MixerRouteSend MixerRevisionPublication::routeSend(size_t token, bool target) const noexcept {
  const auto *send = active_->routes ? active_->routes->send(token) : nullptr;
  if (!send || !send->enabled)
    return {0, MixerNoDestination, 0, false, 0, 0};
  auto result = *send;
  const auto revision = routeBlockRevision();
  const auto &values = sendOverrides_[token - MixerSendOffset];
  if (values[0].revision == revision)
    result.amount = values[0].value;
  if (values[1].revision == revision)
    result.gate = values[1].value;
  const auto amount = active_->sendAutomation[token - MixerSendOffset].value;
  if (amount >= 0 && amount <= 1)
    result.amount = amount;
  const auto &gate = routeSendGates_[token - MixerSendOffset];
  if (!target && gate.incarnation == send->incarnation)
    result.gate = gate.current;
  return result;
}

MixerRouteSend MixerRevisionPublication::performedDynamicSend(size_t token) const noexcept {
  if (!mixerVisited_ || token < MixerSendOffset || token >= MixerMaxEntries || startupSite_[token] >= 0)
    return {0, MixerNoDestination, 0, false, 0, 0};
  return routeSend(token);
}

double *MixerRevisionPublication::routeLane(size_t slot, size_t lane, size_t samples) noexcept {
  if (slot >= routeSlots_ || lane >= startup_.routeChannels || samples != routeQuantum_ ||
      !active_->routes || !active_->routes->strip(slot))
    return nullptr;
  return routeAudio_.data() + (slot * startup_.routeChannels + lane) * routeQuantum_;
}

void MixerRevisionPublication::routeSeed(size_t slot, size_t lane, const double *audio,
                                         size_t samples) noexcept {
  if (auto *target = routeLane(slot, lane, samples))
    std::copy_n(audio, samples, target);
}

void MixerRevisionPublication::routeRead(size_t slot, size_t lane, double *audio, size_t samples) noexcept {
  if (const auto *source = routeLane(slot, lane, samples))
    std::copy_n(source, samples, audio);
  else
    std::fill_n(audio, samples, 0.0);
}

void MixerRevisionPublication::routeAdd(size_t slot, size_t lane, const double *audio,
                                        size_t samples) noexcept {
  if (auto *target = routeLane(slot, lane, samples)) {
    for (size_t sample = 0; sample < samples; ++sample)
      target[sample] += audio[sample];
  }
}

void MixerRevisionPublication::routeMeter(size_t slot, size_t lane, const double *audio,
                                          size_t samples, bool trigger) noexcept {
  if (slot >= routeSlots_ || lane >= startup_.routeChannels || !active_->routes)
    return;
  const auto *strip = active_->routes->strip(slot);
  auto &meter = routeMeters_[slot * startup_.routeChannels + lane];
  if (!strip || strip->role != MixerRouteRole::Return)
    return;
  if (meter.incarnation != strip->incarnation) {
    meter.incarnation = strip->incarnation;
    meter.samples = 0;
    meter.squares = meter.maximum = 0;
    meter.rms = meter.peak = 0;
  }
  for (size_t sample = 0; sample < samples; ++sample) {
    const double value = audio[sample];
    if (!std::isfinite(value))
      continue;
    meter.squares += value * value;
    meter.maximum = std::max(meter.maximum, std::abs(value));
  }
  meter.samples += samples;
  if (trigger && meter.samples) {
    meter.rms = std::sqrt(meter.squares / meter.samples);
    meter.peak = meter.maximum;
    meter.samples = 0;
    meter.squares = meter.maximum = 0;
  }
}

uint64_t MixerRevisionPublication::readRouteMeter(size_t slot, double *rms, double *peak) const noexcept {
  const auto *strip = slot < routeSlots_ && active_->routes ? active_->routes->strip(slot) : nullptr;
  if (!strip || strip->role != MixerRouteRole::Return)
    return 0;
  const auto width = startup_.routeChannels;
  for (size_t lane = 0; lane < width; ++lane) {
    const auto &meter = routeMeters_[slot * width + lane];
    const bool current = meter.incarnation == strip->incarnation;
    rms[lane] = current && std::isfinite(meter.rms) ? meter.rms : 0;
    peak[lane] = current && std::isfinite(meter.peak) ? meter.peak : 0;
  }
  return strip->incarnation;
}

} // namespace blue
