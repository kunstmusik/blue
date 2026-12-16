#include "ProjectPerformance.h"

#include <algorithm>
#include <cmath>
#include <iomanip>
#include <limits>
#include <locale>
#include <sstream>
#include <tuple>

namespace blue {
namespace {
using Disposition = ProjectPerformanceDisposition;
constexpr uint64_t closed = uint64_t{1} << 63;
constexpr uint64_t maxFrame = uint64_t{1} << 52;
constexpr size_t maxReservedBytes = 16 * 1024 * 1024;

bool terminal(Disposition disposition) noexcept {
  return disposition == Disposition::Cancelled || disposition == Disposition::Finished ||
      disposition == Disposition::RuntimeFailure;
}

ProjectPerformanceReceipt rejected(ProjectPerformanceIdentity identity, const char *diagnostic) {
  return {identity, Disposition::Rejected, {}, {}, diagnostic};
}

bool appendField(std::ostringstream &line, const ProjectInputField &field) {
  line << ' ';
  if (const auto *number = std::get_if<double>(&field)) {
    if (!std::isfinite(*number)) return false;
    line << *number;
    return true;
  }
  const auto &value = std::get<std::string>(field);
  // Stock Csound's line reader interprets a backslash before a quote as an
  // escaped quote. It cannot express a string ending in a literal backslash.
  if ((!value.empty() && value.back() == '\\') ||
      value.find_first_of(std::string_view("\0\r\n", 3)) != std::string::npos) return false;
  line << '"';
  for (const char character : value) {
    if (character == '"') line << '\\';
    line << character;
  }
  line << '"';
  return true;
}
} // namespace

ProjectPerformance::ProjectPerformance(ProjectPerformanceIdentity session, double sampleRate, uint32_t quantum,
                                       csound::CSOUND *csound, const csound::ScoreVoiceApi &host)
    : session_(session), sampleRate_(sampleRate), quantum_(quantum), csound_(csound), host_(host) {}

bool ProjectPerformance::owns(const ProjectPerformanceIdentity &identity) const noexcept {
  return identity.session != 0 && identity.generation != 0 && identity.session == session_.session &&
      identity.generation == session_.generation;
}

bool ProjectPerformance::claimRequest(const ProjectPerformanceIdentity &identity) noexcept {
  if (!owns(identity) || identity.request <= requestHighWater_ ||
      (write_.load(std::memory_order_acquire) & closed)) return false;
  requestHighWater_ = identity.request;
  return true;
}

ProjectPerformanceReceipt ProjectPerformance::submit(const ProjectInputBatch &batch,
                                                      uint64_t revision, uint64_t orchestra) {
  const auto refuse = [&](const char *detail) { return rejected(batch.identity, detail); };
  if (!claimRequest(batch.identity)) return refuse("The project audio request is stale or duplicated");
  if (batch.revision != revision) return refuse("The installed project playback revision changed");
  if (discardedThroughEpoch_ && batch.epoch <= *discardedThroughEpoch_)
    return refuse("The project input epoch was cancelled");
  if (!batch.owner || batch.rows.empty() || batch.rows.size() > capacity ||
      !host_.resolveOwnedTarget || !host_.startOwned || !std::isfinite(sampleRate_) || sampleRate_ <= 0 || !quantum_)
    return refuse("Project input is unavailable or the batch exceeds the voice capacity");

  std::vector<Prepared> prepared;
  prepared.reserve(batch.rows.size());
  std::array<size_t, capacity> available;
  size_t free = 0;
  for (size_t i = 0; i < slots_.size(); ++i)
    if (!slots_[i].inUse) available[free++] = i;
  if (free < batch.rows.size()) return refuse("Project input voice capacity is exhausted");

  auto write = write_.load(std::memory_order_acquire);
  if (write & closed) return refuse("The project audio session ended");
  auto bytes = reservedBytes_;
  for (const auto &row : batch.rows) {
    if (!row.token || std::any_of(slots_.begin(), slots_.end(), [&](const auto &slot) {
          return slot.inUse && slot.prepared.token == row.token;
        }) || std::any_of(prepared.begin(), prepared.end(), [&](const auto &event) { return event.token == row.token; }))
      return refuse("A project input voice token is missing or duplicated");
    if (row.onsetFrames > maxFrame || !std::isfinite(row.duration) ||
        row.pfields.size() > host_.info.maxPfields - std::min<uint32_t>(host_.info.maxPfields, 3))
      return refuse("A project input row exceeds the host timing or p-field limits");
    const auto *name = std::get_if<std::string>(&row.instrument);
    const auto p1 = name ? 0 : std::get<double>(row.instrument);
    csound::ScoreOwnedTarget target{};
    if (!host_.resolveOwnedTarget(csound_, row.target, p1, name ? name->c_str() : nullptr, &target))
      return refuse("A project input target is unavailable on the installed orchestra");

    const auto delay = ((row.onsetFrames + quantum_ / 2) / quantum_) * quantum_;
    if (delay > maxFrame) return refuse("A project input onset exceeds the host frame limit");
    double scheduled = row.duration;
    if (row.duration > 0) {
      const auto end = static_cast<long double>(row.onsetFrames) +
          static_cast<long double>(row.duration) * sampleRate_;
      if (end > maxFrame) return refuse("A project input duration exceeds the host frame limit");
      const auto rounded = std::floor(end / quantum_ + 0.5L) * quantum_;
      scheduled = std::max(std::numeric_limits<double>::min(), static_cast<double>((rounded - delay) / sampleRate_));
    } else if (row.duration < 0) {
      // Csound ties a matching p1 if a prior activation has an indefinite
      // off-time. A managed hold has a scheduling horizon outside the
      // supported clock, with its true signed p3 exposed inside the voice.
      scheduled = static_cast<double>(maxFrame) / sampleRate_;
    }
    std::ostringstream line;
    line.imbue(std::locale::classic());
    line << std::setprecision(std::numeric_limits<double>::max_digits10)
         << "i " << target.dispatchP1 << " 0 " << scheduled;
    auto stringBytes = host_.info.maxOwnedStringBytes;
    for (const auto &value : row.pfields) {
      if (const auto *field = std::get_if<std::string>(&value)) {
        if (field->size() >= stringBytes)
          return refuse("The project input strings exceed Csound's live score field buffer");
        stringBytes -= field->size() + 1;
      }
      if (!appendField(line, value)) return refuse("A project input p-field cannot be represented by this Csound host");
    }
    line << '\n';
    auto scoreLine = line.str();
    if (scoreLine.size() > maxReservedBytes - bytes)
      return refuse("Project input score-line storage is exhausted");
    bytes += scoreLine.size();
    prepared.push_back({batch.identity, batch.owner, row.token, revision, orchestra, delay,
                        write + prepared.size(), target, static_cast<double>(row.onsetFrames) / sampleRate_,
                        row.duration, std::move(scoreLine)});
  }

  for (size_t i = 0; i < prepared.size(); ++i) {
    const auto index = available[i];
    auto &slot = slots_[index];
    slot.prepared = std::move(prepared[i]);
    slot.inUse = true;
    slot.readMarks = 0;
    slot.cancellation.store(0, std::memory_order_relaxed);
    slot.publishedMarks.store(0, std::memory_order_relaxed);
    pending_[(write + i) % capacity] = index;
  }
  const auto next = write + prepared.size();
  if (!write_.compare_exchange_strong(write, next, std::memory_order_release, std::memory_order_relaxed)) {
    for (size_t i = 0; i < prepared.size(); ++i) slots_[available[i]].inUse = false;
    return refuse("The project audio session ended");
  }
  epochHighWater_ = std::max(epochHighWater_, batch.epoch);
  reservedBytes_ = bytes;
  return {batch.identity, Disposition::Admitted, {}, {}, {}};
}

void ProjectPerformance::cancel(uint64_t owner, std::optional<uint64_t> token) noexcept {
  const auto mark = cancelledThrough_.load(std::memory_order_relaxed) + 1;
  for (auto &slot : slots_) {
    if (slot.inUse && (!owner || slot.prepared.owner == owner) && (!token || slot.prepared.token == *token) &&
        slot.cancellation.load(std::memory_order_relaxed) == 0)
      slot.cancellation.store(mark, std::memory_order_relaxed);
  }
  cancelledThrough_.store(mark, std::memory_order_release);
}

ProjectPerformanceReceipt ProjectPerformance::release(const ProjectInputRelease &request) {
  if (!request.owner || !claimRequest(request.identity))
    return rejected(request.identity, "The project audio request is stale or duplicated");
  cancel(request.owner, request.token);
  return {request.identity, Disposition::Admitted, {}, request.token, {}};
}

ProjectPerformanceReceipt ProjectPerformance::panic(const ProjectPerformanceIdentity &identity) {
  if (!claimRequest(identity)) return rejected(identity, "The project audio request is stale or duplicated");
  discardedThroughEpoch_ = epochHighWater_;
  cancel(0, {});
  return {identity, Disposition::Admitted, {}, {}, {}};
}

std::vector<ProjectPerformanceReceipt> ProjectPerformance::read(const ProjectPerformanceIdentity &identity) {
  if (!owns(identity) || !identity.request || identity.request < lastRead_)
    return {rejected(identity, "The project audio receipt request is stale")};
  if (identity.request == lastRead_) return lastReadReceipts_;

  std::vector<std::pair<uint64_t, ProjectPerformanceReceipt>> ordered;
  std::array<size_t, capacity> observed{};
  for (size_t index = 0; index < slots_.size(); ++index) {
    const auto &slot = slots_[index];
    if (!slot.inUse) continue;
    const auto limit = observed[index] = slot.publishedMarks.load(std::memory_order_acquire);
    for (auto i = slot.readMarks; i < limit; ++i) {
      const auto &mark = slot.marks[i];
      ordered.emplace_back(mark.order, ProjectPerformanceReceipt{slot.prepared.request, mark.disposition,
          mark.frame, slot.prepared.token, mark.diagnostic ? mark.diagnostic : ""});
    }
  }
  std::sort(ordered.begin(), ordered.end(), [](const auto &left, const auto &right) { return left.first < right.first; });
  std::vector<ProjectPerformanceReceipt> receipts;
  receipts.reserve(ordered.size());
  for (auto &receipt : ordered) receipts.push_back(std::move(receipt.second));
  lastReadReceipts_ = receipts;
  lastRead_ = identity.request;
  for (size_t index = 0; index < slots_.size(); ++index) {
    auto &slot = slots_[index];
    if (!slot.inUse || observed[index] == slot.readMarks) continue;
    slot.readMarks = observed[index];
    if (terminal(slot.marks[slot.readMarks - 1].disposition)) {
      reservedBytes_ -= slot.prepared.scoreLine.size();
      slot.prepared = {};
      slot.inUse = false;
    }
  }
  return receipts;
}

void ProjectPerformance::report(Slot &slot, Disposition disposition, uint64_t frame,
                                const char *diagnostic) noexcept {
  const auto count = slot.publishedMarks.load(std::memory_order_relaxed);
  if (terminal(disposition)) {
    slot.phase = Phase::Unused;
    --active_;
  }
  slot.marks[count] = {disposition, frame, ++reportOrder_, diagnostic};
  slot.publishedMarks.store(count + 1, std::memory_order_release);
}

bool ProjectPerformance::boundary(uint64_t frame, uint64_t revision, uint64_t orchestra, bool changing) noexcept {
  const auto write = write_.load(std::memory_order_acquire) & ~closed;
  const auto cancelled = cancelledThrough_.load(std::memory_order_acquire);
  const auto isCancelled = [cancelled](const Slot &slot) {
    const auto mark = slot.cancellation.load(std::memory_order_relaxed);
    return mark && mark <= cancelled;
  };
  const auto current = [&](const Slot &slot) {
    return slot.prepared.revision == revision && slot.prepared.orchestra == orchestra;
  };
  if (!changing) {
    for (; observed_ < write; ++observed_) {
      auto &slot = slots_[pending_[observed_ % capacity]];
      ++active_;
      slot.phase = Phase::Waiting;
      if (!current(slot) || frame > maxFrame - slot.prepared.delay) {
        report(slot, Disposition::Cancelled, frame, "The installed project playback or Orchestra revision changed");
        continue;
      }
      slot.due = frame + slot.prepared.delay;
    }
  }
  if (!active_) return false;
  std::array<Slot *, capacity> due;
  size_t count = 0;
  for (auto &slot : slots_) {
    if (slot.phase == Phase::Waiting) {
      if (isCancelled(slot)) report(slot, Disposition::Cancelled, frame);
      else if (slot.due <= frame) due[count++] = &slot;
    } else if (slot.phase == Phase::Sounding && isCancelled(slot)) {
      uint32_t state = 0;
      if (host_.release(csound_, &slot.activation, &state) != 0)
        report(slot, Disposition::RuntimeFailure, frame, "Csound lost an owned project input activation");
      else
        slot.phase = Phase::Releasing;
    }
  }
  std::sort(due.begin(), due.begin() + count, [](const Slot *left, const Slot *right) {
    return std::tie(left->due, left->prepared.order) < std::tie(right->due, right->prepared.order);
  });
  bool dispatched = false;
  for (size_t i = 0; i < count; ++i) {
    auto &slot = *due[i];
    const auto &event = slot.prepared;
    const auto result = host_.startOwned(csound_,
        {event.target, event.audibleStart, event.audibleDuration, event.scoreLine.c_str()}, &slot.activation);
    if (result == -2) {
      report(slot, Disposition::Cancelled, frame, "The installed project input target changed before onset");
    } else if (result != 0) {
      report(slot, Disposition::RuntimeFailure, frame, "Csound could not start a reserved project input voice");
    } else {
      slot.phase = Phase::Starting;
      dispatched = true;
    }
  }
  return dispatched;
}

void ProjectPerformance::performed(uint64_t frame) noexcept {
  if (!active_) return;
  for (auto &slot : slots_) {
    if (slot.phase == Phase::Starting) {
      uint32_t outcome = 0;
      if (host_.ownedTrigger(csound_, &slot.activation, &outcome) != 0 || (outcome != 1 && outcome != 3)) {
        host_.acknowledgeOwned(csound_, &slot.activation);
        report(slot, Disposition::RuntimeFailure, frame, "Csound rejected initialization of the project input voice");
        continue;
      }
      slot.phase = Phase::Sounding;
      if (outcome == 1) report(slot, Disposition::Started, frame);
    } else if (slot.phase == Phase::Releasing && slot.publishedMarks.load(std::memory_order_relaxed) == 1) {
      report(slot, Disposition::Released, frame);
    }
    if (slot.phase != Phase::Sounding && slot.phase != Phase::Releasing) continue;
    uint32_t activation = 0;
    if (host_.activation(csound_, &slot.activation, &activation) != 0) {
      report(slot, Disposition::RuntimeFailure, frame, "Csound lost an owned project input activation");
    } else if (activation == 3 && host_.acknowledgeOwned(csound_, &slot.activation) == 0) {
      report(slot, Disposition::Finished, frame);
    }
  }
}

void ProjectPerformance::end(uint64_t frame, bool failed) noexcept {
  const auto write = write_.fetch_or(closed, std::memory_order_acq_rel) & ~closed;
  for (; observed_ < write; ++observed_) {
    slots_[pending_[observed_ % capacity]].phase = Phase::Waiting;
    ++active_;
  }
  for (auto &slot : slots_)
    if (slot.phase != Phase::Unused)
      report(slot, failed ? Disposition::RuntimeFailure : Disposition::Cancelled, frame,
             "The project audio session ended");
}

} // namespace blue
