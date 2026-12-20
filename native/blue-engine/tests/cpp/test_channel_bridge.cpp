#include "../../src/automation/AutomationStore.h"
#include "../../src/csound/CsoundLoader.h"
#include "../../src/engine/CsoundEngine.h"
#include "../../src/ipc/SharedMemory.h"
#include "../../src/ipc/ZmqHandler.h"
#include "../../src/protocol/Protocol.h"

#include <zmq.h>

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstring>
#include <future>
#include <iostream>
#include <limits>
#include <stdexcept>
#include <string>
#include <thread>
#include <vector>

namespace {

constexpr int kCtestSkipReturnCode = 77;

void require(bool condition, const std::string &message) {
  if (!condition) {
    throw std::runtime_error(message);
  }
}

bool approxEqual(double left, double right, double tolerance = 1e-6) {
  return std::abs(left - right) <= tolerance;
}

void testIeee754BitwiseDeduplicationAndSpecialValues() {
  const std::string shmName = "be-ieee-test";
  blue::SharedMemory shm;
  if (!shm.create(shmName)) {
    throw std::runtime_error("shared memory unavailable");
  }

  require(shm.createChannel("pos_zero", +0.0), "Failed pos_zero channel creation");
  require(shm.createChannel("neg_zero", -0.0), "Failed neg_zero channel creation");
  require(shm.createChannel("inf_val", std::numeric_limits<double>::infinity()), "Failed inf channel creation");

  double readVal = 0.0;
  require(shm.getChannel("pos_zero", readVal), "Failed pos_zero read");
  uint64_t posBits = 0;
  std::memcpy(&posBits, &readVal, sizeof(double));

  require(shm.getChannel("neg_zero", readVal), "Failed neg_zero read");
  uint64_t negBits = 0;
  std::memcpy(&negBits, &readVal, sizeof(double));

  // Verify sign bit distinguishes +0.0 from -0.0 (bit 63)
  require((posBits & (1ULL << 63)) == 0, "+0.0 sign bit must be 0");
  require((negBits & (1ULL << 63)) != 0, "-0.0 sign bit must be 1");

  require(shm.getChannel("inf_val", readVal), "Failed inf read");
  require(std::isinf(readVal) && readVal > 0, "Infinity bit pattern mismatch");
}

} // namespace

namespace {

void appendUint16LE(std::string& payload, uint16_t value) {
  payload.push_back(static_cast<char>(value & 0xffu));
  payload.push_back(static_cast<char>((value >> 8) & 0xffu));
}

std::vector<uint8_t> makeProtocolRequest(blue::Command command,
                                         const std::string& payload) {
  std::vector<uint8_t> request(5 + payload.size());
  request[0] = static_cast<uint8_t>(command);
  request[1] = static_cast<uint8_t>(payload.size() & 0xffu);
  request[2] = static_cast<uint8_t>((payload.size() >> 8) & 0xffu);
  request[3] = static_cast<uint8_t>((payload.size() >> 16) & 0xffu);
  request[4] = static_cast<uint8_t>((payload.size() >> 24) & 0xffu);
  std::memcpy(request.data() + 5, payload.data(), payload.size());
  return request;
}

struct BatchResponseView {
  bool transportOk = false;
  uint8_t status = 0xff;
  std::string payload;
};

BatchResponseView roundTrip(void *socket, const std::vector<uint8_t> &request) {
  const int sendResult = zmq_send(socket, request.data(), request.size(), 0);
  std::vector<uint8_t> response(64 * 1024);
  const int responseSize = sendResult >= 0
      ? zmq_recv(socket, response.data(), response.size(), 0)
      : -1;

  BatchResponseView result;
  result.transportOk = sendResult >= 0 && responseSize >= 5;
  if (result.transportOk) {
    result.status = response[0];
    const uint32_t payloadSize = static_cast<uint32_t>(response[1])
        | (static_cast<uint32_t>(response[2]) << 8)
        | (static_cast<uint32_t>(response[3]) << 16)
        | (static_cast<uint32_t>(response[4]) << 24);
    if (payloadSize <= static_cast<uint32_t>(responseSize - 5)) {
      result.payload.assign(reinterpret_cast<const char*>(response.data() + 5),
                            payloadSize);
    } else {
      result.transportOk = false;
    }
  }

  return result;
}

BatchResponseView batchRoundTrip(blue::ZmqHandler& handler,
                                 const std::string& endpoint,
                                 const std::vector<uint8_t>& request) {
  void* context = zmq_ctx_new();
  void* socket = zmq_socket(context, ZMQ_REQ);
  const int timeoutMs = 4000;
  zmq_setsockopt(socket, ZMQ_RCVTIMEO, &timeoutMs, sizeof(timeoutMs));
  zmq_setsockopt(socket, ZMQ_SNDTIMEO, &timeoutMs, sizeof(timeoutMs));
  zmq_connect(socket, endpoint.c_str());

  bool processed = false;
  std::thread control([&]() { processed = handler.processOne(); });
  auto result = roundTrip(socket, request);
  control.join();
  result.transportOk = result.transportOk && processed;

  zmq_close(socket);
  zmq_ctx_destroy(context);
  return result;
}

std::string makeBatchSetPayload(
    const std::vector<std::pair<std::string, double>>& entries) {
  std::string payload;
  appendUint16LE(payload, static_cast<uint16_t>(entries.size()));
  for (const auto& entry : entries) {
    appendUint16LE(payload, static_cast<uint16_t>(entry.first.size()));
    payload.append(entry.first);
    payload.append(reinterpret_cast<const char*>(&entry.second), sizeof(double));
  }
  return payload;
}

std::string makeBatchGetPayload(const std::vector<std::string>& names) {
  std::string payload;
  appendUint16LE(payload, static_cast<uint16_t>(names.size()));
  for (const auto& name : names) {
    appendUint16LE(payload, static_cast<uint16_t>(name.size()));
    payload.append(name);
  }
  return payload;
}

class GatePerformance {
public:
  explicit GatePerformance(blue::CsoundEngine &engine) : engine_(engine) {
    perform_ = blue::CsoundLoader::csoundPerformKsmps;
    reset_ = blue::CsoundLoader::csoundReset;
    hold_.store(false);
    blocked_.store(false);
    complete_.store(false);
    holdReset_.store(false);
    blockedInReset_.store(false);
    blue::CsoundLoader::csoundPerformKsmps = [](blue::csound::CSOUND *cs) {
      if (hold_.load()) {
        blocked_.store(true);
        while (hold_.load()) std::this_thread::sleep_for(std::chrono::milliseconds(1));
        blocked_.store(false);
      }
      return complete_.load() ? 1 : perform_(cs);
    };
    blue::CsoundLoader::csoundReset = [](blue::csound::CSOUND *cs) {
      if (holdReset_.load()) {
        blockedInReset_.store(true);
        while (holdReset_.load()) std::this_thread::sleep_for(std::chrono::milliseconds(1));
      }
      reset_(cs);
    };
  }

  ~GatePerformance() {
    hold_.store(false);
    holdReset_.store(false);
    engine_.stop();
    blue::CsoundLoader::csoundPerformKsmps = perform_;
    blue::CsoundLoader::csoundReset = reset_;
  }

  void hold() {
    hold_.store(true);
    waitFor([] { return blocked_.load(); });
  }

  void release() {
    hold_.store(false);
    waitFor([] { return !blocked_.load(); });
  }

  void releaseForRecompile() {
    try {
      waitFor([this] { return engine_.isPerformStopRequestedForTesting(); });
      release();
    } catch (...) {
      hold_.store(false);
      throw;
    }
  }

  void completeAtReset() {
    holdReset_.store(true);
    complete_.store(true);
    hold_.store(false);
    waitFor([] { return blockedInReset_.load(); });
  }

  void finishReset() {
    holdReset_.store(false);
    waitFor([this] { return engine_.getStateSnapshot().state == blue::EngineLifecycleState::STOPPED; });
  }

private:
  template <typename Condition>
  void waitFor(const Condition &condition) {
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(2);
    while (!condition() && std::chrono::steady_clock::now() < deadline)
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
    require(condition(), "timed out controlling the gate performance thread");
  }

  blue::CsoundEngine &engine_;
  static inline decltype(blue::CsoundLoader::csoundPerformKsmps) perform_;
  static inline decltype(blue::CsoundLoader::csoundReset) reset_;
  static inline std::atomic<bool> hold_, blocked_, complete_, holdReset_, blockedInReset_;
};

void testOrderedGateWritesThroughHandler(blue::ZmqHandler& handler,
                                        const std::string& endpoint,
                                        blue::CsoundEngine& engine) {
  auto send = [&](blue::Command command, const std::string& payload) {
    auto reply = batchRoundTrip(handler, endpoint, makeProtocolRequest(command, payload));
    require(reply.transportOk && reply.status == static_cast<uint8_t>(blue::Status::OK),
            "ordered gate request failed: " + reply.payload);
    return reply.payload;
  };
  auto write = [&](const std::string& writer, uint64_t id, const std::string& body = "") {
    std::string identity = writer;
    for (unsigned shift = 0; shift < 64; shift += 8) {
      identity.push_back(static_cast<char>((id >> shift) & 0xff));
    }
    auto reply = send(blue::Command::ORDERED_GATE_WRITE, identity + body);
    require(reply.size() >= 25 && reply.compare(0, 24, identity) == 0,
            "ordered gate receipt must echo the exact writer and 64-bit request ID");
    return reply.substr(24);
  };
  const std::string applied(1, 0), rejected(1, 1), fenced(1, 2), expired(1, 3), queued(1, 4);
  const std::string createdWriter(16, 'C'), liveWriter(16, 'L'), nextWriter(16, 'N');
  const uint64_t firstId = (uint64_t{1} << 54) + 37;
  auto apply = [&](uint64_t id, const std::string& body) {
    auto receipt = write(liveWriter, id, body);
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(1);
    while (receipt == queued && std::chrono::steady_clock::now() < deadline) {
      std::this_thread::sleep_for(std::chrono::milliseconds(1));
      receipt = write(liveWriter, id);
    }
    require(receipt == applied && engine.channelWriteProgress().drained.position != 0,
            "applied receipt must follow consumption by the audio FIFO");
    require(write(liveWriter, id) == applied,
            "same-ID lookup must retain the drained audio FIFO receipt");
  };
  auto requireValues = [&](double a, double b) {
    std::vector<double> values;
    require(engine.getChannels({"gate-a", "gate-b"}, values) &&
                values == std::vector<double>({a, b}),
            "ordered gate writes must preserve both staged channel values");
  };

  send(blue::Command::CREATE_ENGINE, createdWriter);
  require(engine.setOption("-+rtaudio=null"), engine.getLastError());
  require(engine.setOption("-odac"), engine.getLastError());
  const std::string orchestra = R"(
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1
chn_k "gate-a", 3
chn_k "gate-b", 3
chn_k "gate-commit", 3
instr 1
endin
)";
  require(engine.compileOrc(orchestra), engine.getLastError());
  require(engine.readScore("i1 0 5"), engine.getLastError());
  GatePerformance performance(engine);
  send(blue::Command::START, liveWriter);

  const auto delayed = makeBatchSetPayload({{"gate-a", 9}, {"gate-b", 8}});
  require(write(createdWriter, firstId + 20, delayed) == expired,
          "START must retire the pre-performance writer");
  require(write(liveWriter, firstId) == fenced &&
              write(liveWriter, firstId, delayed) == fenced,
          "resolving an unseen ID must fence its later payload");
  const auto invalid = makeBatchSetPayload({{"gate-a", 7}, {"missing-gate", 1}});
  auto rejection = write(liveWriter, firstId + 1, invalid);
  require(rejection.size() > 1 && rejection.front() == rejected.front() &&
              write(liveWriter, firstId + 1) == rejection,
          "same-ID lookup must retain the authoritative batch rejection");
  requireValues(0, 0);

  apply(firstId + 2, makeBatchSetPayload({{"gate-a", 1}, {"gate-b", 0}}));
  requireValues(1, 0);
  apply(firstId + 3, makeBatchSetPayload({{"gate-a", 0}, {"gate-b", 1}}));
  require(write(liveWriter, firstId + 2) == applied && write(liveWriter, firstId + 1) == rejection,
          "a later write must preserve the definitive receipts of earlier writes");
  require(write(liveWriter, firstId, delayed) == fenced,
          "a retained fence must still reject delivery of the original batch");
  // Drain a later FIFO item without rewriting either staged channel.
  apply(firstId + 4, makeBatchSetPayload({{"gate-commit", 1}}));
  requireValues(0, 1);

  const auto recompileWhileHeld = [&](const std::string& orc) {
    // Hold the last k-cycle until the control thread commits to joining it.
    // The successful block drains exactly one of two queued writes.
    auto release = std::async(std::launch::async, [&] { performance.releaseForRecompile(); });
    auto reply = batchRoundTrip(
        handler, endpoint, makeProtocolRequest(blue::Command::COMPILE_ORC, orc));
    release.get();
    require(reply.transportOk, "live recompile did not return a reply");
    return reply.status;
  };
  for (bool valid : {true, false}) {
    const auto first = firstId + (valid ? 5 : 7);
    performance.hold();
    require(write(liveWriter, first, delayed) == queued &&
                write(liveWriter, first + 1, makeBatchSetPayload({{"gate-a", 21}})) == queued,
            "both ordered writes must wait for the held audio block");
    const auto status = recompileWhileHeld(valid ? "instr 2\nendin\n" : "instr");
    require((status == static_cast<uint8_t>(blue::Status::OK)) == valid,
            "recompile result must match validity of the orchestra");
    require(write(liveWriter, first) == applied && write(liveWriter, first + 1) == fenced,
            "recompile must distinguish drained and discarded gate writes");
    require(write(liveWriter, first + 1, delayed) == fenced,
            "retrying a discarded request must not apply it to new bindings");
    requireValues(9, 8);
  }
  require(write(liveWriter, firstId + 5) == applied && write(liveWriter, firstId + 6) == fenced,
          "another recompile must preserve the previous final outcomes");
  apply(firstId + 9, makeBatchSetPayload({{"gate-a", 0}, {"gate-b", 1}}));
  requireValues(0, 1);

  performance.hold();
  const auto pending = firstId + 10;
  require(write(liveWriter, pending, delayed) == queued, "an unconsumed write is queued");
  for (size_t i = 1; i <= blue::RealtimeChannelMailbox::kCapacity + 32; ++i)
    require(write(liveWriter, pending + i) == fenced, "an unseen lookup records its fence");
  require(write(liveWriter, pending) == queued,
          "bounded terminal history must retain a still-queued receipt when its slot comes up for reuse");
  performance.release();
  apply(pending, delayed);
  performance.hold();
  const auto abandoned = pending + blue::RealtimeChannelMailbox::kCapacity + 33;
  require(write(liveWriter, abandoned, makeBatchSetPayload({{"gate-a", 21}, {"gate-b", 22}})) == queued,
          "another ordered write waits in the stopped block");
  require(engine.setChannel("gate-b", 12), "an ordinary write also waits in the stopped block");
  require(!engine.channelWriteProgress().ended, "live progress can precede admission of the next write");
  performance.completeAtReset();
  require(engine.channelWriteProgress().ended && engine.isRunning(),
          "the FIFO must close before Csound finishes resetting");
  const auto late = engine.writeChannels({{"gate-a", 41}}, true);
  require(late.status == blue::CsoundEngine::ChannelWriteStatus::Unavailable && late.error.empty(),
          "a valid live write crossing the terminal FIFO edge must be unavailable");
  require(!engine.setChannel("gate-b", 42), "ordinary writes cannot queue during reset");
  require(write(liveWriter, abandoned + 1, delayed) == expired,
          "new live IDs must expire while the closed performance resets");
  performance.finishReset();
  require(write(liveWriter, pending) == applied && write(liveWriter, abandoned) == expired,
          "natural completion preserves drained receipts and expires writes left in the FIFO");
  require(write(liveWriter, abandoned + 1, delayed) == expired,
          "a writer bound by START cannot write after natural completion");

  require(engine.compileOrc(orchestra), engine.getLastError());
  requireValues(9, 12);
  send(blue::Command::STOP, "");
  require(write(liveWriter, firstId + 5, delayed) == expired,
          "a stopped performance must retire its writer");
  send(blue::Command::DESTROY_ENGINE, "");
  send(blue::Command::CREATE_ENGINE, nextWriter);
  require(write(nextWriter, 1, makeBatchSetPayload({{"gate-a", 1}, {"gate-b", 0}})) == applied,
          "a replacement engine must accept its new writer starting at one");
  require(write(liveWriter, firstId + 5, delayed) == expired && write(nextWriter, 1) == applied,
          "an old writer must leave the replacement engine receipt intact");
  requireValues(1, 0);
  send(blue::Command::DESTROY_ENGINE, "");
}

void testBatchChannelCommandsThroughHandler(blue::CsoundEngine& engine) {
  blue::SharedMemory batchShm;
  require(batchShm.create("be-batch-bridge"), "Failed to create batch shm");
  blue::CsoundEngine batchEngine;
  batchEngine.setSharedMemory(&batchShm);
  require(batchEngine.create(), batchEngine.getLastError());
  require(batchEngine.setOption("-+rtaudio=null"), batchEngine.getLastError());
  require(batchEngine.setOption("-odac"), batchEngine.getLastError());
  require(batchEngine.setOption("-d"), batchEngine.getLastError());

  blue::ZmqHandler handler(batchEngine, batchShm);
  const std::string controlEndpoint = "tcp://127.0.0.1:39183";
  const std::string pubEndpoint = "tcp://127.0.0.1:39184";
  require(handler.bind(controlEndpoint, pubEndpoint),
          "batch bridge test could not bind its endpoints");

  auto setReply = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_SET_CHANNELS,
          makeBatchSetPayload({{"bx7-a", 1.5}, {"bx7-b", -2.25}, {"bx7-c", 99.125}})));
  require(setReply.transportOk && setReply.status == static_cast<uint8_t>(blue::Status::OK),
          "batch set should apply a fully valid payload");

  auto getReply = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_GET_CHANNELS,
          makeBatchGetPayload({"bx7-c", "bx7-a", "bx7-b"})));
  require(getReply.transportOk && getReply.status == static_cast<uint8_t>(blue::Status::OK),
          "batch get should succeed for existing channels");
  require(getReply.payload.size() == 2 + 3 * sizeof(double),
          "batch get payload size must match the requested count");
  const uint16_t count = static_cast<uint16_t>(static_cast<unsigned char>(getReply.payload[0]))
      | static_cast<uint16_t>(static_cast<unsigned char>(getReply.payload[1]) << 8);
  require(count == 3, "batch get count header must match the request");
  double c = 0.0, a = 0.0, b = 0.0;
  std::memcpy(&c, getReply.payload.data() + 2, sizeof(double));
  std::memcpy(&a, getReply.payload.data() + 2 + 8, sizeof(double));
  std::memcpy(&b, getReply.payload.data() + 2 + 16, sizeof(double));
  require(a == 1.5 && b == -2.25 && c == 99.125,
          "batch get values must correspond exactly to request order");

  // Exercise the >16-entry hash-set path on direct CsoundEngine::setChannels()
  // including whole-batch duplicate rejection without Csound/SHM mutation.
  std::vector<std::pair<std::string, double>> largeBatch;
  largeBatch.reserve(64);
  for (int i = 0; i < 64; ++i) {
    largeBatch.emplace_back("bx7-large-" + std::to_string(i), 10.0 + i);
  }
  require(batchEngine.setChannels(largeBatch), batchEngine.getLastError());
  double shmMirrored = 0.0;
  require(batchShm.getChannel("bx7-large-63", shmMirrored)
              && approxEqual(shmMirrored, 73.0),
          "stopped large batch must mirror channels directly to shared memory");
  auto dupBatch = largeBatch;
  dupBatch[0].second = 999.0;
  dupBatch[63].first = dupBatch[12].first;
  require(!batchEngine.setChannels(dupBatch),
          "direct large setChannels batch must reject late duplicates");
  require(batchEngine.getChannel("bx7-large-0", shmMirrored)
              && approxEqual(shmMirrored, 10.0),
          "rejected direct batch set must not mutate earlier channel values");

  // Once the Csound channels are live, a batch must preflight every target
  // before applying any value. A late missing or automated channel must not
  // leave the earlier channel changed.
  require(batchEngine.compileOrc(R"(
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1

gk_bx7_a init 0
gk_bx7_a chnexport "bx7-a", 3
gk_bx7_b init 0
gk_bx7_b chnexport "bx7-b", 3

instr 1
    aout init 0
    out aout, aout
endin
)"),
          batchEngine.getLastError());
  auto batchStore = batchEngine.getAutomationStore();
  require(batchStore->createAutomation(
              "bx7-b", blue::AutomationCurve::LINEAR,
              {{0.0, 0.0}, {5.0, 1.0}}, true, "-1", nullptr)
              == blue::AutomationPrepareError::Ok,
          "failed to create batch automation");
  require(batchEngine.readScore("i1 0 5"), batchEngine.getLastError());
  require(batchEngine.start(), batchEngine.getLastError());

  auto liveSet = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_SET_CHANNELS,
          makeBatchSetPayload({{"bx7-a", 6.25}})));
  require(liveSet.transportOk
              && liveSet.status == static_cast<uint8_t>(blue::Status::OK),
          "live batch set should enqueue successfully");
  double appliedValue = 0.0;
  bool observedLiveBatch = false;
  for (int attempt = 0; attempt < 20; ++attempt) {
    if (batchEngine.getChannel("bx7-a", appliedValue)
        && approxEqual(appliedValue, 6.25)) {
      observedLiveBatch = true;
      break;
    }
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  require(observedLiveBatch,
          "performance thread should apply the queued batch at a k-boundary");

  auto missingLiveChannel = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_SET_CHANNELS,
          makeBatchSetPayload({{"bx7-a", 9.0}, {"bx7-missing", 3.0}})));
  require(missingLiveChannel.transportOk
              && missingLiveChannel.status == static_cast<uint8_t>(blue::Status::ERROR),
          "batch set must reject a missing live channel");
  double unchangedValue = 0.0;
  require(batchEngine.getChannel("bx7-a", unchangedValue), batchEngine.getLastError());
  require(approxEqual(unchangedValue, 6.25),
          "missing-channel rejection must not apply an earlier batch value");

  auto automatedLateChannel = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_SET_CHANNELS,
          makeBatchSetPayload({{"bx7-a", 8.0}, {"bx7-b", 4.0}})));
  require(automatedLateChannel.transportOk
              && automatedLateChannel.status == static_cast<uint8_t>(blue::Status::ERROR),
          "batch set must reject a later automated channel");
  require(batchEngine.getChannel("bx7-a", unchangedValue), batchEngine.getLastError());
  require(approxEqual(unchangedValue, 6.25),
          "automation rejection must not apply an earlier batch value");

  // single-channel commands remain wire-compatible alongside the batch pair
  double directValue = 0.0;
  require(batchEngine.getChannel("bx7-a", directValue),
          batchEngine.getLastError());
  require(approxEqual(directValue, 6.25),
          "batch-set value must be readable through GET_CHANNEL");

  batchEngine.stop();

  // Exercise stopped-mode batch write AFTER compileOrc so exported bound
  // channels exist and single-lookup stopped mirroring updates both Csound's
  // control channel storage and SharedMemory.
  batchStore->clear();
  require(batchEngine.setOption("-+rtaudio=null"), batchEngine.getLastError());
  require(batchEngine.setOption("-odac"), batchEngine.getLastError());
  require(batchEngine.setOption("-d"), batchEngine.getLastError());
  require(batchEngine.compileOrc(R"(
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1

gk_bx7_a init 0
gk_bx7_a chnexport "bx7-a", 3
gk_bx7_b init 0
gk_bx7_b chnexport "bx7-b", 3

instr 1
    aout init 0
    out aout, aout
endin
)"),
          batchEngine.getLastError());
  require(batchEngine.prepareStoppedBoundChannelsForTesting(),
          "failed to prepare Csound bound channels in stopped mode");
  auto stoppedCompiledSet = batchRoundTrip(
      handler, controlEndpoint,
      makeProtocolRequest(
          blue::Command::BATCH_SET_CHANNELS,
          makeBatchSetPayload({{"bx7-a", 14.25}, {"bx7-b", -7.5}, {"bx7-stopped-unbound", 3.125}})));
  require(stoppedCompiledSet.transportOk
              && stoppedCompiledSet.status == static_cast<uint8_t>(blue::Status::OK),
          "stopped batch set after compile must succeed");
  double csoundVal = 0.0;
  double shmVal = 0.0;
  const bool csoundReadA = batchEngine.readCsoundControlChannelForTesting("bx7-a", csoundVal);
  require(csoundReadA && approxEqual(csoundVal, 14.25),
          "stopped batch set must write bound channel bx7-a to Csound (ok="
              + std::string(csoundReadA ? "true" : "false")
              + ", val=" + std::to_string(csoundVal) + ")");
  require(batchShm.getChannel("bx7-a", shmVal)
              && approxEqual(shmVal, 14.25),
          "stopped batch set must mirror bound channel bx7-a to SharedMemory");
  require(batchEngine.readCsoundControlChannelForTesting("bx7-b", csoundVal)
              && approxEqual(csoundVal, -7.5),
          "stopped batch set must write bound channel bx7-b to Csound");
  require(batchShm.getChannel("bx7-b", shmVal)
              && approxEqual(shmVal, -7.5),
          "stopped batch set must mirror bound channel bx7-b to SharedMemory");
  require(batchShm.getChannel("bx7-stopped-unbound", shmVal)
              && approxEqual(shmVal, 3.125),
          "stopped batch set must mirror unbound channel to SharedMemory");

  batchEngine.destroy();
  testOrderedGateWritesThroughHandler(handler, controlEndpoint, batchEngine);
}

void testOrdinaryPlaybackObservations() {
  blue::SharedMemory shm;
  blue::CsoundEngine engine;
  const std::string launchName = "be-ordinary-observations";
  const std::string endpoint = "tcp://127.0.0.1:39185";
  blue::ZmqHandler handler(engine, shm, launchName);
  std::promise<bool> bound;
  auto binding = bound.get_future();
  struct Control {
    blue::ZmqHandler &handler;
    std::thread worker;
    ~Control() {
      handler.requestShutdown();
      worker.join();
    }
  } control{handler, std::thread([&] {
    const bool ready = handler.bind(endpoint, "tcp://127.0.0.1:39186");
    bound.set_value(ready);
    if (ready)
      while (handler.processOne()) {}
  })};
  require(binding.get(), "could not bind ordinary playback test");

  std::unique_ptr<void, decltype(&zmq_ctx_destroy)> context(zmq_ctx_new(), zmq_ctx_destroy);
  require(static_cast<bool>(context), "could not create client context");
  std::unique_ptr<void, decltype(&zmq_close)> socket(zmq_socket(context.get(), ZMQ_REQ), zmq_close);
  require(static_cast<bool>(socket), "could not create client socket");
  const int timeoutMs = 4000;
  zmq_setsockopt(socket.get(), ZMQ_RCVTIMEO, &timeoutMs, sizeof(timeoutMs));
  zmq_setsockopt(socket.get(), ZMQ_SNDTIMEO, &timeoutMs, sizeof(timeoutMs));
  const int linger = 0;
  zmq_setsockopt(socket.get(), ZMQ_LINGER, &linger, sizeof(linger));
  require(zmq_connect(socket.get(), endpoint.c_str()) == 0, "could not connect test client");
  const auto request = [&](blue::Command command, const std::string &payload = "") {
    auto reply = roundTrip(socket.get(), makeProtocolRequest(command, payload));
    require(reply.transportOk, "ordinary playback transport did not reply");
    return reply;
  };
  const auto send = [&](blue::Command command, const std::string &payload = "") {
    auto reply = request(command, payload);
    require(reply.status == static_cast<uint8_t>(blue::Status::OK),
            "ordinary playback request failed: " + reply.payload);
    return reply.payload;
  };
  const auto rejected = [&](blue::Command command, const std::string &payload) {
    auto reply = request(command, payload);
    require(reply.status == static_cast<uint8_t>(blue::Status::ERROR),
            "invalid ordinary playback request succeeded");
    return reply.payload;
  };
  const auto state = [&] { return send(blue::Command::GET_ENGINE_STATE); };
  const auto field = [](const std::string &json, const std::string &key) {
    const auto prefix = "\"" + key + "\":";
    const auto found = json.find(prefix);
    require(found != std::string::npos, "missing state field: " + key);
    return std::stoull(json.substr(found + prefix.size()));
  };
  const auto waitForState = [&](auto condition) {
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(4);
    for (;;) {
      auto snapshot = state();
      if (condition(snapshot)) return snapshot;
      require(std::chrono::steady_clock::now() < deadline, "timed out waiting for " + snapshot);
      std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
  };
  const auto readLE = [](const char *bytes, size_t size) {
    uint64_t result = 0;
    for (size_t i = 0; i < size; ++i)
      result |= static_cast<uint64_t>(static_cast<unsigned char>(bytes[i])) << (8 * i);
    return result;
  };
  const auto meterRequest = [](uint64_t pass, uint64_t ack) {
    std::string body;
    for (uint64_t value : {pass, ack}) {
      for (size_t i = 0; i < 8; ++i)
        body.push_back(static_cast<char>((value >> (8 * i)) & 0xff));
    }
    return body;
  };

  const auto capabilities = send(blue::Command::GET_CAPABILITIES);
  require(capabilities.find("\"ordinary-terminal-v1\"") != std::string::npos,
          "the selected Csound must expose the error counter");
  require(capabilities.find("\"ordinary-meter-windows-v1\"") != std::string::npos,
          "the selected Csound must expose full scale");
  const std::string writer(16, 'W');
  const std::string start = writer + std::string(2, '\0');
  const auto configure = [&](const std::string &scale) {
    send(blue::Command::CREATE_OWNED_ENGINE, writer + launchName);
    send(blue::Command::SET_OPTION, "-+rtaudio=null");
    send(blue::Command::SET_OPTION, "-odac");
    send(blue::Command::SET_OPTION, "-d");
    send(blue::Command::COMPILE_ORC, scale + R"(
sr = 44100
ksmps = 64
nchnls = 2
chn_k "bm_meter_rms_sub_room_0", 2
chn_k "bm_meter_peak_sub_room_0", 2
chn_k "bm_meter_rms_sub_room_1", 2
chn_k "bm_meter_peak_sub_room_1", 2
chn_k "bm_meter_rms_sub_room_2_0", 2
chn_k "bm_meter_peak_sub_room_2_0", 2
chn_k "bm_meter_rms_sub_room_2_1", 2
chn_k "bm_meter_peak_sub_room_2_1", 2
instr 1
  kWindow = timeinstk()
  kBurst = (kWindow >= 93 && kWindow <= 115 ? 1.4 : 0.2)
  chnset 0dbfs * kBurst * 0.5, "bm_meter_rms_sub_room_0"
  chnset 0dbfs * kBurst, "bm_meter_peak_sub_room_0"
  chnset 0dbfs * kBurst * 0.25, "bm_meter_rms_sub_room_1"
  chnset 0dbfs * kBurst * 0.5, "bm_meter_peak_sub_room_1"
  chnset 0dbfs * 0.3 * 0.5, "bm_meter_rms_sub_room_2_0"
  chnset 0dbfs * 0.3, "bm_meter_peak_sub_room_2_0"
  chnset 0dbfs * 0.6 * 0.5, "bm_meter_rms_sub_room_2_1"
  chnset 0dbfs * 0.6, "bm_meter_peak_sub_room_2_1"
endin
instr 2
  aFail oscili 1, 440, 999
  out aFail, aFail
endin
)");
  };
  const auto prepare = [&](const std::string &scale, const std::string &score) {
    configure(scale);
    require(send(blue::Command::READ_SCORE, score).empty(), "Score submission must acknowledge");
  };

  // Csound refuses some Scores without increasing its performance error
  // counter. Test both ordinary and fully suppressed native messages.
  for (const auto *option : {"-m0", "-m16"}) {
    configure("0dbfs = 1\n");
    send(blue::Command::SET_OPTION, option);
    require(rejected(blue::Command::READ_SCORE, "i 1 0 0\n}\ni 1 0 0")
                .find("Csound rejected the Score before playback") != std::string::npos,
            "a parser refusal must be visible on the control socket");
    require(rejected(blue::Command::START_QUALIFIED, start).find("fresh Csound instance") != std::string::npos &&
            field(state(), "sampleFrames") == 0 && field(state(), "passId") == 0,
            "a rejected Score must not start a silent pass");
    send(blue::Command::DESTROY_ENGINE);
  }

  // Invalid export bindings fail synchronously before any block can run.
  prepare("0dbfs = 1\n", "i1 0 0.4\ne\n");
  require(rejected(blue::Command::PREPARE_METER_WINDOWS, "1:2:sub_room,sub_room").find("layout") != std::string::npos,
          "duplicate keys must be rejected");
  send(blue::Command::PREPARE_METER_WINDOWS, "1:2:missing");
  require(rejected(blue::Command::START_QUALIFIED, start).find("meter exports") != std::string::npos &&
          field(state(), "sampleFrames") == 0,
          "unqualified exports must fail before audio");
  send(blue::Command::DESTROY_ENGINE);

  uint64_t lastPass = 0;
  for (const std::string scale : {"0dbfs = 1\n", "0dbfs = 8\n", ""}) {
    prepare(scale, "i1 0 0.4\ne\n");
    send(blue::Command::PREPARE_METER_WINDOWS, "1:2:sub_room_2,sub_room");
    send(blue::Command::START_QUALIFIED, start);
    const auto live = waitForState([&](const auto &json) { return field(json, "sampleFrames") >= 1472; });
    const auto pass = field(live, "passId");
    require(pass > lastPass, "every fresh pass needs a new identity");
    lastPass = pass;
    require(live.find("\"csoundErrors\":null") != std::string::npos,
            "a running pass cannot certify a terminal error count");
    const auto firstRequest = meterRequest(pass, 0);
    const auto first = send(blue::Command::READ_METER_WINDOWS, firstRequest);
    require(first.size() == 16 + 4 * 12, "first meter observation did not arrive");
    const auto firstSeq = readLE(first.data() + 8, 8);
    require(firstSeq > 0 && firstSeq < 5, "first receipt must predate the burst");
    rejected(blue::Command::READ_METER_WINDOWS, meterRequest(pass + 1, 0));
    rejected(blue::Command::READ_METER_WINDOWS, meterRequest(pass, firstSeq + 500));

    // No read or acknowledgement during the overload window. All status is
    // reconciled by polling, with no subscriber to receive terminal PUB.
    const auto terminal = waitForState([](const auto &json) {
      return json.find("\"state\":\"stopped\"") != std::string::npos;
    });
    require(field(terminal, "passId") == pass && field(terminal, "sampleFrames") > 1472 &&
            terminal.find("\"stopReason\":\"completed\"") != std::string::npos &&
            terminal.find("\"csoundErrors\":0") != std::string::npos,
            "natural completion must certify a clean pass: " + terminal);
    require(send(blue::Command::READ_METER_WINDOWS, firstRequest) == first,
            "an unacknowledged observation must replay exactly after pressure");
    const auto latest = send(blue::Command::READ_METER_WINDOWS, meterRequest(pass, firstSeq));
    require(latest.size() == first.size() && readLE(latest.data(), 8) == pass &&
            readLE(latest.data() + 8, 8) > firstSeq,
            "the next observation must cover the withheld windows of this pass");
    const float expected[] = {0.15f, 0.3f, 0.3f, 0.3f, 0.6f, 0.6f,
                              0.1f, 0.2f, 1.4f, 0.05f, 0.1f, 0.7f};
    for (size_t i = 0; i < 12; ++i) {
      const auto bits = static_cast<uint32_t>(readLE(latest.data() + 16 + i * 4, 4));
      float actual;
      std::memcpy(&actual, &bits, sizeof(actual));
      require(approxEqual(actual, expected[i]), "wrong calibrated meter lane value " + std::to_string(i));
    }
    const auto empty = send(blue::Command::READ_METER_WINDOWS,
                            meterRequest(pass, readLE(latest.data() + 8, 8)));
    require(empty.size() == 16 && readLE(empty.data() + 8, 8) == 0,
            "reading an exhausted pass must not replay acknowledged peaks");
    send(blue::Command::DESTROY_ENGINE);
    rejected(blue::Command::READ_METER_WINDOWS, firstRequest);
  }

  prepare("0dbfs = 1\n", "i1 0 0.4\ni2 0.18 0.1\ne\n");
  send(blue::Command::START_QUALIFIED, start);
  const auto failed = waitForState([](const auto &json) {
    return json.find("\"state\":\"stopped\"") != std::string::npos;
  });
  require(field(failed, "passId") > lastPass && field(failed, "sampleFrames") > 1472 &&
          field(failed, "csoundErrors") > 0 &&
          failed.find("\"stopReason\":\"error\"") != std::string::npos,
          "an acknowledged Score can fail after positive progress: " + failed);
  send(blue::Command::DESTROY_ENGINE);
}

}  // namespace

int main(int argc, char **argv) {
  try {
    if (argc == 1) testIeee754BitwiseDeduplicationAndSpecialValues();

    if (!blue::CsoundLoader::load()) {
      std::cout << "Skipping channel bridge test: "
                << blue::CsoundLoader::getError() << std::endl;
      return kCtestSkipReturnCode;
    }

    if (argc == 2 && std::string_view(argv[1]) == "ordinary-playback") {
      testOrdinaryPlaybackObservations();
      std::cout << "Ordinary playback observation tests passed" << std::endl;
      return 0;
    }
    blue::SharedMemory shm;
    require(shm.create("be-chan-bridge"), "Failed to create shared memory");

    blue::CsoundEngine engine;
    engine.setSharedMemory(&shm);

    require(engine.create(), engine.getLastError());
    require(engine.setOption("-+rtaudio=null"), engine.getLastError());
    require(engine.setOption("-odac"), engine.getLastError());
    require(engine.setOption("-d"), engine.getLastError());

    require(engine.createChannel("freq", 330.0), engine.getLastError());
    require(engine.setChannel("amp", 0.25), engine.getLastError());

    testBatchChannelCommandsThroughHandler(engine);

    double value = 0.0;
    require(engine.getChannel("freq", value), engine.getLastError());
    require(approxEqual(value, 330.0), "Pending freq value mismatch before compile");
    require(shm.getChannel("freq", value), "Missing freq mirror before compile");
    require(approxEqual(value, 330.0), "Shared-memory freq mismatch before compile");

    const std::string orc = R"(
sr = 48000
ksmps = 32
nchnls = 2
0dbfs = 1

gk_freq init 0
gk_freq chnexport "freq", 3

gk_amp init 0
gk_amp chnexport "amp", 3

instr 1
    aout init 0
    out aout, aout
endin
)";

    require(engine.compileOrc(orc), engine.getLastError());
    require(engine.getChannel("freq", value), engine.getLastError());
    require(approxEqual(value, 330.0), "Pending freq value was not applied after compile");
    require(engine.getChannel("amp", value), engine.getLastError());
    require(approxEqual(value, 0.25), "Pending amp value was not applied after compile");
    require(shm.getChannel("amp", value), "Missing amp mirror after compile");
    require(approxEqual(value, 0.25), "Shared-memory amp mismatch after compile");

    auto store = engine.getAutomationStore();
    std::vector<blue::AutomationPoint> automationPoints = {
        {0.0, 330.0},
        {0.3, 660.0},
    };
    uint32_t automationId = 0;
    require(store->createAutomation(
                "freq", blue::AutomationCurve::LINEAR, automationPoints, true,
                "-1", &automationId) == blue::AutomationPrepareError::Ok,
            "Failed to create automation");
    require(automationId > 0, "Failed to create automation");

    require(engine.readScore("i1 0 0.4"), engine.getLastError());
    require(engine.start(), engine.getLastError());

    require(!engine.setChannel("freq", 440.0),
            "SET_CHANNEL should fail for an automated channel during playback");
    require(engine.getLastError().find("automated channel") != std::string::npos,
            "Unexpected error for automated channel write rejection");

    double liveValue = 0.0;
    double mirroredValue = 0.0;
    bool observedAutomation = false;
    for (int i = 0; i < 20; ++i) {
      std::this_thread::sleep_for(std::chrono::milliseconds(25));
      if (!engine.getChannel("freq", liveValue) || !shm.getChannel("freq", mirroredValue)) {
        continue;
      }
      if (liveValue > 340.0 && mirroredValue > 340.0) {
        observedAutomation = true;
        break;
      }
    }

    require(observedAutomation, "Automation did not update the live control channel");
    require(liveValue < 670.0, "Live control channel overshot the expected range");
    require(std::abs(liveValue - mirroredValue) < 5.0,
            "Shared-memory mirror did not track the live control channel");

    // Exercise the pointer lifetime boundary while playback is active. The
    // engine must quiesce the perform thread before Csound can replace channel
    // storage, then publish a fresh binding snapshot before resuming.
    require(engine.compileOrc(R"(
instr 2
    aout init 0
    out aout, aout
endin
)"),
            "Live orchestra recompilation failed while playback was active");

    engine.stop();
    engine.destroy();

    std::cout << "Channel bridge tests passed" << std::endl;
    return 0;
  } catch (const std::exception &error) {
    if (std::string(error.what()).find("shared memory unavailable") !=
        std::string::npos) {
      std::cout << "Skipping channel bridge test: shared memory unavailable"
                << std::endl;
      return kCtestSkipReturnCode;
    }
    std::cerr << "Channel bridge test failed: " << error.what() << std::endl;
    return 1;
  }
}
