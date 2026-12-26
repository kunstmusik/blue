#pragma once

#include "ipc/CurveServer.h"
#include <cstdlib>
#include <string>
#include <zmq.h>

// Generate real keys for every fixture process. Multi-engine tests create
// separate fixtures so that clients cannot cross launch boundaries.
struct CurveFixture {
  blue::CurveCredentials credentials;
  char serverPublic[41]{};
  char clientPublic[41]{};
  char clientSecret[41]{};

  CurveFixture() {
    char serverSecret[41]{};
    if (zmq_curve_keypair(serverPublic, serverSecret) != 0 ||
        zmq_curve_keypair(clientPublic, clientSecret) != 0 ||
        !zmq_z85_decode(credentials.serverSecret.data(), serverSecret) ||
        !zmq_z85_decode(credentials.clientPublic.data(), clientPublic)) {
      std::abort();
    }
  }

  void configure(void* socket, int timeoutMs = 4000) const {
    const int linger = 0;
    if (!socket ||
        zmq_setsockopt(socket, ZMQ_SNDTIMEO, &timeoutMs, sizeof(timeoutMs)) != 0 ||
        zmq_setsockopt(socket, ZMQ_RCVTIMEO, &timeoutMs, sizeof(timeoutMs)) != 0 ||
        zmq_setsockopt(socket, ZMQ_LINGER, &linger, sizeof(linger)) != 0 ||
        zmq_setsockopt(socket, ZMQ_CURVE_SERVERKEY, serverPublic, 40) != 0 ||
        zmq_setsockopt(socket, ZMQ_CURVE_PUBLICKEY, clientPublic, 40) != 0 ||
        zmq_setsockopt(socket, ZMQ_CURVE_SECRETKEY, clientSecret, 40) != 0) {
      std::abort();
    }
  }
};

inline const CurveFixture& testCurve() {
  static const CurveFixture keys;
  return keys;
}

inline std::string testEndpoint(int port) {
  return "tcp://127.0.0.1:" + std::to_string(port);
}
