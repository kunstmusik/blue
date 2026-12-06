#include "RuntimeScoreProtocol.h"

#include <cmath>
#include <cstring>
#include <limits>
#include <unordered_set>
#include <utility>

namespace blue {
namespace {

static_assert(sizeof(double) == 8 && std::numeric_limits<double>::is_iec559);

uint32_t readUint32LE(const char* bytes) {
    const auto* data = reinterpret_cast<const unsigned char*>(bytes);
    return static_cast<uint32_t>(data[0])
         | (static_cast<uint32_t>(data[1]) << 8)
         | (static_cast<uint32_t>(data[2]) << 16)
         | (static_cast<uint32_t>(data[3]) << 24);
}

uint64_t readUint64LE(const char* bytes) {
    const auto* data = reinterpret_cast<const unsigned char*>(bytes);
    uint64_t value = 0;
    for (unsigned int index = 0; index < sizeof(value); ++index) {
        value |= static_cast<uint64_t>(data[index]) << (index * 8);
    }
    return value;
}

double readDoubleLE(const char* bytes) {
    const uint64_t bits = readUint64LE(bytes);
    double value = 0.0;
    std::memcpy(&value, &bits, sizeof(value));
    return value;
}

} // namespace

bool isValidUtf8(const std::string& text) {
    for (size_t i = 0; i < text.size();) {
        const auto byte = static_cast<unsigned char>(text[i]);
        if (byte <= 0x7f) {
            i += 1;
            continue;
        }
        size_t continuationCount = 0;
        unsigned char firstContinuationMin = 0x80;
        unsigned char firstContinuationMax = 0xbf;
        if (byte >= 0xc2 && byte <= 0xdf) {
            continuationCount = 1;
        } else if (byte == 0xe0) {
            continuationCount = 2;
            firstContinuationMin = 0xa0;
        } else if (byte >= 0xe1 && byte <= 0xec) {
            continuationCount = 2;
        } else if (byte == 0xed) {
            continuationCount = 2;
            firstContinuationMax = 0x9f;
        } else if (byte >= 0xee && byte <= 0xef) {
            continuationCount = 2;
        } else if (byte == 0xf0) {
            continuationCount = 3;
            firstContinuationMin = 0x90;
        } else if (byte >= 0xf1 && byte <= 0xf3) {
            continuationCount = 3;
        } else if (byte == 0xf4) {
            continuationCount = 3;
            firstContinuationMax = 0x8f;
        } else {
            return false;
        }
        if (i + continuationCount >= text.size()) return false;
        const auto firstContinuation = static_cast<unsigned char>(text[i + 1]);
        if (firstContinuation < firstContinuationMin || firstContinuation > firstContinuationMax) {
            return false;
        }
        for (size_t j = 2; j <= continuationCount; ++j) {
            const auto continuation = static_cast<unsigned char>(text[i + j]);
            if (continuation < 0x80 || continuation > 0xbf) return false;
        }
        i += continuationCount + 1;
    }
    return true;
}

bool parseAutomationEntryPayload(
    const std::string& payload,
    size_t& offset,
    AutomationBatchEntry& entry,
    size_t& nameOffsetOut,
    size_t& nameLengthOut,
    std::string& errorMessage,
    const AutomationWireLimits& limits) {
    const size_t payloadSize = payload.size();
    const size_t remaining = (offset <= payloadSize) ? (payloadSize - offset) : 0;
    const size_t nameLen = (remaining > 0)
        ? strnlen(payload.data() + offset, remaining)
        : 0;
    if (nameLen == 0 || nameLen == remaining || nameLen > limits.nameBytes) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] channel name must be a non-empty NUL-terminated string";
        return false;
    }

    nameOffsetOut = offset;
    nameLengthOut = nameLen;
    entry.channelName.assign(payload, offset, nameLen);
    if (!isValidUtf8(entry.channelName)) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] channel name must be valid UTF-8";
        return false;
    }
    offset += nameLen + 1;

    if (payloadSize - offset < 1 + 1 + sizeof(uint32_t)) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] payload too small for curve, enabled, and resolution length";
        return false;
    }

    const uint8_t curveValue = static_cast<uint8_t>(payload[offset]);
    if (curveValue > static_cast<uint8_t>(AutomationCurve::EXPONENTIAL)) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] unknown curve code";
        return false;
    }
    entry.curve = static_cast<AutomationCurve>(curveValue);
    offset += 1;

    const uint8_t enabledValue = static_cast<uint8_t>(payload[offset]);
    if (enabledValue > 1) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] enabled must be 0 or 1";
        return false;
    }
    entry.enabled = (enabledValue == 1);
    offset += 1;

    const uint32_t resolutionLength = readUint32LE(payload.data() + offset);
    offset += sizeof(uint32_t);
    if (resolutionLength == 0 || resolutionLength > payloadSize - offset ||
        resolutionLength > limits.resolutionBytes) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] resolution length does not fit the payload";
        return false;
    }

    entry.resolutionText.assign(payload, offset, resolutionLength);
    offset += resolutionLength;
    for (const char c : entry.resolutionText) {
        if (static_cast<unsigned char>(c) < 0x20 || static_cast<unsigned char>(c) > 0x7e) {
            errorMessage = "[AUTOMATION_PAYLOAD_INVALID] resolution must be printable ASCII";
            return false;
        }
    }

    JavaBigDecimal parsedResolution;
    const auto resolutionStatus = parseJavaBigDecimal(entry.resolutionText, parsedResolution);
    if (resolutionStatus == DecimalParseError::InvalidSyntax) {
        errorMessage = "[INVALID_DECIMAL_SYNTAX] automation resolution is not valid Java decimal text";
        return false;
    }
    if (resolutionStatus == DecimalParseError::ScaleOverflow) {
        errorMessage = "[DECIMAL_SCALE_OVERFLOW] automation resolution scale is outside Java int range";
        return false;
    }
    if (parsedResolution.canonicalText() != entry.resolutionText) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] resolution must use canonical Java decimal text";
        return false;
    }

    if (payloadSize - offset < sizeof(uint32_t)) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] payload too small for point count";
        return false;
    }
    const uint32_t nPoints = readUint32LE(payload.data() + offset);
    offset += sizeof(uint32_t);

    const uint64_t pointsBytes = static_cast<uint64_t>(nPoints) * 16u;
    if (pointsBytes > payloadSize - offset || nPoints > limits.points) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] point count does not match remaining bytes";
        return false;
    }

    entry.points.clear();
    entry.points.reserve(nPoints);
    for (uint32_t i = 0; i < nPoints; ++i) {
        const double time = readDoubleLE(payload.data() + offset);
        offset += sizeof(double);
        const double value = readDoubleLE(payload.data() + offset);
        offset += sizeof(double);
        if (!std::isfinite(time) || !std::isfinite(value)) {
            errorMessage = "[NON_FINITE_AUTOMATION_INPUT] automation points must be finite";
            return false;
        }
        entry.points.emplace_back(time, value);
    }
    return true;
}

namespace {

constexpr size_t kStatusBytes = 167;

class Reader {
public:
    explicit Reader(const std::string& payload) : payload_(payload) {}

    size_t remaining() const { return payload_.size() - offset; }

    uint8_t byte() { return static_cast<uint8_t>(payload_[offset++]); }

    uint16_t u16() {
        const uint16_t low = byte();
        return low | (static_cast<uint16_t>(byte()) << 8);
    }

    uint32_t u32() {
        const auto value = readUint32LE(payload_.data() + offset);
        offset += 4;
        return value;
    }

    uint64_t u64() {
        const auto value = readUint64LE(payload_.data() + offset);
        offset += 8;
        return value;
    }

    double f64() {
        const auto value = readDoubleLE(payload_.data() + offset);
        offset += 8;
        return value;
    }

    bool owner(RuntimeScoreOwner& owner) {
        if (remaining() < 16) return false;
        owner = {u64(), u64()};
        return owner.sessionId != 0 && owner.generation != 0;
    }

    size_t offset = 0;

private:
    const std::string& payload_;
};

bool isBeat(double value) { return std::isfinite(value) && value >= 0; }

bool parseAutomationBatch(const std::string& payload, Reader& reader,
                          std::vector<AutomationBatchEntry>& output) {
    if (reader.remaining() < 2) return false;
    const uint16_t count = reader.u16();
    if (count > RUNTIME_SCORE_MAX_AUTOMATIONS) return false;

    std::unordered_set<std::string> names;
    names.reserve(count);
    output.reserve(count);
    uint32_t remainingPoints = RUNTIME_SCORE_MAX_AUTOMATION_POINTS;
    for (uint16_t index = 0; index < count; ++index) {
        AutomationBatchEntry entry;
        size_t nameOffset = 0;
        size_t nameLength = 0;
        std::string detail;
        if (!parseAutomationEntryPayload(payload, reader.offset, entry, nameOffset,
                                         nameLength, detail, {63, 256, remainingPoints}) ||
            !names.insert(entry.channelName).second) {
            return false;
        }
        double previous = -1;
        for (const auto& point : entry.points) {
            if (!isBeat(point.time) || point.time <= previous) return false;
            previous = point.time;
        }
        remainingPoints -= static_cast<uint32_t>(entry.points.size());
        output.push_back(std::move(entry));
    }
    return true;
}

void appendU32(std::string& output, uint32_t value) {
    for (unsigned index = 0; index < 4; ++index) {
        output.push_back(static_cast<char>((value >> (index * 8)) & 0xffu));
    }
}

void appendU64(std::string& output, uint64_t value) {
    for (unsigned index = 0; index < 8; ++index) {
        output.push_back(static_cast<char>((value >> (index * 8)) & 0xffu));
    }
}

void appendF64(std::string& output, double value) {
    uint64_t bits = 0;
    std::memcpy(&bits, &value, sizeof(bits));
    appendU64(output, bits);
}

void appendRejection(std::string& output, const RuntimeScoreRejection& rejection) {
    using Kind = RuntimeScoreRejectionKind;
    if (rejection.kind == Kind::NONE) return;
    output.push_back(static_cast<char>(rejection.kind));
    if (rejection.kind == Kind::MISSING_CHANNEL) {
        const auto length = strnlen(rejection.channel.data(), rejection.channel.size());
        output.push_back(static_cast<char>(length));
        output.append(rejection.channel.data(), length);
    } else if (rejection.kind == Kind::STARTS_PER_BLOCK || rejection.kind == Kind::VOICE_RECORDS) {
        appendU32(output, rejection.limit);
    }
}

void appendResult(std::string& output, const RuntimeScoreResult& result) {
    appendU64(output, result.identity);
    output.push_back(static_cast<char>(result.code));
    appendU64(output, result.effectiveFrame);
}

} // namespace

bool parseRuntimeScoreStatusQuery(const std::string& payload, RuntimeScoreStatusQuery& output) {
    if (payload.empty()) {
        output = {};
        return true;
    }
    RuntimeScoreStatusQuery query;
    Reader reader(payload);
    if ((payload.size() != 24 && payload.size() != 25 && payload.size() != 32) || !reader.owner(query.owner)) return false;
    query.commandId = reader.u64();
    if (reader.remaining() == 1) {
        if (!query.commandId || reader.byte() != 1) return false;
        query.abandonUnseenCommand = true;
    } else if (reader.remaining()) {
        query.revision = reader.u64();
        if (query.commandId != 0 || query.revision == 0) return false;
    }
    output = query;
    return true;
}

bool parseRuntimeScoreRetire(const std::string& payload, RuntimeScoreOwner& output) {
    RuntimeScoreOwner owner;
    Reader reader(payload);
    if (payload.size() != 16 || !reader.owner(owner)) return false;
    output = owner;
    return true;
}

bool parseRuntimeScoreControl(const std::string& payload, RuntimeScoreControl& output) {
    RuntimeScoreControl control;
    Reader reader(payload);
    if (payload.size() < 33 || !reader.owner(control.owner)) return false;
    control.commandId = reader.u64();
    control.requiredAppliedRevision = reader.u64();
    if (control.commandId == 0) return false;
    control.kind = static_cast<RuntimeScoreCommandKind>(reader.byte());
    switch (control.kind) {
    case RuntimeScoreCommandKind::PLAY:
    case RuntimeScoreCommandKind::SEEK:
        if (reader.remaining() != 8) return false;
        control.positionBeat = reader.f64();
        if (!isBeat(control.positionBeat)) return false;
        break;
    case RuntimeScoreCommandKind::SET_LOOP: {
        if (reader.remaining() < 1) return false;
        const uint8_t enabled = reader.byte();
        if (enabled > 1) return false;
        control.loopEnabled = enabled != 0;
        if (control.loopEnabled) {
            if (reader.remaining() != 16) return false;
            control.loopStartBeat = reader.f64();
            control.loopEndBeat = reader.f64();
            if (!isBeat(control.loopStartBeat) || !isBeat(control.loopEndBeat) ||
                control.loopEndBeat <= control.loopStartBeat) return false;
        }
        break;
    }
    case RuntimeScoreCommandKind::PAUSE:
    case RuntimeScoreCommandKind::RESUME:
    case RuntimeScoreCommandKind::STOP:
        break;
    default:
        return false;
    }
    if (reader.remaining() != 0) return false;
    output = control;
    return true;
}

namespace {

constexpr size_t kEventFixedBytes = 25;
constexpr size_t kMinimumEventBytes = kEventFixedBytes + 3 * 8;
bool parseRuntimeScoreEvents(Reader& reader, uint32_t eventCount, std::vector<RuntimeScoreEvent>& events,
                             double endBeat = std::numeric_limits<double>::infinity()) {
    if (eventCount * kMinimumEventBytes > reader.remaining()) return false;
    events.reserve(eventCount);
    std::unordered_set<uint64_t> keys;
    keys.reserve(eventCount);
    double previous = -1;
    for (uint32_t index = 0; index < eventCount; ++index) {
        if (reader.remaining() < kEventFixedBytes) return false;
        RuntimeScoreEvent event{reader.u64(), reader.f64(), reader.f64(), {}};
        uint16_t fields = reader.byte();
        if (fields == 0) {
            if (reader.remaining() < sizeof(uint16_t)) return false;
            fields = reader.u16();
            if (fields <= UINT8_MAX) return false;
        }
        if (event.key == 0 || !keys.insert(event.key).second ||
            !isBeat(event.startBeat) || !isBeat(event.endBeat) ||
            event.startBeat < previous || event.endBeat <= event.startBeat || event.endBeat > endBeat ||
            fields < 3 || fields > RUNTIME_SCORE_MAX_PFIELDS || fields * 8u > reader.remaining()) {
            return false;
        }
        event.pfields.reserve(fields);
        for (uint16_t field = 0; field < fields; ++field) {
            const double value = reader.f64();
            if (!std::isfinite(value)) return false;
            event.pfields.push_back(value);
        }
        if (event.pfields[0] <= 0 || event.pfields[1] < 0 || event.pfields[2] <= 0) return false;
        previous = event.startBeat;
        events.push_back(std::move(event));
    }

    return true;
}

} // namespace

bool parseRuntimeScoreCandidate(const std::string& payload, RuntimeScoreCandidate& output) {
    constexpr size_t kTempoRowBytes = 17;
    RuntimeScoreCandidate candidate;
    Reader reader(payload);
    if (payload.size() < 58 || payload.size() > RUNTIME_SCORE_MAX_BYTES ||
        !reader.owner(candidate.owner)) return false;

    candidate.revision = reader.u64();
    candidate.expectedAppliedRevision = reader.u64();
    candidate.endBeat = reader.f64();
    candidate.tailSeconds = reader.f64();
    const uint32_t tempoCount = reader.u32();
    const uint32_t eventCount = reader.u32();
    if (candidate.revision <= candidate.expectedAppliedRevision ||
        !isBeat(candidate.endBeat) || !isBeat(candidate.tailSeconds) ||
        candidate.tailSeconds > RUNTIME_SCORE_MAX_TAIL_SECONDS ||
        tempoCount == 0 || tempoCount > RUNTIME_SCORE_MAX_TEMPO_POINTS ||
        eventCount > RUNTIME_SCORE_MAX_EVENTS ||
        tempoCount * kTempoRowBytes + eventCount * kMinimumEventBytes + 2 > reader.remaining()) {
        return false;
    }

    candidate.tempo.reserve(tempoCount);
    double previous = -1;
    for (uint32_t index = 0; index < tempoCount; ++index) {
        const double beat = reader.f64();
        const double bpm = reader.f64();
        const uint8_t linear = reader.byte();
        if (!isBeat(beat) || beat <= previous || (index == 0 && beat != 0) ||
            !std::isfinite(bpm) || bpm <= 0 || linear > 1) return false;
        candidate.tempo.push_back({beat, bpm, linear != 0});
        previous = beat;
    }

    if (!parseRuntimeScoreEvents(reader, eventCount, candidate.events)) return false;

    if (!parseAutomationBatch(payload, reader, candidate.automations)) return false;
    if (reader.remaining() > 0) {
        const auto flags = reader.byte();
        if (!flags || (flags & ~127u) || ((flags & (32u | 64u)) && !(flags & 16u)) ||
            (flags & 3u) == 3u || (flags & 9u) == 9u) return false;
        if (flags & 1) {
            if (reader.remaining() < 16) return false;
            const auto start = reader.f64();
            const auto end = reader.f64();
            if (!isBeat(start) || !isBeat(end) || end <= start) return false;
            candidate.loop = RuntimeScoreLoop{true, start, end};
        } else if (flags & 2) {
            candidate.loop = RuntimeScoreLoop{false, 0, 0};
        }
        if (flags & 4) {
            if (reader.remaining() < 4) return false;
            const auto count = reader.u32();
            if (count == 0 || count > 4096 || count > reader.remaining() / 10) return false;
            std::unordered_set<std::string> names;
            for (const auto& automation : candidate.automations) names.insert(automation.channelName);
            candidate.fixedChannels.reserve(count);
            for (uint32_t index = 0; index < count; ++index) {
                if (reader.remaining() < 1) return false;
                const auto length = reader.byte();
                if (!length || length > 63 || reader.remaining() < size_t(length) + 8) return false;
                auto name = payload.substr(reader.offset, length);
                reader.offset += length;
                const auto value = reader.f64();
                if (!std::isfinite(value) || name.find('\0') != std::string::npos ||
                    !isValidUtf8(name) || !names.insert(name).second) return false;
                candidate.fixedChannels.emplace_back(std::move(name), value);
            }
        }
        if (flags & 8) {
            if (reader.remaining() < 8) return false;
            const double beat = reader.f64();
            if (!isBeat(beat) || beat > candidate.endBeat) return false;
            candidate.reanchorBeat = beat;
        }
        if (flags & 16) {
            if ((flags & 11) || reader.remaining() < 2 || !candidate.events.empty() ||
                !candidate.automations.empty() || candidate.tempo.size() != 1 ||
                candidate.tempo.front().linear || candidate.endBeat != 0 || candidate.tailSeconds != 0) return false;
            const bool positioned = flags & 64;
            if (positioned) {
                if (reader.remaining() < 3) return false;
                const auto mode = reader.byte();
                if (mode > static_cast<uint8_t>(ClipLaunchMode::FromProject)) return false;
                candidate.clipLaunchMode = static_cast<ClipLaunchMode>(mode);
            }
            const auto clipCount = reader.u16();
            const auto recordSize = 21u + (flags & 32 ? 8u : 0u) + (positioned ? 4u : 0u);
            if (clipCount > RUNTIME_SCORE_MAX_CLIPS || clipCount * recordSize > reader.remaining()) return false;
            std::unordered_set<uint64_t> identities;
            uint32_t remainingEvents = RUNTIME_SCORE_MAX_EVENTS;
            auto& clips = candidate.clips.emplace();
            clips.reserve(clipCount);
            for (uint16_t index = 0; index < clipCount; ++index) {
                if (reader.remaining() < recordSize) return false;
                const auto id = reader.u64();
                const auto beats = reader.f64();
                const auto playback = reader.byte();
                const auto trackKey = positioned ? reader.u32() : 0;
                const auto stopRevision = (flags & 32) ? reader.u64() : 0;
                const auto count = reader.u32();
                if (id == 0 || !identities.insert(id).second || !isBeat(beats) ||
                    beats <= 0 || beats > RUNTIME_SCORE_MAX_CLIP_BEATS || playback > (positioned ? 3 : 1) ||
                    (positioned && trackKey == 0) ||
                    count > remainingEvents || stopRevision > candidate.revision) return false;
                RuntimeScoreClip clip{id, beats, (playback & 1) != 0, {}, stopRevision, trackKey, (playback & 2) != 0};
                if (!parseRuntimeScoreEvents(reader, count, clip.events, beats)) return false;
                if (clip.audioReader && (clip.events.size() != 1 || clip.events[0].startBeat != 0 ||
                                         clip.events[0].endBeat != beats)) return false;
                remainingEvents -= count;
                clips.push_back(std::move(clip));
            }
            if (flags & 32) {
                if (reader.remaining() < 2) return false;
                const auto count = reader.u16();
                if (count > RUNTIME_SCORE_MAX_TEMPO_POINTS || reader.remaining() != count * 16u) return false;
                for (uint16_t i = 0; i < count; ++i) {
                    const auto beat = reader.f64();
                    const auto interval = reader.f64();
                    if (!isBeat(beat) || !std::isfinite(interval) || interval <= 0 ||
                        (i == 0 ? beat != 0 : beat <= candidate.clipLaunchGrid.back().startBeat)) return false;
                    candidate.clipLaunchGrid.push_back({beat, interval});
                }
            }
        }
        if (reader.remaining()) return false;
    }
    output = std::move(candidate);
    return true;
}

std::string serializeRuntimeScoreResult(const RuntimeScoreResult& result) {
    std::string output;
    output.reserve(17);
    appendResult(output, result);
    appendRejection(output, result.rejection);
    return output;
}

std::string serializeRuntimeScoreClipsStatus(const RuntimeScoreClipsStatus& status) {
    std::string output;
    output.reserve(35 + 8 * status.activeCount + (status.queuedCount ? 2 + 8 * status.queuedCount : 0));
    output.push_back(static_cast<char>(status.readiness));
    appendU64(output, status.owner.sessionId);
    appendU64(output, status.owner.generation);
    appendU64(output, status.appliedRevision);
    appendU64(output, status.frame);
    output.push_back(static_cast<char>(status.activeCount));
    output.push_back(static_cast<char>(status.activeCount >> 8));
    for (uint16_t index = 0; index < status.activeCount; ++index) {
        appendU64(output, status.activeInstanceIds[index]);
    }
    if (status.queuedCount) {
        output.push_back(static_cast<char>(status.queuedCount));
        output.push_back(static_cast<char>(status.queuedCount >> 8));
        for (uint16_t index = 0; index < status.queuedCount; ++index)
            appendU64(output, status.queuedInstanceIds[index]);
    }
    return output;
}

std::string serializeRuntimeScoreClipsFeedback(const RuntimeScoreClipsFeedback& feedback) {
    const uint16_t count = feedback.readiness == RuntimeScoreReadiness::READY && feedback.owner.sessionId != 0
        ? (feedback.count > RUNTIME_SCORE_MAX_CLIPS ? RUNTIME_SCORE_MAX_CLIPS : feedback.count)
        : 0;
    std::string output;
    output.reserve(35 + 49 * count);
    output.push_back(static_cast<char>(feedback.readiness));
    appendU64(output, feedback.owner.sessionId);
    appendU64(output, feedback.owner.generation);
    appendU64(output, feedback.appliedRevision);
    appendU64(output, feedback.frame);
    output.push_back(static_cast<char>(count));
    output.push_back(static_cast<char>(count >> 8));
    for (uint16_t index = 0; index < count; ++index) {
        const auto& row = feedback.rows[index];
        appendU64(output, row.instanceId);
        output.push_back(static_cast<char>(row.state));
        appendU64(output, row.audibleRevision);
        appendU64(output, row.phaseFrames);
        appendU64(output, row.cycleFrames);
        appendU64(output, row.stopRevision);
        appendU64(output, row.stopFrame);
    }
    return output;
}

std::string serializeRuntimeScoreStatus(const RuntimeScoreStatus& status) {
    std::string output;
    output.reserve(kStatusBytes);
    output.push_back(static_cast<char>(status.readiness));
    appendU64(output, status.owner.sessionId);
    appendU64(output, status.owner.generation);
    appendU64(output, status.acceptedRevision);
    appendU64(output, status.appliedRevision);
    appendU64(output, status.appliedFrame);
    appendU64(output, status.frame);
    appendF64(output, status.positionBeat);
    appendU64(output, status.pass);
    output.push_back(static_cast<char>(status.transport));
    appendU64(output, status.lastCommandId);
    appendResult(output, status.result);
    appendF64(output, status.sampleRate);
    appendU32(output, status.ksmps);
    const auto& limits = status.limits;
    appendU32(output, limits.candidateBytes);
    appendU32(output, limits.events);
    appendU32(output, limits.pendingCommands);
    appendU32(output, limits.retainedCommandResults);
    appendU32(output, limits.dueEventsPerBlock);
    appendU32(output, limits.wrapsPerBlock);
    appendU32(output, limits.voiceRecords);
    appendU32(output, limits.terminalRecords);
    appendU32(output, limits.retainedGenerations);
    appendU64(output, status.failedDispatchCount);
    appendU64(output, status.lastFailedTrigger);
    appendU32(output, static_cast<uint32_t>(status.lastDispatchError));
    appendF64(output, status.positionSeconds);
    appendRejection(output, status.result.rejection);
    return output;
}

} // namespace blue
