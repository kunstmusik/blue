#pragma once

#include <functional>
#include <optional>

namespace blue {

// An empty result means shutdown prevented entry into Csound. Only an
// actual compiler call consumes a program or can change registrations.
using LiveSourceCompiler = std::function<std::optional<int>(const char *)>;

} // namespace blue
