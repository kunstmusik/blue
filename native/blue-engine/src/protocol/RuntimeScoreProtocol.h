#pragma once

#include "../automation/AutomationStore.h"
#include "../csound/CsoundTypes.h"

#include <array>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <string>
#include <utility>
#include <vector>

namespace blue {

constexpr uint32_t RUNTIME_SCORE_MAX_BYTES = 4 * 1024 * 1024;
constexpr uint32_t RUNTIME_SCORE_MAX_EVENTS = 8192;
constexpr uint16_t RUNTIME_SCORE_MAX_CLIPS = 128;
constexpr double RUNTIME_SCORE_MAX_CLIP_BEATS = 65536;
constexpr uint32_t RUNTIME_SCORE_MAX_TEMPO_POINTS = 1024;
constexpr uint16_t RUNTIME_SCORE_MAX_PFIELDS = csound::MAX_EVENT_PFIELDS;
constexpr uint16_t RUNTIME_SCORE_MAX_AUTOMATIONS = 256;
constexpr uint32_t RUNTIME_SCORE_MAX_AUTOMATION_POINTS = 65536;
constexpr double RUNTIME_SCORE_MAX_TAIL_SECONDS = 60;
constexpr uint32_t RUNTIME_SCORE_MAX_PENDING_CONTROLS = 16;
constexpr uint32_t RUNTIME_SCORE_MAX_CONTROL_RESULTS = 32;
constexpr uint32_t RUNTIME_SCORE_MAX_DUE_EVENTS = 64;
constexpr uint32_t RUNTIME_SCORE_MAX_WRAPS = 1;
constexpr uint32_t RUNTIME_SCORE_MAX_RETAINED_GENERATIONS = 2;

struct RuntimeScoreOwner {
    uint64_t sessionId = 0;
    uint64_t generation = 0;

    bool operator==(const RuntimeScoreOwner& other) const {
        return sessionId == other.sessionId && generation == other.generation;
    }
    bool operator!=(const RuntimeScoreOwner& other) const { return !(*this == other); }
};

struct RuntimeScoreWireTempoPoint {
    double beat;
    double bpm;
    bool linear;
};

struct RuntimeScoreEvent {
    uint64_t key;
    double startBeat;
    double endBeat;
    std::vector<double> pfields;
};

enum class ClipLaunchMode : uint8_t { FromStart = 0, FromClip = 1, FromProject = 2 };

struct RuntimeScoreClip {
    uint64_t instanceId;
    double durationBeats;
    bool loop;
    std::vector<RuntimeScoreEvent> events;
    uint64_t stopRevision = 0;
    uint32_t trackKey = 0;
    bool audioReader = false;
};

struct ClipLaunchGridPoint {
    double startBeat;
    double intervalBeats;
};

struct RuntimeScoreLoop {
    bool enabled;
    double startBeat;
    double endBeat;
};

struct RuntimeScoreCandidate {
    RuntimeScoreOwner owner;
    uint64_t revision = 0;
    uint64_t expectedAppliedRevision = 0;
    double endBeat = 0;
    double tailSeconds = 0;
    std::vector<RuntimeScoreWireTempoPoint> tempo;
    std::vector<RuntimeScoreEvent> events;
    std::vector<AutomationBatchEntry> automations;
    std::optional<RuntimeScoreLoop> loop;
    std::vector<std::pair<std::string, double>> fixedChannels;
    std::optional<double> reanchorBeat;
    std::optional<std::vector<RuntimeScoreClip>> clips;
    std::vector<ClipLaunchGridPoint> clipLaunchGrid;
    ClipLaunchMode clipLaunchMode = ClipLaunchMode::FromStart;
};

enum class RuntimeScoreCommandKind : uint8_t { PLAY = 1, PAUSE, RESUME, SEEK, SET_LOOP, STOP };
struct RuntimeScoreControl {
    RuntimeScoreOwner owner;
    uint64_t commandId = 0;
    uint64_t requiredAppliedRevision = 0;
    RuntimeScoreCommandKind kind = RuntimeScoreCommandKind::STOP;
    double positionBeat = 0;
    bool loopEnabled = false;
    double loopStartBeat = 0;
    double loopEndBeat = 0;
};

enum class RuntimeScoreResultCode : uint8_t {
    NONE, NOT_SEEN, EXPIRED, DEFERRED, ADMITTED, APPLIED, REJECTED,
    CAPACITY, STALE_OWNER, DEPENDENCY, UNAVAILABLE,
};

enum class RuntimeScoreRejectionKind : uint8_t {
    NONE, MISSING_CHANNEL, STARTS_PER_BLOCK, VOICE_RECORDS, INVALID_SCORE, INVALID_TRANSPORT, STALE_BINDINGS,
};

struct RuntimeScoreRejection {
    RuntimeScoreRejectionKind kind = RuntimeScoreRejectionKind::NONE;
    uint32_t limit = 0;
    std::array<char, 64> channel{};
};

struct RuntimeScoreResult {
    uint64_t identity = 0;
    RuntimeScoreResultCode code = RuntimeScoreResultCode::NONE;
    uint64_t effectiveFrame = 0;
    RuntimeScoreRejection rejection{};
};

enum class RuntimeScoreReadiness : uint8_t {
    READY, NO_ENGINE, NO_EXTENSION, INCOMPATIBLE_EXTENSION, UNSUPPORTED_SESSION, UNQUALIFIED,
};

enum class RuntimeScoreWireTransport : uint8_t { STOPPED, PLAYING, PAUSED, DRAINING, COMPLETED };

struct RuntimeScoreLimits {
    uint32_t candidateBytes = RUNTIME_SCORE_MAX_BYTES;
    uint32_t events = RUNTIME_SCORE_MAX_EVENTS;
    uint32_t pendingCommands = RUNTIME_SCORE_MAX_PENDING_CONTROLS;
    uint32_t retainedCommandResults = RUNTIME_SCORE_MAX_CONTROL_RESULTS;
    uint32_t dueEventsPerBlock = RUNTIME_SCORE_MAX_DUE_EVENTS;
    uint32_t wrapsPerBlock = RUNTIME_SCORE_MAX_WRAPS;
    uint32_t voiceRecords = 0;
    uint32_t terminalRecords = 0;
    uint32_t retainedGenerations = RUNTIME_SCORE_MAX_RETAINED_GENERATIONS;
};

struct RuntimeScoreStatusQuery {
    RuntimeScoreOwner owner;
    uint64_t commandId = 0;
    uint64_t revision = 0;
    bool abandonUnseenCommand = false;
};

struct RuntimeScoreStatus {
    RuntimeScoreReadiness readiness = RuntimeScoreReadiness::NO_ENGINE;
    RuntimeScoreOwner owner;
    uint64_t acceptedRevision = 0;
    uint64_t appliedRevision = 0;
    uint64_t appliedFrame = 0;
    uint64_t frame = 0;
    double positionBeat = 0;
    uint64_t pass = 0;
    RuntimeScoreWireTransport transport = RuntimeScoreWireTransport::STOPPED;
    uint64_t lastCommandId = 0;
    RuntimeScoreResult result;
    double sampleRate = 0;
    uint32_t ksmps = 0;
    RuntimeScoreLimits limits;
    uint64_t failedDispatchCount = 0;
    uint64_t lastFailedTrigger = 0;
    int32_t lastDispatchError = 0;
    double positionSeconds = 0;
};

struct RuntimeScoreClipsStatus {
    RuntimeScoreReadiness readiness = RuntimeScoreReadiness::NO_ENGINE;
    RuntimeScoreOwner owner;
    uint64_t appliedRevision = 0;
    uint64_t frame = 0;
    uint16_t activeCount = 0;
    std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> activeInstanceIds{};
    uint16_t queuedCount = 0;
    std::array<uint64_t, RUNTIME_SCORE_MAX_CLIPS> queuedInstanceIds{};
};

enum class RuntimeScoreClipFeedbackState : uint8_t { QUEUED = 1, ACTIVE = 2 };

struct RuntimeScoreClipFeedbackRow {
    uint64_t instanceId = 0;
    RuntimeScoreClipFeedbackState state = RuntimeScoreClipFeedbackState::QUEUED;
    uint64_t audibleRevision = 0;
    uint64_t phaseFrames = 0;
    uint64_t cycleFrames = 0;
    uint64_t stopRevision = 0;
    uint64_t stopFrame = 0;
};

struct RuntimeScoreClipsFeedback {
    RuntimeScoreReadiness readiness = RuntimeScoreReadiness::NO_ENGINE;
    RuntimeScoreOwner owner;
    uint64_t appliedRevision = 0;
    uint64_t frame = 0;
    uint16_t count = 0;
    std::array<RuntimeScoreClipFeedbackRow, RUNTIME_SCORE_MAX_CLIPS> rows{};
};

bool parseRuntimeScoreStatusQuery(const std::string& payload, RuntimeScoreStatusQuery& output);
bool parseRuntimeScoreCandidate(const std::string& payload, RuntimeScoreCandidate& output);
bool parseRuntimeScoreControl(const std::string& payload, RuntimeScoreControl& output);
bool parseRuntimeScoreRetire(const std::string& payload, RuntimeScoreOwner& output);
std::string serializeRuntimeScoreClipsStatus(const RuntimeScoreClipsStatus& status);
std::string serializeRuntimeScoreClipsFeedback(const RuntimeScoreClipsFeedback& feedback);
std::string serializeRuntimeScoreStatus(const RuntimeScoreStatus& status);
std::string serializeRuntimeScoreResult(const RuntimeScoreResult& result);

struct AutomationWireLimits {
    size_t nameBytes = SIZE_MAX;
    size_t resolutionBytes = SIZE_MAX;
    uint32_t points = UINT32_MAX;
};

// Shared by current automation operations and Runtime Score's atomic batch.
bool isValidUtf8(const std::string& text);
bool parseAutomationEntryPayload(const std::string& payload, size_t& offset,
    AutomationBatchEntry& entry, size_t& nameOffsetOut, size_t& nameLengthOut,
    std::string& errorMessage, const AutomationWireLimits& limits = {});

} // namespace blue
