#pragma once

#include "CsoundTypes.h"

#include <cmath>
#include <limits>
#include <memory>
#include <optional>
#include <vector>

namespace blue {

enum class RuntimeScoreReaderMath { IntegerOnly, Fused, Uncontracted, Reassociated, Contracted };

struct RuntimeScorePreparedReader {
  static constexpr int64_t frameUnits = int64_t{1} << 28;

  struct Cursor {
    int64_t position;
    int64_t increment;
  };

  uint32_t channels = 0;
  uint32_t sourceRate = 0;
  RuntimeScoreReaderMath arithmetic = RuntimeScoreReaderMath::IntegerOnly;
  std::vector<double> samples;

  std::optional<Cursor> entry(double seconds, double sampleRate) const noexcept {
    if (!(sampleRate >= 8000 && sampleRate <= 384000)) return std::nullopt;
    const double ratio = sourceRate / sampleRate;
    const double outputFrames = seconds * sampleRate;
    const double sourceFrames = outputFrames * ratio;
    if (!(std::abs(sourceFrames) < std::numeric_limits<int32_t>::max())) return std::nullopt;
    const Cursor cursor{std::llround(sourceFrames * frameUnits), std::llround(ratio * frameUnits)};
    if (arithmetic == RuntimeScoreReaderMath::IntegerOnly &&
        (cursor.increment != frameUnits || cursor.position % frameUnits != 0)) return std::nullopt;
    return cursor;
  }
  void read(Cursor &cursor, bool wrap, double scale, double *left, double *right,
            uint32_t begin, uint32_t end, uint32_t block) const noexcept;
};

struct RuntimeScoreReaderLoad {
  std::unique_ptr<const RuntimeScorePreparedReader> reader;
  RuntimeScoreReaderIssue issue = RuntimeScoreReaderIssue::UNSUPPORTED;
};

RuntimeScoreReaderLoad prepareRuntimeScoreReader(
    csound::CSOUND *cs, const char *path, double sampleRate, size_t maxSamples, RuntimeScoreReaderMath arithmetic);
RuntimeScoreReaderMath qualifyRuntimeScoreReaderMath();

} // namespace blue
