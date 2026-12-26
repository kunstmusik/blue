#include "ZmqHandler.h"
#include "SharedMemory.h"
#include "engine/CsoundEngine.h"
#include "protocol/Capabilities.h"
#include "protocol/Protocol.h"
#include "protocol/OrchestraRevisionProtocol.h"
#include "protocol/ProjectPerformanceProtocol.h"
#include "protocol/RuntimeScoreProtocol.h"
#include "../automation/AutomationStore.h"
#include "../automation/AutomationTypes.h"

#include <zmq.h>
#include <algorithm>
#include <cerrno>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <limits>
#include <map>
#include <string>
#include <string_view>
#include <unordered_set>
#include <utility>
#include <vector>

namespace blue {

namespace {

bool parseNamePayload(const std::string& payload, std::string& name) {
    const size_t terminator = payload.find('\0');
    if (terminator == std::string::npos || terminator == 0 || terminator + 1 != payload.size()) {
        return false;
    }
    name.assign(payload.data(), terminator);
    return isValidUtf8(name);
}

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

void appendUint32LE(std::string& output, uint32_t value) {
    output.push_back(static_cast<char>(value & 0xffu));
    output.push_back(static_cast<char>((value >> 8) & 0xffu));
    output.push_back(static_cast<char>((value >> 16) & 0xffu));
    output.push_back(static_cast<char>((value >> 24) & 0xffu));
}

void appendUint64LE(std::string& output, uint64_t value) {
    for (unsigned int index = 0; index < sizeof(value); ++index) {
        output.push_back(static_cast<char>((value >> (index * 8)) & 0xffu));
    }
}

void appendFloatLE(std::string& output, float value) {
    static_assert(sizeof(float) == 4 && std::numeric_limits<float>::is_iec559);
    uint32_t bits = 0;
    std::memcpy(&bits, &value, sizeof(bits));
    appendUint32LE(output, bits);
}

void appendDoubleLE(std::string& output, double value) {
    uint64_t bits = 0;
    std::memcpy(&bits, &value, sizeof(bits));
    appendUint64LE(output, bits);
}

void writeUint16LE(char* dst, uint16_t value) {
    auto* u = reinterpret_cast<unsigned char*>(dst);
    u[0] = static_cast<unsigned char>(value & 0xffu);
    u[1] = static_cast<unsigned char>((value >> 8) & 0xffu);
}

void writeUint32LE(char* dst, uint32_t value) {
    auto* u = reinterpret_cast<unsigned char*>(dst);
    u[0] = static_cast<unsigned char>(value & 0xffu);
    u[1] = static_cast<unsigned char>((value >> 8) & 0xffu);
    u[2] = static_cast<unsigned char>((value >> 16) & 0xffu);
    u[3] = static_cast<unsigned char>((value >> 24) & 0xffu);
}

void writeDoubleLE(char* dst, double value) {
    uint64_t bits = 0;
    std::memcpy(&bits, &value, sizeof(bits));
    auto* u = reinterpret_cast<unsigned char*>(dst);
    for (size_t i = 0; i < 8; ++i) {
        u[i] = static_cast<unsigned char>((bits >> (i * 8)) & 0xffu);
    }
}

// Documented protocol maximums for batch channel commands (batch-channels-v1).
constexpr uint16_t BATCH_MAX_CHANNELS = 256;
constexpr uint16_t QUALIFIED_MAX_CHANNELS = 4096;
constexpr uint16_t BATCH_MAX_NAME_BYTES = 63;  // fits the 64-byte shm field

struct BatchChannelEntry {
    std::string name;
    double value = 0.0;
};

// Parse a batch payload's entries with whole-payload validation: exact
// length, count bounds, non-empty NUL-free valid-UTF-8 names within the
// engine channel-name limit, and (for sets) finite values. Duplicate names
// are rejected so entry order never becomes meaning-bearing. Returns false
// with a diagnostic instead of applying any write.
bool parseBatchChannelPayload(
    std::string_view payload,
    bool withValues,
    std::vector<BatchChannelEntry>& entries,
    std::string& errorMessage,
    size_t minimum = 1,
    size_t maximum = BATCH_MAX_CHANNELS) {
    if (payload.size() < 2) {
        errorMessage = "BATCH payload truncated before count";
        return false;
    }
    const size_t count = static_cast<size_t>(static_cast<unsigned char>(payload[0]))
        | (static_cast<size_t>(static_cast<unsigned char>(payload[1])) << 8);
    if (count < minimum || count > maximum) {
        errorMessage = "BATCH channel count out of bounds";
        return false;
    }
    constexpr size_t kLinearDuplicateLimit = 16;
    size_t offset = 2;
    entries.reserve(count);
    std::unordered_set<std::string_view> seenNames;
    if (count > kLinearDuplicateLimit) {
        seenNames.reserve(count);
    }
    for (size_t index = 0; index < count; ++index) {
        if (offset + 2 > payload.size()) {
            errorMessage = "BATCH payload truncated in entry header";
            return false;
        }
        const size_t nameLength = static_cast<size_t>(static_cast<unsigned char>(payload[offset]))
            | (static_cast<size_t>(static_cast<unsigned char>(payload[offset + 1])) << 8);
        offset += 2;
        if (nameLength == 0 || nameLength > BATCH_MAX_NAME_BYTES) {
            errorMessage = "BATCH channel name length out of bounds";
            return false;
        }
        if (offset + nameLength > payload.size()) {
            errorMessage = "BATCH payload truncated in channel name";
            return false;
        }
        const size_t nameOffset = offset;
        BatchChannelEntry entry;
        entry.name = payload.substr(offset, nameLength);
        offset += nameLength;
        if (entry.name.find('\0') != std::string::npos) {
            errorMessage = "BATCH channel name contains NUL";
            return false;
        }
        if (!isValidUtf8(entry.name)) {
            errorMessage = "BATCH channel name is not valid UTF-8";
            return false;
        }
        const std::string_view nameView(payload.data() + nameOffset, nameLength);
        if (count <= kLinearDuplicateLimit) {
            for (const auto& previous : entries) {
                if (previous.name == nameView) {
                    errorMessage = "BATCH payload contains duplicate channel name";
                    return false;
                }
            }
        } else if (!seenNames.insert(nameView).second) {
            errorMessage = "BATCH payload contains duplicate channel name";
            return false;
        }
        if (withValues) {
            if (offset + sizeof(double) > payload.size()) {
                errorMessage = "BATCH payload truncated in channel value";
                return false;
            }
            entry.value = readDoubleLE(payload.data() + offset);
            offset += sizeof(double);
            if (!std::isfinite(entry.value)) {
                errorMessage = "BATCH channel value must be finite";
                return false;
            }
        }
        entries.push_back(std::move(entry));
    }
    if (offset != payload.size()) {
        errorMessage = "BATCH payload has trailing bytes";
        return false;
    }
    return true;
}

constexpr uint16_t BATCH_MAX_AUTOMATIONS = 256;

bool parseBatchAutomationPayload(
    const std::string& payload,
    std::vector<AutomationBatchEntry>& entries,
    std::string& errorMessage) {
    if (payload.size() < 2) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] BATCH payload truncated before count";
        return false;
    }
    const size_t count = static_cast<size_t>(static_cast<unsigned char>(payload[0]))
        | (static_cast<size_t>(static_cast<unsigned char>(payload[1])) << 8);
    if (count == 0 || count > BATCH_MAX_AUTOMATIONS) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] BATCH automation count out of bounds";
        return false;
    }

    constexpr size_t kLinearDuplicateLimit = 16;
    size_t offset = 2;
    entries.clear();
    entries.reserve(count);
    std::unordered_set<std::string_view> seenNames;
    if (count > kLinearDuplicateLimit) {
        seenNames.reserve(count);
    }

    for (size_t index = 0; index < count; ++index) {
        AutomationBatchEntry entry;
        size_t nameOffset = 0;
        size_t nameLength = 0;
        if (!parseAutomationEntryPayload(payload, offset, entry, nameOffset, nameLength, errorMessage)) {
            return false;
        }
        const std::string_view nameView(payload.data() + nameOffset, nameLength);
        if (count <= kLinearDuplicateLimit) {
            for (const auto& previous : entries) {
                if (previous.channelName == nameView) {
                    errorMessage = "[AUTOMATION_PAYLOAD_INVALID] BATCH payload contains duplicate channel name";
                    return false;
                }
            }
        } else if (!seenNames.insert(nameView).second) {
            errorMessage = "[AUTOMATION_PAYLOAD_INVALID] BATCH payload contains duplicate channel name";
            return false;
        }
        entries.push_back(std::move(entry));
    }

    if (offset != payload.size()) {
        errorMessage = "[AUTOMATION_PAYLOAD_INVALID] BATCH payload has trailing bytes";
        return false;
    }
    return true;
}

Response responseForAutomationPrepareError(AutomationPrepareError status) {
    if (status == AutomationPrepareError::NotFound) {
        return Response::error("[AUTOMATION_NOT_FOUND] no automation for channel");
    }
    return Response::error(
        std::string("[") + automationPrepareErrorName(status) + "] automation definition rejected");
}

std::vector<std::pair<std::string, double>> takeChannelValues(
    std::vector<BatchChannelEntry>& entries) {
    std::vector<std::pair<std::string, double>> values;
    values.reserve(entries.size());
    for (auto& entry : entries) {
        values.emplace_back(std::move(entry.name), entry.value);
    }
    return values;
}

CsoundEngine::ChannelWriteResult setBatchChannels(CsoundEngine& engine, const std::string& payload,
                                                 bool requirePerforming = false) {
    std::vector<BatchChannelEntry> entries;
    std::string errorMessage;
    if (!parseBatchChannelPayload(payload, true, entries, errorMessage)) {
        return {CsoundEngine::ChannelWriteStatus::Rejected, {}, std::move(errorMessage)};
    }
    return engine.writeChannels(takeChannelValues(entries), requirePerforming);
}

}  // namespace

ZmqHandler::ZmqHandler(CsoundEngine& engine, SharedMemory& shm, std::string launchName)
    : engine_(engine), shm_(shm), launchName_(std::move(launchName))
{
    context_ = zmq_ctx_new();

    engine_.setStateChangeCallback([this](const EngineStateSnapshot &snapshot) {
        enqueueStateSnapshot(snapshot);
    });
}

ZmqHandler::~ZmqHandler() {
    engine_.setStateChangeCallback(nullptr);
    if (curve_) zmq_ctx_shutdown(context_);
    if (controlSocket_) {
        zmq_close(controlSocket_);
    }
    if (pubSocket_) {
        zmq_close(pubSocket_);
    }
    curve_.reset();
    if (context_) {
        zmq_ctx_destroy(context_);
    }
}

bool ZmqHandler::bind(const std::string& controlEndpoint, const std::string& pubEndpoint,
                      const CurveCredentials* credentials) {
    if (!context_ || controlSocket_ || pubSocket_) return false;
    const bool local = !credentials && controlEndpoint.rfind("inproc://", 0) == 0 &&
                       pubEndpoint.rfind("inproc://", 0) == 0;
    if (!local && !validServerEndpoints(controlEndpoint, pubEndpoint, credentials != nullptr)) return false;
    controlSocket_ = zmq_socket(context_, ZMQ_REP);
    if (!controlSocket_) {
        std::fprintf(stderr, "Failed to create ZMQ control socket\n");
        return false;
    }

    pubSocket_ = zmq_socket(context_, ZMQ_PUB);
    if (!pubSocket_) {
        std::fprintf(stderr, "Failed to create ZMQ pub socket\n");
        return false;
    }

    const int linger = 0;
    zmq_setsockopt(controlSocket_, ZMQ_LINGER, &linger, sizeof(linger));
    zmq_setsockopt(pubSocket_, ZMQ_LINGER, &linger, sizeof(linger));

    if (credentials) {
        curve_ = std::make_unique<CurveServer>();
        if (!curve_->configure(context_, controlSocket_, pubSocket_, *credentials)) {
            std::fprintf(stderr, "Failed to initialize TCP authentication\n");
            return false;
        }
    }

    if (zmq_bind(controlSocket_, controlEndpoint.c_str()) != 0) {
        const int error = zmq_errno();
        bindAddressInUse_ = error == EADDRINUSE;
        std::fprintf(stderr, "Failed to bind control socket to %s: %s\n", controlEndpoint.c_str(), zmq_strerror(error));
        return false;
    }

    if (zmq_bind(pubSocket_, pubEndpoint.c_str()) != 0) {
        const int error = zmq_errno();
        bindAddressInUse_ = error == EADDRINUSE;
        std::fprintf(stderr, "Failed to bind pub socket to %s: %s\n", pubEndpoint.c_str(), zmq_strerror(error));
        return false;
    }

    std::printf("blue-engine listening on control endpoint %s and pub endpoint %s\n", controlEndpoint.c_str(), pubEndpoint.c_str());
    return true;
}

bool ZmqHandler::processOne() {
    publishPendingStateSnapshots();
    publishMetersIfDue();

    if (shutdownRequested_.load(std::memory_order_relaxed)) {
        return false;
    }

    zmq_pollitem_t items[] = {
        {controlSocket_, 0, ZMQ_POLLIN, 0},
        {curve_ ? curve_->socket() : nullptr, 0, ZMQ_POLLIN, 0},
    };

    // ZeroMQ sockets are thread-affine. A bounded poll keeps requestShutdown
    // safe from signal and owner-monitor threads without sending on an
    // inproc socket owned by this thread. When meters are active during playback,
    // pace poll timeout dynamically to ensure sustained ~35Hz meter delivery.
    int pollTimeout = 25;
    if (pubSocket_ && engine_.hasMeterChannels()) {
        const auto snapshot = engine_.getStateSnapshot();
        if (snapshot.state == EngineLifecycleState::RUNNING && snapshot.sampleRate > 0.0) {
            const int64_t minSampleInterval = static_cast<int64_t>(snapshot.sampleRate / 36.0);
            if (lastMeterSampleFrames_ >= 0) {
                const int64_t elapsedSamples = snapshot.sampleFrames - lastMeterSampleFrames_;
                const int64_t remainingSamples = minSampleInterval - elapsedSamples;
                if (remainingSamples > 0) {
                    const int remainingMs = static_cast<int>((remainingSamples * 1000) / snapshot.sampleRate);
                    pollTimeout = std::max(2, std::min(25, remainingMs));
                } else {
                    pollTimeout = 2;
                }
            } else {
                pollTimeout = 10;
            }
        }
    }

    int rc = zmq_poll(items, curve_ ? 2 : 1, pollTimeout);
    if (rc == -1) {
        if (zmq_errno() == EINTR) {
            publishPendingStateSnapshots();
            publishMetersIfDue();
            return !shutdownRequested_.load(std::memory_order_relaxed);
        }
        return false;
    }

    // Service one handshake per poll without starving commands, owner exit
    // or meters. Never continue listening after an authentication fault.
    if (curve_ && (items[1].revents & ZMQ_POLLIN) && !curve_->answer()) {
        std::fprintf(stderr, "TCP authentication service failed\n");
        return false;
    }
    if (!(items[0].revents & ZMQ_POLLIN)) {
        publishPendingStateSnapshots();
        publishMetersIfDue();
        return !shutdownRequested_.load(std::memory_order_relaxed);
    }

    // Receive request
    zmq_msg_t msg;
    zmq_msg_init(&msg);

    rc = zmq_msg_recv(&msg, controlSocket_, 0);
    if (rc == -1) {
        zmq_msg_close(&msg);
        if (zmq_errno() == EAGAIN) {
            publishPendingStateSnapshots();
            publishMetersIfDue();
            return !shutdownRequested_.load(std::memory_order_relaxed);
        }
        std::fprintf(stderr, "Receive error: %s\n", zmq_strerror(zmq_errno()));
        return false;
    }

    // Parse request
    Request req;
    bool parsed = Request::parse(
        static_cast<uint8_t*>(zmq_msg_data(&msg)),
        zmq_msg_size(&msg),
        req
    );
    zmq_msg_close(&msg);

    // Keep the writer and bounded history when an in-place compile refreshes
    // its channel generation. A later gate retry must see its original result.
    const auto settleRecompiledWrites = [this](const CsoundEngine::ChannelWriteReceipt &retired) {
        if (!retired.generation) return;
        for (auto &write : gateWrites_) {
            if (write.receipt.generation != retired.generation) continue;
            write.outcome = write.receipt.position <= retired.position
                ? GateWriteOutcome::Drained : GateWriteOutcome::Fenced;
            write.receipt = {};
        }
    };

    const auto resetGateWrites = [this](bool live) {
        gateWriterLive_ = live;
        gateWriteId_ = 0;
        gateWrites_ = {};
        gateWriteCursor_ = 0;
    };

    Response resp;

    if (!parsed) {
        resp = Response::error("Invalid request format");
    } else {
        // Handle command
        switch (req.command) {
            case Command::CREATE_OWNED_ENGINE:
                if (launchName_.empty() || req.payload.size() != 16 + launchName_.size() ||
                    req.payload.compare(16, launchName_.size(), launchName_) != 0) {
                    resp = Response::error("Endpoint contention: startup owner does not match");
                    break;
                }
                req.payload.resize(16);
                [[fallthrough]];

            case Command::CREATE_ENGINE:
            case Command::START:
                if (!req.payload.empty() && req.payload.size() != 16) {
                    resp = Response::error("Invalid gate writer identity");
                    break;
                }
                if (req.command != Command::START ? engine_.create() : engine_.start()) {
                    gateWriter_ = req.payload;
                    qualifiedStartupOwner_ = req.command == Command::CREATE_OWNED_ENGINE;
                    resetGateWrites(req.command == Command::START);
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;

            case Command::START_QUALIFIED: {
                const size_t writerBytes = 16;
                if (req.payload.size() < writerBytes) {
                    resp = Response::error("Qualified startup is missing its writer identity");
                    break;
                }
                std::vector<BatchChannelEntry> entries;
                std::string error;
                const auto seeds = std::string_view(req.payload).substr(writerBytes);
                if (!parseBatchChannelPayload(seeds, true, entries, error, 0, QUALIFIED_MAX_CHANNELS)) {
                    resp = Response::error(error);
                    break;
                }
                if (!qualifiedStartupOwner_ || gateWriter_.size() != writerBytes ||
                    req.payload.compare(0, writerBytes, gateWriter_) != 0) {
                    resp = Response::error("Qualified startup writer does not own this engine");
                    break;
                }
                qualifiedStartupOwner_ = false;
                const auto values = takeChannelValues(entries);
                if (engine_.start(&values)) {
                    resetGateWrites(true);
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;
            }

            case Command::PREPARE_METER_WINDOWS:
                if (!qualifiedStartupOwner_) {
                    resp = Response::error("Meter windows require an owned ordinary engine");
                } else if (engine_.prepareMeterWindows(req.payload)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;

            case Command::READ_METER_WINDOWS: {
                if (req.payload.size() != 16) {
                    resp = Response::error("Invalid meter window read request");
                    break;
                }
                const auto passId = readUint64LE(req.payload.data());
                const auto ack = readUint64LE(req.payload.data() + 8);
                auto frame = engine_.readMeterWindows(passId, ack);
                if (!frame) {
                    resp = Response::error("Meter window pass or acknowledgement does not match");
                    break;
                }
                std::string bytes;
                bytes.reserve(16 + frame->lanes.size() * 3 * sizeof(float));
                appendUint64LE(bytes, passId);
                appendUint64LE(bytes, frame->sequence);
                for (const auto &lane : frame->lanes) {
                    appendFloatLE(bytes, lane.rms);
                    appendFloatLE(bytes, lane.peak);
                    appendFloatLE(bytes, lane.maxPeak);
                }
                resp = Response::ok(std::move(bytes));
                break;
            }

            case Command::COMPILE_ORC: {
                CsoundEngine::ChannelWriteReceipt retired;
                const bool compiled = engine_.compileOrc(req.payload, &retired);
                settleRecompiledWrites(retired);
                if (compiled) {
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;
            }

            case Command::READ_SCORE:
                if (engine_.readScore(req.payload, qualifiedStartupOwner_)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;

            case Command::SET_OPTION:
                if (engine_.setOption(req.payload)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;

            case Command::STOP:
                qualifiedStartupOwner_ = false;
                gateWriter_.clear();
                engine_.stop();
                resp = Response::ok();
                break;

            case Command::DESTROY_ENGINE:
                qualifiedStartupOwner_ = false;
                gateWriter_.clear();
                engine_.destroy();
                resp = Response::ok();
                break;

            case Command::GET_ENGINE_STATE:
                resp = Response::ok(serializeStateSnapshot(engine_.getStateSnapshot()));
                break;

            case Command::GET_CAPABILITIES:
                resp = Response::ok(engineCapabilitiesJson());
                break;

            case Command::RUNTIME_SCORE_STATUS: {
                RuntimeScoreStatusQuery query;
                resp = parseRuntimeScoreStatusQuery(req.payload, query)
                    ? Response::ok(serializeRuntimeScoreStatus(engine_.runtimeScoreStatus(query)))
                    : Response::error("Invalid Runtime Score status query");
                break;
            }

            case Command::RUNTIME_SCORE_CLIPS_STATUS: {
                RuntimeScoreOwner owner;
                resp = req.payload.empty() || parseRuntimeScoreRetire(req.payload, owner)
                    ? Response::ok(serializeRuntimeScoreClipsStatus(engine_.runtimeScoreClipsStatus(owner)))
                    : Response::error("Invalid Runtime Score Clips status query");
                break;
            }

            case Command::RUNTIME_SCORE_CLIPS_FEEDBACK: {
                RuntimeScoreOwner owner;
                resp = req.payload.empty() || parseRuntimeScoreRetire(req.payload, owner)
                    ? Response::ok(serializeRuntimeScoreClipsFeedback(engine_.runtimeScoreClipsFeedback(owner)))
                    : Response::error("Invalid Runtime Score Clips feedback query");
                break;
            }

            case Command::RUNTIME_SCORE_PUBLISH: {
                RuntimeScoreCandidate candidate;
                resp = parseRuntimeScoreCandidate(req.payload, candidate)
                    ? Response::ok(serializeRuntimeScoreResult(engine_.publishRuntimeScore(std::move(candidate))))
                    : Response::error("Invalid Runtime Score publication");
                break;
            }

            case Command::RUNTIME_SCORE_CONTROL: {
                RuntimeScoreControl control;
                resp = parseRuntimeScoreControl(req.payload, control)
                    ? Response::ok(serializeRuntimeScoreResult(engine_.controlRuntimeScore(control)))
                    : Response::error("Invalid Runtime Score control");
                break;
            }

            case Command::RUNTIME_SCORE_RETIRE: {
                RuntimeScoreOwner owner;
                resp = parseRuntimeScoreRetire(req.payload, owner)
                    ? Response::ok(serializeRuntimeScoreResult(engine_.retireRuntimeScore(owner)))
                    : Response::error("Invalid Runtime Score retirement");
                break;
            }

            case Command::RUNTIME_SCORE_SHARED_PUBLISH: {
                RuntimeScoreSharedCandidate candidate;
                resp = parseRuntimeScoreSharedCandidate(req.payload, candidate)
                    ? Response::ok(serializeRuntimeScoreSharedResult(engine_.publishRuntimeScoreShared(std::move(candidate))))
                    : Response::error("Invalid shared Score publication");
                break;
            }

            case Command::RUNTIME_SCORE_SHARED_CONTROL: {
                RuntimeScoreSharedControl control;
                resp = parseRuntimeScoreSharedControl(req.payload, control)
                    ? Response::ok(serializeRuntimeScoreSharedResult(engine_.controlRuntimeScoreShared(control)))
                    : Response::error("Invalid shared Score control");
                break;
            }

            case Command::RUNTIME_SCORE_SHARED_READ: {
                RuntimeScoreSharedRead query;
                resp = parseRuntimeScoreSharedRead(req.payload, query)
                    ? Response::ok(serializeRuntimeScoreSharedSnapshot(
                        engine_.runtimeScoreSharedSnapshot(query), query.includeClipPhase))
                    : Response::error("Invalid shared Score snapshot query");
                break;
            }

            case Command::SHARED_TRANSACTION_STAGE: {
                SharedTransactionStage stage;
                resp = parseSharedTransactionStage(req.payload, stage)
                    ? Response::ok(serializeSharedTransactionReceipt(engine_.stageSharedPlaybackTransaction(std::move(stage))))
                    : Response::error("Invalid shared playback Stage");
                break;
            }

            case Command::SHARED_TRANSACTION_DECIDE: {
                SharedTransactionDecision decision;
                resp = parseSharedTransactionDecision(req.payload, decision)
                    ? Response::ok(serializeSharedTransactionReceipt(engine_.decideSharedPlaybackTransaction(decision)))
                    : Response::error("Invalid shared playback Decide");
                break;
            }

            case Command::SHARED_TRANSACTION_READ: {
                SharedTransactionRead request;
                resp = parseSharedTransactionRead(req.payload, request)
                    ? Response::ok(serializeSharedTransactionSnapshot(engine_.sharedPlaybackTransactionSnapshot(request)))
                    : Response::error("Invalid shared playback Read");
                break;
            }

            case Command::PROJECT_EVALUATE: {
                ProjectEvaluate evaluate;
                std::string diagnostic;
                if (!decodeProjectEvaluate(req.payload, evaluate, diagnostic)) {
                    resp = Response::error(diagnostic);
                    break;
                }
                CsoundEngine::ChannelWriteReceipt previous;
                const auto receipt = engine_.evaluateProject(evaluate, &previous);
                settleRecompiledWrites(previous);
                resp = Response::ok(encodeProjectPerformanceReceipt(receipt));
                break;
            }

            case Command::PROJECT_INPUT_BATCH: {
                ProjectInputBatch batch;
                std::string diagnostic;
                resp = decodeProjectInputBatch(req.payload, batch, diagnostic)
                    ? Response::ok(encodeProjectPerformanceReceipt(engine_.submitProjectInput(batch)))
                    : Response::error(diagnostic);
                break;
            }

            case Command::PROJECT_INPUT_RELEASE: {
                ProjectInputRelease release;
                std::string diagnostic;
                resp = decodeProjectInputRelease(req.payload, release, diagnostic)
                    ? Response::ok(encodeProjectPerformanceReceipt(engine_.releaseProjectInput(release)))
                    : Response::error(diagnostic);
                break;
            }

            case Command::PROJECT_INPUT_PANIC:
            case Command::PROJECT_INPUT_READ: {
                ProjectPerformanceIdentity identity;
                std::string diagnostic;
                if (req.command == Command::PROJECT_INPUT_READ) {
                    resp = decodeProjectInputRead(req.payload, identity, diagnostic)
                        ? Response::ok(encodeProjectPerformanceReceipts(identity, engine_.readProjectInput(identity)))
                        : Response::error(diagnostic);
                } else {
                    resp = decodeProjectInputPanic(req.payload, identity, diagnostic)
                        ? Response::ok(encodeProjectPerformanceReceipt(engine_.panicProjectInput(identity)))
                        : Response::error(diagnostic);
                }
                break;
            }

            case Command::ORCHESTRA_REVISION_STATUS:
            case Command::ORCHESTRA_REVISION_PREPARE:
            case Command::ORCHESTRA_REVISION_PUBLISH:
            case Command::ORCHESTRA_REVISION_CANCEL:
            case Command::ORCHESTRA_REVISION_INSPECT: {
                OrchestraRevisionRequest candidate;
                std::string diagnostic;
                resp = decodeOrchestraRevision(req.command, req.payload, candidate, diagnostic)
                    ? Response::ok(encodeOrchestraRevision(engine_.orchestraRevision(req.command, std::move(candidate))))
                    : Response::error(diagnostic);
                break;
            }

            case Command::MIXER_REVISION_STATUS:
                resp = req.payload.empty()
                    ? Response::ok(serializeMixerStatus(engine_.mixerRevisionStatus()))
                    : Response::error("Invalid live mixer status query");
                break;

            case Command::MIXER_REVISION_PREPARE: {
                MixerRevisionCandidate candidate;
                resp = parseMixerCandidate(req.payload, candidate)
                    ? Response::ok(serializeMixerReceipt(engine_.prepareMixerRevision(std::move(candidate))))
                    : Response::error("Invalid live mixer candidate");
                break;
            }

            case Command::MIXER_REVISION_PUBLISH:
            case Command::MIXER_REVISION_CANCEL:
            case Command::MIXER_REVISION_INSPECT: {
                MixerRevisionFence fence;
                if (!parseMixerFence(req.payload, fence, req.command == Command::MIXER_REVISION_INSPECT)) {
                    resp = Response::error("Invalid live mixer revision fence");
                    break;
                }
                MixerRevisionReceipt receipt;
                if (req.command == Command::MIXER_REVISION_PUBLISH)
                    receipt = engine_.publishMixerRevision(fence);
                else if (req.command == Command::MIXER_REVISION_CANCEL)
                    receipt = engine_.cancelMixerRevision(fence);
                else
                    receipt = engine_.inspectMixerRevision(fence);
                resp = Response::ok(serializeMixerReceipt(receipt));
                break;
            }

            case Command::MIXER_REVISION_STRING:
            case Command::MIXER_REVISION_NUMERIC: {
                const bool string = req.command == Command::MIXER_REVISION_STRING;
                MixerScopedWrite write;
                resp = parseMixerScopedWrite(req.payload, write, string) &&
                            (!string || isValidUtf8(write.text))
                    ? Response::ok(serializeMixerReceipt(engine_.writeScopedMixerControl(write)))
                    : Response::error("Invalid scoped live mixer control");
                break;
            }

            case Command::MIXER_ROUTING_STATUS: {
                if (!req.payload.empty()) {
                    resp = Response::error("Invalid live mixer routing status query");
                    break;
                }
                const auto status = engine_.mixerRoutingStatus();
                resp = status.maxStrips
                    ? Response::ok(serializeMixerRoutingStatus(status))
                    : Response::error("Live mixer routing is unavailable for this performance.");
                break;
            }

            case Command::MIXER_ROUTING_PREPARE: {
                MixerRoutingCandidate candidate;
                const auto validColdText = [](const MixerColdDescriptor &effect) {
                    return isValidUtf8(effect.definition) &&
                        std::all_of(effect.strings.begin(), effect.strings.end(), [](const auto &port) {
                            return isValidUtf8(port.second);
                        });
                };
                resp = parseMixerRoutingCandidate(req.payload, candidate) &&
                        std::all_of(candidate.mixer.cold.begin(), candidate.mixer.cold.end(), validColdText)
                    ? Response::ok(serializeMixerReceipt(engine_.prepareMixerRouting(std::move(candidate), req.payload)))
                    : Response::error("Invalid live mixer routing candidate");
                break;
            }

            case Command::MIXER_ROUTING_PUBLISH:
            case Command::MIXER_ROUTING_CANCEL:
            case Command::MIXER_ROUTING_INSPECT: {
                MixerRevisionFence fence;
                if (!parseMixerFence(req.payload, fence, req.command == Command::MIXER_ROUTING_INSPECT)) {
                    resp = Response::error("Invalid live mixer routing fence");
                    break;
                }
                MixerRevisionReceipt receipt;
                if (req.command == Command::MIXER_ROUTING_PUBLISH)
                    receipt = engine_.publishMixerRevision(fence, true);
                else if (req.command == Command::MIXER_ROUTING_CANCEL)
                    receipt = engine_.cancelMixerRevision(fence, true);
                else
                    receipt = engine_.inspectMixerRevision(fence, true);
                resp = Response::ok(serializeMixerReceipt(receipt));
                break;
            }

            case Command::MIXER_ROUTING_CONTROL: {
                MixerRoutingWrite write;
                resp = parseMixerRoutingWrite(req.payload, write)
                    ? Response::ok(serializeMixerReceipt(engine_.writeMixerRoutingControl(write)))
                    : Response::error("Invalid live mixer routing control");
                break;
            }

            case Command::SET_CHANNEL: {
                // payload: name\0 + double value (8 bytes)
                size_t nameLen = std::strlen(req.payload.c_str());
                if (req.payload.size() >= nameLen + 1 + sizeof(double)) {
                    std::string name = req.payload.substr(0, nameLen);
                    const double value = readDoubleLE(req.payload.data() + nameLen + 1);
                    if (engine_.setChannel(name, value)) {
                        resp = Response::ok();
                    } else {
                        resp = Response::error(engine_.getLastError());
                    }
                } else {
                    resp = Response::error("Invalid SET_CHANNEL payload");
                }
                break;
            }

            case Command::GET_CHANNEL: {
                // payload: name\0
                std::string name = req.payload.c_str();
                double value;
                if (engine_.getChannel(name, value)) {
                    std::string payload;
                    payload.reserve(sizeof(double));
                    appendDoubleLE(payload, value);
                    resp = Response::ok(payload);
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;
            }

            case Command::CREATE_CHANNEL: {
                // payload: name\0 + double initial (8 bytes)
                size_t nameLen = std::strlen(req.payload.c_str());
                double initialValue = 0.0;
                if (req.payload.size() >= nameLen + 1 + sizeof(double)) {
                    initialValue = readDoubleLE(req.payload.data() + nameLen + 1);
                }
                std::string name = req.payload.substr(0, nameLen);
                if (engine_.createChannel(name, initialValue)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error(engine_.getLastError());
                }
                break;
            }

            case Command::GET_SHM_NAME:
                resp = Response::ok(req.payload == "launch-name-v1" && !launchName_.empty()
                    ? "launch-name-v1:" + launchName_ : shm_.getName());
                break;

            case Command::BATCH_SET_CHANNELS: {
                auto write = setBatchChannels(engine_, req.payload);
                resp = write.status == CsoundEngine::ChannelWriteStatus::Accepted
                    ? Response::ok() : Response::error(write.error);
                break;
            }

            case Command::ORDERED_GATE_WRITE: {
                constexpr size_t identitySize = 24;
                if (req.payload.size() < identitySize || readUint64LE(req.payload.data() + 16) == 0) {
                    resp = Response::error("Invalid ordered gate write identity");
                    break;
                }
                const auto id = readUint64LE(req.payload.data() + 16);
                auto reply = req.payload.substr(0, identitySize);
                if (req.payload.compare(0, 16, gateWriter_) != 0) {
                    resp = Response::ok(reply + static_cast<char>(GateWriteOutcome::Unavailable));
                    break;
                }
                const auto outcomeFor = [](const GateWrite &record, CsoundEngine::ChannelWriteProgress progress) {
                    if (record.outcome != GateWriteOutcome::Queued) return record.outcome;
                    if (record.receipt.generation != progress.drained.generation) return GateWriteOutcome::Unavailable;
                    if (record.receipt.position <= progress.drained.position) return GateWriteOutcome::Drained;
                    return progress.ended ? GateWriteOutcome::Unavailable : GateWriteOutcome::Queued;
                };
                auto progress = engine_.channelWriteProgress();
                if (gateWriterLive_ && progress.ended && id > gateWriteId_) {
                    resp = Response::ok(reply + static_cast<char>(GateWriteOutcome::Unavailable));
                    break;
                }
                auto record = gateWrites_.end();
                if (id > gateWriteId_) {
                    gateWriteId_ = id;
                    for (size_t i = 0; i < gateWrites_.size(); ++i) {
                        auto slot = gateWrites_.begin() + gateWriteCursor_++ % gateWrites_.size();
                        if (outcomeFor(*slot, progress) != GateWriteOutcome::Queued) {
                            record = slot;
                            break;
                        }
                    }
                    if (record != gateWrites_.end()) {
                        *record = {id};
                        if (req.payload.size() > identitySize) {
                            auto write = setBatchChannels(engine_, req.payload.substr(identitySize), gateWriterLive_);
                            switch (write.status) {
                            case CsoundEngine::ChannelWriteStatus::Accepted:
                                if (write.receipt.position == 0) {
                                    record->outcome = GateWriteOutcome::Drained;
                                } else {
                                    record->outcome = GateWriteOutcome::Queued;
                                    record->receipt = write.receipt;
                                }
                                break;
                            case CsoundEngine::ChannelWriteStatus::Rejected:
                                record->outcome = GateWriteOutcome::Rejected;
                                record->error = std::move(write.error);
                                break;
                            case CsoundEngine::ChannelWriteStatus::Unavailable:
                                record->outcome = GateWriteOutcome::Unavailable;
                                break;
                            }
                            progress = engine_.channelWriteProgress();
                        }
                    }
                } else {
                    record = std::find_if(gateWrites_.begin(), gateWrites_.end(),
                        [id](const auto &slot) { return slot.id == id; });
                }
                if (record == gateWrites_.end()) {
                    resp = Response::ok(reply + static_cast<char>(GateWriteOutcome::Unavailable));
                } else {
                    resp = Response::ok(reply + static_cast<char>(outcomeFor(*record, progress)) + record->error);
                }
                break;
            }

            case Command::BATCH_GET_CHANNELS: {
                std::vector<BatchChannelEntry> entries;
                std::string errorMessage;
                if (!parseBatchChannelPayload(req.payload, false, entries, errorMessage)) {
                    resp = Response::error(errorMessage);
                    break;
                }
                std::string payload;
                payload.reserve(2 + entries.size() * sizeof(double));
                payload.push_back(static_cast<char>(entries.size() & 0xffu));
                payload.push_back(static_cast<char>((entries.size() >> 8) & 0xffu));
                std::vector<std::string> channelNames;
                channelNames.reserve(entries.size());
                for (const auto& entry : entries) {
                    channelNames.push_back(entry.name);
                }
                std::vector<double> values;
                if (!engine_.getChannels(channelNames, values)) {
                    resp = Response::error(engine_.getLastError());
                    payload.clear();
                } else {
                    for (const double value : values) {
                        appendDoubleLE(payload, value);
                    }
                }
                if (!payload.empty()) {
                    resp = Response::ok(payload);
                }
                break;
            }

            // Automation commands (protocol version 2: exact decimal text)
            case Command::CREATE_AUTOMATION:
            case Command::UPDATE_AUTOMATION: {
                // payload: channel_name\0 + curve(1B) + enabled(1B) +
                //          resolutionLength(u32-le) + resolution(ascii) +
                //          n_points(u32-le) + points
                AutomationBatchEntry entry;
                size_t offset = 0;
                size_t nameOffset = 0;
                size_t nameLength = 0;
                std::string errorMessage;
                if (!parseAutomationEntryPayload(
                        req.payload, offset, entry, nameOffset, nameLength, errorMessage)) {
                    resp = Response::error(errorMessage);
                    break;
                }
                if (offset != req.payload.size()) {
                    resp = Response::error(
                        "[AUTOMATION_PAYLOAD_INVALID] point count does not match remaining bytes");
                    break;
                }

                auto store = engine_.getAutomationStore();
                if (req.command == Command::CREATE_AUTOMATION) {
                    uint32_t id = 0;
                    const auto status = store->createAutomation(
                        entry.channelName, entry.curve, entry.points,
                        entry.enabled, entry.resolutionText, &id);
                    if (status != AutomationPrepareError::Ok) {
                        resp = responseForAutomationPrepareError(status);
                        break;
                    }
                    std::string idPayload;
                    idPayload.reserve(sizeof(uint32_t));
                    appendUint32LE(idPayload, id);
                    resp = Response::ok(idPayload);
                } else {
                    const auto status = store->updateAutomation(
                        entry.channelName, entry.curve, entry.points,
                        entry.enabled, entry.resolutionText);
                    resp = (status == AutomationPrepareError::Ok)
                        ? Response::ok()
                        : responseForAutomationPrepareError(status);
                }
                break;
            }

            case Command::BATCH_CREATE_AUTOMATIONS:
            case Command::BATCH_UPDATE_AUTOMATIONS: {
                std::vector<AutomationBatchEntry> entries;
                std::string errorMessage;
                if (!parseBatchAutomationPayload(req.payload, entries, errorMessage)) {
                    resp = Response::error(errorMessage);
                    break;
                }

                auto store = engine_.getAutomationStore();
                if (req.command == Command::BATCH_CREATE_AUTOMATIONS) {
                    std::vector<uint32_t> ids;
                    const auto status = store->createAutomations(entries, &ids);
                    if (status != AutomationPrepareError::Ok) {
                        resp = responseForAutomationPrepareError(status);
                        break;
                    }
                    std::string idPayload;
                    idPayload.reserve(2 + ids.size() * sizeof(uint32_t));
                    idPayload.push_back(static_cast<char>(ids.size() & 0xffu));
                    idPayload.push_back(static_cast<char>((ids.size() >> 8) & 0xffu));
                    for (const uint32_t id : ids) {
                        appendUint32LE(idPayload, id);
                    }
                    resp = Response::ok(idPayload);
                } else {
                    const auto status = store->updateAutomations(entries);
                    resp = (status == AutomationPrepareError::Ok)
                        ? Response::ok()
                        : responseForAutomationPrepareError(status);
                }
                break;
            }

            case Command::DELETE_AUTOMATION: {
                // payload: channel_name\0
                std::string channelName;
                auto store = engine_.getAutomationStore();
                if (!parseNamePayload(req.payload, channelName)) {
                    resp = Response::error("[AUTOMATION_PAYLOAD_INVALID] expected one UTF-8 channel name");
                } else if (store->deleteAutomation(channelName)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error("[AUTOMATION_NOT_FOUND] no automation for channel");
                }
                break;
            }

            case Command::ENABLE_AUTOMATION: {
                // payload: channel_name\0
                std::string channelName;
                auto store = engine_.getAutomationStore();
                if (!parseNamePayload(req.payload, channelName)) {
                    resp = Response::error("[AUTOMATION_PAYLOAD_INVALID] expected one UTF-8 channel name");
                } else if (store->setEnabled(channelName, true)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error("[AUTOMATION_NOT_FOUND] no automation for channel");
                }
                break;
            }

            case Command::DISABLE_AUTOMATION: {
                // payload: channel_name\0
                std::string channelName;
                auto store = engine_.getAutomationStore();
                if (!parseNamePayload(req.payload, channelName)) {
                    resp = Response::error("[AUTOMATION_PAYLOAD_INVALID] expected one UTF-8 channel name");
                } else if (store->setEnabled(channelName, false)) {
                    resp = Response::ok();
                } else {
                    resp = Response::error("[AUTOMATION_NOT_FOUND] no automation for channel");
                }
                break;
            }

            case Command::LIST_AUTOMATIONS: {
                auto store = engine_.getAutomationStore();
                auto automations = store->listAutomations();

                // Build response: count(4B) + entries
                std::string payload;
                uint32_t count = static_cast<uint32_t>(automations.size());
                appendUint32LE(payload, count);

                for (const auto& def : automations) {
                    // id(4B) + enabled(1B) + channel(64B) + n_points(4B)
                    appendUint32LE(payload, def.id);

                    uint8_t enabledByte = def.enabled ? 1 : 0;
                    payload.append(reinterpret_cast<const char*>(&enabledByte), 1);

                    char channelBuf[64] = {0};
                    std::strncpy(channelBuf, def.channelName.c_str(), 63);
                    payload.append(channelBuf, 64);

                    uint32_t nPoints = static_cast<uint32_t>(def.points.size());
                    appendUint32LE(payload, nPoints);
                }

                resp = Response::ok(payload);
                break;
            }

            case Command::CLEAR_AUTOMATIONS: {
                auto store = engine_.getAutomationStore();
                store->clear();
                resp = Response::ok();
                break;
            }

            default:
                resp = Response::error("Unknown command");
                break;
        }
    }

    publishPendingStateSnapshots();

    // Send response
    auto data = resp.serialize();
    zmq_send(controlSocket_, data.data(), data.size(), 0);

    return true;
}

void ZmqHandler::requestShutdown() {
    shutdownRequested_.store(true, std::memory_order_release);
}

void ZmqHandler::enqueueStateSnapshot(const EngineStateSnapshot &snapshot) {
    {
        std::lock_guard<std::mutex> lock(pendingStateMutex_);
        pendingStateSnapshots_.push_back(snapshot);
    }
}

void ZmqHandler::publishPendingStateSnapshots() {
    std::vector<EngineStateSnapshot> snapshots;
    {
        std::lock_guard<std::mutex> lock(pendingStateMutex_);
        if (pendingStateSnapshots_.empty()) {
            return;
        }
        snapshots.swap(pendingStateSnapshots_);
    }

    for (const auto &snapshot : snapshots) {
        publishStateSnapshot(snapshot);
    }
}

void ZmqHandler::publishStateSnapshot(const EngineStateSnapshot &snapshot) {
    if (!pubSocket_) {
        return;
    }

    const std::string payload = serializeStateSnapshot(snapshot);
    zmq_send(pubSocket_, ENGINE_STATE_TOPIC, std::strlen(ENGINE_STATE_TOPIC), ZMQ_SNDMORE);
    zmq_send(pubSocket_, payload.data(), payload.size(), 0);
}

std::string ZmqHandler::serializeStateSnapshot(const EngineStateSnapshot &snapshot) {
    std::string json = "{";
    json += "\"state\":\"";
    json += stateToString(snapshot.state);
    json += "\",";
    json += "\"stopReason\":\"";
    json += stopReasonToString(snapshot.stopReason);
    json += "\",";
    json += "\"engineCreated\":";
    json += snapshot.engineCreated ? "true" : "false";
    json += ",";
    json += "\"running\":";
    json += snapshot.running ? "true" : "false";
    json += ",";
    json += "\"sampleFrames\":" + std::to_string(snapshot.sampleFrames) + ",";
    json += "\"sampleRate\":" + std::to_string(snapshot.sampleRate) + ",";
    json += "\"ksmps\":" + std::to_string(snapshot.ksmps) + ",";
    json += "\"sequence\":" + std::to_string(snapshot.sequence) + ",";
    json += "\"passId\":" + std::to_string(snapshot.passId) + ",";
    json += "\"csoundErrors\":";
    json += snapshot.csoundErrors ? std::to_string(*snapshot.csoundErrors) : "null";
    if (snapshot.stopReason == EngineStopReason::FAILED) {
        json += snapshot.failureReason == EngineFailureReason::CSOUND_ERRORS
                    ? ",\"failureReason\":\"csound-errors\""
                    : ",\"failureReason\":\"other\"";
    }
    json += ",\"lastError\":\"" + escapeJsonString(snapshot.lastError) + "\"";
    json += "}";
    return json;
}

const char* ZmqHandler::stateToString(EngineLifecycleState state) {
    switch (state) {
        case EngineLifecycleState::EMPTY:
            return "empty";
        case EngineLifecycleState::READY:
            return "ready";
        case EngineLifecycleState::RUNNING:
            return "running";
        case EngineLifecycleState::STOPPED:
            return "stopped";
    }

    return "empty";
}

const char* ZmqHandler::stopReasonToString(EngineStopReason stopReason) {
    switch (stopReason) {
        case EngineStopReason::NONE:
            return "none";
        case EngineStopReason::COMPLETED:
            return "completed";
        case EngineStopReason::STOP_REQUESTED:
            return "stop-requested";
        case EngineStopReason::DESTROYED:
            return "destroyed";
        case EngineStopReason::FAILED:
            return "error";
    }

    return "none";
}

std::string ZmqHandler::escapeJsonString(const std::string &value) {
    std::string escaped;
    escaped.reserve(value.size());

    for (const char ch : value) {
        switch (ch) {
            case '\\':
                escaped += "\\\\";
                break;
            case '"':
                escaped += "\\\"";
                break;
            case '\n':
                escaped += "\\n";
                break;
            case '\r':
                escaped += "\\r";
                break;
            case '\t':
                escaped += "\\t";
                break;
            default:
                escaped += ch;
                break;
        }
    }

    return escaped;
}

void ZmqHandler::publishMetersIfDue() {
    if (!pubSocket_) {
        return;
    }

    const auto snapshot = engine_.getStateSnapshot();
    if (snapshot.state != EngineLifecycleState::RUNNING || snapshot.sampleRate <= 0.0) {
        lastMeterSampleFrames_ = -1;
        return;
    }

    const int64_t currentSamples = snapshot.sampleFrames;
    // Pace meter updates at ~35-36 Hz based on audio time (sample count)
    const int64_t minSampleInterval = static_cast<int64_t>(snapshot.sampleRate / 36.0);

    if (lastMeterSampleFrames_ >= 0 && (currentSamples - lastMeterSampleFrames_) < minSampleInterval) {
        return;
    }

    // Values are sampled by the engine's perform thread and handed over as an
    // immutable snapshot; this thread only encodes and publishes the copy.
    const auto values = engine_.getMeterValuesSnapshot();
    if (!values || values->channels.empty() || values->nchnls <= 0) {
        return;
    }

    lastMeterSampleFrames_ = currentSamples;
    publishMeterFrame(*values);
}

void ZmqHandler::publishMeterFrame(const MeterValuesSnapshot &values) {
    const uint16_t channelCount = static_cast<uint16_t>(values.channels.size());
    const uint16_t nchnls = static_cast<uint16_t>(values.nchnls);
    const size_t entrySize = 64 + nchnls * 8 * 2;
    const size_t totalSize = 8 + channelCount * entrySize;

    meterFrameBuffer_.resize(totalSize);
    char* const bufferData = meterFrameBuffer_.data();
    const uint32_t seq = ++meterSequence_;

    writeUint32LE(bufferData + 0, seq);
    writeUint16LE(bufferData + 4, channelCount);
    writeUint16LE(bufferData + 6, nchnls);

    size_t offset = 8;
    for (const auto &channel : values.channels) {
        std::memset(bufferData + offset, 0, 64);
        const size_t keyLen = std::min<size_t>(channel.csdKey.size(), 63);
        if (keyLen > 0) {
            std::memcpy(bufferData + offset, channel.csdKey.data(), keyLen);
        }

        size_t valOffset = offset + 64;
        // RMS values (already sanitized at capture; clamp defensively)
        for (int c = 0; c < nchnls; ++c) {
            double v = static_cast<size_t>(c) < channel.rms.size() ? channel.rms[c] : 0.0;
            if (!std::isfinite(v) || v < 0.0) {
                v = 0.0;
            }
            writeDoubleLE(bufferData + valOffset, v);
            valOffset += 8;
        }

        // Peak values
        for (int c = 0; c < nchnls; ++c) {
            double v = static_cast<size_t>(c) < channel.peak.size() ? channel.peak[c] : 0.0;
            if (!std::isfinite(v) || v < 0.0) {
                v = 0.0;
            }
            writeDoubleLE(bufferData + valOffset, v);
            valOffset += 8;
        }

        offset += entrySize;
    }

    static constexpr const char* METER_TOPIC = "engine.meters";
    zmq_send(pubSocket_, METER_TOPIC, std::strlen(METER_TOPIC), ZMQ_SNDMORE);
    zmq_send(pubSocket_, bufferData, totalSize, 0);
}

}  // namespace blue
