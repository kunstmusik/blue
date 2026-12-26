#include "engine/CsoundEngine.h"
#include "ipc/SharedMemory.h"
#include "ipc/ZmqHandler.h"
#include "protocol/Capabilities.h"
#include "protocol/Protocol.h"

#ifdef NDEBUG
#undef NDEBUG // Assertions include live socket operations in this fixture.
#endif
#include <cassert>
#include <chrono>
#include <iostream>
#include <string_view>
#include <thread>
#include <zmq.h>
#include "curve_fixture.h"

#ifndef _WIN32
#include <fcntl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

int main() {
  // Test two concurrent engine/handler pairs binding to distinct TCP ports
  blue::SharedMemory shm1;
  blue::SharedMemory shm2;
#ifndef _WIN32
  const auto name = "be-private-" + std::to_string(getpid());
  const auto oldMask = umask(0);
  const bool created = shm1.create(name);
  umask(oldMask);
  assert(created);
  const int fd = shm_open(("/" + name).c_str(), O_RDONLY, 0);
  struct stat info {};
  assert(fd >= 0 && fstat(fd, &info) == 0 && (info.st_mode & 0777) == 0600);
  close(fd);
  assert(!shm2.create(name));
#endif
  blue::CsoundEngine engine1;
  blue::CsoundEngine engine2;

  blue::ZmqHandler handler1(engine1, shm1);
  blue::ZmqHandler handler2(engine2, shm2);

  const int port1 = 5710;
  const int pubPort1 = 5711;
  const int port2 = 5712;
  const int pubPort2 = 5713;

  if (handler1.bind(testEndpoint(port1), testEndpoint(pubPort1))) return 1;
  CurveFixture keys1;
  if (!handler1.bind(testEndpoint(port1), testEndpoint(pubPort1), &keys1.credentials)) return 1;
  CurveFixture keys2;
  if (!handler2.bind(testEndpoint(port2), testEndpoint(pubPort2), &keys2.credentials)) return 1;

  // Run handler background threads to process requests
  std::atomic<bool> stopHandlers{false};
  std::thread thread1([&handler1, &stopHandlers]() {
    while (!stopHandlers.load()) {
      handler1.processOne();
    }
  });

  std::thread thread2([&handler2, &stopHandlers]() {
    while (!stopHandlers.load()) {
      handler2.processOne();
    }
  });

  // Create two ZMQ REQ clients connecting to each engine independently
  void *context = zmq_ctx_new();
  assert(context != nullptr);

  void *req1 = zmq_socket(context, ZMQ_REQ);
  assert(req1 != nullptr);
  constexpr int timeoutMs = 4000;
  keys1.configure(req1, timeoutMs);
  std::string addr1 = "tcp://127.0.0.1:" + std::to_string(port1);
  assert(zmq_connect(req1, addr1.c_str()) == 0);

  void *req2 = zmq_socket(context, ZMQ_REQ);
  assert(req2 != nullptr);
  keys2.configure(req2, timeoutMs);
  std::string addr2 = "tcp://127.0.0.1:" + std::to_string(port2);
  assert(zmq_connect(req2, addr2.c_str()) == 0);

  // Send GET_CAPABILITIES (1 byte command + 4 bytes length 0) to both and verify responses
  uint8_t reqBytes[5] = { static_cast<uint8_t>(blue::Command::GET_CAPABILITIES), 0, 0, 0, 0 };

  // Client 1 request/response
  assert(zmq_send(req1, reqBytes, sizeof(reqBytes), 0) == sizeof(reqBytes));
  char buf1[4096];
  int len1 = zmq_recv(req1, buf1, sizeof(buf1), 0);
  assert(len1 > 5);
  assert(static_cast<uint8_t>(buf1[0]) == static_cast<uint8_t>(blue::Status::OK));

  // Client 2 request/response
  assert(zmq_send(req2, reqBytes, sizeof(reqBytes), 0) == sizeof(reqBytes));
  char buf2[4096];
  int len2 = zmq_recv(req2, buf2, sizeof(buf2), 0);
  assert(len2 > 5);
  assert(static_cast<uint8_t>(buf2[0]) == static_cast<uint8_t>(blue::Status::OK));

  // A capable sidecar without a performance has no routing layout to decode.
  reqBytes[0] = static_cast<uint8_t>(blue::Command::MIXER_ROUTING_STATUS);
  assert(zmq_send(req1, reqBytes, sizeof(reqBytes), 0) == sizeof(reqBytes));
  len1 = zmq_recv(req1, buf1, sizeof(buf1), 0);
  assert(len1 > 5);
  assert(static_cast<uint8_t>(buf1[0]) == static_cast<uint8_t>(blue::Status::ERROR));
  assert(std::string_view(buf1 + 5, len1 - 5) ==
         "Live mixer routing is unavailable for this performance.");

  // Clean up clients
  zmq_close(req1);
  zmq_close(req2);
  zmq_ctx_term(context);

  // Stop handlers
  handler1.requestShutdown();
  handler2.requestShutdown();
  stopHandlers = true;

  if (thread1.joinable()) thread1.join();
  if (thread2.joinable()) thread2.join();

  std::cout << "Engine concurrency tests passed\n";
  return 0;
}
