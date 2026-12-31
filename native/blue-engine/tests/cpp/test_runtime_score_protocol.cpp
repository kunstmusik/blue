// These test assertions must also execute in Release builds.
#ifdef NDEBUG
#undef NDEBUG
#endif

#include "protocol/Protocol.h"
#include "protocol/RuntimeScoreProtocol.h"

#include <cassert>
#include <fstream>
#include <sstream>
#include <string>

namespace {

using namespace blue;
constexpr RuntimeScoreOwner owner{9007199254740993ull, 0xfedcba9876543210ull};
constexpr uint64_t command = 0xfffffffffffffffeull;
constexpr uint64_t revision = 9007199254740999ull;
constexpr uint64_t boundary = 0xf000000000000001ull;

void checkWideFieldEncoding(const std::string& golden) {
    // The published golden has two tempo rows and one four-field event.
    constexpr size_t countOffset = 56 + 2 * 17 + 24;
    const auto header = golden.substr(0, countOffset);
    const auto fieldsOffset = countOffset + 1;
    const auto trailer = golden.substr(fieldsOffset + 4 * 8);
    const auto originalFields = golden.substr(fieldsOffset, 4 * 8);
    const auto lastField = originalFields.substr(3 * 8); // binary64 -0.5
    for (const unsigned count : {65u, 255u, 256u, 32767u, 32768u}) {
        std::string packet = header;
        if (count > 255) {
            packet.push_back(0);
            packet.push_back(static_cast<char>(count & 0xff));
            packet.push_back(static_cast<char>(count >> 8));
        } else {
            packet.push_back(static_cast<char>(count));
        }
        packet += originalFields;
        for (unsigned i = 4; i < count; ++i) packet += lastField;
        RuntimeScoreCandidate candidate;
        assert(parseRuntimeScoreCandidate(packet + trailer, candidate) == (count <= 32767));
        if (count <= 32767) {
            std::vector<double> expected{7.25, 0.125, 1.125};
            expected.resize(count, -0.5);
            assert(candidate.events.size() == 1 && candidate.events[0].pfields == expected);
            assert(candidate.automations.size() == 1 && candidate.automations[0].channelName == "kvol");
        }
    }
    RuntimeScoreCandidate candidate;
    // A four-field count in extended form, then a canonical count with an incomplete payload.
    assert(!parseRuntimeScoreCandidate(header + std::string("\0\4\0", 3) + originalFields + trailer, candidate));
    assert(!parseRuntimeScoreCandidate(header + std::string("\0\0\1", 3) + originalFields + trailer, candidate));
}

bool decodeRequest(const std::string& name, const std::string& bytes) {
    Request request;
    if (!Request::parse(reinterpret_cast<const uint8_t*>(bytes.data()), bytes.size(), request)) {
        return false;
    }
    switch (request.command) {
    case Command::RUNTIME_SCORE_CLIPS_STATUS:
    case Command::RUNTIME_SCORE_CLIPS_FEEDBACK: {
        const bool isFeedback = request.command == Command::RUNTIME_SCORE_CLIPS_FEEDBACK;
        if (request.payload.empty()) return name == (isFeedback ? "clips-feedback-current" : "clips-current");
        RuntimeScoreOwner queried;
        if (!parseRuntimeScoreRetire(request.payload, queried)) return false;
        assert(queried == owner);
        return true;
    }
    case Command::RUNTIME_SCORE_STATUS: {
        RuntimeScoreStatusQuery query;
        if (!parseRuntimeScoreStatusQuery(request.payload, query)) return false;
        assert(query.owner == (name == "current-status" ? RuntimeScoreOwner{} : owner));
        assert(query.commandId == ((name == "command-status" || name == "abandon-command") ? command : 0));
        assert(query.revision == (name == "resolve-publication" ? revision : 0));
        assert(query.abandonUnseenCommand == (name == "abandon-command"));
        return true;
    }
    case Command::RUNTIME_SCORE_RETIRE: {
        RuntimeScoreOwner retired;
        if (!parseRuntimeScoreRetire(request.payload, retired)) return false;
        assert(retired == owner);
        return true;
    }
    case Command::RUNTIME_SCORE_CONTROL: {
        RuntimeScoreControl control;
        if (!parseRuntimeScoreControl(request.payload, control)) return false;
        if (name == "seek") {
            assert(control.owner == owner && control.commandId == command);
            assert(control.requiredAppliedRevision == revision);
            assert(control.kind == RuntimeScoreCommandKind::SEEK && control.positionBeat == 0.125);
        }
        return true;
    }
    case Command::RUNTIME_SCORE_PUBLISH: {
        RuntimeScoreCandidate candidate;
        if (!parseRuntimeScoreCandidate(request.payload, candidate)) return false;
        if (name == "publish-reanchor-fixed") {
            assert(candidate.loop && !candidate.loop->enabled && candidate.reanchorBeat == 4);
            assert(candidate.fixedChannels.size() == 1 && candidate.fixedChannels.front().second == -2.5);
        }
        if (name == "publish-loop-fixed") {
            assert(candidate.loop && candidate.loop->enabled && candidate.loop->endBeat == 4);
            assert(candidate.fixedChannels.size() == 1 && candidate.fixedChannels[0].first == "gain" && candidate.fixedChannels[0].second == -2.5);
        }
        if (name == "publish-loop" || name == "publish-disable-loop") {
            assert(candidate.loop && candidate.loop->enabled == (name == "publish-loop"));
            assert(candidate.loop->startBeat == 0 && candidate.loop->endBeat == (candidate.loop->enabled ? 4 : 0));
        }
        if (name == "publish-clips-legato-clip" || name == "publish-clips-legato-project") {
            assert(candidate.clipLaunchMode == (name == "publish-clips-legato-clip" ? ClipLaunchMode::FromClip : ClipLaunchMode::FromProject));
            assert(candidate.clips && candidate.clips->size() == 2 && candidate.clipLaunchGrid.size() == 1);
            assert(candidate.clips->front().trackKey == 0xfedcba98 && candidate.clips->front().stopRevision == revision);
            assert(candidate.clips->back().trackKey == 0xfedcba98 && candidate.clips->back().audioReader);
            assert(candidate.clips->back().events.front().pfields.back() == 0.125);
        }
        if (name == "publish-clips-quantized") {
            assert(candidate.clips && candidate.clips->size() == 2);
            assert(candidate.clips->front().instanceId == 1 && candidate.clips->front().stopRevision == revision);
            assert(candidate.clips->back().instanceId == 2 && candidate.clips->back().stopRevision == 0);
            assert(candidate.clipLaunchGrid.size() == 2);
            assert(candidate.clipLaunchGrid[0].startBeat == 0 && candidate.clipLaunchGrid[0].intervalBeats == 3);
            assert(candidate.clipLaunchGrid[1].startBeat == 3 && candidate.clipLaunchGrid[1].intervalBeats == 2.5);
        }
        if (name == "publish-clips") {
            assert(candidate.clips && candidate.clips->size() == 2 && candidate.events.empty());
            const auto& first = candidate.clips->front();
            const auto& second = candidate.clips->back();
            assert(first.instanceId == 0x8000000000000001ull && first.durationBeats == 2 && first.loop);
            assert(second.instanceId == 0x8000000000000002ull && !second.loop);
            assert(first.events.size() == 1 && second.events.size() == 1 &&
                   first.events[0].key == second.events[0].key);
        }
        if (name == "publish") {
            checkWideFieldEncoding(request.payload);
            assert(!candidate.loop);
            assert(candidate.owner == owner && candidate.revision == revision);
            assert(candidate.expectedAppliedRevision == revision - 1);
            assert(candidate.endBeat == 8 && candidate.tailSeconds == 0.25);
            assert(candidate.tempo.size() == 2 && candidate.tempo.front().linear);
            assert(candidate.tempo.back().bpm == 120 && candidate.tempo.back().beat == 4);
            assert(candidate.events.size() == 1 && candidate.events.front().key == 0x8000000000000001ull);
            assert((candidate.events.front().pfields == std::vector<double>{7.25, 0.125, 1.125, -0.5}));
            assert(candidate.automations.size() == 1 && candidate.automations.front().channelName == "kvol");
            assert(candidate.automations.front().resolutionText == "0.01");
            assert(candidate.automations.front().points.back().time == 0.5);
        }
        return true;
    }
    default:
        return false;
    }
}

RuntimeScoreStatus goldenStatus() {
    RuntimeScoreStatus status;
    status.readiness = RuntimeScoreReadiness::READY;
    status.owner = owner;
    status.acceptedRevision = revision;
    status.appliedRevision = revision - 1;
    status.appliedFrame = boundary - 8;
    status.frame = boundary;
    status.positionBeat = 0.125;
    status.pass = 0x8000000000000002ull;
    status.transport = RuntimeScoreWireTransport::PAUSED;
    status.lastCommandId = command;
    status.result = {command, RuntimeScoreResultCode::APPLIED, boundary};
    status.sampleRate = 48000;
    status.ksmps = 32;
    status.limits.voiceRecords = 4096;
    status.limits.terminalRecords = 4096;
    status.failedDispatchCount = 0x8000000000000003ull;
    status.lastFailedTrigger = 0x8000000000000004ull;
    status.lastDispatchError = -42;
    status.positionSeconds = 0.1240234375;
    return status;
}

constexpr uint64_t sharedRun = 0x8000000000000015ull;
constexpr uint64_t sharedClip = 0x8000000000000002ull;

bool decodeSharedRequest(const std::string& name, const std::string& bytes) {
    Request request;
    if (!Request::parse(reinterpret_cast<const uint8_t*>(bytes.data()), bytes.size(), request)) return false;
    switch (request.command) {
    case Command::RUNTIME_SCORE_SHARED_PUBLISH: {
        RuntimeScoreSharedCandidate candidate;
        if (!parseRuntimeScoreSharedCandidate(request.payload, candidate)) return false;
        assert(name == "mixed" || name == "mixed-track");
        assert(candidate.score.owner == owner && candidate.score.revision == revision);
        assert(candidate.score.expectedAppliedRevision == revision - 1);
        assert((candidate.trackKeys == std::vector<uint32_t>{7, 8}));
        assert((candidate.scoreTrackKeys == std::vector<uint32_t>{7, 0}));
        assert((candidate.scoreOrder == std::vector<uint32_t>{1, 0}));
        assert(candidate.score.events.size() == 2 && candidate.score.events[0].pfields[0] == 7.25);
        assert((candidate.score.events[1].pfields == std::vector<double>{7.125, 0.125, 0.375, 4}));
        assert(candidate.score.clips && candidate.score.clips->front().instanceId == sharedClip);
        assert(candidate.readerEntries.size() == 1 && candidate.readerEntries.front().entryFrame == 20);
        assert(candidate.readerEntries.front().mediaRevision == revision);
        if (name == "mixed-track") {
            assert(candidate.trackInstrumentTargets.size() == 1);
            assert(candidate.trackInstrumentTargets[0].trackKey == 7 &&
                   candidate.trackInstrumentTargets[0].target == 80);
            assert(candidate.score.events[0].trackTarget &&
                   candidate.score.events[0].trackTarget->assignable &&
                   candidate.score.events[0].trackTarget->originalP1 == 1.25);
            assert(!candidate.score.events[1].trackTarget && !candidate.score.clips->front().events[0].trackTarget);
        } else {
            assert(candidate.trackInstrumentTargets.empty() && !candidate.score.events[0].trackTarget);
        }
        return true;
    }
    case Command::RUNTIME_SCORE_SHARED_CONTROL: {
        RuntimeScoreSharedControl control;
        if (!parseRuntimeScoreSharedControl(request.payload, control)) return false;
        assert(control.owner == owner && control.requiredAppliedRevision == revision);
        if (name == "capture-crossing") {
            assert(control.kind == RuntimeScoreSharedKind::RESERVE && control.runToken == sharedRun);
            assert(control.commandId == command && control.crossing && control.crossing->pass == 4);
            assert(control.grid == RuntimeScoreSharedGrid::BAR && control.crossing->beat == 20);
            assert(control.changes.size() == 2 && control.changes[1].source.instanceId == sharedClip);
            assert(control.changes[1].entry == ClipLaunchMode::FromProject);
        } else if (name == "prepared-return") {
            assert(control.kind == RuntimeScoreSharedKind::RESERVE && control.prepared && !control.crossing);
            assert(control.changes.size() == 1 && control.changes.front().source.kind == RuntimeScoreSharedSourceKind::SCORE);
        } else if (name == "stop-all-clips") {
            assert(control.kind == RuntimeScoreSharedKind::STOP_ALL_CLIPS && control.grid == RuntimeScoreSharedGrid::BAR);
            assert(control.changes.empty() && control.commandId == command && control.runToken == sharedRun);
        } else if (name == "stop-clip") {
            assert(control.kind == RuntimeScoreSharedKind::STOP_CLIP && control.expectedTrackKey == 8);
            assert(control.expectedClipInstance == sharedClip && control.commandId == command);
        } else if (name == "seek-clear-end") {
            assert(control.commandId == command && control.runToken == sharedRun);
            assert(control.kind == RuntimeScoreSharedKind::SEEK && control.positionBeat == 4 && control.clearBoundedEnd);
            auto plain = request.payload.substr(0, request.payload.size() - 1);
            assert(parseRuntimeScoreSharedControl(plain, control) && !control.clearBoundedEnd);
            assert(!parseRuntimeScoreSharedControl(request.payload + "x", control));
        } else if (name == "resume-parked") {
            assert(control.commandId == command && control.runToken == 0 && control.positionBeat == 0);
            assert(control.kind == RuntimeScoreSharedKind::PLAY && control.boundedEndBeat == 8);
        } else {
            assert(name == "ready" || name == "cancel");
            assert(control.runToken == sharedRun && control.commandId == command + 1);
            assert(control.targetCommandId == command);
            if (name == "ready") assert(control.kind == RuntimeScoreSharedKind::READY && control.trackKeys.empty());
            else assert(control.kind == RuntimeScoreSharedKind::CANCEL && control.trackKeys == std::vector<uint32_t>{7});
        }
        if (name == "stop-clip" || name == "prepared-return") {
            assert(!control.expectedPending && (control.changes.empty() || !control.changes[0].expectedPending));
            auto guarded = request.payload;
            if (name == "prepared-return") guarded.at(42) |= 4; // grid follows five u64s and kind
            const std::string id("\x15\0\0\0\0\0\0\0", 8);
            assert(parseRuntimeScoreSharedControl(guarded + id, control));
            assert((name == "stop-clip" ? control.expectedPending : control.changes[0].expectedPending) == 21);
            assert(!parseRuntimeScoreSharedControl(guarded + id.substr(0, 7), control));
            assert(!parseRuntimeScoreSharedControl(guarded + id + "x", control));
            assert(!parseRuntimeScoreSharedControl(guarded + std::string(8, '\0'), control));
            assert(!parseRuntimeScoreSharedControl(guarded + std::string(8, '\xff'), control));
            assert(!parseRuntimeScoreSharedControl(guarded + request.payload.substr(16, 8), control));
        }
        if (name == "capture-crossing") {
            auto guarded = request.payload;
            guarded.at(42) |= 4;
            guarded.append(8, '\0');
            assert(!parseRuntimeScoreSharedControl(guarded, control));
            guarded.append("\x15\0\0\0\0\0\0\0", 8);
            assert(parseRuntimeScoreSharedControl(guarded, control));
            assert(control.changes[0].expectedPending == 0 && control.changes[1].expectedPending == 21);
        }
        return true;
    }
    case Command::RUNTIME_SCORE_SHARED_READ: {
        RuntimeScoreSharedRead query;
        if (!parseRuntimeScoreSharedRead(request.payload, query)) return false;
        if (name == "read-current" || name == "read-current-phase") {
            assert(query.owner == RuntimeScoreOwner{} && query.afterRecord == 0);
        } else {
            assert((name == "read-after" || name == "read-after-phase") && query.owner == owner && query.afterRecord == boundary);
        }
        assert(query.includeClipPhase == (name == "read-current-phase" || name == "read-after-phase"));
        return true;
    }
    default:
        return false;
    }
}

RuntimeScoreSharedResult sharedApplied() {
    RuntimeScoreSharedResult result;
    result.identity = command;
    result.kind = RuntimeScoreSharedKind::RESERVE;
    result.code = RuntimeScoreSharedResultCode::APPLIED;
    result.runToken = sharedRun;
    result.revision = revision;
    result.crossing = RuntimeScoreSharedCrossing{{20, 4}, boundary};
    result.effective = RuntimeScoreSharedEffective{boundary, 0};
    result.members = {{7, {}, 20}, {8, {RuntimeScoreSharedSourceKind::CLIP, sharedClip}, 2}};
    return result;
}

void checkSharedFixtures() {
    std::ifstream input(BLUE_SHARED_PLAYBACK_WIRE_FIXTURES);
    assert(input);
    size_t requests = 0;
    size_t responses = 0;
    std::string line;
    while (std::getline(input, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream row(line);
        std::string name, kind, valid, hex;
        std::getline(row, name, '\t');
        std::getline(row, kind, '\t');
        std::getline(row, valid, '\t');
        std::getline(row, hex, '\t');
        std::string bytes;
        for (size_t offset = 0; offset < hex.size(); offset += 2) {
            bytes.push_back(static_cast<char>(std::stoi(hex.substr(offset, 2), nullptr, 16)));
        }
        if (kind == "request") {
            assert(decodeSharedRequest(name, bytes) == (valid == "1"));
            ++requests;
            continue;
        }
        // The native side originates responses. The TypeScript suite rejects malformed responses.
        if (valid != "1") continue;
        auto result = sharedApplied();
        if (kind == "result") {
            if (name == "reserved") result.code = RuntimeScoreSharedResultCode::RESERVED;
            if (name == "ready") {
                result.code = RuntimeScoreSharedResultCode::READY;
                result.kind = RuntimeScoreSharedKind::READY;
                result.targetCommandId = command;
                result.identity = command + 1;
            }
            if (name == "missed") {
                result.code = RuntimeScoreSharedResultCode::MISSED;
                result.reason = RuntimeScoreSharedReason::UNREADY;
            }
            if (name == "reader-capacity") {
                result.kind = RuntimeScoreSharedKind::PUBLISH;
                result.code = RuntimeScoreSharedResultCode::REJECTED;
                result.reason = RuntimeScoreSharedReason::MISSING_BINDING;
                result.crossing.reset();
                result.members.clear();
                result.readerDiagnostic = RuntimeScoreSharedReaderDiagnostic{
                    RuntimeScoreReaderIssue::CAPACITY, 8, sharedClip, 11};
            }
            if (name == "applied-frame-zero") {
                result.crossing = RuntimeScoreSharedCrossing{};
                result.effective = RuntimeScoreSharedEffective{};
            }
            if (result.code != RuntimeScoreSharedResultCode::APPLIED) result.effective.reset();
            assert(serializeRuntimeScoreSharedResult(result) == bytes);
        } else {
            assert(kind == "snapshot");
            RuntimeScoreSharedSnapshot status;
            status.readiness = RuntimeScoreSharedReadiness::READY;
            status.owner = owner;
            status.acceptedRevision = status.appliedRevision = revision;
            status.lastCommandId = command;
            status.frame = boundary;
            status.runToken = sharedRun;
            status.beat = 20;
            status.pass = 4;
            status.transport = RuntimeScoreWireTransport::PLAYING;
            status.scoreParticipating = true;
            status.sampleRate = 44100;
            status.ksmps = 64;
            status.limits.voiceRecords = status.limits.terminalRecords = 128;
            status.tracks = {
                {7, {}, {}},
                {8, {RuntimeScoreSharedSourceKind::CLIP, sharedClip},
                 RuntimeScoreSharedPending{
                   command - 1, {RuntimeScoreSharedSourceKind::STOPPED, 0},
                   RuntimeScoreSharedCrossing{{24, 4}, boundary + 64}}}
            };
            status.results = {result};
            status.overflow = name == "snapshot-overflow";
            status.records = {{boundary, result, {{7, boundary - 1, sharedRun}}, {}}};
            const bool includeClipPhase = name == "snapshot-clip-phase";
            const bool includeReaders = name == "snapshot-score-readers" || includeClipPhase;
            if (name == "snapshot-retirement" || includeReaders) {
                status.retirement = RuntimeScoreSharedRetirement{command, {{sharedClip, 0}, {sharedClip, revision}}};
            }
            if (includeReaders) {
                status.retirement->scoreReaders = std::vector<RuntimeScoreSharedScoreReaderRetention>{
                    {sharedClip, revision}, {sharedClip, revision + 1}};
            }
            if (includeClipPhase) status.tracks.back().clipPhase = RuntimeScoreSharedClipPhase{1024.25, 16384.5};
            assert(serializeRuntimeScoreSharedSnapshot(status, includeClipPhase) == bytes);
        }
        ++responses;
    }
    assert(requests >= 28 && responses == 11);
    RuntimeScoreSharedCandidate candidate;
    assert(!parseRuntimeScoreSharedCandidate(std::string(RUNTIME_SCORE_MAX_BYTES + 1, '\0'), candidate));
}

} // namespace

void checkSharedTransactionFixtures() {
    std::ifstream input(BLUE_SHARED_TRANSACTION_WIRE_FIXTURES);
    assert(input);
    size_t checked = 0;
    std::string line;
    while (std::getline(input, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream row(line);
        std::string name, kind, valid, hex, bytes;
        std::getline(row, name, '\t');
        std::getline(row, kind, '\t');
        std::getline(row, valid, '\t');
        std::getline(row, hex);
        for (size_t offset = 0; offset < hex.size(); offset += 2)
            bytes.push_back(static_cast<char>(std::stoul(hex.substr(offset, 2), nullptr, 16)));
        if (kind == "receipt") {
            SharedTransactionReceipt receipt{SharedTransactionOutcome::Queued, SharedTransactionReason::None,
                                             5, 3, 0, 1024, 3, 7};
            assert(serializeSharedTransactionReceipt(receipt) == bytes);
        } else if (kind == "snapshot") {
            SharedTransactionSnapshot snapshot{SharedTransactionOutcome::Expired, 7, 0, 3, 1024,
                SharedTransactionMode::Audition, 2.5, 4, 0,
                {{SharedTransactionOutcome::Applied, SharedTransactionReason::None, 5, 3, 12, 1024, 3, 7}}};
            assert(serializeSharedTransactionSnapshot(snapshot) == bytes);
        } else {
            assert(kind == "request");
            Request request;
            assert(Request::parse(reinterpret_cast<const uint8_t*>(bytes.data()), bytes.size(), request));
            bool decoded = false;
            switch (request.command) {
            case Command::SHARED_TRANSACTION_STAGE: {
                SharedTransactionStage stage;
                stage.header.command = 99;
                decoded = parseSharedTransactionStage(request.payload, stage);
                if (name == "audition" && decoded) {
                    assert(stage.header.owner.sessionId == UINT64_C(9007199254740993));
                    assert(stage.header.run == 2 && stage.header.project == 7);
                    assert(stage.score.score.revision == 3 && stage.startBeat == 2 && stage.endBeat == 8);
                }
                if (name == "private-live" && decoded) {
                    assert(stage.purpose == SharedTransactionPurpose::Live && stage.privateBundle);
                    // Corrupt the input version, binding scope and row ordinal independently.
                    for (auto offset : {size_t{88}, request.payload.size() - 18, request.payload.size() - 10}) {
                        auto bad = request.payload;
                        bad[offset] = 2;
                        SharedTransactionStage invalid;
                        assert(!parseSharedTransactionStage(bad, invalid));
                    }
                }
                if (name == "private-values" && decoded) {
                    assert(stage.purpose == SharedTransactionPurpose::Project);
                    assert(!stage.privateBundle && stage.privateValues.size() == 1);
                    const auto& entry = stage.privateValues.front();
                    assert(entry.owner == 7 && entry.control == 9 && entry.value == 0.75 && !entry.replacement);
                    const auto valuesOffset = request.payload.size() - 27;
                    // Start from the v1 golden, then exercise both row kinds in
                    // v2 with checked lengths, curve kind and point ordering.
                    const auto automationPacket = [&](std::string suffix) {
                        auto packet = request.payload;
                        packet[valuesOffset] = 2;
                        packet[valuesOffset - 4] += static_cast<char>(suffix.size());
                        packet += suffix;
                        return packet;
                    };
                    SharedTransactionStage automation;
                    assert(parseSharedTransactionStage(automationPacket(std::string("\0", 1)), automation));
                    assert(!automation.privateValues.front().replacement);
                    const std::string pointZero(8, '\0');
                    const std::string pointOne("\0\0\0\0\0\0\xf0\x3f", 8);
                    const std::string curvePrefix("\1\2\2\0", 4);
                    const auto validCurve = curvePrefix + pointZero + pointOne + pointOne + pointZero;
                    assert(parseSharedTransactionStage(automationPacket(validCurve), automation));
                    const auto& curve = *automation.privateValues.front().replacement;
                    assert(curve.id == 9 && curve.value == 0.75 && curve.curve == SharedPrivateCurve::Step &&
                           curve.points.size() == 2 && curve.points.front().value == 1 &&
                           curve.points.back().phase == 1 && curve.points.back().value == 0);
                    assert(parseSharedTransactionStage(automationPacket(std::string("\1\0\0\0", 4)), automation));
                    assert(automation.privateValues.front().replacement->points.empty());
                    assert(!parseSharedTransactionStage(automationPacket(std::string("\2", 1)), automation));
                    assert(!parseSharedTransactionStage(automationPacket(validCurve.substr(0, validCurve.size() - 1)), automation));
                    assert(!parseSharedTransactionStage(automationPacket(curvePrefix + pointOne + pointOne + pointZero + pointZero), automation));
                    auto apply = request.payload;
                    apply[1] = static_cast<char>(SharedTransactionPurpose::Apply);
                    SharedTransactionStage bindingOnly;
                    assert(!parseSharedTransactionStage(apply, bindingOnly)); // Not the immediate successor.
                }
                if (!decoded) assert(stage.header.command == 99);
                break;
            }
            case Command::SHARED_TRANSACTION_DECIDE: {
                SharedTransactionDecision decision;
                decision.header.command = 99;
                decoded = parseSharedTransactionDecision(request.payload, decision);
                if (!decoded) assert(decision.header.command == 99);
                break;
            }
            case Command::SHARED_TRANSACTION_READ: {
                SharedTransactionRead read;
                read.afterSequence = 99;
                decoded = parseSharedTransactionRead(request.payload, read);
                if (!decoded) assert(read.afterSequence == 99);
                break;
            }
            default: assert(false);
            }
            assert(decoded == (valid == "1"));
        }
        ++checked;
    }
    assert(checked == 29);
}

int main() {
    checkSharedTransactionFixtures();
    checkSharedFixtures();
    RuntimeScoreStatusQuery query;
    std::string recovery(32, '\0');
    recovery[0] = 1;
    recovery[8] = 2;
    recovery[24] = 3;
    assert(parseRuntimeScoreStatusQuery(recovery, query) && query.owner.sessionId == 1 &&
           query.owner.generation == 2 && query.commandId == 0 && query.revision == 3);
    for (size_t byte : {0, 8, 16, 24}) {
        auto invalid = recovery;
        invalid[byte] = byte == 16 ? 1 : 0;
        assert(!parseRuntimeScoreStatusQuery(invalid, query));
    }
    assert(!parseRuntimeScoreStatusQuery(recovery.substr(0, 31), query));
    assert(!parseRuntimeScoreStatusQuery(recovery + "x", query));

    std::ifstream input(BLUE_RUNTIME_SCORE_WIRE_FIXTURES);
    assert(input);
    size_t requests = 0;
    size_t responses = 0;
    std::string line;
    while (std::getline(input, line)) {
        if (line.empty() || line[0] == '#') continue;
        std::istringstream row(line);
        std::string name, kind, valid, hex;
        std::getline(row, name, '\t');
        std::getline(row, kind, '\t');
        std::getline(row, valid, '\t');
        std::getline(row, hex);
        std::string bytes;
        for (size_t offset = 0; offset < hex.size(); offset += 2) {
            bytes.push_back(static_cast<char>(std::stoul(hex.substr(offset, 2), nullptr, 16)));
        }
        if (kind == "request") {
            assert(decodeRequest(name, bytes) == (valid == "1"));
            ++requests;
        } else if (kind == "clips-status" && valid == "1") {
            RuntimeScoreClipsStatus status{RuntimeScoreReadiness::READY, owner, revision, boundary,
                                                2, {0x8000000000000001ull, 0x8000000000000002ull}};
            if (name == "clips-status-queued") {
                status.activeCount = status.queuedCount = 1;
                status.queuedInstanceIds[0] = 0x8000000000000002ull;
            }
            assert(bytes == serializeRuntimeScoreClipsStatus(status));
            ++responses;
        } else if (kind == "clips-feedback" && valid == "1") {
            RuntimeScoreClipsFeedback feedback{RuntimeScoreReadiness::READY, owner, revision, boundary};
            if (name == "clips-feedback-non-ready") {
                feedback = {RuntimeScoreReadiness::UNSUPPORTED_SESSION, {0, owner.generation}, 0, 0, 0, {}};
            } else if (name == "clips-feedback-queued") {
                feedback.count = 1;
                feedback.rows[0] = {0x8000000000000001ull, RuntimeScoreClipFeedbackState::QUEUED, 0, 0, 0, 0, 0};
            } else if (name == "clips-feedback-active") {
                feedback.count = 2;
                feedback.rows[0] = {0x8000000000000001ull, RuntimeScoreClipFeedbackState::ACTIVE,
                                    revision - 1, 128, 1024, 0, 0};
                feedback.rows[1] = {0x8000000000000002ull, RuntimeScoreClipFeedbackState::QUEUED, 0, 0, 0, 0, 0};
            } else if (name == "clips-feedback-stopping") {
                feedback.count = 1;
                feedback.rows[0] = {0x8000000000000001ull, RuntimeScoreClipFeedbackState::ACTIVE,
                                    revision - 1, 128, 1024, revision, boundary + 1024};
            }
            assert(bytes == serializeRuntimeScoreClipsFeedback(feedback));
            ++responses;
        } else if (valid == "1") {
            auto result = RuntimeScoreResult{command, RuntimeScoreResultCode::APPLIED, boundary};
            if (name == "rejected-result") result = {command, RuntimeScoreResultCode::REJECTED, 0};
            if (name == "dependency-result") result = {command, RuntimeScoreResultCode::DEPENDENCY, 0};
            auto status = goldenStatus();
            if (name.find("rejected-missing-") == 0 || name.find("rejected-limit-") == 0) {
                result = {command, RuntimeScoreResultCode::REJECTED, 0};
                if (name.find("missing") != std::string::npos) {
                    result.rejection.kind = RuntimeScoreRejectionKind::MISSING_CHANNEL;
                    result.rejection.channel = {'g', 'a', 'i', 'n'};
                } else {
                    result.rejection = {RuntimeScoreRejectionKind::STARTS_PER_BLOCK, 64};
                }
                status.result = result;
            }
            const auto expected = kind == "result"
                ? serializeRuntimeScoreResult(result)
                : serializeRuntimeScoreStatus(status);
            assert(bytes == expected);
            ++responses;
        }
    }
    assert(requests >= 20 && responses == 15);
    // Non-ready or unowned feedback serializes zero rows (35 bytes).
    RuntimeScoreClipsFeedback nonReady{RuntimeScoreReadiness::NO_ENGINE, {0, owner.generation}, 0, 0, 1};
    assert(serializeRuntimeScoreClipsFeedback(nonReady).size() == 35);
}
