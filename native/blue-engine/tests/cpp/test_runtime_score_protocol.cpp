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

} // namespace

int main() {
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
