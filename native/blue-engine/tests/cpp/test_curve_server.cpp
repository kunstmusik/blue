#include "curve_fixture.h"
#include <cstdlib>
#include <sstream>

namespace {
void check(bool success) {
  if (!success) std::abort();
}

bool readKeys(const std::string& bytes, blue::CurveCredentials& result) {
  std::istringstream input(bytes);
  return blue::readCurveCredentials(input, result);
}

void checkZap(const CurveFixture& owner) {
  void* context = zmq_ctx_new();
  check(context != nullptr);
  void* control = zmq_socket(context, ZMQ_REP);
  void* pub = zmq_socket(context, ZMQ_PUB);
  void* peer = zmq_socket(context, ZMQ_REQ);
  check(control && pub && peer);
  {
    blue::CurveServer server;
    check(server.configure(context, control, pub, owner.credentials));
    blue::CurveServer duplicate;
    check(!duplicate.configure(context, control, pub, owner.credentials));
    check(zmq_connect(peer, "inproc://zeromq.zap.01") == 0);
    for (auto* socket : {control, pub}) {
      int mechanism = 0;
      size_t length = sizeof(mechanism);
      check(zmq_getsockopt(socket, ZMQ_MECHANISM, &mechanism, &length) == 0);
      check(length == sizeof(mechanism) && mechanism == ZMQ_CURVE);
    }

    const auto request = [&](std::string_view domain, std::string_view mechanism,
                             const blue::CurveKey& key, bool accept) {
      const std::array<std::string_view, 6> prefix{
          "1.0", "sequence", domain, "127.0.0.1", "", mechanism};
      for (auto frame : prefix) {
        check(zmq_send(peer, frame.data(), frame.size(), ZMQ_SNDMORE) >= 0);
      }
      check(zmq_send(peer, key.data(), key.size(), 0) == 32);
      zmq_pollitem_t item{server.socket(), 0, ZMQ_POLLIN, 0};
      check(zmq_poll(&item, 1, 1000) == 1 && server.answer());
      const std::array<std::string_view, 6> expected{
          "1.0", "sequence", accept ? "200" : "400", accept ? "OK" : "Denied",
          accept ? "owner" : "", ""};
      for (auto frame : expected) {
        char buffer[32];
        const int length = zmq_recv(peer, buffer, sizeof(buffer), 0);
        check(length == static_cast<int>(frame.size()));
        check(std::string_view(buffer, frame.size()) == frame);
      }
    };
    const auto& key = owner.credentials.clientPublic;
    request("blue-engine", "CURVE", key, true);
    request("blue-engine", "CURVE", CurveFixture{}.credentials.clientPublic, false);
    request("other", "CURVE", key, false);
    request("blue-engine", "NULL", key, false);
    request("blue-engine", "CURVE", key, true);

    zmq_ctx_shutdown(context);
    zmq_close(peer);
    zmq_close(control);
    zmq_close(pub);
  }
  check(zmq_ctx_destroy(context) == 0);
}
}  // namespace

int main() {
  const auto tcp = testEndpoint(5555);
  const auto pub = testEndpoint(5556);
  const std::string ipc = "ipc:///tmp/blue";
  check(blue::validServerEndpoints(tcp, pub, true));
  check(!blue::validServerEndpoints(tcp, pub, false));
  check(!blue::validServerEndpoints(tcp, tcp, true));
  check(!blue::validServerEndpoints(tcp, ipc, true));
  check(!blue::validServerEndpoints(ipc, tcp, false));
  check(blue::validServerEndpoints(ipc, ipc + "-pub", false));
  check(!blue::validServerEndpoints(ipc, ipc + "-pub", true));
  for (const auto* invalid : {"tcp://*:5556", "tcp://0.0.0.0:5556", "tcp://127.0.0.1:0",
                              "tcp://127.0.0.1:65536", "tcp://127.0.0.1:5556x",
                              "tcp://127.0.0.1:05555", "tcp://127.0.0.1:*"}) {
    check(!blue::validServerEndpoints(tcp, invalid, true));
  }

  const CurveFixture keys;
  checkZap(keys);
  char secret[41]{};
  check(zmq_z85_encode(secret, keys.credentials.serverSecret.data(), 32));
  const std::string bytes = std::string(secret) + keys.clientPublic;
  blue::CurveCredentials parsed;
  check(readKeys(bytes, parsed));
  check(parsed.serverSecret == keys.credentials.serverSecret);
  check(parsed.clientPublic == keys.credentials.clientPublic);
  check(!readKeys("", parsed));
  check(parsed.serverSecret == blue::CurveKey{} && parsed.clientPublic == blue::CurveKey{});
  check(!readKeys(bytes.substr(0, 79), parsed));
  check(!readKeys(bytes + "\n", parsed));
  check(!readKeys(bytes + "\x1a", parsed));
  for (size_t offset : {0, 40}) {
    for (char invalid : {'\0', ' ', '~', '\x7f'}) {
      check(!readKeys(std::string(bytes).replace(offset, 1, 1, invalid), parsed));
    }
    check(!readKeys(std::string(bytes).replace(offset, 40, 40, '0'), parsed));
    check(!readKeys(std::string(bytes).replace(offset, 5, "#####"), parsed));
  }
}
