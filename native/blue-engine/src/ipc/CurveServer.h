#pragma once

#include <array>
#include <cstdint>
#include <istream>
#include <string_view>

namespace blue {

using CurveKey = std::array<uint8_t, 32>;

struct CurveCredentials {
    CurveCredentials() = default;
    CurveCredentials(const CurveCredentials&) = delete;
    CurveCredentials& operator=(const CurveCredentials&) = delete;
    ~CurveCredentials();

    CurveKey serverSecret{};
    CurveKey clientPublic{};
};

bool readCurveCredentials(std::istream& input, CurveCredentials& credentials);
bool parsePort(std::string_view text, int& port);
bool validServerEndpoints(std::string_view control, std::string_view pub, bool curve);

// The handler owns this socket on the same thread and context as REP and PUB.
// Keep it bound for the entire lifetime of both network listeners.
class CurveServer {
public:
    CurveServer() = default;
    CurveServer(const CurveServer&) = delete;
    CurveServer& operator=(const CurveServer&) = delete;
    ~CurveServer();

    bool configure(void* context, void* control, void* pub, const CurveCredentials& credentials);
    void* socket() const { return zap_; }
    bool answer();

private:
    void* zap_ = nullptr;
    CurveKey clientPublic_{};
};

}  // namespace blue
