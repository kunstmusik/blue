#pragma once

#include "curve_fixture.h"
#include "ipc/ZmqHandler.h"

#include <memory>
#include <thread>

// Keep a single authenticated connection and control loop for the workload.
// Reconnecting and waiting for an idle poll after each command can outlast
// the running score while testing hundreds of ordered gate receipts.
class CurveSession {
public:
  CurveSession(blue::ZmqHandler& handler, const std::string& endpoint, int timeoutMs)
      : handler_(handler) {
    const int immediate = 1;
    testCurve().configure(socket_.get(), timeoutMs);
    if (zmq_setsockopt(socket_.get(), ZMQ_IMMEDIATE, &immediate, sizeof(immediate)) != 0 ||
        zmq_connect(socket_.get(), endpoint.c_str()) != 0) {
      std::abort();
    }
    worker_ = std::thread([this] {
      while (handler_.processOne()) {}
    });
  }

  ~CurveSession() {
    handler_.requestShutdown();
    worker_.join();
  }

  void* socket() const { return socket_.get(); }

private:
  blue::ZmqHandler& handler_;
  std::unique_ptr<void, decltype(&zmq_ctx_destroy)> context_{zmq_ctx_new(), zmq_ctx_destroy};
  std::unique_ptr<void, decltype(&zmq_close)> socket_{zmq_socket(context_.get(), ZMQ_REQ), zmq_close};
  std::thread worker_;
};
