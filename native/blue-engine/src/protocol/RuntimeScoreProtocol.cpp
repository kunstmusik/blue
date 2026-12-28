#include "RuntimeScoreProtocol.h"
#include "ProjectPerformanceProtocol.h"

#include <algorithm>
#include <cmath>
#include <cstring>
#include <limits>
#include <unordered_map>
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

bool parseRuntimeScoreCandidateBody(const std::string& payload, RuntimeScoreCandidate& output, bool shared) {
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
        candidate.launcherAutomation = (flags & 128u) != 0;
        if (candidate.launcherAutomation && (!shared || !(flags & 64u) || (flags & 4u) ||
            candidate.automations.size() != 1 || !candidate.automations.front().enabled)) return false;
        if (!flags || ((flags & (32u | 64u)) && !(flags & 16u)) ||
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
            const bool positioned = flags & 64;
            if (reader.remaining() < 2 ||
                (shared ? !positioned : ((flags & 11) || !candidate.events.empty() ||
                 !candidate.automations.empty() || candidate.tempo.size() != 1 ||
                 candidate.tempo.front().linear || candidate.endBeat != 0 || candidate.tailSeconds != 0))) {
                return false;
            }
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
            uint32_t remainingEvents = RUNTIME_SCORE_MAX_EVENTS - eventCount;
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
                    count > remainingEvents || stopRevision > candidate.revision || (shared && stopRevision)) return false;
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

bool readSharedTrackKeys(Reader& reader, std::vector<uint32_t>& keys) {
    if (reader.remaining() < 2) return false;
    const auto count = reader.u16();
    if (count > RUNTIME_SCORE_MAX_CLIPS || count * 4u > reader.remaining()) return false;
    std::unordered_set<uint32_t> seen;
    keys.reserve(count);
    for (uint16_t i = 0; i < count; ++i) {
        const auto key = reader.u32();
        if (key == 0 || !seen.insert(key).second) return false;
        keys.push_back(key);
    }
    return true;
}

bool readSharedSource(Reader& reader, RuntimeScoreSharedSource& source) {
    source.kind = static_cast<RuntimeScoreSharedSourceKind>(reader.byte());
    source.instanceId = reader.u64();
    return source.kind <= RuntimeScoreSharedSourceKind::STOPPED &&
        (source.kind == RuntimeScoreSharedSourceKind::CLIP) == (source.instanceId != 0);
}

void appendU16(std::string& output, uint16_t value) {
    output.push_back(static_cast<char>(value));
    output.push_back(static_cast<char>(value >> 8));
}

void appendSharedSource(std::string& output, const RuntimeScoreSharedSource& source) {
    output.push_back(static_cast<char>(source.kind));
    appendU64(output, source.instanceId);
}

void appendSharedCrossing(std::string& output, const std::optional<RuntimeScoreSharedCrossing>& crossing) {
    output.push_back(crossing.has_value());
    if (!crossing) return;
    appendF64(output, crossing->position.beat);
    appendU64(output, crossing->position.pass);
    appendU64(output, crossing->frame);
}

void appendSharedResult(std::string& output, const RuntimeScoreSharedResult& result) {
    appendU64(output, result.identity);
    output.push_back(static_cast<char>(result.kind));
    output.push_back(static_cast<char>(result.code));
    appendU64(output, result.runToken);
    appendU64(output, result.revision);
    appendU64(output, result.targetCommandId);
    output.push_back(static_cast<char>(result.reason));
    appendSharedCrossing(output, result.crossing);
    output.push_back(result.effective.has_value());
    if (result.effective) {
        appendU64(output, result.effective->frame);
        appendU32(output, result.effective->order);
    }
    appendU16(output, static_cast<uint16_t>(result.members.size()));
    for (const auto& member : result.members) {
        appendU32(output, member.trackKey);
        appendSharedSource(output, member.source);
        appendF64(output, member.entryBeat);
    }
}

} // namespace

bool parseRuntimeScoreCandidate(const std::string& payload, RuntimeScoreCandidate& output) {
    return parseRuntimeScoreCandidateBody(payload, output, false);
}

namespace {
bool readTrackInstrumentTargets(Reader& reader, RuntimeScoreSharedCandidate& candidate,
                                const std::unordered_set<uint32_t>& tracks) {
    if (reader.remaining() == 0) return true; // Legacy candidate.
    if (reader.remaining() < 5 || reader.byte() != 1) return false;
    const auto bindingCount = reader.u16();
    if (!bindingCount || bindingCount > tracks.size() || reader.remaining() < bindingCount * 8u + 2)
        return false;
    std::unordered_set<uint32_t> mappedTracks, addresses;
    for (uint16_t i = 0; i < bindingCount; ++i) {
        RuntimeScoreTrackInstrumentTarget binding{reader.u32(), reader.u32()};
        if (!tracks.count(binding.trackKey) || !mappedTracks.insert(binding.trackKey).second ||
            !binding.target || binding.target > 32767 || !addresses.insert(binding.target).second)
            return false;
        candidate.trackInstrumentTargets.push_back(binding);
    }
    const auto eventCount = reader.u16();
    if (eventCount > RUNTIME_SCORE_MAX_EVENTS || reader.remaining() != eventCount * 25u) return false;
    if (!eventCount) return true;
    using EventRows = std::unordered_map<uint64_t, RuntimeScoreEvent *>;
    std::unordered_map<uint64_t, EventRows> events;
    for (size_t i = 0; i < candidate.score.events.size(); ++i) {
        if (!mappedTracks.count(candidate.scoreTrackKeys[i])) continue;
        auto &event = candidate.score.events[i];
        events[0].emplace(event.key, &event);
    }
    if (candidate.score.clips) {
        for (auto &clip : *candidate.score.clips) {
            if (clip.audioReader || !mappedTracks.count(clip.trackKey)) continue;
            for (auto &event : clip.events) events[clip.instanceId].emplace(event.key, &event);
        }
    }
    for (const auto &entry : candidate.readerEntries) {
        const auto rows = events.find(entry.clipInstanceId);
        if (rows != events.end()) rows->second.erase(entry.eventKey);
    }
    for (uint16_t i = 0; i < eventCount; ++i) {
        const auto clip = reader.u64(), key = reader.u64();
        const auto p1 = reader.f64();
        const auto flags = reader.byte();
        if (flags > 1 || !std::isfinite(p1) || (p1 != 0 && (p1 < 1 || p1 >= 32768))) return false;
        const auto rows = events.find(clip);
        if (rows == events.end()) return false;
        const auto event = rows->second.find(key);
        if (event == rows->second.end() || event->second->trackTarget) return false;
        event->second->trackTarget = RuntimeScoreTrackTarget{p1, flags != 0};
    }
    return true;
}
} // namespace

bool parseRuntimeScoreSharedCandidate(const std::string& payload, RuntimeScoreSharedCandidate& output) {
    RuntimeScoreSharedCandidate candidate;
    Reader reader(payload);
    if (payload.size() < 8 || payload.size() > RUNTIME_SCORE_MAX_BYTES) return false;
    const auto bodyBytes = reader.u32();
    if (bodyBytes > reader.remaining() - 4 ||
        !parseRuntimeScoreCandidateBody(payload.substr(reader.offset, bodyBytes), candidate.score, true)) return false;
    reader.offset += bodyBytes;
    if (!readSharedTrackKeys(reader, candidate.trackKeys)) return false;
    std::unordered_set<uint32_t> tracks(candidate.trackKeys.begin(), candidate.trackKeys.end());
    const auto& events = candidate.score.events;
    if (reader.remaining() < events.size() * 8 + 2) return false;
    std::unordered_set<uint32_t> order;
    order.reserve(events.size());
    candidate.scoreTrackKeys.reserve(events.size());
    candidate.scoreOrder.reserve(events.size());
    for (size_t i = 0; i < events.size(); ++i) {
        const auto track = reader.u32();
        const auto ordinal = reader.u32();
        if ((track != 0 && !tracks.count(track)) || !order.insert(ordinal).second) return false;
        candidate.scoreTrackKeys.push_back(track);
        candidate.scoreOrder.push_back(ordinal);
    }
    const auto count = reader.u16();
    if (count > RUNTIME_SCORE_MAX_EVENTS || reader.remaining() < count * 56u) return false;
    std::unordered_map<uint64_t, std::unordered_set<uint64_t>> readerKeys;
    if (count != 0) {
        auto& scoreKeys = readerKeys[0];
        scoreKeys.reserve(events.size());
        for (const auto& event : events) scoreKeys.insert(event.key);
    }
    if (candidate.score.clips) {
        for (const auto& clip : *candidate.score.clips) {
            if (!tracks.count(clip.trackKey)) return false;
            if (count != 0 && clip.audioReader) readerKeys[clip.instanceId].insert(clip.events.front().key);
        }
    }
    candidate.readerEntries.reserve(count);
    for (uint16_t i = 0; i < count; ++i) {
        RuntimeScoreSharedReaderEntry entry{
            reader.u64(), reader.u64(), reader.u64(), reader.u64(),
            reader.u64(), reader.u64(), reader.u64()
        };
        const auto clip = readerKeys.find(entry.clipInstanceId);
        if (clip == readerKeys.end() || !clip->second.erase(entry.eventKey) ||
            entry.mediaId == 0 || entry.mediaRevision == 0 ||
            entry.entryFrame < entry.renderedStart || entry.entryFrame >= entry.renderedEnd) return false;
        candidate.readerEntries.push_back(entry);
    }
    if (!readTrackInstrumentTargets(reader, candidate, tracks)) return false;
    candidate.wireBytes = payload;
    output = std::move(candidate);
    return true;
}

namespace {
constexpr uint8_t kSharedTransactionVersion = 1;
constexpr size_t kTransactionHeaderBytes = 82;

bool readTransactionHeader(Reader& reader, SharedTransactionHeader& header) {
    if (!reader.owner(header.owner)) return false;
    header.command = reader.u64();
    header.epoch = reader.u64();
    header.candidate = reader.u64();
    header.run = reader.u64();
    header.project = reader.u64();
    header.orchestra = reader.u64();
    header.mixer = reader.u64();
    header.dependency = reader.u64();
    return header.command && header.epoch;
}

bool readPrivateCurve(Reader& reader, SharedPrivateControl& control) {
    if (reader.remaining() < 3) return false;
    const auto curve = reader.byte();
    const auto points = reader.u16();
    if (curve > static_cast<uint8_t>(SharedPrivateCurve::Step) ||
        points > SharedPrivateMaxControlPoints || points * 16u > reader.remaining()) return false;
    control.curve = static_cast<SharedPrivateCurve>(curve);
    control.points.reserve(points);
    double previous = -1;
    for (uint16_t point = 0; point < points; ++point) {
        SharedPrivatePoint row{reader.f64(), reader.f64()};
        if (!isBeat(row.phase) || row.phase > 1 || row.phase < previous || !std::isfinite(row.value))
            return false;
        previous = row.phase;
        control.points.push_back(row);
    }
    return true;
}

bool readPrivateBundle(const std::string& payload, SharedPrivateBundle& bundle) {
    Reader reader(payload);
    if (reader.remaining() < 9 || reader.byte() != kSharedTransactionVersion) return false;
    const auto definitionCount = reader.u16();
    const auto occurrenceCount = reader.u16();
    const auto eventCount = reader.u32();
    if (!definitionCount || definitionCount > SharedPrivateMaxDefinitions ||
        !occurrenceCount || occurrenceCount > SharedPrivateMaxOccurrences ||
        !eventCount || eventCount > RUNTIME_SCORE_MAX_EVENTS) return false;
    bundle.definitions.reserve(definitionCount);
    for (uint16_t i = 0; i < definitionCount; ++i) {
        if (reader.remaining() < 10) return false;
        SharedPrivateDefinition definition;
        definition.routeTarget = reader.u32();
        definition.controlCount = reader.u16();
        const auto length = reader.u32();
        if (!length || length > reader.remaining() || length > SharedPrivateMaxBodyBytes ||
            definition.controlCount > SharedPrivateMaxControls) return false;
        definition.body = payload.substr(reader.offset, length);
        reader.offset += length;
        if (definition.body.find('\0') != std::string::npos || !isValidUtf8(definition.body)) return false;
        bundle.definitions.push_back(std::move(definition));
    }
    bundle.occurrences.reserve(occurrenceCount);
    std::vector<bool> usedDefinitions(definitionCount);
    for (uint16_t i = 0; i < occurrenceCount; ++i) {
        if (reader.remaining() < 26) return false;
        SharedPrivateOccurrence occurrence;
        occurrence.definition = reader.u16();
        occurrence.owner = reader.u64();
        occurrence.originSeconds = reader.f64();
        occurrence.spanSeconds = reader.f64();
        if (occurrence.definition >= definitionCount || !occurrence.owner ||
            !std::isfinite(occurrence.originSeconds) || !std::isfinite(occurrence.spanSeconds) ||
            occurrence.spanSeconds <= 0) return false;
        const auto controlCount = bundle.definitions[occurrence.definition].controlCount;
        usedDefinitions[occurrence.definition] = true;
        occurrence.controls.reserve(controlCount);
        std::unordered_set<uint64_t> ids;
        for (uint16_t slot = 0; slot < controlCount; ++slot) {
            if (reader.remaining() < 19) return false;
            SharedPrivateControl control;
            control.id = reader.u64();
            control.value = reader.f64();
            if (!control.id || !ids.insert(control.id).second || !std::isfinite(control.value) ||
                !readPrivateCurve(reader, control)) return false;
            occurrence.controls.push_back(std::move(control));
        }
        bundle.occurrences.push_back(std::move(occurrence));
    }
    if (reader.remaining() != eventCount * 18u ||
        std::find(usedDefinitions.begin(), usedDefinitions.end(), false) != usedDefinitions.end()) return false;
    std::vector<bool> usedOccurrences(occurrenceCount);
    std::unordered_map<uint64_t, std::unordered_set<uint64_t>> events;
    bundle.events.reserve(eventCount);
    for (uint32_t i = 0; i < eventCount; ++i) {
        SharedPrivateEventBinding binding{reader.u64(), reader.u64(), reader.u16()};
        if (!binding.event || binding.occurrence >= occurrenceCount ||
            !events[binding.clipInstance].insert(binding.event).second) return false;
        usedOccurrences[binding.occurrence] = true;
        bundle.events.push_back(binding);
    }
    return std::find(usedOccurrences.begin(), usedOccurrences.end(), false) == usedOccurrences.end();
}

bool readPrivateValues(const std::string& payload, std::vector<SharedPrivateValue>& output) {
    Reader reader(payload);
    if (reader.remaining() < 3) return false;
    const auto version = reader.byte();
    if (version != 1 && version != 2) return false;
    const auto count = reader.u16();
    const bool supportsAutomation = version == 2;
    const auto rowBytes = supportsAutomation ? 25u : 24u;
    if (!count || count > SharedPrivateMaxValues || reader.remaining() < count * rowBytes) return false;

    std::unordered_map<uint64_t, std::unordered_set<uint64_t>> ids;
    output.reserve(count);
    for (uint16_t i = 0; i < count; ++i) {
        if (reader.remaining() < rowBytes) return false;
        SharedPrivateValue row{reader.u64(), reader.u64(), reader.f64(), std::nullopt};
        if (!row.owner || !row.control || !std::isfinite(row.value) ||
            !ids[row.owner].insert(row.control).second) return false;
        if (supportsAutomation) {
            const auto kind = reader.byte();
            if (kind > 1) return false;
            if (kind == 1) {
                SharedPrivateControl control{row.control, row.value, SharedPrivateCurve::Linear, {}};
                if (!readPrivateCurve(reader, control)) return false;
                row.replacement = std::move(control);
            }
        }
        output.push_back(std::move(row));
    }
    return reader.remaining() == 0;
}

bool validatePrivateScoreBindings(const RuntimeScoreSharedCandidate& score, const SharedPrivateBundle& bundle) {
    std::unordered_map<uint64_t, std::unordered_set<uint64_t>> keys;
    const auto add = [&](uint64_t instance, const std::vector<RuntimeScoreEvent>& events) {
        auto& group = keys[instance];
        for (const auto& event : events) {
            if (!event.trackTarget) group.insert(event.key);
        }
    };
    add(0, score.score.events);
    if (score.score.clips) {
        for (const auto& clip : *score.score.clips) {
            if (!clip.audioReader) add(clip.instanceId, clip.events);
        }
    }
    for (const auto& reader : score.readerEntries) {
        const auto group = keys.find(reader.clipInstanceId);
        if (group != keys.end()) group->second.erase(reader.eventKey);
    }
    return std::all_of(bundle.events.begin(), bundle.events.end(), [&](const auto& binding) {
        const auto group = keys.find(binding.clipInstance);
        return group != keys.end() && group->second.count(binding.event);
    });
}
} // namespace

bool parseSharedTransactionStage(const std::string& payload, SharedTransactionStage& output) {
    if (payload.size() < kTransactionHeaderBytes + 1 || payload.size() > RUNTIME_SCORE_MAX_BYTES) return false;
    Reader reader(payload);
    SharedTransactionStage stage;
    if (reader.byte() != kSharedTransactionVersion) return false;
    const auto purpose = reader.byte();
    if (purpose > static_cast<uint8_t>(SharedTransactionPurpose::Clip) ||
        !readTransactionHeader(reader, stage.header) || !stage.header.candidate) return false;
    stage.purpose = static_cast<SharedTransactionPurpose>(purpose);
    const auto sections = reader.byte();
    const bool audition = stage.purpose == SharedTransactionPurpose::Audition;
    const bool project = stage.purpose == SharedTransactionPurpose::Project ||
        stage.purpose == SharedTransactionPurpose::Apply;
    if (audition) {
        if ((sections != 2 && sections != 3) || reader.remaining() < 34 ||
            reader.byte() != 1 || reader.u32() != 24) return false;
        stage.startBeat = reader.f64();
        stage.endBeat = reader.f64();
        stage.tailSeconds = reader.f64();
        if (!isBeat(stage.startBeat) || !isBeat(stage.endBeat) || stage.endBeat <= stage.startBeat ||
            !isBeat(stage.tailSeconds) || stage.tailSeconds > RUNTIME_SCORE_MAX_TAIL_SECONDS) return false;
    } else if (project) {
        if (sections != 2 && sections != 3) return false;
    } else if (stage.purpose == SharedTransactionPurpose::Live ? sections != 2 : sections != 0) {
        return false;
    }
    if (audition || project) {
        if (reader.remaining() < 5 || reader.byte() != 2) return false;
        const auto length = reader.u32();
        if (length > reader.remaining() ||
            !parseRuntimeScoreSharedCandidate(payload.substr(reader.offset, length), stage.score)) return false;
        if (stage.score.score.launcherAutomation) return false;
        reader.offset += length;
        const auto& score = stage.score.score;
        if (score.owner != stage.header.owner) return false;
        if (audition && (score.revision != stage.header.candidate || score.expectedAppliedRevision ||
            score.endBeat < stage.endBeat || score.tailSeconds != stage.tailSeconds ||
            (score.clips && !score.clips->empty()) || !score.fixedChannels.empty() || score.loop ||
            score.reanchorBeat)) return false;
        if (project && score.expectedAppliedRevision != stage.header.project) return false;
        uint8_t previous = 2;
        const auto optionalSections = sections - (project ? 1 : 2);
        for (int section = 0; section < optionalSections; ++section) {
            if (reader.remaining() < 5) return false;
            const auto tag = reader.byte();
            const auto sectionLength = reader.u32();
            if (tag <= previous || sectionLength > reader.remaining()) return false;
            previous = tag;
            auto bytes = payload.substr(reader.offset, sectionLength);
            reader.offset += sectionLength;
            if (tag == 3) {
                stage.privateBundle.emplace();
                stage.privateWire = std::move(bytes);
                if (!readPrivateBundle(stage.privateWire, *stage.privateBundle) ||
                    !validatePrivateScoreBindings(stage.score, *stage.privateBundle)) return false;
            } else if (project && tag == 5) {
                stage.valuesWire = std::move(bytes);
                if (!readPrivateValues(stage.valuesWire, stage.privateValues)) return false;
            } else {
                return false;
            }
        }
        // Apply descriptors can only stage private voices and control values.
        // Never interpret ordinary project edits as a binding-only update.
        if (stage.purpose == SharedTransactionPurpose::Apply &&
            (score.revision != stage.header.project + 1 || score.loop || score.reanchorBeat ||
             (score.clips && !score.clips->empty()) || !score.fixedChannels.empty() ||
             !score.automations.empty() || !stage.score.trackKeys.empty() ||
             !stage.score.readerEntries.empty() || !stage.score.trackInstrumentTargets.empty() ||
             score.events.size() != (stage.privateBundle ? stage.privateBundle->events.size() : 0)))
            return false;
    } else if (stage.purpose == SharedTransactionPurpose::Live) {
        if (reader.remaining() < 10 || reader.byte() != 4) return false;
        const auto length = reader.u32();
        if (!length || length > reader.remaining() - 5) return false;
        stage.inputWire = payload.substr(reader.offset, length);
        ProjectInputBatch input;
        std::string error;
        if (!decodeProjectInputBatch(stage.inputWire, input, error) ||
            input.identity.session != stage.header.owner.sessionId ||
            input.identity.generation != stage.header.owner.generation ||
            input.epoch != stage.header.epoch || input.revision != stage.header.project) return false;
        reader.offset += length;
        if (reader.byte() != 3) return false;
        const auto privateLength = reader.u32();
        if (privateLength != reader.remaining()) return false;
        stage.privateBundle.emplace();
        stage.privateWire = payload.substr(reader.offset, privateLength);
        if (!readPrivateBundle(stage.privateWire, *stage.privateBundle)) return false;
        for (const auto& binding : stage.privateBundle->events)
            if (binding.clipInstance || !binding.event || binding.event > input.rows.size()) return false;
        reader.offset += privateLength;
    }
    if (reader.remaining()) return false;
    output = std::move(stage);
    return true;
}

bool parseSharedTransactionDecision(const std::string& payload, SharedTransactionDecision& output) {
    if (payload.size() != kTransactionHeaderBytes + sizeof(double)) return false;
    Reader reader(payload);
    SharedTransactionDecision decision;
    if (reader.byte() != kSharedTransactionVersion) return false;
    const auto action = reader.byte();
    if (action > static_cast<uint8_t>(SharedTransactionAction::Return) ||
        !readTransactionHeader(reader, decision.header)) return false;
    decision.action = static_cast<SharedTransactionAction>(action);
    if ((decision.action == SharedTransactionAction::Adopt || decision.action == SharedTransactionAction::Cancel) !=
        (decision.header.candidate != 0)) return false;
    decision.anchorBeat = reader.f64();
    if (!isBeat(decision.anchorBeat) ||
        (decision.action != SharedTransactionAction::Return && decision.anchorBeat != 0)) return false;
    output = decision;
    return true;
}

bool parseSharedTransactionRead(const std::string& payload, SharedTransactionRead& output) {
    if (payload.size() != 25) return false;
    Reader reader(payload);
    SharedTransactionRead query;
    if (reader.byte() != kSharedTransactionVersion || !reader.owner(query.owner)) return false;
    query.afterSequence = reader.u64();
    output = query;
    return true;
}

std::string serializeSharedTransactionReceipt(const SharedTransactionReceipt& receipt) {
    std::string output;
    output.reserve(51);
    output.push_back(kSharedTransactionVersion);
    output.push_back(static_cast<char>(receipt.outcome));
    output.push_back(static_cast<char>(receipt.reason));
    appendU64(output, receipt.command);
    appendU64(output, receipt.candidate);
    appendU64(output, receipt.sequence);
    appendU64(output, receipt.frame);
    appendU64(output, receipt.run);
    appendU64(output, receipt.project);
    return output;
}

std::string serializeSharedTransactionSnapshot(const SharedTransactionSnapshot& snapshot) {
    std::string output;
    output.reserve(53 + 51 * snapshot.receipts.size());
    output.push_back(kSharedTransactionVersion);
    output.push_back(static_cast<char>(snapshot.outcome));
    appendU64(output, snapshot.project);
    appendU64(output, snapshot.pending);
    appendU64(output, snapshot.run);
    appendU64(output, snapshot.frame);
    output.push_back(static_cast<char>(snapshot.mode));
    appendF64(output, snapshot.beat);
    appendU32(output, snapshot.voiceCount);
    appendU32(output, snapshot.pendingCount);
    appendU16(output, static_cast<uint16_t>(snapshot.receipts.size()));
    for (const auto& receipt : snapshot.receipts) output += serializeSharedTransactionReceipt(receipt);
    return output;
}

bool parseRuntimeScoreSharedControl(const std::string& payload, RuntimeScoreSharedControl& output) {
    RuntimeScoreSharedControl control;
    Reader reader(payload);
    if (payload.size() < 41 || !reader.owner(control.owner)) return false;
    control.commandId = reader.u64();
    control.requiredAppliedRevision = reader.u64();
    control.runToken = reader.u64();
    if (control.commandId == 0 || control.requiredAppliedRevision == 0) return false;
    control.kind = static_cast<RuntimeScoreSharedKind>(reader.byte());
    switch (control.kind) {
    case RuntimeScoreSharedKind::PLAY:
    case RuntimeScoreSharedKind::SEEK: {
        const bool play = control.kind == RuntimeScoreSharedKind::PLAY;
        if (reader.remaining() < (play ? 9u : 8u)) return false;
        control.positionBeat = reader.f64();
        if (!isBeat(control.positionBeat)) return false;
        if (play) {
            const auto bounded = reader.byte();
            if (bounded > 1 || reader.remaining() != bounded * 8u) return false;
            if (bounded) {
                const double end = reader.f64();
                if (!isBeat(end) || end <= control.positionBeat) return false;
                control.boundedEndBeat = end;
            }
        } else if (reader.remaining()) {
            if (reader.remaining() != 1 || reader.byte() != 1) return false;
            control.clearBoundedEnd = true;
        }
        break;
    }
    case RuntimeScoreSharedKind::SET_LOOP: {
        if (reader.remaining() < 1) return false;
        const auto enabled = reader.byte();
        if (enabled > 1 || reader.remaining() != enabled * 16u) return false;
        if (enabled) {
            const auto start = reader.f64();
            const auto end = reader.f64();
            if (!isBeat(start) || !isBeat(end) || end <= start) return false;
            control.loop = RuntimeScoreLoop{true, start, end};
        }
        break;
    }
    case RuntimeScoreSharedKind::RESERVE: {
        if (reader.remaining() < 4) return false;
        control.grid = static_cast<RuntimeScoreSharedGrid>(reader.byte());
        const auto flags = reader.byte();
        if (control.grid > RuntimeScoreSharedGrid::SIXTEENTH || flags > 7) return false;
        control.prepared = (flags & 2) != 0;
        if (flags & 1) {
            if (reader.remaining() < 18) return false;
            control.crossing = RuntimeScoreSharedBeat{reader.f64(), reader.u64()};
            if (!isBeat(control.crossing->beat)) return false;
        }
        const auto count = reader.u16();
        if (count == 0 || count > RUNTIME_SCORE_MAX_CLIPS || reader.remaining() != count * ((flags & 4) ? 22u : 14u)) return false;
        std::unordered_set<uint32_t> keys;
        control.changes.reserve(count);
        for (uint16_t i = 0; i < count; ++i) {
            RuntimeScoreSharedChange change;
            change.trackKey = reader.u32();
            if (change.trackKey == 0 || !keys.insert(change.trackKey).second ||
                !readSharedSource(reader, change.source)) return false;
            change.entry = static_cast<ClipLaunchMode>(reader.byte());
            if (change.entry > ClipLaunchMode::FromProject ||
                (change.source.kind != RuntimeScoreSharedSourceKind::CLIP && change.entry != ClipLaunchMode::FromStart)) {
                return false;
            }
            control.changes.push_back(change);
        }
        if (flags & 4) {
            bool guarded = false;
            for (auto &change : control.changes) {
                change.expectedPending = reader.u64();
                if (change.expectedPending >= control.commandId) return false;
                guarded |= change.expectedPending != 0;
            }
            if (!guarded) return false;
        }
        break;
    }
    case RuntimeScoreSharedKind::STOP_ALL_CLIPS:
        if (reader.remaining() != 1) return false;
        control.grid = static_cast<RuntimeScoreSharedGrid>(reader.byte());
        if (control.grid > RuntimeScoreSharedGrid::SIXTEENTH) return false;
        break;
    case RuntimeScoreSharedKind::STOP_CLIP:
        if (reader.remaining() != 12 && reader.remaining() != 20) return false;
        control.expectedTrackKey = reader.u32();
        control.expectedClipInstance = reader.u64();
        if (!control.expectedTrackKey || !control.expectedClipInstance) return false;
        if (reader.remaining()) {
            control.expectedPending = reader.u64();
            if (!control.expectedPending || control.expectedPending >= control.commandId) return false;
        }
        break;
    case RuntimeScoreSharedKind::READY:
    case RuntimeScoreSharedKind::CANCEL:
        if (reader.remaining() < 8) return false;
        control.targetCommandId = reader.u64();
        if (!control.targetCommandId || control.targetCommandId == control.commandId) return false;
        if (control.kind == RuntimeScoreSharedKind::CANCEL && !readSharedTrackKeys(reader, control.trackKeys)) return false;
        break;
    case RuntimeScoreSharedKind::PAUSE:
    case RuntimeScoreSharedKind::RESUME:
    case RuntimeScoreSharedKind::STOP:
    case RuntimeScoreSharedKind::JOIN_SCORE:
        break;
    default:
        return false;
    }
    if (reader.remaining()) return false;
    output = std::move(control);
    return true;
}

bool parseRuntimeScoreSharedRead(const std::string& payload, RuntimeScoreSharedRead& output) {
    RuntimeScoreSharedRead query;
    Reader reader(payload);
    if (reader.remaining() == 24 || reader.remaining() == 25) {
        if (!reader.owner(query.owner)) return false;
        query.afterRecord = reader.u64();
    }
    if (reader.remaining()) {
        if (reader.remaining() != 1 || reader.byte() != 1) return false;
        query.includeClipPhase = true;
    }
    output = query;
    return true;
}

std::string serializeRuntimeScoreSharedResult(const RuntimeScoreSharedResult& result) {
    std::string output;
    appendSharedResult(output, result);
    if (result.readerDiagnostic && result.kind == RuntimeScoreSharedKind::PUBLISH &&
        result.code == RuntimeScoreSharedResultCode::REJECTED) {
        const auto& diagnostic = *result.readerDiagnostic;
        output.push_back(static_cast<char>(diagnostic.issue));
        appendU32(output, diagnostic.trackKey);
        appendU64(output, diagnostic.clipInstanceId);
        appendU64(output, diagnostic.eventKey);
    }
    return output;
}

std::string serializeRuntimeScoreSharedSnapshot(const RuntimeScoreSharedSnapshot& snapshot, bool includeClipPhase) {
    std::string output;
    output.push_back(static_cast<char>(snapshot.readiness));
    appendU64(output, snapshot.owner.sessionId);
    appendU64(output, snapshot.owner.generation);
    appendU64(output, snapshot.acceptedRevision);
    appendU64(output, snapshot.appliedRevision);
    appendU64(output, snapshot.lastCommandId);
    appendU64(output, snapshot.frame);
    appendU64(output, snapshot.runToken);
    appendF64(output, snapshot.beat);
    appendU64(output, snapshot.pass);
    output.push_back(static_cast<char>(snapshot.transport));
    output.push_back(snapshot.scoreParticipating);
    appendF64(output, snapshot.sampleRate);
    appendU32(output, snapshot.ksmps);
    const auto& limits = snapshot.limits;
    appendU32(output, limits.candidateBytes);
    appendU32(output, limits.events);
    appendU32(output, limits.pendingCommands);
    appendU32(output, limits.retainedCommandResults);
    appendU32(output, limits.dueEventsPerBlock);
    appendU32(output, limits.wrapsPerBlock);
    appendU32(output, limits.voiceRecords);
    appendU32(output, limits.terminalRecords);
    appendU32(output, limits.retainedGenerations);
    appendU32(output, RUNTIME_SCORE_MAX_CLIPS);
    appendU32(output, RUNTIME_SCORE_MAX_CLIPS);
    appendU32(output, RUNTIME_SCORE_MAX_EVENTS);
    appendU32(output, RUNTIME_SCORE_MAX_CONTROL_RESULTS);
    appendU16(output, static_cast<uint16_t>(snapshot.tracks.size()));
    for (const auto& track : snapshot.tracks) {
        appendU32(output, track.trackKey);
        appendSharedSource(output, track.source);
        output.push_back(track.pending.has_value());
        if (track.pending) {
            appendU64(output, track.pending->commandId);
            appendSharedSource(output, track.pending->source);
            appendSharedCrossing(output, track.pending->crossing);
        }
        if (includeClipPhase) {
            output.push_back(track.clipPhase.has_value());
            if (track.clipPhase) {
                appendF64(output, track.clipPhase->phaseFrames);
                appendF64(output, track.clipPhase->cycleFrames);
            }
        }
    }
    appendU16(output, static_cast<uint16_t>(snapshot.results.size()));
    for (const auto& result : snapshot.results) appendSharedResult(output, result);
    output.push_back(snapshot.overflow);
    appendU16(output, static_cast<uint16_t>(snapshot.records.size()));
    for (const auto& record : snapshot.records) {
        appendU64(output, record.sequence);
        appendSharedResult(output, record.result);
        appendU32(output, static_cast<uint32_t>(record.releases.size()));
        for (const auto& release : record.releases) {
            appendU32(output, release.trackKey);
            appendU64(output, release.voiceHandle);
            appendU64(output, release.generation);
        }
        const auto& loop = record.loop;
        output.push_back(loop ? (loop->enabled ? 1 : 2) : 0);
        if (loop && loop->enabled) {
            appendF64(output, loop->startBeat);
            appendF64(output, loop->endBeat);
        }
    }
    if (snapshot.retirement) {
        appendU64(output, snapshot.retirement->throughCommandId);
        appendU16(output, static_cast<uint16_t>(snapshot.retirement->clips.size()));
        for (const auto& clip : snapshot.retirement->clips) {
            appendU64(output, clip.instanceId);
            appendU64(output, clip.mediaRevision);
        }
        if (snapshot.retirement->scoreReaders) {
            const auto& scoreReaders = *snapshot.retirement->scoreReaders;
            appendU16(output, static_cast<uint16_t>(scoreReaders.size()));
            for (const auto& reader : scoreReaders) {
                appendU64(output, reader.mediaId);
                appendU64(output, reader.mediaRevision);
            }
        }
    }
    return output;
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
