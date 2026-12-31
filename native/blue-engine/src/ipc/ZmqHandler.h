#pragma once

#include <array>
#include <string>
#include <memory>
#include <atomic>
#include <mutex>
#include <vector>

#include "engine/CsoundEngine.h"
#include "CurveServer.h"

namespace blue {

class SharedMemory;

class ZmqHandler {
public:
    explicit ZmqHandler(CsoundEngine& engine, SharedMemory& shm, std::string launchName = {});
    ~ZmqHandler();

    // Non-copyable
    ZmqHandler(const ZmqHandler&) = delete;
    ZmqHandler& operator=(const ZmqHandler&) = delete;

    // Initialize and bind to control and pubsub endpoints.
    bool bind(const std::string& controlEndpoint, const std::string& pubEndpoint,
              const CurveCredentials* credentials = nullptr);
    bool bindAddressInUse() const { return bindAddressInUse_; }

    // Process one request, using a bounded poll so other threads can request
    // shutdown without touching ZeroMQ sockets they do not own.
    // Returns false if should shutdown
    bool processOne();

    // Request shutdown
    void requestShutdown();

    bool isShutdownRequested() const { return shutdownRequested_.load(); }

private:
    CsoundEngine& engine_;
    SharedMemory& shm_;
    const std::string launchName_;
    void* context_ = nullptr;
    std::unique_ptr<CurveServer> curve_;
    void* controlSocket_ = nullptr;
    void* pubSocket_ = nullptr;
    bool bindAddressInUse_ = false;
    std::atomic<bool> shutdownRequested_{false};
    enum class GateWriteOutcome : char {
        Drained = 0,
        Rejected = 1,
        Fenced = 2,
        Unavailable = 3,
        Queued = 4,
    };

    struct GateWrite {
        uint64_t id = 0;
        // A nonzero generation identifies an accepted, unresolved FIFO write.
        CsoundEngine::ChannelWriteReceipt receipt;
        GateWriteOutcome outcome = GateWriteOutcome::Fenced;
        std::string error;
    };

    std::string gateWriter_;
    bool gateWriterLive_ = false;
    bool qualifiedStartupOwner_ = false;
    uint64_t gateWriteId_ = 0;
    // Outstanding writes can occupy the whole mailbox. Keep additional
    // history for terminal receipts without evicting writes still queued.
    std::array<GateWrite, RealtimeChannelMailbox::kCapacity + 32> gateWrites_;
    size_t gateWriteCursor_ = 0;
    int controlPort_ = 0;
    int pubPort_ = 0;
    std::mutex pendingStateMutex_;
    std::vector<EngineStateSnapshot> pendingStateSnapshots_;

    // Meter frame sequencing and audio-time pacing. Values come from the
    // engine's race-safe perform-thread snapshots; this class never reads
    // Csound channel memory directly.
    uint32_t meterSequence_ = 0;
    int64_t lastMeterSampleFrames_ = -1;
    std::vector<char> meterFrameBuffer_;

    void enqueueStateSnapshot(const EngineStateSnapshot &snapshot);
    void publishPendingStateSnapshots();
    void publishStateSnapshot(const EngineStateSnapshot &snapshot);
    void publishMetersIfDue();
    void publishMeterFrame(const MeterValuesSnapshot &values);
    static std::string serializeStateSnapshot(const EngineStateSnapshot &snapshot);
    static const char* stateToString(EngineLifecycleState state);
    static const char* stopReasonToString(EngineStopReason stopReason);
    static std::string escapeJsonString(const std::string &value);
};

}  // namespace blue
