#include "MixerRevisionPublication.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>

namespace blue {
namespace {
constexpr auto waitingTail = std::numeric_limits<uint64_t>::max();
}

MixerRevisionPublication::MixerRevisionPublication(uint64_t generation, MixerStartup startup)
    : generation_(generation), startup_(std::move(startup)), committed_(std::make_unique<RenderPlan>()) {
  startupSite_.fill(-1);
  committed_->authored = startup_.chains;
  committed_->sites.resize(startup_.chains.size());
  for (size_t site = 0; site < startup_.chains.size(); ++site) {
    for (auto token : startup_.chains[site]) {
      startupSite_[token] = static_cast<int>(site);
      committed_->sites[site].push_back({token, false});
      if (token < MixerSendOffset) {
        committed_->activeTokens[token] = true;
        ++committed_->audibleOwners;
      }
    }
  }
  active_ = committed_.get();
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
    if (ready && scopedControls_)
      result.flags |= MixerScopedControls;
    if (after != 0) {
      result.flags |= MixerResourceStatus | MixerOwnerStatus;
      result.sampleRate = sampleRate_;
      result.activeOwners = committed_->audibleOwners;
      result.residentOwners = residentOwners_;
      result.documentId = document_;
      result.lastApplied = lastApplied_;
      result.activeChains = committed_->authored;
    }
    return result;
  }
}

bool MixerRevisionPublication::start(
    double sampleRate, const std::function<double *(const std::string &)> &findChannel,
    const std::function<char *(const std::string &)> &findString) {
  if (!std::isfinite(sampleRate) || sampleRate < 1'000 || sampleRate > 1'000'000)
    return false;
  sampleRate_ = static_cast<uint32_t>(std::llround(sampleRate));
  drainFrames_ = std::llround(sampleRate * 10);
  fadeFrames_ = std::max<int64_t>(2, std::llround(sampleRate * 0.010));
  scopedControls_ = static_cast<bool>(findString);
  for (uint16_t token = 0; token < startup_.controls.size(); ++token) {
    for (const auto &name : startup_.controls[token]) {
      auto *pointer = findChannel(name);
      if (!pointer) {
        controls_.clear();
        drainFrames_ = 0;
        return false;
      }
      controls_.push_back({name, pointer, *pointer, *pointer, *pointer, token});
    }
    for (const auto &name : startup_.strings[token]) {
      auto *buffer = findString ? findString(name) : nullptr;
      if (buffer)
        strings_.push_back({name, buffer, token});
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
    for (auto &tail : pending_->tails) {
      if (tail.starting) {
        tail.starting = false;
        tail.frame = appliedFrame_;
      }
      retired_[tail.token] = true;
    }
    for (const auto token : pending_->attach)
      retired_[token] = false;
    for (const auto token : pending_->reactivate)
      retired_[token] = false;
    auto receipt = result(pendingFence_, MixerOutcome::Applied);
    receipt.sampleFrame = appliedFrame_;
    committedRevision_ = receipt.audibleRevision;
    lastApplied_ = receipt;
    remember(pendingFence_, std::move(receipt));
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
  collect();
  const auto fence = candidate.fence;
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
  } else if (!candidate.cold.empty()) {
    outcome = MixerOutcome::Unsupported;
    detail = "This performance has no qualified same-instance cold effect preparation";
  } else {
    pending_ = makePlan(std::move(candidate.chains), outcome, detail);
    if (pending_) {
      pendingFence_ = fence;
      preparedFrame_ = observedFrame_.load(std::memory_order_acquire);
      stage_.store(Stage::Prepared, std::memory_order_release);
    }
  }
  auto receipt = result(fence, outcome, detail.c_str());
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

  ScopedValue value;
  value.baseRevision = fence.baseRevision;
  value.slot = write.slot;
  value.string = write.string;
  if (value.string) {
    const auto port = std::find_if(strings_.begin(), strings_.end(), [&](const auto &entry) {
      return entry.token == write.slot && entry.name == write.channel;
    });
    if (port == strings_.end() || write.text.size() > MixerMaxStringBytes ||
        write.text.find('\0') != std::string::npos)
      return result(fence, MixerOutcome::Unsupported, "String control does not belong to the mixer owner");
    value.index = static_cast<uint16_t>(port - strings_.begin());
    value.size = static_cast<uint16_t>(write.text.size());
    std::copy(write.text.begin(), write.text.end(), value.text.begin());
  } else {
    const auto port = std::find_if(controls_.begin(), controls_.end(), [&](const auto &entry) {
      return entry.token == write.slot && entry.name == write.channel;
    });
    if (port == controls_.end() || !std::isfinite(write.number))
      return result(fence, MixerOutcome::Unsupported, "Numeric control does not belong to the mixer owner");
    if (automated)
      return result(fence, MixerOutcome::Unsupported, "An active automation owns this mixer control");
    value.index = static_cast<uint16_t>(port - controls_.begin());
    value.number = write.number;
  }

  if (pending_ && pendingFence_ == fence) {
    if (stage_.load(std::memory_order_acquire) != Stage::Prepared || !pending_->activeTokens[value.slot])
      return result(fence, MixerOutcome::Unsupported, "The prepared mixer owner is unavailable");
    auto &entries = pending_->initialControls;
    const auto prior = std::find_if(entries.begin(), entries.end(), [&](const auto &entry) {
      return entry.string == value.string && entry.index == value.index;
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

  if (!committed_->activeTokens[value.slot])
    return result(fence, MixerOutcome::Unsupported, "The mixer control owner is inactive");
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
    prior->string = value.string;
  }
  if (value.string) {
    auto *destination = strings_[value.index].buffer;
    if (prior) {
      const auto *end = std::find(destination, destination + MixerMaxStringBytes, '\0');
      prior->size = static_cast<uint16_t>(end - destination);
      std::copy_n(destination, prior->size, prior->text.data());
      prior->text[prior->size] = '\0';
    }
    std::copy_n(value.text.data(), value.size + 1, destination);
  } else {
    auto *destination = controls_[value.index].pointer;
    if (prior)
      prior->number = *destination;
    *destination = value.number;
  }
}

void MixerRevisionPublication::consumeScopedWrite() noexcept {
  const auto read = scopedRead_.load(std::memory_order_relaxed);
  if (read == scopedWrite_.load(std::memory_order_acquire))
    return;
  const auto &value = scopedWrites_[read % scopedCapacity];
  if (value.baseRevision == audibleRevision_.load(std::memory_order_relaxed) &&
      active_->activeTokens[value.slot]) {
    const auto replaced = adopting_ && std::any_of(
        active_->initialControls.begin(), active_->initialControls.end(), [&](const auto &newValue) {
          return value.string == newValue.string && value.index == newValue.index;
        });
    if (!replaced)
      applyScoped(value);
  }
  scopedRead_.store(read + 1, std::memory_order_release);
}

std::unique_ptr<MixerRevisionPublication::RenderPlan> MixerRevisionPublication::makePlan(
    MixerChains chains, MixerOutcome &failure, std::string &detail) const {
  failure = MixerOutcome::Unsupported;
  if (chains.size() != startup_.chains.size()) {
    detail = "Mixer sites differ from the compiled orchestra";
    return nullptr;
  }
  std::array<bool, MixerMaxEntries> seen{};
  for (size_t site = 0; site < chains.size(); ++site) {
    for (const auto token : chains[site]) {
      if (token >= startupSite_.size() || startupSite_[token] < 0 || seen[token]) {
        detail = "Mixer operation is missing, duplicated, or needs an unprepared effect";
        return nullptr;
      }
      if (token >= MixerSendOffset && startupSite_[token] != static_cast<int>(site)) {
        detail = "A send can only be reordered at its compiled mixer site";
        return nullptr;
      }
      seen[token] = true;
    }
  }
  for (uint16_t send = MixerSendOffset; send < startupSite_.size(); ++send) {
    if (startupSite_[send] >= 0 && !seen[send]) {
      detail = "Mixer edits must retain the compiled sends";
      return nullptr;
    }
  }

  const auto now = observedFrame_.load(std::memory_order_acquire);
  auto next = std::make_unique<RenderPlan>();
  std::copy_n(seen.begin(), MixerSendOffset, next->activeTokens.begin());
  next->audibleOwners = static_cast<uint16_t>(std::count(next->activeTokens.begin(), next->activeTokens.end(), true));
  next->authored = std::move(chains);
  next->sites.resize(next->authored.size());

  std::array<bool, MixerSendOffset> draining{};
  for (size_t site = 0; site < committed_->sites.size(); ++site) {
    const auto &before = committed_->authored[site];
    for (const auto operation : committed_->sites[site]) {
      const auto token = operation.token;
      if (token >= MixerSendOffset)
        continue;
      if (operation.tail) {
        const auto prior = std::find_if(committed_->tails.begin(), committed_->tails.end(),
                              [token](const Tail &tail) { return tail.token == token; });
        if (now - prior->frame >= drainFrames_)
          continue;
        draining[token] = true;
        if (seen[token])
          next->attach.push_back(token);
        else
          next->tails.push_back(*prior);
      } else if (!seen[token]) {
        const auto own = std::find(before.begin(), before.end(), token);
        next->tails.push_back({token, site, {own + 1, before.end()}, waitingTail, true});
        next->detach.push_back(token);
      }
    }
  }
  for (size_t token = 0; token < retired_.size(); ++token) {
    if (!seen[token] || !retired_[token] || draining[token])
      continue;
    if (!startup_.historyFree[token]) {
      detail = "The effect has retired and needs fresh processor storage";
      return nullptr;
    }
    next->reactivate.push_back(token);
  }
  for (size_t site = 0; site < next->authored.size(); ++site) {
    const auto &authored = next->authored[site];
    const auto end = authored.size();
    std::vector<std::vector<uint16_t>> at(end + 1);
    for (const auto &tail : next->tails) {
      if (tail.site != site)
        continue;
      size_t anchor = end;
      for (const auto successor : tail.successors) {
        const auto found = std::find(authored.begin(), authored.end(), successor);
        if (found != authored.end()) {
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
      if (position < end)
        operations.push_back({authored[position], false});
    }
  }
  failure = MixerOutcome::Prepared;
  return next;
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
  if (frame_ >= nextExpiry_)
    refreshDrains();
  if (stage_.load(std::memory_order_acquire) == Stage::Pending) {
    auto stage = Stage::Pending;
    if (stage_.compare_exchange_strong(stage, Stage::Processing, std::memory_order_acq_rel))
      adopt();
  }
  consumeScopedWrite();
}

bool MixerRevisionPublication::expired(const Owner &owner) const noexcept {
  return frame_ - owner.frame >= drainFrames_;
}

void MixerRevisionPublication::adopt() noexcept {
  for (const auto token : pending_->attach) {
    if (expired(owners_[token]) && !startup_.historyFree[token]) {
      applyFailure_ = "The effect retired before this revision reached the mixer boundary";
      stage_.store(Stage::Failed, std::memory_order_release);
      return;
    }
  }
  for (const auto token : pending_->attach) {
    auto &owner = owners_[token];
    previousOwners_[token] = owner;
    // A proved history-free processor can start a fresh incarnation if its
    // prior tail crossed expiry after the control thread prepared this edit.
    const auto inherited = expired(owner) ? 1 : gain(1, frame_ - owner.frame, owner.initialGain);
    owner = {inherited < 1 ? Mode::Restore : Mode::Active, frame_, inherited};
  }
  for (const auto token : pending_->reactivate) {
    previousOwners_[token] = owners_[token];
    owners_[token] = {};
  }
  for (const auto token : pending_->detach) {
    auto &owner = owners_[token];
    previousOwners_[token] = owner;
    const auto inherited = owner.mode == Mode::Restore
                               ? gain(2, frame_ - owner.frame, owner.initialGain) : 1;
    owner = {Mode::Tail, frame_, inherited};
  }
  beforeAdoption_ = active_;
  active_ = pending_.get();
  for (size_t index = 0; index < pending_->initialControls.size(); ++index)
    applyScoped(pending_->initialControls[index], &priorControls_[index]);
  refreshDrains();
  adopting_ = true;
}

void MixerRevisionPublication::prepareControls() noexcept {
  for (auto &port : controls_) {
    const auto &owner = owners_[port.token];
    if (owner.mode != Mode::Tail || expired(owner))
      continue;
    if (owner.frame == frame_)
      port.frozen = port.latest;
    port.desired = *port.pointer;
    *port.pointer = port.frozen;
    port.overridden = true;
  }
}

uint64_t MixerRevisionPublication::completeBlock(bool performed) noexcept {
  for (auto &port : controls_) {
    if (port.overridden) {
      *port.pointer = port.desired;
      port.overridden = false;
    } else if (performed && mixerVisited_) {
      port.latest = *port.pointer;
    }
  }
  if (!performed || !mixerVisited_) {
    if (adopting_) {
      // A suspended dispatcher may run again. Keep its prior graph until a
      // full, successful mixer block has actually consumed the revision.
      active_ = beforeAdoption_;
      for (size_t index = 0; index < pending_->initialControls.size(); ++index)
        applyScoped(priorControls_[index]);
      for (const auto token : pending_->attach)
        owners_[token] = previousOwners_[token];
      for (const auto token : pending_->detach)
        owners_[token] = previousOwners_[token];
      for (const auto token : pending_->reactivate)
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
        mixerBound_ && drainFrames_ != 0)
      ready_.store(true, std::memory_order_release);
    return 0;
  }
  adopting_ = false;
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
  for (const auto &tail : active_->tails) {
    auto &owner = owners_[tail.token];
    if (owner.mode != Mode::Tail)
      continue;
    if (expired(owner)) {
      owner.mode = Mode::Retired;
      ++released_;
    } else {
      ++draining_;
      nextExpiry_ = std::min(nextExpiry_, owner.frame + drainFrames_);
    }
  }
}

void MixerRevisionPublication::recordBoundary(uint64_t revision) noexcept {
  highWater_ = std::max(highWater_, static_cast<uint16_t>(active_->audibleOwners + draining_));
  boundarySequence_.fetch_add(1, std::memory_order_acq_rel);
  boundaryFrame_.store(frame_, std::memory_order_relaxed);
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
  if (operation.tail && expired(owner))
    return {};
  const auto elapsed = frame_ - owner.frame;
  if (operation.tail)
    return {token, 1, elapsed, owner.initialGain};
  if (owner.mode == Mode::Restore && elapsed < fadeFrames_)
    return {token, 2, elapsed, owner.initialGain};
  return {token};
}

bool MixerRevisionPublication::stereo(size_t pre, size_t post) const noexcept {
  const auto hasStereo = [this](size_t site) {
    if (site >= active_->sites.size())
      return false;
    return std::any_of(active_->sites[site].begin(), active_->sites[site].end(),
                       [this](const Operation &operation) {
                         return operation.token < MixerSendOffset && startup_.stereo[operation.token] &&
                                (!operation.tail || !expired(owners_[operation.token]));
                       });
  };
  return hasStereo(pre) || hasStereo(post);
}

double MixerRevisionPublication::gain(uint8_t mode, uint64_t elapsed, double initialGain) const noexcept {
  if (mode == 1) {
    if (elapsed >= drainFrames_)
      return 0;
    if (elapsed <= drainFrames_ - fadeFrames_)
      return initialGain;
    return initialGain * (static_cast<double>(drainFrames_ - 1 - elapsed) /
                          static_cast<double>(fadeFrames_ - 1));
  }
  if (mode == 2 && elapsed < fadeFrames_)
    return initialGain + (1 - initialGain) * (static_cast<double>(elapsed) /
                                             static_cast<double>(fadeFrames_ - 1));
  return 1;
}

} // namespace blue
