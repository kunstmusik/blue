#include "MixerRevisionPublication.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <iterator>
#include <limits>
#include <map>
#include <string_view>

namespace blue {

namespace {
uint16_t boundedStringSize(const MixerStringChannel &channel) noexcept {
  const auto *data = *channel.data;
  if (!data)
    return 0;
  const auto *limit = data + std::min(*channel.capacity, size_t(MixerMaxStringBytes) + 1);
  const auto *end = std::find(data, limit, '\0');
  return end != limit ? static_cast<uint16_t>(end - data + 1) : 0;
}
} // namespace
namespace {
constexpr auto waitingFade = std::numeric_limits<uint64_t>::max();
}

MixerRevisionPublication::MixerRevisionPublication(uint64_t generation, MixerStartup startup)
    : generation_(generation), startup_(std::move(startup)), committed_(std::make_unique<RenderPlan>()) {
  startupSite_.fill(-1);
  committed_->authored = startup_.chains;
  if (hasRouting()) {
    std::string error;
    committed_->routes = prepareMixerRoutingPlan(startup_.routes, startup_.chains, MixerMaxStrips,
                                                 nullptr, error);
    if (committed_->routes) {
      for (const auto &strip : startup_.routes.strips) {
        stripIncarnations_[strip.slot] = strip.incarnation;
        compiledRouteSlots_[strip.slot] = true;
      }
      for (const auto &send : startup_.routes.sends)
        sendIncarnations_[send.token - MixerSendOffset] = send.incarnation;
    }
  }
  committed_->coldRack.fill(-1);
  activeRackTokens_.fill(-1);
  committed_->sites.resize(startup_.chains.size());
  for (size_t site = 0; site < startup_.chains.size(); ++site) {
    for (auto token : startup_.chains[site]) {
      startupSite_[token] = static_cast<int>(site);
      committed_->sites[site].push_back({token, false});
      if (token < MixerSendOffset) {
        committed_->activeTokens[token] = true;
        committed_->incarnations[token] = 1;
        ++committed_->audibleOwners;
      }
    }
  }
  committed_->finishAutomationPorts();
  active_ = committed_.get();
  automationPlan_.store(active_, std::memory_order_release);
  residentOwners_ = committed_->audibleOwners;
}

MixerRevisionStatus MixerRevisionPublication::status() {
  MixerRevisionStatus result;
  result.engineGeneration = generation_;
  for (;;) {
    collect();
    const auto before = boundarySequence_.load(std::memory_order_acquire);
    if (before & 1)
      continue;
    result.audibleRevision = boundaryRevision_.load(std::memory_order_relaxed);
    result.currentFrame = boundaryFrame_.load(std::memory_order_relaxed);
    result.draining = boundaryDraining_.load(std::memory_order_relaxed);
    result.highWater = boundaryHighWater_.load(std::memory_order_relaxed);
    result.released = boundaryReleased_.load(std::memory_order_relaxed);
    std::atomic_thread_fence(std::memory_order_acquire);
    const auto after = boundarySequence_.load(std::memory_order_relaxed);
    if (before != after || result.audibleRevision != committedRevision_)
      continue;

    const auto ready = ready_.load(std::memory_order_acquire);
    result.flags = MixerConfigured | (ready ? MixerReady | MixerTails : 0);
    if (ready && prepareCold_)
      result.flags |= MixerCold | MixerColdControls;
    if (ready && scopedControls_)
      result.flags |= MixerScopedControls;
    if (after != 0) {
      result.flags |= MixerResourceStatus | MixerOwnerStatus;
      result.sampleRate = sampleRate_;
      result.activeOwners = committed_->audibleOwners;
      result.residentOwners = residentOwners_;
      if (prepareCold_) {
        result.residentOwners += static_cast<uint16_t>(std::count(rackInstalled_.begin(), rackInstalled_.end(), true));
        result.coldReserved = static_cast<uint16_t>(pending_ ? pending_->coldFresh.size() : 0);
        for (const auto &chain : committed_->authored) {
          for (const auto token : chain) {
            if (token < MixerSendOffset && committed_->coldRack[token] >= 0)
              ++result.coldOwned;
          }
        }
        for (const auto &tail : committed_->fadeOuts) {
          if (!committed_->bypassedTokens[tail.token] && committed_->coldRack[tail.token] >= 0 && result.currentFrame - tail.frame < fadeFrames_)
            ++result.coldOwned;
        }
      }
      result.documentId = document_;
      result.lastApplied = lastApplied_;
      result.activeChains = committed_->authored;
      for (auto &chain : result.activeChains) {
        for (auto &token : chain) {
          if (token < MixerSendOffset && committed_->bypassedTokens[token])
            token |= MixerBypassFlag;
        }
      }
      if (startup_.coldInstruments)
        result.compileBudget = compileBudget_;
    }
    return result;
  }
}

bool MixerRevisionPublication::start(
    double sampleRate, const std::function<double *(const std::string &)> &findChannel,
    const std::function<MixerStringChannel(const std::string &)> &findString, PrepareCold prepareCold) {
  if (!std::isfinite(sampleRate) ||
      (hasRouting() ? sampleRate < 0.5 || sampleRate > UINT32_MAX
                    : sampleRate < 1'000 || sampleRate > 1'000'000))
    return false;
  sampleRate_ = static_cast<uint32_t>(std::llround(sampleRate));
  fadeFrames_ = std::max<int64_t>(2, std::llround(sampleRate * 0.010));
  // Match the existing Csound 5 ms gate bank for owners without a generated
  // startup strip or Send branch.
  routeGateStep_ = routeQuantum_ / (0.005 * sampleRate);
  scopedControls_ = static_cast<bool>(findString);
  if (startup_.coldBank)
    prepareCold_ = std::move(prepareCold);
  for (uint16_t token = 0; token < startup_.controls.size(); ++token) {
    for (const auto &name : startup_.controls[token]) {
      auto *pointer = findChannel(name);
      if (!pointer) {
        controls_.clear();
        fadeFrames_ = 0;
        return false;
      }
      controls_.push_back({name, pointer, *pointer, *pointer, *pointer, token});
    }
    for (const auto &name : startup_.strings[token]) {
      auto channel = findString ? findString(name) : MixerStringChannel{};
      if (channel)
        strings_.push_back({name, channel, token});
      else
        scopedControls_ = false;
    }
  }
  return true;
}

bool MixerRevisionPublication::owns(const MixerRevisionFence &fence) const noexcept {
  return fence.engineGeneration == generation_ &&
         (document_.empty() || fence.documentId == document_);
}

MixerRevisionReceipt MixerRevisionPublication::result(
    const MixerRevisionFence &fence, MixerOutcome outcome, const char *detail) const {
  return {outcome, generation_, audibleRevision_.load(std::memory_order_acquire),
          fence.requestId, fence.desiredRevision, 0, 0, detail};
}

MixerRevisionReceipt MixerRevisionPublication::current(const MixerRevisionFence &fence) const {
  for (const auto &entry : history_) {
    if (fence.requestId == 0 || entry.fence.requestId != fence.requestId)
      continue;
    if (entry.fence == fence)
      return entry.receipt;
    return result(fence, MixerOutcome::Failed, "Mixer request identity has different fences");
  }
  if (pending_ && pendingFence_.requestId == fence.requestId) {
    if (!(pendingFence_ == fence))
      return result(fence, MixerOutcome::Failed, "Mixer request identity has different fences");
    auto receipt = result(fence, stage_.load(std::memory_order_acquire) == Stage::Prepared
                             ? MixerOutcome::Prepared : MixerOutcome::Pending);
    receipt.sampleFrame = preparedFrame_;
    return receipt;
  }
  if (ended_.load(std::memory_order_acquire))
    return result(fence, MixerOutcome::SessionEnded);
  return result(fence, MixerOutcome::Unknown);
}

void MixerRevisionPublication::remember(const MixerRevisionFence &fence, MixerRevisionReceipt receipt) {
  history_[historyWrite_] = {fence, std::move(receipt)};
  historyWrite_ = (historyWrite_ + 1) % history_.size();
}

void MixerRevisionPublication::collect() {
  if (!pending_)
    return;
  auto stage = stage_.load(std::memory_order_acquire);
  if (ended_.load(std::memory_order_acquire) &&
      (stage == Stage::Prepared || stage == Stage::Pending)) {
    if (stage_.compare_exchange_strong(stage, Stage::Ended, std::memory_order_acq_rel))
      stage = Stage::Ended;
  }
  if (stage == Stage::Applied) {
    for (auto &tail : pending_->fadeOuts) {
      if (tail.starting) {
        tail.starting = false;
        tail.frame = appliedFrame_;
      }
      retired_[tail.token] = !pending_->bypassedTokens[tail.token];
    }
    for (const auto token : pending_->discard)
      retired_[token] = true;
    for (const auto token : pending_->attach)
      retired_[token] = false;
    for (const auto token : pending_->coldFresh)
      retired_[token] = false;
    auto receipt = result(pendingFence_, MixerOutcome::Applied);
    receipt.sampleFrame = appliedFrame_;
    committedRevision_ = receipt.audibleRevision;
    lastApplied_ = receipt;
    remember(pendingFence_, std::move(receipt));
    if (pending_->routes) {
      const auto *before = committed_->routes.get();
      for (const auto &strip : pending_->routes->graph.strips) {
        const auto *previous = before->strip(strip.slot);
        if (!previous || previous->incarnation != strip.incarnation)
          lastStripSequence_[strip.slot] = {};
        stripIncarnations_[strip.slot] = strip.incarnation;
      }
      for (const auto &send : pending_->routes->graph.sends) {
        const auto index = send.token - MixerSendOffset;
        const auto *previous = before->send(send.token);
        if (!previous || previous->incarnation != send.incarnation)
          lastSendSequence_[index] = {};
        sendIncarnations_[index] = send.incarnation;
      }
    }
    committed_ = std::move(pending_);
  } else if (stage == Stage::Failed || stage == Stage::Ended) {
    remember(pendingFence_, result(pendingFence_,
                              stage == Stage::Failed ? MixerOutcome::Unsupported : MixerOutcome::SessionEnded,
                              stage == Stage::Failed ? applyFailure_ : ""));
    pending_.reset();
  } else {
    return;
  }
  stage_.store(Stage::Idle, std::memory_order_release);
}

MixerRevisionReceipt MixerRevisionPublication::prepare(MixerRevisionCandidate candidate) {
  if (hasRouting())
    return result(candidate.fence, MixerOutcome::Unsupported,
                  "A routing mixer requires a complete route plan");
  return prepareCandidate(std::move(candidate), std::nullopt);
}

MixerRevisionReceipt MixerRevisionPublication::prepareCandidate(
    MixerRevisionCandidate candidate, std::optional<MixerRouteGraph> routes) {
  collect();
  const auto fence = candidate.fence;
  const auto reportColdFailure = candidate.reportColdFailure;
  const auto reportCapacityReason = candidate.reportCapacityReason;
  if (!owns(fence))
    return result(fence, MixerOutcome::SessionEnded);
  if (fence.requestId <= highestRequest_)
    return current(fence);
  if (document_.empty()) {
    if (!ready_.load(std::memory_order_acquire) || !isMixerProtocolName(fence.documentId))
      return result(fence, ended_.load(std::memory_order_acquire)
                               ? MixerOutcome::SessionEnded : MixerOutcome::Unsupported);
    document_ = fence.documentId;
  }
  highestRequest_ = fence.requestId;
  std::string detail;
  MixerRevisionReceipt diagnostic;
  MixerOutcome outcome = MixerOutcome::Prepared;
  if (ended_.load(std::memory_order_acquire)) {
    outcome = MixerOutcome::SessionEnded;
  } else if (!ready_.load(std::memory_order_acquire)) {
    outcome = MixerOutcome::Unsupported;
  } else if (fence.baseRevision != audibleRevision_.load(std::memory_order_acquire)) {
    outcome = MixerOutcome::StaleBase;
  } else if (pending_) {
    outcome = MixerOutcome::Capacity;
    detail = "Another mixer revision has reserved the publication slot";
  } else {
    pending_ = makePlan(std::move(candidate), std::move(routes), outcome, detail, diagnostic);
    if (ended_.load(std::memory_order_acquire)) {
      pending_.reset();
      outcome = MixerOutcome::SessionEnded;
    }
    if (pending_) {
      pendingFence_ = fence;
      preparedFrame_ = observedFrame_.load(std::memory_order_acquire);
      stage_.store(Stage::Prepared, std::memory_order_release);
    }
  }
  // Shutdown can supersede a preparation failure before the receipt is built.
  if (outcome == MixerOutcome::SessionEnded)
    detail.clear();
  auto receipt = result(fence, outcome, detail.c_str());
  if (reportColdFailure && (outcome == MixerOutcome::Failed || outcome == MixerOutcome::Unsupported))
    receipt.failedColdSlot = diagnostic.failedColdSlot;
  if (reportCapacityReason && outcome == MixerOutcome::Capacity) {
    receipt.capacityReason = diagnostic.capacityReason;
    receipt.failedColdSlot = diagnostic.failedColdSlot;
  }
  if (outcome == MixerOutcome::Prepared)
    receipt.sampleFrame = preparedFrame_;
  else
    remember(fence, receipt);
  return receipt;
}

MixerRevisionReceipt MixerRevisionPublication::publish(const MixerRevisionFence &fence) {
  collect();
  if (!owns(fence))
    return result(fence, MixerOutcome::SessionEnded);
  if (pending_ && pendingFence_ == fence) {
    auto stage = Stage::Prepared;
    stage_.compare_exchange_strong(stage, Stage::Pending, std::memory_order_acq_rel);
    collect();
  }
  return current(fence);
}

MixerRevisionReceipt MixerRevisionPublication::cancel(const MixerRevisionFence &fence) {
  collect();
  if (!owns(fence))
    return result(fence, MixerOutcome::SessionEnded);
  if (pending_ && pendingFence_ == fence) {
    auto stage = stage_.load(std::memory_order_acquire);
    if ((stage == Stage::Prepared || stage == Stage::Pending) &&
        stage_.compare_exchange_strong(stage, Stage::Idle, std::memory_order_acq_rel)) {
      pending_.reset();
      remember(fence, result(fence, MixerOutcome::Cancelled));
    }
    collect();
  }
  return current(fence);
}

MixerRevisionReceipt MixerRevisionPublication::inspect(const MixerRevisionFence &fence) {
  collect();
  return owns(fence) ? current(fence) : result(fence, MixerOutcome::SessionEnded);
}

MixerRevisionReceipt MixerRevisionPublication::writeControl(const MixerScopedWrite &write, bool automated) {
  collect();
  const auto &fence = write.fence;
  if (!owns(fence) || ended_.load(std::memory_order_acquire))
    return result(fence, MixerOutcome::SessionEnded);
  if (!scopedControls_ || !ready_.load(std::memory_order_acquire))
    return result(fence, MixerOutcome::Unsupported, "Scoped mixer controls are unavailable");
  if (fence.baseRevision != committedRevision_)
    return result(fence, MixerOutcome::StaleBase);
  if (write.slot >= MixerSendOffset)
    return result(fence, MixerOutcome::Unsupported, "Mixer control owner slot is invalid");

  const bool staging = pending_ && pendingFence_ == fence;
  const auto &plan = staging ? *pending_ : *committed_;
  if (!plan.activeTokens[write.slot])
    return result(fence, MixerOutcome::Unsupported, "The mixer control owner is inactive");

  ScopedValue value;
  value.incarnation = plan.incarnations[write.slot];
  value.request = fence.requestId;
  value.slot = write.slot;
  value.rack = plan.coldRack[write.slot];
  value.string = write.string;
  if (value.string) {
    const auto &ports = value.rack < 0 ? strings_ : coldPorts_[value.rack].strings;
    const auto port = std::find_if(ports.begin(), ports.end(), [&](const auto &entry) {
      return entry.token == write.slot && entry.name == write.channel;
    });
    if (port == ports.end() || write.text.size() > MixerMaxStringBytes ||
        write.text.find('\0') != std::string::npos)
      return result(fence, MixerOutcome::Unsupported, "String control does not belong to the mixer owner");
    value.index = static_cast<uint16_t>(port - ports.begin());
    value.size = static_cast<uint16_t>(write.text.size());
    std::copy(write.text.begin(), write.text.end(), value.text.begin());
  } else {
    const auto &ports = value.rack < 0 ? controls_ : coldPorts_[value.rack].numeric;
    const auto port = std::find_if(ports.begin(), ports.end(), [&](const auto &entry) {
      return entry.token == write.slot && entry.name == write.channel;
    });
    if (port == ports.end() || !std::isfinite(write.number))
      return result(fence, MixerOutcome::Unsupported, "Numeric control does not belong to the mixer owner");
    if (automated)
      return result(fence, MixerOutcome::Unsupported, "An active automation owns this mixer control");
    value.index = static_cast<uint16_t>(port - ports.begin());
    value.number = write.number;
  }

  if (staging) {
    if (stage_.load(std::memory_order_acquire) != Stage::Prepared)
      return result(fence, MixerOutcome::Unsupported, "The prepared mixer owner is unavailable");
    auto &entries = pending_->initialControls;
    const auto prior = std::find_if(entries.begin(), entries.end(), [&](const auto &entry) {
      return entry.string == value.string && entry.rack == value.rack && entry.index == value.index;
    });
    if (prior != entries.end()) {
      *prior = std::move(value);
    } else {
      if (entries.size() == scopedCapacity)
        return result(fence, MixerOutcome::Capacity, "Too many controls in the prepared mixer revision");
      entries.push_back(std::move(value));
    }
    return result(fence, MixerOutcome::Prepared);
  }

  if (fence.requestId <= highestScopedRequest_) {
    return result(fence, lastScopedFence_ == fence ? MixerOutcome::Pending : MixerOutcome::Unknown);
  }
  const auto writeIndex = scopedWrite_.load(std::memory_order_relaxed);
  if (writeIndex - scopedRead_.load(std::memory_order_acquire) >= scopedCapacity)
    return result(fence, MixerOutcome::Capacity, "Scoped mixer control queue is full");
  if (document_.empty())
    document_ = fence.documentId;
  highestScopedRequest_ = fence.requestId;
  lastScopedFence_ = fence;
  scopedWrites_[writeIndex % scopedCapacity] = std::move(value);
  scopedWrite_.store(writeIndex + 1, std::memory_order_release);
  return result(fence, MixerOutcome::Pending);
}

void MixerRevisionPublication::applyScoped(const ScopedValue &value, ScopedValue *prior) noexcept {
  if (prior) {
    prior->slot = value.slot;
    prior->index = value.index;
    prior->rack = value.rack;
    prior->string = value.string;
  }
  if (value.string) {
    const auto &ports = value.rack < 0 ? strings_ : coldPorts_[value.rack].strings;
    const auto &channel = ports[value.index].channel;
    if (prior) {
      prior->size = UINT16_MAX;
      const auto size = boundedStringSize(channel);
      if (!size)
        return;
      prior->size = size - 1;
      std::memcpy(prior->text.data(), *channel.data, size);
    }
    if (value.size <= MixerMaxStringBytes && *channel.data && value.size < *channel.capacity)
      std::memcpy(*channel.data, value.text.data(), value.size + 1);
  } else {
    const auto &ports = value.rack < 0 ? controls_ : coldPorts_[value.rack].numeric;
    auto *destination = ports[value.index].pointer;
    if (prior)
      prior->number = *destination;
    *destination = value.number;
  }
}

// Only the audio thread touches this fence. Keep it with the actual port:
// the next topology edit may replace the plan before the preview queue drains.
uint64_t &MixerRevisionPublication::stagedRequest(const ScopedValue &value) noexcept {
  if (value.string)
    return (value.rack < 0 ? strings_ : coldPorts_[value.rack].strings)[value.index].stagedRequest;
  return (value.rack < 0 ? controls_ : coldPorts_[value.rack].numeric)[value.index].stagedRequest;
}

void MixerRevisionPublication::consumeScopedWrite() noexcept {
  const auto read = scopedRead_.load(std::memory_order_relaxed);
  if (read == scopedWrite_.load(std::memory_order_acquire))
    return;
  const auto &value = scopedWrites_[read % scopedCapacity];
  if (active_->incarnations[value.slot] == value.incarnation && value.request >= stagedRequest(value)) {
    applyScoped(value);
  } else if (adopting_) {
    // The staged owner or value may still roll back. Only retire a
    // superseded write once the mixer has actually performed this block.
    discardScopedOnCommit_ = true;
    return;
  }
  scopedRead_.store(read + 1, std::memory_order_release);
}

double *MixerRevisionPublication::findColdControl(const std::string &name) const noexcept {
  const auto &ports = automationPlan_.load(std::memory_order_acquire)->automationPorts;
  const auto found = std::lower_bound(ports.begin(), ports.end(), name,
                                     [](const auto &entry, const std::string &target) {
                                       return entry.first < target;
                                     });
  return found != ports.end() && found->first == name ? found->second : nullptr;
}

bool MixerRevisionPublication::reserveCold(
    RenderPlan &next, const std::vector<MixerColdDescriptor> &effects, uint64_t now,
    MixerOutcome &failure, std::string &detail, MixerRevisionReceipt &diagnostic) {
  if (effects.empty())
    return true;
  if (!prepareCold_) {
    detail = "This performance has no qualified same-instance cold effect preparation";
    return false;
  }
  std::array<bool, MixerMaxColdStages> taken{};
  for (const auto rack : next.coldRack) {
    if (rack >= 0)
      taken[static_cast<size_t>(rack)] = true;
  }
  // Compiling another processor must never overwrite a rack the previous
  // graph can still use before this revision reaches the audio boundary.
  for (size_t token = 0; token < MixerSendOffset; ++token) {
    const int rack = committed_->coldRack[token];
    if (rack >= 0 && committed_->ownsProcessor(token))
      taken[rack] = true;
  }
  for (const auto &fade : committed_->fadeOuts) {
    const int rack = committed_->coldRack[fade.token];
    if (rack >= 0 && now - fade.frame < fadeFrames_)
      taken[rack] = true;
  }
  if (effects.size() > static_cast<size_t>(std::count(taken.begin(), taken.end(), false))) {
    failure = MixerOutcome::Capacity;
    detail = "All private stock mixer racks are still owned";
    diagnostic.capacityReason = MixerCapacityReason::ProcessorSlots;
    return false;
  }
  std::map<std::string_view, uint16_t> aliases;
  const auto reserveAliases = [&](const auto &ports) {
    for (const auto &port : ports)
      aliases.emplace(port.name, port.token);
  };
  reserveAliases(controls_);
  reserveAliases(strings_);
  for (size_t rack = 0; rack < taken.size(); ++rack) {
    if (!taken[rack])
      continue;
    reserveAliases(coldPorts_[rack].numeric);
    reserveAliases(coldPorts_[rack].strings);
  }
  for (const auto &effect : effects) {
    const auto token = effect.slot;
    if (!next.ownsProcessor(token) || next.coldRack[token] >= 0 ||
        committed_->ownsProcessor(token) || (startupSite_[token] >= 0 && !retired_[token]) ||
        std::any_of(next.fadeOuts.begin(), next.fadeOuts.end(), [token](const auto &tail) {
          return tail.token == token;
        })) {
      diagnostic.failedColdSlot = token;
      detail = "The previous processor is still active or draining";
      return false;
    }
    const auto available = [&](const auto &ports) {
      return std::all_of(ports.begin(), ports.end(), [&](const auto &port) {
        return aliases.emplace(port.first, token).first->second == token;
      });
    };
    if (!available(effect.numeric) || !available(effect.strings)) {
      diagnostic.failedColdSlot = token;
      detail = "A new effect declares another owner's control alias";
      return false;
    }
  }
  for (const auto &effect : effects) {
    const auto token = effect.slot;
    const auto free = std::find(taken.begin(), taken.end(), false);
    const auto rack = static_cast<uint16_t>(free - taken.begin());
    MixerColdPorts bindings;
    const auto prepared = prepareCold_(rack, effect, bindings, detail);
    if (prepared != MixerOutcome::Prepared) {
      diagnostic.failedColdSlot = token;
      failure = prepared;
      if (prepared == MixerOutcome::Capacity)
        diagnostic.capacityReason = MixerCapacityReason::CompilerBudget;
      return false;
    }
    // Stock installations are resident even if a later descriptor fails.
    // Only the candidate plan assigns rack ownership and makes ports audible.
    auto &ports = coldPorts_[rack];
    ports = {};
    ports.token = token;
    ports.numeric.reserve(bindings.numeric.size());
    for (auto &[name, pointer] : bindings.numeric)
      ports.numeric.push_back({std::move(name), pointer, *pointer, *pointer, *pointer, token});
    ports.strings.reserve(bindings.strings.size());
    for (auto &[name, pointer] : bindings.strings)
      ports.strings.push_back({std::move(name), pointer, token});
    rackInstalled_[rack] = true;
    taken[rack] = true;
    next.coldRack[token] = static_cast<int8_t>(rack);
    next.coldStereo[token] = effect.stereo;
    next.coldInstrument[token] = bindings.instrument;
    next.coldFresh.push_back(token);
  }
  return true;
}

bool MixerRevisionPublication::movedSurvivingEntry(const RenderPlan &before, const RenderPlan &after) {
  const auto sounding = [](const RenderPlan &plan, uint16_t token) {
    if (token < MixerSendOffset)
      return plan.activeTokens[token];
    const auto *send = plan.routes ? plan.routes->send(token) : nullptr;
    return !plan.routes || (send && send->enabled);
  };
  std::array<int, MixerMaxEntries> sites;
  std::array<size_t, MixerMaxEntries> positions{};
  sites.fill(-1);
  for (size_t site = 0; site < before.authored.size(); ++site) {
    const auto &entries = before.authored[site];
    for (size_t index = 0; index < entries.size(); ++index) {
      const auto token = entries[index];
      if (sounding(before, token)) {
        sites[token] = static_cast<int>(site);
        positions[token] = index;
      }
    }
  }
  for (size_t site = 0; site < after.authored.size(); ++site) {
    size_t nextPosition = 0;
    for (const auto token : after.authored[site]) {
      if (sites[token] < 0 || !sounding(after, token))
        continue;
      if (sites[token] != static_cast<int>(site) || positions[token] < nextPosition)
        return true;
      nextPosition = positions[token] + 1;
    }
  }
  return false;
}

std::unique_ptr<MixerRevisionPublication::RenderPlan> MixerRevisionPublication::makePlan(
    MixerRevisionCandidate candidate, std::optional<MixerRouteGraph> routes, MixerOutcome &failure, std::string &detail,
    MixerRevisionReceipt &diagnostic) {
  auto &chains = candidate.chains;
  failure = MixerOutcome::Unsupported;
  if (chains.size() != startup_.chains.size()) {
    detail = "Mixer sites differ from the compiled orchestra";
    return nullptr;
  }
  std::array<bool, MixerMaxEntries> seen{};
  std::array<bool, MixerSendOffset> bypassed{};
  std::array<bool, MixerSendOffset> offered{};
  for (const auto &effect : candidate.cold) {
    if (effect.slot >= MixerSendOffset || offered[effect.slot]) {
      detail = "Duplicate or invalid cold processor slot";
      return nullptr;
    }
    offered[effect.slot] = true;
  }
  for (size_t site = 0; site < chains.size(); ++site) {
    for (auto &token : chains[site]) {
      const bool bypass = (token & MixerBypassFlag) != 0;
      token &= ~MixerBypassFlag;
      if (token >= startupSite_.size() || (bypass && token >= MixerSendOffset) || seen[token] ||
          (startupSite_[token] < 0 &&
           ((token >= MixerSendOffset && !routes) ||
            (token < MixerSendOffset && !offered[token] && committed_->coldRack[token] < 0)))) {
        detail = "Mixer operation is missing, duplicated, or needs an unprepared effect";
        return nullptr;
      }
      if (!routes && token >= MixerSendOffset && startupSite_[token] != static_cast<int>(site)) {
        detail = "A send can only be reordered at its compiled mixer site";
        return nullptr;
      }
      seen[token] = true;
      if (token < MixerSendOffset)
        bypassed[token] = bypass;
    }
  }
  for (uint16_t send = MixerSendOffset; send < startupSite_.size(); ++send) {
    if (!routes && startupSite_[send] >= 0 && !seen[send]) {
      detail = "Mixer edits must retain the compiled sends";
      return nullptr;
    }
  }

  // A rack can be reused after the audio thread finishes its expiry block.
  const auto now = boundaryFrame_.load(std::memory_order_acquire);
  auto next = std::make_unique<RenderPlan>();
  if (routes) {
    if (!committed_->routes || !routeSlots_)
      return nullptr;
    if (routes->strips.size() > routeSlots_ ||
        std::any_of(routes->strips.begin(), routes->strips.end(), [this](const auto &strip) {
          return strip.slot >= routeSlots_;
        })) {
      failure = MixerOutcome::Capacity;
      detail = "This mix exceeds the prepared audio-strip capacity";
      return nullptr;
    }
    next->routes = prepareMixerRoutingPlan(std::move(*routes), chains, routeSlots_, &startup_.routes, detail);
    if (!next->routes)
      return nullptr;
    const auto &prior = *committed_->routes;
    for (const auto &strip : next->routes->graph.strips) {
      const auto *before = prior.strip(strip.slot);
      if ((!before || before->incarnation != strip.incarnation) &&
          (before || strip.incarnation <= stripIncarnations_[strip.slot])) {
        detail = "A route strip incarnation is stale";
        return nullptr;
      }
    }
    for (const auto &send : next->routes->graph.sends) {
      const auto *before = prior.send(send.token);
      if ((!before || before->incarnation != send.incarnation) &&
          (before || send.incarnation <= sendIncarnations_[send.token - MixerSendOffset])) {
        detail = "A Send incarnation is stale";
        return nullptr;
      }
    }
    for (const auto &strip : prior.graph.strips) {
      const auto *updated = next->routes->strip(strip.slot);
      if (!updated || updated->output != strip.output)
        next->smoothTopology = true;
    }
    for (const auto &send : prior.graph.sends) {
      const auto *updated = next->routes->send(send.token);
      // A closed tap no longer executes, so its gate cannot ramp the last
      // contribution away. Correct the output step without retaining the edge.
      if (send.enabled && (!updated || !updated->enabled || updated->destination != send.destination))
        next->smoothTopology = true;
    }
  }
  next->coldRack = committed_->coldRack;
  next->coldStereo = committed_->coldStereo;
  next->coldInstrument = committed_->coldInstrument;
  next->bypassedTokens = bypassed;
  for (size_t token = 0; token < next->activeTokens.size(); ++token) {
    next->activeTokens[token] = seen[token] && !bypassed[token];
    if (next->activeTokens[token]) {
      next->incarnations[token] = committed_->activeTokens[token] ? committed_->incarnations[token]
                                                                 : committedRevision_ + 2;
    }
  }
  next->audibleOwners = static_cast<uint16_t>(std::count(next->activeTokens.begin(), next->activeTokens.end(), true));
  next->authored = std::move(chains);
  next->sites.resize(next->authored.size());
  next->smoothTopology |= movedSurvivingEntry(*committed_, *next);

  std::array<bool, MixerSendOffset> retainedFade{};
  for (size_t site = 0; site < committed_->sites.size(); ++site) {
    const auto &before = committed_->authored[site];
    const bool stripPresent = !next->routes || next->routes->strip(site / 2);
    for (const auto operation : committed_->sites[site]) {
      const auto token = operation.token;
      if (token >= MixerSendOffset)
        continue;
      if (operation.fadingOut) {
        const auto prior = std::find_if(committed_->fadeOuts.begin(), committed_->fadeOuts.end(),
                                      [token](const FadeOut &fade) { return fade.token == token; });
        if (now - prior->frame >= fadeFrames_)
          continue;
        if (!next->activeTokens[token]) {
          if (stripPresent) {
            retainedFade[token] = true;
            next->fadeOuts.push_back(*prior);
          } else if (!committed_->bypassedTokens[token] && !seen[token]) {
            next->discard.push_back(token);
          }
        }
      } else if (!next->activeTokens[token]) {
        if (stripPresent) {
          const auto own = std::find(before.begin(), before.end(), token);
          std::vector<uint16_t> successors;
          for (auto successor = std::next(own); successor != before.end(); ++successor) {
            if (*successor >= MixerSendOffset || committed_->activeTokens[*successor])
              successors.push_back(*successor);
          }
          retainedFade[token] = true;
          next->fadeOuts.push_back({token, site, std::move(successors), waitingFade, true});
          next->detach.push_back(token);
        } else if (!seen[token]) {
          next->discard.push_back(token);
        }
      }
    }
  }

  for (size_t token = 0; token < retired_.size(); ++token) {
    if (offered[token]) {
      // A fresh Undo can adopt a new rack before the short fade completes.
      // reserveCold still protects the former rack until the boundary.
      next->coldRack[token] = -1;
    } else if (!seen[token] && !retainedFade[token]) {
      next->coldRack[token] = -1;
      if (committed_->bypassedTokens[token])
        next->discard.push_back(static_cast<uint16_t>(token));
    } else if (seen[token] && !committed_->ownsProcessor(token) && retired_[token]) {
      if (!startup_.historyFree[token] || committed_->coldRack[token] >= 0) {
        detail = "The removed effect needs fresh processor storage";
        return nullptr;
      }
      if (next->activeTokens[token])
        next->attach.push_back(static_cast<uint16_t>(token));
    } else if (next->activeTokens[token] && committed_->bypassedTokens[token]) {
      next->attach.push_back(static_cast<uint16_t>(token));
    }
  }

  for (size_t site = 0; site < next->authored.size(); ++site) {
    const auto &authored = next->authored[site];
    const auto end = authored.size();
    std::vector<std::vector<uint16_t>> at(end + 1);
    for (const auto &tail : next->fadeOuts) {
      if (tail.site != site)
        continue;
      size_t anchor = end;
      for (const auto successor : tail.successors) {
        const auto found = std::find(authored.begin(), authored.end(), successor);
        if (found != authored.end() && (successor >= MixerSendOffset || next->activeTokens[successor])) {
          anchor = static_cast<size_t>(found - authored.begin());
          break;
        }
      }
      at[anchor].push_back(tail.token);
    }
    auto &operations = next->sites[site];
    for (size_t position = 0; position <= end; ++position) {
      for (const auto tail : at[position])
        operations.push_back({tail, true});
      if (position < end && (authored[position] >= MixerSendOffset || next->activeTokens[authored[position]]))
        operations.push_back({authored[position], false});
    }
  }
  if (!reserveCold(*next, candidate.cold, now, failure, detail, diagnostic))
    return nullptr;
  for (size_t token = 0; token < MixerSendOffset; ++token) {
    if (!next->activeTokens[token] || next->coldRack[token] < 0)
      continue;
    for (const auto &port : coldPorts_[next->coldRack[token]].numeric)
      next->automationPorts.emplace_back(port.name, port.pointer);
  }
  if (next->routes) {
    for (const auto &strip : next->routes->graph.strips) {
      if (compiledRouteSlots_[strip.slot])
        continue;
      const auto suffix = std::to_string(strip.slot) + "_" + std::to_string(strip.incarnation);
      auto &ports = next->stripAutomation[strip.slot];
      next->automationPorts.emplace_back("blue_route_level_" + suffix, &ports[0].value);
      next->automationPorts.emplace_back("blue_route_pan_" + suffix, &ports[1].value);
    }
  }
  next->finishAutomationPorts();
  failure = MixerOutcome::Prepared;
  return next;
}

// A routed Send always reads its amount from this plan, even at a compiled
// tap. Build the lookup off the performer, using only validated route owners.
// Rebinding on adoption must never carry a pointer into the previous plan.
void MixerRevisionPublication::RenderPlan::finishAutomationPorts() {
  if (routes) {
    for (const auto &send : routes->graph.sends)
      automationPorts.emplace_back(
          "blue_route_send_" + std::to_string(send.token) + "_" + std::to_string(send.incarnation),
          &sendAutomation[send.token - MixerSendOffset].value);
  }
  std::sort(automationPorts.begin(), automationPorts.end(),
            [](const auto &a, const auto &b) { return a.first < b.first; });
}

bool MixerRevisionPublication::bind() noexcept {
  if (mixerBound_)
    return false;
  mixerBound_ = true;
  return true;
}

void MixerRevisionPublication::beginBlock(uint64_t frame) noexcept {
  frame_ = frame;
  observedFrame_.store(frame, std::memory_order_release);
  mixerVisited_ = false;
  controlsPrepared_ = false;
  discardScopedOnCommit_ = false;
  if (frame_ >= nextExpiry_)
    refreshDrains();
  if (stage_.load(std::memory_order_acquire) == Stage::Pending) {
    auto stage = Stage::Pending;
    if (stage_.compare_exchange_strong(stage, Stage::Processing, std::memory_order_acq_rel))
      adopt();
  }
  consumeScopedWrite();
  consumeRoutingWrites();
}

bool MixerRevisionPublication::expired(const Owner &owner) const noexcept {
  return frame_ - owner.frame >= fadeFrames_;
}

void MixerRevisionPublication::adopt() noexcept {
  smoothTopology_ = pending_->smoothTopology;
  for (const auto token : pending_->attach) {
    auto &owner = owners_[token];
    previousOwners_[token] = owner;
    const auto inherited = owner.mode == Mode::FadeOut && !expired(owner)
                               ? gain(1, frame_ - owner.frame, owner.initialGain) : 0;
    owner = {inherited < 1 ? Mode::FadeIn : Mode::Active, frame_, inherited};
  }
  for (const auto token : pending_->coldFresh) {
    previousOwners_[token] = owners_[token];
    if (owners_[token].mode == Mode::FadeOut && !expired(owners_[token]))
      smoothTopology_ = true;
    owners_[token] = pending_->bypassedTokens[token] ? Owner{Mode::Bypassed, frame_, 0}
                                                     : Owner{Mode::FadeIn, frame_, 0};
  }
  for (const auto token : pending_->detach) {
    auto &owner = owners_[token];
    previousOwners_[token] = owner;
    const auto inherited = owner.mode == Mode::FadeIn
                               ? gain(2, frame_ - owner.frame, owner.initialGain) : 1;
    owner = {Mode::FadeOut, frame_, inherited};
  }
  for (const auto token : pending_->discard) {
    previousOwners_[token] = owners_[token];
    owners_[token] = {Mode::Retired, frame_, 0};
  }
  if (pending_->routes)
    bindingEpoch_.fetch_add(1, std::memory_order_release);
  beforeAdoption_ = active_;
  active_ = pending_.get();
  automationPlan_.store(active_, std::memory_order_release);
  if (!active_->automationPorts.empty() || !beforeAdoption_->automationPorts.empty())
    bindingEpoch_.fetch_add(1, std::memory_order_release);
  for (size_t index = 0; index < pending_->initialControls.size(); ++index) {
    const auto &value = pending_->initialControls[index];
    auto &prior = priorControls_[index];
    auto &request = stagedRequest(value);
    prior.request = request;
    request = std::max(request, value.request);
    applyScoped(value, &prior);
  }
  refreshDrains();
  adopting_ = true;
}

void MixerRevisionPublication::preparePort(ControlPort &port) noexcept {
  const auto &owner = owners_[port.token];
  if (owner.mode != Mode::FadeOut || expired(owner))
    return;
  if (owner.frame == frame_)
    port.frozen = port.latest;
  port.desired = *port.pointer;
  *port.pointer = port.frozen;
  port.overridden = true;
}

void MixerRevisionPublication::preparePort(StringPort &port) noexcept {
  const auto &owner = owners_[port.token];
  if (owner.mode != Mode::FadeOut || expired(owner) || !port.latestSize)
    return;
  const auto size = boundedStringSize(port.channel);
  if (!size || *port.channel.capacity < port.latestSize || (size == port.latestSize &&
                std::memcmp(*port.channel.data, port.latest.data(), size) == 0))
    return;
  port.desiredSize = size;
  std::memcpy(port.desired.data(), *port.channel.data, size);
  std::memcpy(*port.channel.data, port.latest.data(), port.latestSize);
}

template <typename Visitor> void MixerRevisionPublication::visitControls(Visitor visit) noexcept {
  const auto visitWarm = [&](auto &ports) {
    for (auto &port : ports) {
      if (active_->coldRack[port.token] < 0)
        visit(port);
    }
  };
  visitWarm(controls_);
  visitWarm(strings_);
  for (size_t rack = 0; rack < activeRackTokens_.size(); ++rack) {
    if (activeRackTokens_[rack] < 0)
      continue;
    for (auto &port : coldPorts_[rack].numeric)
      visit(port);
    for (auto &port : coldPorts_[rack].strings)
      visit(port);
  }
}

void MixerRevisionPublication::prepareControls() noexcept {
  if (controlsPrepared_)
    return;
  controlsPrepared_ = true;
  visitControls([this](auto &port) { preparePort(port); });
}

void MixerRevisionPublication::completePort(ControlPort &port, bool heard) noexcept {
  if (port.overridden) {
    if (heard || *port.pointer == port.frozen)
      *port.pointer = port.desired;
    port.overridden = false;
  } else if (heard && active_->activeTokens[port.token]) {
    port.latest = *port.pointer;
  }
}

void MixerRevisionPublication::completePort(StringPort &port, bool heard) noexcept {
  if (port.desiredSize) {
    if (*port.channel.data && *port.channel.capacity >= port.desiredSize &&
        (heard || (boundedStringSize(port.channel) == port.latestSize &&
                   std::memcmp(*port.channel.data, port.latest.data(), port.latestSize) == 0)))
      std::memcpy(*port.channel.data, port.desired.data(), port.desiredSize);
    port.desiredSize = 0;
  } else if (heard && active_->activeTokens[port.token]) {
    port.latestSize = boundedStringSize(port.channel);
    if (port.latestSize)
      std::memcpy(port.latest.data(), *port.channel.data, port.latestSize);
  }
}

void MixerRevisionPublication::markMixerComplete() noexcept {
  if (mixerVisited_)
    return;
  // Stock Score automation can run after this instrument in the same block.
  visitControls([this](auto &port) { completePort(port, true); });
  mixerVisited_ = true;
}

uint64_t MixerRevisionPublication::completeBlock(bool performed) noexcept {
  if (!mixerVisited_ && controlsPrepared_)
    visitControls([this](auto &port) { completePort(port, false); });
  if (!performed || !mixerVisited_) {
    if (adopting_) {
      // A suspended dispatcher may run again. Keep its prior graph until a
      // full, successful mixer block has actually consumed the revision.
      const auto *declined = active_;
      active_ = beforeAdoption_;
      automationPlan_.store(active_, std::memory_order_release);
      if (!declined->automationPorts.empty() || !active_->automationPorts.empty())
        bindingEpoch_.fetch_add(1, std::memory_order_release);
      for (size_t index = 0; index < pending_->initialControls.size(); ++index) {
        const auto &prior = priorControls_[index];
        stagedRequest(prior) = prior.request;
        applyScoped(prior);
      }
      for (const auto token : pending_->attach)
        owners_[token] = previousOwners_[token];
      for (const auto token : pending_->detach)
        owners_[token] = previousOwners_[token];
      for (const auto token : pending_->discard)
        owners_[token] = previousOwners_[token];
      for (const auto token : pending_->coldFresh)
        owners_[token] = previousOwners_[token];
      refreshDrains();
      adopting_ = false;
      ready_.store(false, std::memory_order_release);
      if (performed) {
        applyFailure_ = "The compiled mixer did not execute this block";
        stage_.store(Stage::Failed, std::memory_order_release);
      } else {
        end();
      }
    } else if (ready_.load(std::memory_order_relaxed)) {
      ready_.store(false, std::memory_order_release);
    }
    return 0;
  }
  if (!adopting_) {
    recordBoundary(audibleRevision_.load(std::memory_order_relaxed));
    if (!ready_.load(std::memory_order_relaxed) && !ended_.load(std::memory_order_relaxed) &&
        mixerBound_ && fadeFrames_ != 0)
      ready_.store(true, std::memory_order_release);
    return 0;
  }
  adopting_ = false;
  if (discardScopedOnCommit_)
    scopedRead_.store(scopedRead_.load(std::memory_order_relaxed) + 1, std::memory_order_release);
  released_ += pending_->discard.size();
  // A bypass fade can finish after preparing deletion, while the previous
  // revision still keeps the processor. Discard that held state on commit.
  for (const auto &fade : pending_->fadeOuts) {
    auto &owner = owners_[fade.token];
    if (owner.mode == Mode::Bypassed && !pending_->bypassedTokens[fade.token]) {
      owner.mode = Mode::Retired;
      ++released_;
    }
  }
  for (const auto token : pending_->coldFresh) {
    if (previousOwners_[token].mode == Mode::FadeOut)
      ++released_;
  }
  const auto receiptId = pendingFence_.requestId;
  appliedFrame_ = frame_;
  const auto revision = audibleRevision_.fetch_add(1, std::memory_order_acq_rel) + 1;
  recordBoundary(revision);
  stage_.store(Stage::Applied, std::memory_order_release);
  return receiptId;
}

void MixerRevisionPublication::refreshDrains() noexcept {
  nextExpiry_ = UINT64_MAX;
  draining_ = 0;
  activeRackTokens_.fill(-1);
  if (prepareCold_) {
    for (const auto &chain : active_->authored) {
      for (const auto token : chain) {
        if (token < MixerSendOffset && active_->activeTokens[token] && active_->coldRack[token] >= 0)
          activeRackTokens_[active_->coldRack[token]] = token;
      }
    }
  }
  for (const auto &tail : active_->fadeOuts) {
    auto &owner = owners_[tail.token];
    if (owner.mode != Mode::FadeOut)
      continue;
    if (expired(owner)) {
      owner.mode = active_->bypassedTokens[tail.token] ? Mode::Bypassed : Mode::Retired;
      if (owner.mode == Mode::Retired)
        ++released_;
    } else {
      ++draining_;
      if (active_->coldRack[tail.token] >= 0)
        activeRackTokens_[active_->coldRack[tail.token]] = tail.token;
      nextExpiry_ = std::min(nextExpiry_, owner.frame + fadeFrames_);
    }
  }
}

void MixerRevisionPublication::recordBoundary(uint64_t revision) noexcept {
  highWater_ = std::max(highWater_, static_cast<uint16_t>(active_->audibleOwners + draining_));
  boundarySequence_.fetch_add(1, std::memory_order_acq_rel);
  boundaryFrame_.store(frame_, std::memory_order_release);
  boundaryRevision_.store(revision, std::memory_order_relaxed);
  boundaryReleased_.store(released_, std::memory_order_relaxed);
  boundaryDraining_.store(draining_, std::memory_order_relaxed);
  boundaryHighWater_.store(highWater_, std::memory_order_relaxed);
  boundarySequence_.fetch_add(1, std::memory_order_release);
}

void MixerRevisionPublication::end() noexcept {
  ready_.store(false, std::memory_order_release);
  ended_.store(true, std::memory_order_release);
  auto stage = stage_.load(std::memory_order_relaxed);
  while (stage == Stage::Prepared || stage == Stage::Pending || stage == Stage::Processing) {
    // Publish/cancel can race shutdown on a still-prepared request.
    if (stage_.compare_exchange_weak(stage, Stage::Ended, std::memory_order_acq_rel))
      break;
  }
}

size_t MixerRevisionPublication::count(size_t site) const noexcept {
  return site < active_->sites.size() ? active_->sites[site].size() : 0;
}

MixerRenderEntry MixerRevisionPublication::entry(size_t site, size_t index) const noexcept {
  if (site >= active_->sites.size() || index >= active_->sites[site].size())
    return {};
  const auto operation = active_->sites[site][index];
  const auto token = operation.token;
  if (token >= MixerSendOffset)
    return {token};
  const auto &owner = owners_[token];
  if (operation.fadingOut && expired(owner))
    return {};
  const auto elapsed = frame_ - owner.frame;
  const int rack = active_->coldRack[token];
  const int coldBase = active_->coldInstrument[token] ? -2 - MixerMaxColdStages : -2;
  const int renderToken = rack < 0 ? token : coldBase - rack;
  if (operation.fadingOut)
    return {renderToken, 1, elapsed, owner.initialGain};
  if (owner.mode == Mode::FadeIn && elapsed < fadeFrames_)
    return {renderToken, 2, elapsed, owner.initialGain};
  return {renderToken};
}

bool MixerRevisionPublication::stereo(size_t pre, size_t post) const noexcept {
  const auto hasStereo = [this](size_t site) {
    if (site >= active_->sites.size())
      return false;
    return std::any_of(active_->sites[site].begin(), active_->sites[site].end(),
                       [this](const Operation &operation) {
                         if (operation.token >= MixerSendOffset)
                           return false;
                         const auto token = operation.token;
                         const auto stereo = active_->coldRack[token] < 0 ? startup_.stereo[token] : active_->coldStereo[token];
                         return stereo && (!operation.fadingOut || !expired(owners_[token]));
                       });
  };
  return hasStereo(pre) || hasStereo(post);
}

double MixerRevisionPublication::gain(uint8_t mode, uint64_t elapsed, double initialGain) const noexcept {
  if (mode == 1) {
    if (elapsed >= fadeFrames_)
      return 0;
    return initialGain * (static_cast<double>(fadeFrames_ - 1 - elapsed) /
                          static_cast<double>(fadeFrames_ - 1));
  }
  if (mode == 2 && elapsed < fadeFrames_)
    return initialGain + (1 - initialGain) * (static_cast<double>(elapsed) /
                                             static_cast<double>(fadeFrames_ - 1));
  return 1;
}

} // namespace blue
