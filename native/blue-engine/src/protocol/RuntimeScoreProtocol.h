#pragma once

#include "SharedPrivateProtocol.h"

#include "../automation/AutomationStore.h"
#include "../csound/CsoundTypes.h"

#include <tuple>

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

struct RuntimeScoreTrackTarget {
    double originalP1 = 0; // Zero represents an original target with no numeric binding.
    bool assignable = false;

    bool operator==(const RuntimeScoreTrackTarget& other) const noexcept {
        return originalP1 == other.originalP1 && assignable == other.assignable;
    }
};

struct RuntimeScoreEvent {
    uint64_t key;
    double startBeat;
    double endBeat;
    std::vector<double> pfields;
    std::optional<RuntimeScoreTrackTarget> trackTarget;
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
    bool launcherAutomation = false;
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

// Shared v1 has its own commands and leaves the existing v2 payloads intact.
struct RuntimeScoreSharedReaderEntry {
    uint64_t clipInstanceId = 0; // Zero identifies a Score event.
    uint64_t eventKey = 0;
    uint64_t mediaId = 0;
    uint64_t mediaRevision = 0;
    uint64_t renderedStart = 0;
    uint64_t renderedEnd = 0;
    uint64_t entryFrame = 0;

    bool operator==(const RuntimeScoreSharedReaderEntry& other) const noexcept {
        return clipInstanceId == other.clipInstanceId && eventKey == other.eventKey &&
            mediaId == other.mediaId && mediaRevision == other.mediaRevision &&
            renderedStart == other.renderedStart && renderedEnd == other.renderedEnd &&
            entryFrame == other.entryFrame;
    }
};

struct RuntimeScoreTrackInstrumentTarget {
    uint32_t trackKey = 0, target = 0;

    bool operator==(const RuntimeScoreTrackInstrumentTarget& other) const noexcept {
        return trackKey == other.trackKey && target == other.target;
    }
};

struct RuntimeScoreSharedCandidate {
    RuntimeScoreCandidate score;
    std::vector<uint32_t> trackKeys;
    std::vector<uint32_t> scoreTrackKeys; // Zero is unscoped Score.
    std::vector<uint32_t> scoreOrder;
    std::vector<RuntimeScoreSharedReaderEntry> readerEntries;
    std::vector<RuntimeScoreTrackInstrumentTarget> trackInstrumentTargets;
    std::string wireBytes; // Exact validated bytes used to fence revision retries.
};

enum class RuntimeScoreSharedKind : uint8_t {
    PUBLISH = 0, PLAY, PAUSE, RESUME, SEEK, SET_LOOP, STOP, JOIN_SCORE, RESERVE, READY, CANCEL, STOP_ALL_CLIPS, STOP_CLIP,
};
enum class RuntimeScoreSharedGrid : uint8_t { IMMEDIATE, BAR, HALF, BEAT, EIGHTH, SIXTEENTH };
enum class RuntimeScoreSharedSourceKind : uint8_t { SCORE, CLIP, STOPPED };
struct RuntimeScoreSharedSource {
    RuntimeScoreSharedSourceKind kind = RuntimeScoreSharedSourceKind::SCORE;
    uint64_t instanceId = 0;
};
struct RuntimeScoreSharedChange {
    uint32_t trackKey = 0;
    RuntimeScoreSharedSource source;
    ClipLaunchMode entry = ClipLaunchMode::FromStart;
    uint64_t expectedPending = 0;
};

struct RuntimeScoreSharedBeat {
    double beat = 0;
    uint64_t pass = 0;
};
struct RuntimeScoreSharedCrossing {
    RuntimeScoreSharedBeat position;
    uint64_t frame = 0;
};

struct RuntimeScoreSharedControl {
    RuntimeScoreOwner owner;
    uint64_t commandId = 0;
    uint64_t requiredAppliedRevision = 0;
    uint64_t runToken = 0;
    RuntimeScoreSharedKind kind = RuntimeScoreSharedKind::STOP;
    double positionBeat = 0;
    std::optional<double> boundedEndBeat;
    std::optional<RuntimeScoreLoop> loop;
    RuntimeScoreSharedGrid grid = RuntimeScoreSharedGrid::IMMEDIATE;
    std::optional<RuntimeScoreSharedBeat> crossing;
    bool prepared = false;
    std::vector<RuntimeScoreSharedChange> changes;
    uint64_t targetCommandId = 0;
    std::vector<uint32_t> trackKeys; // Empty means all pending members of the target command.
    uint32_t expectedTrackKey = 0;
    uint64_t expectedClipInstance = 0;
    bool clearBoundedEnd = false; // Seek after clearing the selected render range.
    uint64_t expectedPending = 0; // Optional STOP_CLIP precondition.
};

struct RuntimeScoreSharedRead {
    RuntimeScoreOwner owner;
    uint64_t afterRecord = 0;
    bool includeClipPhase = false;
};

enum class RuntimeScoreSharedReadiness : uint8_t {
    READY, NO_ENGINE, INCOMPATIBLE_RUNTIME, UNSUPPORTED_PROGRAM, UNAVAILABLE_DEVICE, PROFILE_MISMATCH, STALE_OWNER,
    HOST_FAULT,
};
enum class RuntimeScoreSharedResultCode : uint8_t {
    RESERVED, READY, APPLIED, CANCELLED, MISSED, REJECTED, STALE, EXPIRED, UNAVAILABLE,
};
enum class RuntimeScoreSharedReason : uint8_t {
    NONE, CAPACITY, STALE_OWNER, STALE_REVISION, STALE_RUN, CONFLICT, MISSING_BINDING, INVALID_TRANSPORT, HOST_FAULT,
    UNREADY, SUPERSEDED, STALE_SOURCE,
};

struct RuntimeScoreSharedEffective {
    uint64_t frame = 0;
    uint32_t order = 0;
};
struct RuntimeScoreSharedMember {
    uint32_t trackKey = 0;
    RuntimeScoreSharedSource source;
    double entryBeat = 0;
};
struct RuntimeScoreSharedReaderDiagnostic {
    RuntimeScoreReaderIssue issue = RuntimeScoreReaderIssue::INVALID_BINDING;
    uint32_t trackKey = 0;
    uint64_t clipInstanceId = 0;
    uint64_t eventKey = 0;
};
struct RuntimeScoreSharedResult {
    uint64_t identity = 0;
    RuntimeScoreSharedKind kind = RuntimeScoreSharedKind::PUBLISH;
    RuntimeScoreSharedResultCode code = RuntimeScoreSharedResultCode::UNAVAILABLE;
    uint64_t runToken = 0;
    uint64_t revision = 0;
    std::optional<RuntimeScoreSharedCrossing> crossing;
    std::optional<RuntimeScoreSharedEffective> effective;
    RuntimeScoreSharedReason reason = RuntimeScoreSharedReason::NONE;
    std::vector<RuntimeScoreSharedMember> members;
    uint64_t targetCommandId = 0;
    std::optional<RuntimeScoreSharedReaderDiagnostic> readerDiagnostic;
};
struct RuntimeScoreSharedPending {
    uint64_t commandId = 0;
    RuntimeScoreSharedSource source;
    std::optional<RuntimeScoreSharedCrossing> crossing;
};
struct RuntimeScoreSharedClipPhase {
    double phaseFrames;
    double cycleFrames;
};
struct RuntimeScoreSharedTrack {
    uint32_t trackKey = 0;
    RuntimeScoreSharedSource source;
    std::optional<RuntimeScoreSharedPending> pending;
    std::optional<RuntimeScoreSharedClipPhase> clipPhase;
};
struct RuntimeScoreSharedRelease {
    uint32_t trackKey = 0;
    uint64_t voiceHandle = 0;
    uint64_t generation = 0;
};
struct RuntimeScoreSharedRecord {
    uint64_t sequence = 0;
    RuntimeScoreSharedResult result;
    std::vector<RuntimeScoreSharedRelease> releases;
    std::optional<RuntimeScoreLoop> loop;
};
constexpr size_t RUNTIME_SCORE_MAX_VOICE_RECORDS = 4096;
struct RuntimeScoreSharedClipRetention {
    uint64_t instanceId = 0;
    uint64_t mediaRevision = 0;
};
struct RuntimeScoreSharedScoreReaderRetention {
    uint64_t mediaId = 0;
    uint64_t mediaRevision = 0;
};
struct RuntimeScoreSharedRetirement {
    uint64_t throughCommandId = 0;
    std::vector<RuntimeScoreSharedClipRetention> clips;
    std::optional<std::vector<RuntimeScoreSharedScoreReaderRetention>> scoreReaders;
};
struct RuntimeScoreSharedSnapshot {
    RuntimeScoreSharedReadiness readiness = RuntimeScoreSharedReadiness::NO_ENGINE;
    RuntimeScoreOwner owner;
    uint64_t acceptedRevision = 0;
    uint64_t appliedRevision = 0;
    uint64_t lastCommandId = 0;
    uint64_t frame = 0;
    uint64_t runToken = 0;
    double beat = 0;
    uint64_t pass = 0;
    RuntimeScoreWireTransport transport = RuntimeScoreWireTransport::STOPPED;
    bool scoreParticipating = false;
    double sampleRate = 0;
    uint32_t ksmps = 0;
    RuntimeScoreLimits limits;
    std::vector<RuntimeScoreSharedTrack> tracks;
    std::vector<RuntimeScoreSharedResult> results;
    bool overflow = false;
    std::vector<RuntimeScoreSharedRecord> records;
    std::optional<RuntimeScoreSharedRetirement> retirement;
};

enum class SharedTransactionPurpose : uint8_t { Audition, Project, Apply, Live, Clip };
enum class SharedTransactionAction : uint8_t { Adopt, Cancel, Stop, Return };
enum class SharedTransactionOutcome : uint8_t {
    Unavailable, Staged, Queued, Applied, Rejected, Cancelled, Stale, Ended, Retired, Expired, RuntimeFault
};
enum class SharedTransactionReason : uint8_t { None, Owner, Dependency, Capacity, Unsupported, Conflict };
enum class SharedTransactionMode : uint8_t { Project, Audition, Parked };

struct SharedTransactionHeader {
    RuntimeScoreOwner owner;
    uint64_t command = 0, epoch = 0, candidate = 0, run = 0, project = 0;
    uint64_t orchestra = 0, mixer = 0, dependency = 0;

    bool operator==(const SharedTransactionHeader& other) const noexcept {
        return owner == other.owner &&
            std::tie(command, epoch, candidate, run, project, orchestra, mixer, dependency) ==
            std::tie(other.command, other.epoch, other.candidate, other.run, other.project,
                     other.orchestra, other.mixer, other.dependency);
    }
};

struct SharedTransactionStage {
    SharedTransactionHeader header;
    SharedTransactionPurpose purpose = SharedTransactionPurpose::Audition;
    double startBeat = 0, endBeat = 0, tailSeconds = 0;
    RuntimeScoreSharedCandidate score;
    std::optional<SharedPrivateBundle> privateBundle;
    std::string privateWire;
    std::string inputWire;
    std::vector<SharedPrivateValue> privateValues;
    std::string valuesWire;
};

struct SharedTransactionDecision {
    SharedTransactionHeader header;
    SharedTransactionAction action = SharedTransactionAction::Adopt;
    double anchorBeat = 0;

    bool operator==(const SharedTransactionDecision& other) const noexcept {
        return header == other.header && action == other.action && anchorBeat == other.anchorBeat;
    }
};

struct SharedTransactionRead {
    RuntimeScoreOwner owner;
    uint64_t afterSequence = 0;
};

struct SharedTransactionReceipt {
    SharedTransactionOutcome outcome = SharedTransactionOutcome::Unavailable;
    SharedTransactionReason reason = SharedTransactionReason::None;
    uint64_t command = 0, candidate = 0, sequence = 0, frame = 0, run = 0, project = 0;
};

struct SharedTransactionSnapshot {
    SharedTransactionOutcome outcome = SharedTransactionOutcome::Unavailable;
    uint64_t project = 0, pending = 0, run = 0, frame = 0;
    SharedTransactionMode mode = SharedTransactionMode::Project;
    double beat = 0;
    uint32_t voiceCount = 0, pendingCount = 0;
    std::vector<SharedTransactionReceipt> receipts;
};

bool parseSharedTransactionStage(const std::string& payload, SharedTransactionStage& output);
bool parseSharedTransactionDecision(const std::string& payload, SharedTransactionDecision& output);
bool parseSharedTransactionRead(const std::string& payload, SharedTransactionRead& output);
std::string serializeSharedTransactionReceipt(const SharedTransactionReceipt& receipt);
std::string serializeSharedTransactionSnapshot(const SharedTransactionSnapshot& snapshot);

bool parseRuntimeScoreSharedCandidate(const std::string& payload, RuntimeScoreSharedCandidate& output);
bool parseRuntimeScoreSharedControl(const std::string& payload, RuntimeScoreSharedControl& output);
bool parseRuntimeScoreSharedRead(const std::string& payload, RuntimeScoreSharedRead& output);
std::string serializeRuntimeScoreSharedResult(const RuntimeScoreSharedResult& result);
std::string serializeRuntimeScoreSharedSnapshot(const RuntimeScoreSharedSnapshot& snapshot, bool includeClipPhase = false);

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
