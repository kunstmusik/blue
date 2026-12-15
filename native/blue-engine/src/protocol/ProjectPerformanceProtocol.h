#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>
#include <variant>
#include <vector>

namespace blue {

// Payloads start with version u8 (1) and session, generation, request (u64 LE).
// Batch adds owner, epoch, revision (u64 LE), row count u16 LE, and packed rows.
// A row has token and onsetFrames (u64 LE), duration (f64 LE), target (u32 LE),
// a tagged instrument field, a p-field count (u16 LE), and tagged p-fields.
// A field holds tag u8 (0 = f64 LE, 1 = length-prefixed UTF-8). All text uses a
// u32 LE byte count. Release adds owner and token (u64 LE, token 0 means all of
// the owner's voices); Panic and Read are fence only. Evaluate adds language
// u8 followed by original text. A receipt adds disposition u8, flags u8, frame
// and token (u64 LE) when flagged, and diagnostic text. Read replies append a
// receipt count u16 LE and concatenated receipts to the read request fence.
struct ProjectPerformanceIdentity {
    uint64_t session{};
    uint64_t generation{};
    uint64_t request{};
};

using ProjectInputField = std::variant<double, std::string>;

struct ProjectInputRow {
    uint64_t token{};
    uint64_t onsetFrames{};
    double duration{};
    // Zero is only allowed for a named instrument to be resolved by the host.
    uint32_t target{};
    ProjectInputField instrument;
    std::vector<ProjectInputField> pfields;
};

struct ProjectInputBatch {
    ProjectPerformanceIdentity identity;
    uint64_t owner{};
    uint64_t epoch{};
    uint64_t revision{};
    std::vector<ProjectInputRow> rows;
};

struct ProjectInputRelease {
    ProjectPerformanceIdentity identity;
    uint64_t owner{};
    std::optional<uint64_t> token;
};

enum class ProjectEvaluateLanguage : uint8_t { Orchestra, Score };

struct ProjectEvaluate {
    ProjectPerformanceIdentity identity;
    ProjectEvaluateLanguage language{};
    std::string text;
};

enum class ProjectPerformanceDisposition : uint8_t {
    Rejected,
    Admitted,
    Cancelled,
    Started,
    Released,
    Finished,
    RuntimeFailure,
    Submitted,
    Evaluated,
};

struct ProjectPerformanceReceipt {
    ProjectPerformanceIdentity identity;
    ProjectPerformanceDisposition disposition{};
    std::optional<uint64_t> frame;
    std::optional<uint64_t> token;
    std::string diagnostic;
};

bool matchesProjectPerformanceSession(const ProjectPerformanceIdentity &identity,
                                      const ProjectPerformanceIdentity &expected);
bool matchesProjectPerformanceRequest(const ProjectPerformanceIdentity &identity,
                                      const ProjectPerformanceIdentity &expected);

bool decodeProjectInputBatch(std::string_view bytes, ProjectInputBatch &request, std::string &error);
bool decodeProjectInputRelease(std::string_view bytes, ProjectInputRelease &request, std::string &error);
bool decodeProjectInputPanic(std::string_view bytes, ProjectPerformanceIdentity &identity,
                             std::string &error);
bool decodeProjectInputRead(std::string_view bytes, ProjectPerformanceIdentity &identity,
                            std::string &error);
bool decodeProjectEvaluate(std::string_view bytes, ProjectEvaluate &request, std::string &error);

// Empty output denotes an unrepresentable receipt envelope. Malformed
// diagnostic text is replaced with a reference to the full Csound output.
std::string encodeProjectPerformanceReceipt(const ProjectPerformanceReceipt &receipt);
std::string encodeProjectPerformanceReceipts(const ProjectPerformanceIdentity &identity,
                                             const std::vector<ProjectPerformanceReceipt> &receipts);

} // namespace blue
