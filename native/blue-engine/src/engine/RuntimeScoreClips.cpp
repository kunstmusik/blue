#include "RuntimeScoreSession.h"

#include <algorithm>
#include <filesystem>
#include <cmath>
#include <iterator>
#include <unordered_map>

namespace blue {
namespace {

using Rejection = RuntimeScoreRejectionKind;

// Frame arithmetic can land on either side of a musically exact onset or wrap.
long double phaseTolerance(long double duration) noexcept {
  return std::min(1e-7L, duration * 1e-12L);
}

long double phaseInCycle(long double elapsed, long double duration) noexcept {
  const auto phase = std::fmod(elapsed, duration);
  const auto tolerance = phaseTolerance(duration);
  return phase <= tolerance || duration - phase <= tolerance ? 0 : phase;
}

} // namespace

long double RuntimeScoreSession::PreparedRevision::nextLaunchFrame(uint64_t now) const noexcept {
  if (clipGrid.empty()) return now;
  const auto next = std::upper_bound(clipGrid.begin(), clipGrid.end(), now,
      [](uint64_t frame, const GridSegment &segment) { return frame < segment.startFrame; });
  const auto &grid = *std::prev(next);
  const auto boundary = grid.startFrame +
      std::ceil((now - grid.startFrame) / grid.intervalFrames) * grid.intervalFrames;
  return next == clipGrid.end() ? boundary : std::min(boundary, next->startFrame);
}

size_t RuntimeScoreSession::PreparedRevision::clipIndex(uint64_t id) const noexcept {
  const auto found = std::lower_bound(clips.begin(), clips.end(), id,
      [](const auto &clip, uint64_t value) { return clip->id < value; });
  return found != clips.end() && (*found)->id == id ? static_cast<size_t>(found - clips.begin()) : clips.size();
}

long double RuntimeScoreSession::ClipCursor::positionAt(long double frame, const PreparedClip &nextCycle) const noexcept {
  if (!started || complete || (stopFrame && *stopFrame < frame)) return 0;
  const auto elapsed = frame - (origin + cycle * playing->duration);
  if (elapsed < 0) return 0;
  if (elapsed < playing->duration) return phaseInCycle(elapsed, playing->duration);
  // A retained edit becomes audible at this very wrap, before its cursor advances.
  return playing->loop ? phaseInCycle(elapsed - playing->duration, nextCycle.duration) : 0;
}

// A finite score event may start up to one control block after its onset,
// and Csound can retain its record until the block after its endpoint.
size_t RuntimeScoreSession::PreparedClip::peakVoiceRecords(uint32_t quantum) const {
  std::vector<std::pair<long double, int>> edges;
  edges.reserve(events.size() * (loop ? 4 : 2));
  size_t baseline = 0;
  for (const auto &event : events) {
    const long double length = event.endFrame - event.startFrame + 2 * quantum;
    auto end = event.startFrame + length;
    if (loop) {
      // Fold each periodic interval onto a single pass, retaining the voices
      // that are still present when the pass begins.
      const auto fullCycles = static_cast<size_t>(length / duration);
      baseline += fullCycles;
      end -= fullCycles * duration;
      if (end > duration) {
        ++baseline;
        end -= duration;
      }
    }
    edges.emplace_back(event.startFrame, 1);
    edges.emplace_back(end, -1);
  }
  std::sort(edges.begin(), edges.end());
  auto count = static_cast<int>(baseline);
  int maximum = count;
  for (size_t index = 0; index < edges.size();) {
    const auto time = edges[index].first;
    do {
      count += edges[index++].second;
    } while (index < edges.size() && edges[index].first == time);
    maximum = std::max(maximum, count);
  }
  return static_cast<size_t>(maximum);
}

size_t RuntimeScoreSession::PreparedClip::peakStarts(uint32_t quantum) const noexcept {
  const auto count = events.size();
  const auto onset = [&](size_t index) {
    return events[index % count].startFrame + (index >= count ? duration : 0);
  };
  size_t first = 0;
  size_t maximum = 0;
  for (size_t last = 0; last < count * (loop ? 2 : 1); ++last) {
    while (onset(last) - onset(first) >= quantum) ++first;
    maximum = std::max(maximum, last - first + 1);
  }
  return maximum;
}

size_t RuntimeScoreSession::PreparedClip::peakStartsThroughWrapTo(const PreparedClip &next) const noexcept {
  // The outgoing tail and incoming head can round to the same control block.
  return this == &next ? startsPerBlock
      : std::max({startsPerBlock, next.startsPerBlock, lastBlockStarts + next.firstBlockStarts});
}

size_t RuntimeScoreSession::PreparedClip::peakVoicesThroughWrapTo(const PreparedClip &next) const noexcept {
  return this == &next ? peakVoices : std::max(peakVoices, voicesAtWrap + next.peakVoices);
}

bool RuntimeScoreSession::hasSharedReaderFields(const RuntimeScoreEvent &event) noexcept {
  const auto &fields = event.pfields;
  const bool fixedReader = fields.size() == 12 || fields.size() == 14;
  const bool numericFilename = fields.size() > 14 && fields[3] == static_cast<double>(fields.size() - 14);
  return (fixedReader || numericFilename) && std::isfinite(fields[5]) && fields[5] >= 0;
}

std::optional<RuntimeScoreReaderIssue> RuntimeScoreSession::prepareSharedReader(PreparedEvent &event) {
  using Issue = RuntimeScoreReaderIssue;
  const auto &fields = event.event.pfields;
  const bool needsPreparedReader = host_.isPreparedReaderTarget && host_.isPreparedReaderTarget(csound_, fields[0]);
  if (!needsPreparedReader) return std::nullopt;
  if (!host_.prepareReader || !host_.dispatchWithReader) return Issue::UNSUPPORTED;
  if (!event.reader || fields.size() <= 14 || fields[3] != static_cast<double>(fields.size() - 14)) {
    return Issue::INVALID_BINDING;
  }
  const auto &entry = *event.reader;
  if (!entry.mediaId || !entry.mediaRevision) return Issue::INVALID_BINDING;
  const auto length = fields.size() - 14;
  std::string path;
  path.reserve(length);
  for (size_t i = 0; i < length; ++i) {
    const auto code = fields[i + 12];
    if (!(code >= 1 && code <= 255) || code != std::trunc(code)) return Issue::INVALID_BINDING;
    path.push_back(static_cast<char>(code));
  }
  if (!std::filesystem::path(path).is_absolute()) return Issue::INVALID_BINDING;
  const auto key = std::make_tuple(path, entry.mediaId, entry.mediaRevision, entry.clipInstanceId == 0);
  auto found = preparedReaderStorage_.find(key);
  if (found == preparedReaderStorage_.end()) {
    constexpr size_t maxReaderSamples = 256 * 1024 * 1024 / sizeof(double);
    auto loaded = host_.prepareReader(csound_, path.c_str(), sampleRate_, maxReaderSamples - reservedReaderSamples_);
    if (!loaded.reader) return loaded.issue;
    found = preparedReaderStorage_.emplace(key, std::move(loaded.reader)).first;
    reservedReaderSamples_ += found->second->samples.size();
  }
  event.preparedReader = found->second;
  // An arbitrary later join, seek, loop or legato can select any remaining
  // rendered frame. A proven interpolation mode and valid extreme cursors
  // qualify the entire interval, including entries far past the authored start.
  const auto lastFrame = entry.renderedEnd - entry.entryFrame - 1;
  if (event.preparedReader->arithmetic == RuntimeScoreReaderMath::IntegerOnly) return Issue::UNSUPPORTED;
  if (!preparedReaderEntry(event, 0) || !preparedReaderEntry(event, lastFrame)) return Issue::INVALID_ENTRY;
  return std::nullopt;
}

bool RuntimeScoreSession::preparedReaderEntry(const PreparedEvent &event, long double offset) const noexcept {
  if (!event.preparedReader) return true;
  const auto &fields = event.event.pfields;
  const auto seconds = fields[4] + (fields[5] + static_cast<double>(offset / sampleRate_));
  return event.preparedReader->entry(seconds, sampleRate_).has_value();
}

bool RuntimeScoreSession::prepareClips(std::vector<RuntimeScoreClip> clips, long double framesPerBeat, PreparedRevision &revision,
                                       RuntimeScoreRejection &failure,
                                       std::optional<RuntimeScoreSharedReaderDiagnostic> &readerDiagnostic,
                                       RuntimeScorePrivateBindings *privateBindings) {
  if (clips.size() > RUNTIME_SCORE_MAX_CLIPS) return false;
  clipStorage_.erase(std::remove_if(clipStorage_.begin(), clipStorage_.end(),
      [](const auto &cycle) { return cycle.use_count() == 1; }), clipStorage_.end());
  std::sort(clips.begin(), clips.end(), [](const auto &left, const auto &right) {
    return left.instanceId < right.instanceId;
  });
  const auto *previous = activeRevision_.load(std::memory_order_acquire);
  std::unordered_set<uint32_t> destinationTracks;
  size_t totalEvents = shared_ ? revision.events.size() : 0;
  size_t totalStarts = 0;
  size_t totalVoices = 0;
  const bool hasScheduledStops = std::any_of(clips.begin(), clips.end(),
      [](const auto &clip) { return clip.stopRevision != 0; });
  for (auto &clip : clips) {
    totalEvents += clip.events.size();
    const long double duration = clip.durationBeats * framesPerBeat;
    if (clip.instanceId == 0 || (!revision.clips.empty() && revision.clips.back()->id == clip.instanceId) ||
        !std::isfinite(clip.durationBeats) || clip.durationBeats <= 0 ||
        clip.durationBeats > RUNTIME_SCORE_MAX_CLIP_BEATS || !(duration > 0 && duration <= 0x1p52) ||
        (clip.loop && duration < quantum_) || totalEvents > RUNTIME_SCORE_MAX_EVENTS) return false;

    if ((!clip.trackKey && revision.launchMode == ClipLaunchMode::FromClip) ||
        (!shared_ && clip.trackKey && !clip.stopRevision && !destinationTracks.insert(clip.trackKey).second) ||
        (clip.audioReader && (clip.events.size() != 1 || clip.events[0].startBeat != 0 ||
                              clip.events[0].endBeat != clip.durationBeats))) return false;
    PreparedClip prepared{clip.instanceId, duration, clip.loop, {}, clip.trackKey, clip.audioReader};
    const auto mapping = revision.orchestraTrackTargets.find(clip.trackKey);
    if (mapping != revision.orchestraTrackTargets.end()) prepared.orchestraTrackTarget = mapping->second;
    prepared.durationBeats = clip.durationBeats;
    prepared.events.reserve(clip.events.size());
    const auto oldIndex = previous ? previous->clipIndex(prepared.id) : 0;
    const auto old = previous && oldIndex < previous->clips.size()
        ? previous->clips[oldIndex] : nullptr;
    if (old && (old->trackKey != clip.trackKey || old->audioReader != clip.audioReader)) return false;
    std::unordered_map<uint64_t, const PreparedEvent *> priorEvents;
    if (old && orchestraLayout_) {
      priorEvents.reserve(old->events.size());
      for (const auto &event : old->events) priorEvents.try_emplace(event.event.key, &event);
    }
    for (auto &event : clip.events) {
      std::shared_ptr<const RuntimeScorePrivateVoice> privateVoice;
      if (privateBindings) {
        const auto found = privateBindings->find({clip.instanceId, event.key});
        if (found != privateBindings->end()) {
          privateVoice = std::move(found->second);
          privateBindings->erase(found);
        }
      }
      const long double start = event.startBeat * framesPerBeat;
      const long double end = event.endBeat * framesPerBeat;
      if (!(start >= 0 && end > start && end <= duration) ||
          (!prepared.events.empty() && prepared.events.back().startFrame > start) ||
          event.pfields.size() < 3 || event.pfields.size() > host_.info.maxPfields ||
          (privateVoice ? !host_.dispatchPrivate :
           (host_.supportsTarget && !host_.supportsTarget(csound_, event.pfields[0])))) return false;
      const auto eventKey = event.key;
      const auto rejectReader = [&](RuntimeScoreReaderIssue issue) {
        failure.kind = RuntimeScoreRejectionKind::STALE_BINDINGS;
        readerDiagnostic = RuntimeScoreSharedReaderDiagnostic{issue, clip.trackKey, clip.instanceId, eventKey};
        return false;
      };
      std::optional<RuntimeScoreSharedReaderEntry> reader;
      if (shared_ && clip.audioReader) {
        if (!hasSharedReaderFields(event)) return rejectReader(RuntimeScoreReaderIssue::INVALID_BINDING);
        for (const auto &entry : revision.sharedReaderEntries) {
          if (entry.clipInstanceId != clip.instanceId) continue;
          if (reader || entry.eventKey != event.key || !entry.mediaId || !entry.mediaRevision) {
            return rejectReader(RuntimeScoreReaderIssue::INVALID_BINDING);
          }
          if (entry.entryFrame < entry.renderedStart || entry.entryFrame >= entry.renderedEnd) {
            return rejectReader(RuntimeScoreReaderIssue::INVALID_ENTRY);
          }
          reader = entry;
        }
      }
      if (!privateVoice) {
        rememberOrchestraP1(prepared.orchestraP1, event.pfields[0]);
        rememberOrchestraP1(revision.orchestraP1, event.pfields[0]);
      }
      const auto prior = priorEvents.find(event.key);
      const auto owner = privateVoice ? 0 :
          bindOrchestraEvent(event, prior != priorEvents.end() ? prior->second : nullptr);
      prepared.events.push_back({std::move(event), start, end, clip.trackKey, 0, reader, false, {}, owner});
      auto &row = prepared.events.back();
      if (privateVoice) {
        if (clip.audioReader || row.event.trackTarget || !orchestraLayout_) return false;
        row.privateVoice = std::move(privateVoice);
        privateVoiceStorage_.try_emplace(row.privateVoice.get(), row.privateVoice);
      }
      if (row.event.trackTarget) {
        if (clip.audioReader ||
            !bindTrackOrchestraEvent(row, prior != priorEvents.end() ? prior->second : nullptr,
                                    prepared.orchestraTrackTarget, prepared.orchestraFallbacks)) return false;
        if (row.trackOverrideP1) {
          rememberOrchestraP1(prepared.orchestraP1, row.trackOverrideP1);
          rememberOrchestraP1(revision.orchestraP1, row.trackOverrideP1);
          if (row.trackFallbackOwner) {
            rememberOrchestraP1(prepared.orchestraP1, row.event.trackTarget->originalP1);
            rememberOrchestraP1(revision.orchestraP1, row.event.trackTarget->originalP1);
          }
        }
      }
      if (owner && !row.trackOverrideP1)
        prepared.orchestraOwners.emplace_back(static_cast<uint32_t>(row.event.pfields[0]), owner);
      if (shared_ && clip.audioReader && host_.isPreparedReaderTarget &&
          !host_.isPreparedReaderTarget(csound_, row.event.pfields[0])) {
        return rejectReader(RuntimeScoreReaderIssue::INVALID_BINDING);
      }
      if (!row.privateVoice) {
        if (const auto issue = prepareSharedReader(row)) return rejectReader(*issue);
      }
    }

    std::shared_ptr<const PreparedClip> cycle;
    if (old) {
      if (old->duration == duration && old->loop == clip.loop &&
          std::equal(old->events.begin(), old->events.end(), prepared.events.begin(), prepared.events.end(),
                     [](const auto &left, const auto &right) {
            return left.startFrame == right.startFrame && left.endFrame == right.endFrame &&
                   left.event.key == right.event.key && left.event.pfields == right.event.pfields &&
                   left.reader == right.reader && left.orchestraOwner == right.orchestraOwner &&
                   left.privateVoice == right.privateVoice &&
                   left.event.trackTarget == right.event.trackTarget &&
                   left.trackOverrideP1 == right.trackOverrideP1 &&
                   left.trackFallbackOwner == right.trackFallbackOwner;
          })) cycle = old;
      else if (!old->loop || !clip.loop) return false;
    }
    if (!cycle) {
      std::sort(prepared.orchestraOwners.begin(), prepared.orchestraOwners.end());
      prepared.orchestraOwners.erase(std::unique(prepared.orchestraOwners.begin(), prepared.orchestraOwners.end()),
                                     prepared.orchestraOwners.end());
      auto &fallbacks = prepared.orchestraFallbacks.owners;
      std::sort(fallbacks.begin(), fallbacks.end());
      fallbacks.erase(std::unique(fallbacks.begin(), fallbacks.end()), fallbacks.end());
      prepared.contentRevision = revision.revision;
      prepared.peakVoices = prepared.peakVoiceRecords(quantum_);
      prepared.startsPerBlock = prepared.peakStarts(quantum_);
      for (const auto &event : prepared.events) {
        if (event.startFrame < quantum_) ++prepared.firstBlockStarts;
        if (event.startFrame > duration - quantum_) ++prepared.lastBlockStarts;
        if (clip.loop) {
          // Count previous passes whose voice record can still be live at the wrap.
          const auto end = event.endFrame + 2 * quantum_;
          prepared.voicesAtWrap += static_cast<size_t>(std::ceil(end / duration) - 1);
        }
      }
      cycle = std::make_shared<const PreparedClip>(std::move(prepared));
      clipStorage_.push_back(cycle);
    }
    totalStarts += cycle->startsPerBlock;
    if (cycle->startsPerBlock > RUNTIME_SCORE_MAX_DUE_EVENTS ||
        (!shared_ && !hasScheduledStops && totalStarts > RUNTIME_SCORE_MAX_DUE_EVENTS)) {
      failure = {Rejection::STARTS_PER_BLOCK, RUNTIME_SCORE_MAX_DUE_EVENTS};
      return false;
    }
    totalVoices += cycle->peakVoices;
    if (!shared_ && revision.predecessor == 0 && totalVoices > capacity_) {
      failure = {Rejection::VOICE_RECORDS, capacity_};
      return false;
    }
    if (clip.stopRevision > revision.revision) return false;
    revision.clipStops[revision.clips.size()] = clip.stopRevision;
    revision.clips.push_back(std::move(cycle));
  }
  return true;
}

RuntimeScoreRejectionKind RuntimeScoreSession::adoptClips(const PreparedRevision &next,
                                                          const PreparedRevision *previous) noexcept {
  std::array<ClipCursor, RUNTIME_SCORE_MAX_CLIPS> staged{};
  size_t remainingVoices = 0, startsBeforeLaunch = 0, startsAfterLaunch = 0;
  size_t before = 0;
  const auto launchFrame = next.nextLaunchFrame(transport_.frame());
  for (size_t index = 0; index < next.clips.size(); ++index) {
    const auto &clip = *next.clips[index];
    if (previous) {
      while (before < previous->clips.size() && previous->clips[before]->id < clip.id) ++before;
    }
    const bool retained = previous && before < previous->clips.size() && previous->clips[before]->id == clip.id;
    auto &cursor = staged[index];
    if (retained) cursor = clipCursors_[before];
    else {
      cursor.playing = next.clips[index];
      cursor.origin = launchFrame;
      if (next.launchMode == ClipLaunchMode::FromProject) {
        cursor.entryReference = launchFrame;
      } else if (next.launchMode == ClipLaunchMode::FromClip && previous) {
        for (size_t j = 0; j < previous->clips.size(); ++j) {
          const auto &old = *previous->clips[j];
          const auto &source = clipCursors_[j];
          if (old.trackKey != clip.trackKey || !source.started || source.complete) continue;
          if (launchFrame == transport_.frame()) cursor.entryReference = source.positionAt(launchFrame, old);
          else cursor.phaseSource = old.id;
          break;
        }
      }
    }
    const auto stopRevision = next.clipStops[index];
    if (!stopRevision) {
      cursor.stopFrame.reset();
      cursor.stopRevision = 0;
    } else if (!retained || (stopRevision != next.revision && previous->clipStops[before] != stopRevision))
      return Rejection::INVALID_SCORE;
    else if (stopRevision == next.revision) {
      // Without a grid this is a conditional queue cancellation. A late
      // request cannot cut off a clip whose first block has already sounded.
      if (!cursor.started) {
        cursor.complete = true;
        cursor.stopFrame.reset();
        cursor.stopRevision = 0;
      } else if (!cursor.complete && !next.clipGrid.empty()) {
        cursor.stopFrame = launchFrame;
        cursor.stopRevision = stopRevision;
      }
    }
    if (!cursor.started) cursor.playing = next.clips[index];
    if (staged[index].complete) continue;
    const auto &current = *staged[index].playing;
    const auto peakStarts = current.peakStartsThroughWrapTo(clip);
    remainingVoices += current.peakVoicesThroughWrapTo(clip);
    // A block dispatches either side of the launch. Instrument release tails
    // still reserve voice records, but never consume another note start.
    if (cursor.origin < launchFrame) startsBeforeLaunch += peakStarts;
    if (!cursor.stopFrame || *cursor.stopFrame > launchFrame) startsAfterLaunch += peakStarts;
  }
  if (std::max(startsBeforeLaunch, startsAfterLaunch) > RUNTIME_SCORE_MAX_DUE_EVENTS)
    return Rejection::STARTS_PER_BLOCK;
  for (const auto &voice : voices_) {
    const auto index = next.clipIndex(voice.clipId);
    if (voice.releasing || index == next.clips.size() || staged[index].complete) ++remainingVoices;
  }
  if (remainingVoices > capacity_) return Rejection::VOICE_RECORDS;

  clipCursors_ = staged;
  const auto finished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
    return next.clipIndex(voice.clipId) == next.clips.size() && release(voice);
  });
  voices_.erase(finished, voices_.end());
  return Rejection::NONE;
}

void RuntimeScoreSession::dispatchClips(const PreparedRevision &active) noexcept {
  struct Start {
    const PreparedEvent *event;
    uint64_t instanceId;
    uint64_t cycle;
    long double end;
    long double duration;
  };
  std::array<Start, RUNTIME_SCORE_MAX_DUE_EVENTS> due;
  // On a wrap, due[] may still point into the outgoing pass until all starts have dispatched.
  std::array<std::shared_ptr<const PreparedClip>, RUNTIME_SCORE_MAX_CLIPS> outgoing;
  size_t count = 0;
  const long double now = transport_.frame();
  std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> stopped;
  // Resolve queued sources before releasing outgoing voices or advancing either
  // Track. A stopped/deleted source falls back to the beginning of the incoming clip.
  for (size_t index = 0; index < active.clips.size(); ++index) {
    auto &cursor = clipCursors_[index];
    if (!cursor.phaseSource || cursor.complete || now < cursor.origin) continue;
    const auto source = active.clipIndex(cursor.phaseSource);
    if (source < active.clips.size())
      cursor.entryReference = clipCursors_[source].positionAt(cursor.origin, *active.clips[source]);
    cursor.phaseSource = 0;
  }
  size_t stopCount = 0;
  for (size_t index = 0; index < active.clips.size(); ++index) {
    auto &cursor = clipCursors_[index];
    if (cursor.stopFrame && *cursor.stopFrame <= now) {
      cursor.complete = true;
      cursor.stopFrame.reset();
      cursor.stopRevision = 0;
      stopped[stopCount++] = active.clips[index]->id;
    }
  }
  if (stopCount) {
    const auto finished = std::remove_if(voices_.begin(), voices_.end(), [&](Voice &voice) {
      return std::binary_search(stopped.begin(), stopped.begin() + stopCount, voice.clipId) && release(voice);
    });
    voices_.erase(finished, voices_.end());
  }
  const auto capacity = std::min<size_t>(due.size(), capacity_ - voices_.size());
  for (size_t index = 0; index < active.clips.size(); ++index) {
    auto &cursor = clipCursors_[index];
    if (cursor.complete || now < cursor.origin) continue;
    long double entryPhase = 0;
    if (!cursor.started) {
      cursor.started = true;
      const auto &clip = *cursor.playing;
      entryPhase = phaseInCycle(cursor.entryReference, clip.duration);
      cursor.origin -= entryPhase;
      if (entryPhase > 0 && !clip.audioReader) {
        const auto tolerance = phaseTolerance(clip.duration);
        cursor.nextEvent = std::lower_bound(clip.events.begin(), clip.events.end(), entryPhase - tolerance,
            [](const auto &event, long double frame) { return event.startFrame < frame; }) - clip.events.begin();
      }
    }
    // Loops are at least one quantum, so a block can cover at most one wrap.
    while (true) {
      const auto &clip = *cursor.playing;
      const auto start = cursor.origin + cursor.cycle * clip.duration;
      const auto wrap = start + clip.duration;
      const auto dueThrough = now + phaseTolerance(clip.duration);
      while (cursor.nextEvent < clip.events.size()) {
        const auto &event = clip.events[cursor.nextEvent];
        if (start + event.startFrame > dueThrough) break;
        // A partial file pass can expire between its grid line and this first control block.
        if (clip.audioReader && entryPhase > 0 && start + event.endFrame <= now) {
          ++cursor.nextEvent;
          continue;
        }
        if (count == capacity) {
          // A Csound instrument can extend its release beyond its authored
          // duration. Fail this boundary before sending a partial block.
          recordDispatchFailure(0, -3);
          return;
        }
        const auto eventStart = clip.audioReader ? std::max(event.startFrame, entryPhase) : event.startFrame;
        due[count++] = {&event, clip.id, cursor.cycle, start + event.endFrame, event.endFrame - eventStart};
        ++cursor.nextEvent;
      }
      if (wrap > dueThrough) break;
      if (!clip.loop) {
        cursor.complete = true;
        cursor.stopFrame.reset();
        cursor.stopRevision = 0;
        break;
      }
      if (cursor.playing != active.clips[index]) {
        outgoing[index] = std::move(cursor.playing);
        cursor.playing = active.clips[index];
        cursor.origin = wrap;
        cursor.cycle = 0;
      } else {
        ++cursor.cycle;
      }
      cursor.nextEvent = 0;
      entryPhase = 0;
    }
  }
  for (size_t index = 0; index < count && !faulted_; ++index) {
    const auto &start = due[index];
    dispatch(*start.event, start.cycle, start.duration,
             start.instanceId, std::max(now + quantum_, start.end));
  }
}

} // namespace blue
