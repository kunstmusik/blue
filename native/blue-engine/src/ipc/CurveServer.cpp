#include "CurveServer.h"

#include <algorithm>
#include <charconv>
#include <cstring>
#include <zmq.h>

namespace blue {
namespace {

constexpr std::string_view domain = "blue-engine";

template<typename T>
void wipe(T& buffer) {
    volatile auto* ptr = buffer.data();
    for (size_t i = 0; i < buffer.size(); ++i) ptr[i] = 0;
}

bool decodeKey(const char* text, CurveKey& key) {
    if (!std::all_of(text, text + 40, [](char c) { return c >= 33 && c <= 126; })) return false;
    std::array<char, 41> encoded{};
    std::memcpy(encoded.data(), text, 40);
    // Round-trip to reject invalid characters, embedded NULs and overflowing
    // groups even on libzmq versions with permissive Z85 decoders.
    const bool valid = zmq_z85_decode(key.data(), encoded.data()) &&
                       zmq_z85_encode(encoded.data(), key.data(), key.size()) &&
                       std::memcmp(encoded.data(), text, 40) == 0 && key != CurveKey{};
    wipe(encoded);
    return valid;
}

bool configureSocket(void* socket, const CurveKey& secret) {
    const int enabled = 1;
    return zmq_setsockopt(socket, ZMQ_CURVE_SERVER, &enabled, sizeof(enabled)) == 0 &&
           zmq_setsockopt(socket, ZMQ_CURVE_SECRETKEY, secret.data(), secret.size()) == 0 &&
           zmq_setsockopt(socket, ZMQ_ZAP_DOMAIN, domain.data(), domain.size()) == 0;
}

bool loopback(std::string_view endpoint) {
    constexpr std::string_view prefix = "tcp://127.0.0.1:";
    int port;
    return endpoint.substr(0, prefix.size()) == prefix && parsePort(endpoint.substr(prefix.size()), port);
}

}  // namespace

CurveCredentials::~CurveCredentials() {
    wipe(serverSecret);
}

bool readCurveCredentials(std::istream& input, CurveCredentials& credentials) {
    std::array<char, 81> bytes{};
    input.read(bytes.data(), bytes.size());
    const bool valid = input.gcount() == 80 && input.eof() && !input.bad() &&
                       decodeKey(bytes.data(), credentials.serverSecret) &&
                       decodeKey(bytes.data() + 40, credentials.clientPublic);
    wipe(bytes);
    if (!valid) {
        wipe(credentials.serverSecret);
        credentials.clientPublic = {};
    }
    return valid;
}

bool parsePort(std::string_view text, int& port) {
    if (text.empty() || text.front() == '0') return false;
    const auto end = text.data() + text.size();
    const auto result = std::from_chars(text.data(), end, port);
    return result.ec == std::errc{} && result.ptr == end && port > 0 && port <= 65535;
}

bool validServerEndpoints(std::string_view control, std::string_view pub, bool curve) {
    if (control == pub) return false;
    if (curve) return loopback(control) && loopback(pub);
    return control.size() > 6 && control.substr(0, 6) == "ipc://" &&
           pub.size() > 6 && pub.substr(0, 6) == "ipc://";
}

CurveServer::~CurveServer() {
    if (zap_) zmq_close(zap_);
}

bool CurveServer::configure(void* context, void* control, void* pub,
                            const CurveCredentials& credentials) {
    if (!zmq_has("curve") || zap_ || credentials.serverSecret == CurveKey{} ||
        credentials.clientPublic == CurveKey{}) return false;
    clientPublic_ = credentials.clientPublic;
    zap_ = zmq_socket(context, ZMQ_REP);
    const int linger = 0;
    return zap_ && zmq_setsockopt(zap_, ZMQ_LINGER, &linger, sizeof(linger)) == 0 &&
           zmq_bind(zap_, "inproc://zeromq.zap.01") == 0 &&
           configureSocket(control, credentials.serverSecret) &&
           configureSocket(pub, credentials.serverSecret);
}

bool CurveServer::answer() {
    // RFC 27 (https://rfc.zeromq.org/spec/27/). Only libzmq can submit
    // requests on this context. The credential is a binary CURVE public key.
    std::array<std::array<char, 256>, 7> buffers{};
    std::array<std::string_view, 7> frames;
    for (size_t i = 0; i < frames.size(); ++i) {
        auto& buffer = buffers[i];
        const int size = zmq_recv(zap_, buffer.data(), buffer.size(), ZMQ_DONTWAIT);
        if (size < 0 || static_cast<size_t>(size) > buffer.size()) return false;
        frames[i] = {buffer.data(), static_cast<size_t>(size)};
        int more = 0;
        size_t len = sizeof(more);
        if (zmq_getsockopt(zap_, ZMQ_RCVMORE, &more, &len) != 0 || len != sizeof(more) ||
            (more != 0) != (i + 1 < frames.size())) return false;
    }
    const bool allowed = frames[0] == "1.0" && frames[2] == domain && frames[5] == "CURVE" &&
                         frames[6].size() == clientPublic_.size() &&
                         std::memcmp(frames[6].data(), clientPublic_.data(), clientPublic_.size()) == 0;
    const std::array<std::string_view, 6> reply{
        "1.0", frames[1], allowed ? "200" : "400", allowed ? "OK" : "Denied",
        allowed ? "owner" : "", ""};
    for (size_t i = 0; i < reply.size(); ++i) {
        const int flags = ZMQ_DONTWAIT | (i + 1 < reply.size() ? ZMQ_SNDMORE : 0);
        if (zmq_send(zap_, reply[i].data(), reply[i].size(), flags) < 0) return false;
    }
    return true;
}

}  // namespace blue
