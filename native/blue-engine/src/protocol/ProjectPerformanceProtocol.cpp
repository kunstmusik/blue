#include "ProjectPerformanceProtocol.h"
#include "RuntimeScoreProtocol.h"

#include <cmath>
#include <cstring>
#include <limits>
#include <unordered_set>
#include <utility>

namespace blue {
namespace {

constexpr uint8_t version = 1;
constexpr size_t maxPayloadBytes = 16 * 1024 * 1024;
constexpr size_t maxDiagnosticBytes = 16 * 1024;
constexpr size_t maxRows = 4096;
constexpr size_t maxPfields = 4096;
constexpr int frameFlag = 1;
constexpr int tokenFlag = 2;

static_assert(sizeof(double) == 8 && std::numeric_limits<double>::is_iec559);

bool validIdentity(const ProjectPerformanceIdentity &identity) {
    return identity.session && identity.generation && identity.request;
}

bool validText(const std::string &text) {
    return text.find('\0') == std::string::npos && isValidUtf8(text);
}

class Reader {
public:
    explicit Reader(std::string_view bytes) : bytes(bytes) {}

    template <typename T> bool read(T &output) {
        if (bytes.size() < sizeof(T)) return false;
        uint64_t value = 0;
        for (size_t i = 0; i < sizeof(T); ++i)
            value |= static_cast<uint64_t>(static_cast<uint8_t>(bytes[i])) << (i * 8);
        bytes.remove_prefix(sizeof(T));
        output = static_cast<T>(value);
        return true;
    }

    bool number(double &output) {
        uint64_t bits;
        if (!read(bits)) return false;
        std::memcpy(&output, &bits, sizeof(output));
        return std::isfinite(output);
    }

    bool text(std::string &output) {
        uint32_t length;
        if (!read(length) || length > bytes.size()) return false;
        output.assign(bytes.substr(0, length));
        bytes.remove_prefix(length);
        return validText(output);
    }

    bool identity(ProjectPerformanceIdentity &identity) {
        uint8_t payloadVersion;
        return bytes.size() <= maxPayloadBytes && read(payloadVersion) && payloadVersion == version &&
               read(identity.session) && read(identity.generation) && read(identity.request) &&
               validIdentity(identity);
    }

    bool field(ProjectInputField &output) {
        uint8_t kind;
        if (!read(kind)) return false;
        if (kind == 0) return number(output.emplace<double>());
        if (kind == 1) return text(output.emplace<std::string>());
        return false;
    }

    size_t remaining() const { return bytes.size(); }

private:
    std::string_view bytes;
};

template <typename T> void appendLE(std::string &bytes, T value) {
    for (size_t i = 0; i < sizeof(T); ++i)
        bytes.push_back(static_cast<char>((value >> (i * 8)) & 0xff));
}

void appendIdentity(std::string &bytes, const ProjectPerformanceIdentity &identity) {
    appendLE(bytes, version);
    appendLE(bytes, identity.session);
    appendLE(bytes, identity.generation);
    appendLE(bytes, identity.request);
}

bool appendReceipt(std::string &bytes, const ProjectPerformanceReceipt &receipt) {
    const auto disposition = static_cast<uint8_t>(receipt.disposition);
    if (!validIdentity(receipt.identity) || (receipt.token && *receipt.token == 0) ||
        disposition > static_cast<uint8_t>(ProjectPerformanceDisposition::Evaluated))
        return false;
    const std::string_view diagnostic =
        receipt.diagnostic.size() <= maxDiagnosticBytes && validText(receipt.diagnostic)
            ? std::string_view(receipt.diagnostic)
            : "See Csound output for the diagnostic.";
    const auto flags = static_cast<uint8_t>((receipt.frame ? frameFlag : 0) |
                                            (receipt.token ? tokenFlag : 0));
    const size_t length = 31 + (receipt.frame ? 8 : 0) + (receipt.token ? 8 : 0) + diagnostic.size();
    if (length > maxPayloadBytes - bytes.size()) return false;
    appendIdentity(bytes, receipt.identity);
    appendLE(bytes, disposition);
    appendLE(bytes, flags);
    if (receipt.frame) appendLE(bytes, *receipt.frame);
    if (receipt.token) appendLE(bytes, *receipt.token);
    appendLE(bytes, static_cast<uint32_t>(diagnostic.size()));
    bytes.append(diagnostic);
    return true;
}

bool decodeIdentity(std::string_view bytes, ProjectPerformanceIdentity &identity, std::string &error) {
    ProjectPerformanceIdentity parsed;
    Reader reader(bytes);
    if (!reader.identity(parsed) || reader.remaining()) {
        error = "Invalid project performance identity or payload length";
        return false;
    }
    identity = parsed;
    error.clear();
    return true;
}

} // namespace

bool matchesProjectPerformanceSession(const ProjectPerformanceIdentity &identity,
                                      const ProjectPerformanceIdentity &expected) {
    return identity.session != 0 && identity.generation != 0 &&
           identity.session == expected.session && identity.generation == expected.generation;
}

bool matchesProjectPerformanceRequest(const ProjectPerformanceIdentity &identity,
                                      const ProjectPerformanceIdentity &expected) {
    return matchesProjectPerformanceSession(identity, expected) &&
           identity.request != 0 && identity.request == expected.request;
}

bool decodeProjectInputBatch(std::string_view bytes, ProjectInputBatch &request, std::string &error) {
    Reader reader(bytes);
    ProjectInputBatch parsed;
    uint16_t count;
    error = "Invalid project input batch identity, size or ownership";
    // A row has at least 28 fixed bytes, five for a tagged field, and two for
    // the p-field count. Prove that the count can fit before reserving storage.
    constexpr size_t minRowBytes = 35;
    if (!reader.identity(parsed.identity) || !reader.read(parsed.owner) || !parsed.owner ||
        !reader.read(parsed.epoch) || !reader.read(parsed.revision) || !reader.read(count) ||
        !count || count > maxRows || count > reader.remaining() / minRowBytes)
        return false;
    parsed.rows.reserve(count);
    std::unordered_set<uint64_t> tokens;
    tokens.reserve(count);
    for (uint16_t i = 0; i < count; ++i) {
        ProjectInputRow row;
        error = "Invalid or duplicate project input voice token";
        if (!reader.read(row.token) || !row.token || !tokens.insert(row.token).second) return false;
        error = "Invalid project input row timing or instrument";
        if (!reader.read(row.onsetFrames) || !reader.number(row.duration) ||
            !reader.read(row.target) || !reader.field(row.instrument))
            return false;
        if (const auto *instrument = std::get_if<double>(&row.instrument)) {
            if (*instrument <= 0 || !row.target) return false;
        } else if (std::get<std::string>(row.instrument).empty()) {
            return false;
        }
        error = "Invalid project input p-fields";
        uint16_t fields;
        if (!reader.read(fields) || fields > maxPfields || fields > reader.remaining() / 5)
            return false;
        row.pfields.reserve(fields);
        for (uint16_t j = 0; j < fields; ++j) {
            if (!reader.field(row.pfields.emplace_back())) return false;
        }
        parsed.rows.push_back(std::move(row));
    }
    if (reader.remaining()) {
        error = "Trailing project input batch bytes";
        return false;
    }
    request = std::move(parsed);
    error.clear();
    return true;
}

bool decodeProjectInputRelease(std::string_view bytes, ProjectInputRelease &request, std::string &error) {
    Reader reader(bytes);
    ProjectInputRelease parsed;
    uint64_t token;
    if (!reader.identity(parsed.identity) || !reader.read(parsed.owner) || !parsed.owner ||
        !reader.read(token) || reader.remaining()) {
        error = "Invalid project input release identity or payload length";
        return false;
    }
    if (token) parsed.token = token;
    request = parsed;
    error.clear();
    return true;
}

bool decodeProjectInputPanic(std::string_view bytes, ProjectPerformanceIdentity &identity,
                             std::string &error) {
    return decodeIdentity(bytes, identity, error);
}

bool decodeProjectInputRead(std::string_view bytes, ProjectPerformanceIdentity &identity,
                            std::string &error) {
    return decodeIdentity(bytes, identity, error);
}

bool decodeProjectEvaluate(std::string_view bytes, ProjectEvaluate &request, std::string &error) {
    Reader reader(bytes);
    ProjectEvaluate parsed;
    uint8_t language;
    error = "Invalid project evaluation identity or language";
    if (!reader.identity(parsed.identity) || !reader.read(language) ||
        language > static_cast<uint8_t>(ProjectEvaluateLanguage::Score))
        return false;
    error = "Invalid project evaluation UTF-8 text or payload length";
    if (!reader.text(parsed.text) || reader.remaining()) return false;
    parsed.language = static_cast<ProjectEvaluateLanguage>(language);
    request = std::move(parsed);
    error.clear();
    return true;
}

std::string encodeProjectPerformanceReceipt(const ProjectPerformanceReceipt &receipt) {
    std::string bytes;
    if (!appendReceipt(bytes, receipt)) return {};
    return bytes;
}

std::string encodeProjectPerformanceReceipts(const ProjectPerformanceIdentity &identity,
                                             const std::vector<ProjectPerformanceReceipt> &receipts) {
    if (!validIdentity(identity) || receipts.size() > maxRows) return {};
    std::string bytes;
    appendIdentity(bytes, identity);
    appendLE(bytes, static_cast<uint16_t>(receipts.size()));
    for (const auto &receipt : receipts) {
        if (!matchesProjectPerformanceSession(receipt.identity, identity) ||
            !appendReceipt(bytes, receipt))
            return {};
    }
    return bytes;
}

} // namespace blue
