#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <string>
#include <vector>

namespace blue {

inline constexpr size_t SharedPrivateMaxDefinitions = 64;
inline constexpr size_t SharedPrivateMaxOccurrences = 128;
inline constexpr size_t SharedPrivateMaxControls = 64;
inline constexpr size_t SharedPrivateMaxControlPoints = 1024;
inline constexpr size_t SharedPrivateMaxBodyBytes = 256 * 1024;

enum class SharedPrivateCurve : uint8_t { Linear, Exponential, Step };

struct SharedPrivatePoint { double phase = 0, value = 0; };
struct SharedPrivateControl {
    uint64_t id = 0;
    double value = 0;
    SharedPrivateCurve curve = SharedPrivateCurve::Linear;
    std::vector<SharedPrivatePoint> points;
};
struct SharedPrivateDefinition {
    uint32_t routeTarget = 0;
    uint16_t controlCount = 0;
    std::string body;
};
struct SharedPrivateOccurrence {
    uint16_t definition = 0;
    uint64_t owner = 0;
    double originSeconds = 0, spanSeconds = 0;
    std::vector<SharedPrivateControl> controls;
};
struct SharedPrivateEventBinding {
    uint64_t clipInstance = 0, event = 0;
    uint16_t occurrence = 0;
};
inline constexpr size_t SharedPrivateMaxValues = 8192;
struct SharedPrivateValue {
    uint64_t owner = 0, control = 0;
    double value = 0;
    // Present for an explicit automation edit, including an empty replacement
    // curve to disable automation. Missing for manual scalar updates.
    std::optional<SharedPrivateControl> replacement;
};

struct SharedPrivateBundle {
    std::vector<SharedPrivateDefinition> definitions;
    std::vector<SharedPrivateOccurrence> occurrences;
    std::vector<SharedPrivateEventBinding> events;
};

} // namespace blue
