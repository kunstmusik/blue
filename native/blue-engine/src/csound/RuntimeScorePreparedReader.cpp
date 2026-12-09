#include "RuntimeScorePreparedReader.h"
#include "CsoundLoader.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <string>
#include <string_view>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
#ifdef _WIN32
#include <io.h>
#endif
#endif

namespace blue {

namespace {

#ifdef BLUE_CSOUND_OPCODE_SDK
constexpr int32_t kSndfileRead = 0x10; // libsndfile's SFM_READ.
#endif

int64_t positiveRemainder(int64_t number, int64_t length) noexcept {
  const auto remainder = number % length;
  return remainder < 0 ? remainder + length : remainder;
}

double multiplyAdd(double a, double b, double accumulator, bool fused) noexcept {
  if (fused) return std::fma(a, b, accumulator);
  const volatile double product = a * b;
  return product + accumulator;
}

std::array<double, 4> interpolateWeights(double fraction, RuntimeScoreReaderMath arithmetic,
                                         bool fused) noexcept {
  // Four Lagrange basis polynomials at the integer nodes -1, 0, 1, 2.
  // Choose the operation rounding measured by the stock impulse comparison.
  constexpr double oneSixth = 1.0 / 6.0;
  const bool reassociated = arithmetic == RuntimeScoreReaderMath::Fused ||
      arithmetic == RuntimeScoreReaderMath::Reassociated;
  const double sixth = reassociated ? multiplyAdd(fraction * oneSixth, fraction, -oneSixth, fused)
                                 : multiplyAdd(fraction, fraction, -1.0, false) * oneSixth;
  const double half = 0.5 * fraction;
  const double triple = 3.0 * sixth;
  const double center = multiplyAdd(fraction, triple - fraction, 1.0, fused);
  return {fraction * ((half - 0.5) - sixth), center,
          fraction * ((half + 0.5) - triple), fraction * sixth};
}

} // namespace

void RuntimeScorePreparedReader::read(Cursor &cursor, bool wrap, double scale, double *left, double *right,
                                     uint32_t begin, uint32_t end, uint32_t block) const noexcept {
  std::fill_n(left, block, 0.0);
  std::fill_n(right, block, 0.0);
  const auto frames = static_cast<int64_t>(samples.size() / channels);
  const auto period = frames * frameUnits;
  if (wrap) cursor.position = positiveRemainder(cursor.position, period);
  const bool fused = arithmetic == RuntimeScoreReaderMath::Fused || arithmetic == RuntimeScoreReaderMath::Contracted;
  for (uint32_t i = begin; i < end; ++i) {
    if (!wrap && cursor.position >= period + frameUnits) break;
    const auto fraction = positiveRemainder(cursor.position, frameUnits);
    const auto center = (cursor.position - fraction) / frameUnits;
    if (fraction == 0) {
      if (center >= 0 && center < frames) {
        const auto index = static_cast<size_t>(center) * channels;
        left[i] = (0.0 + samples[index]) * scale;
        if (channels == 2) right[i] = (0.0 + samples[index + 1]) * scale;
      }
    } else {
      const auto weights = interpolateWeights(static_cast<double>(fraction) / frameUnits, arithmetic, fused);
      double leftValue = 0;
      double rightValue = 0;
      for (size_t tap = 0; tap < weights.size(); ++tap) {
        auto frame = center - 1 + static_cast<int64_t>(tap);
        if (wrap && (frame < 0 || frame >= frames)) frame = positiveRemainder(frame, frames);
        if (frame < 0 || frame >= frames) continue;
        const auto index = static_cast<size_t>(frame) * channels;
        leftValue = multiplyAdd(weights[tap], samples[index], leftValue, fused);
        if (channels == 2) rightValue = multiplyAdd(weights[tap], samples[index + 1], rightValue, fused);
      }
      left[i] = leftValue * scale;
      right[i] = rightValue * scale;
    }
    cursor.position += cursor.increment;
    if (wrap && cursor.position >= period) cursor.position %= period;
  }
}

RuntimeScoreReaderLoad prepareRuntimeScoreReader(
    csound::CSOUND *instance, const char *path, double sampleRate, size_t maxSamples, RuntimeScoreReaderMath arithmetic) {
#ifdef BLUE_CSOUND_OPCODE_SDK
  auto *cs = reinterpret_cast<::CSOUND *>(instance);
  if (!cs || !cs->SndfileOpen || !cs->SndfileRead || !cs->SndfileClose) return {};
  SFLIB_INFO info{};
  const auto close = [cs](void *file) { cs->SndfileClose(cs, file); };
  std::unique_ptr<void, decltype(close)> file(cs->SndfileOpen(cs, path, kSndfileRead, &info), close);
  if (!file) return {nullptr, RuntimeScoreReaderIssue::UNREADABLE};
  if (!(sampleRate >= 8000 && sampleRate <= 384000) || info.samplerate < 8000 || info.samplerate > 384000 ||
      (info.samplerate != sampleRate && arithmetic == RuntimeScoreReaderMath::IntegerOnly) ||
      (info.channels != 1 && info.channels != 2) || info.frames <= 0) return {};
  if (static_cast<uint64_t>(info.frames) > maxSamples / info.channels) {
    return {nullptr, RuntimeScoreReaderIssue::CAPACITY};
  }
  auto reader = std::make_unique<RuntimeScorePreparedReader>();
  reader->channels = info.channels;
  reader->sourceRate = info.samplerate;
  reader->arithmetic = arithmetic;
  reader->samples.resize(static_cast<size_t>(info.frames) * info.channels);
  if (cs->SndfileRead(cs, file.get(), reader->samples.data(), info.frames) != info.frames) {
    return {nullptr, RuntimeScoreReaderIssue::UNREADABLE};
  }
  if (!std::all_of(reader->samples.begin(), reader->samples.end(), [](double value) { return std::isfinite(value); })) {
    return {nullptr, RuntimeScoreReaderIssue::NON_FINITE};
  }
  return {std::move(reader)};
#else
  (void)instance;
  (void)path;
  (void)sampleRate;
  (void)maxSamples;
  (void)arithmetic;
  return {};
#endif
}

RuntimeScoreReaderMath qualifyRuntimeScoreReaderMath() {
#ifdef BLUE_CSOUND_OPCODE_SDK
  constexpr uint32_t sourceRate = 48000, projectRate = 44100, frames = 97, quantum = 64, blocks = 2;
  const double startSeconds = 37.375 / sourceRate;
  std::error_code error;
  const auto tmp = std::filesystem::temp_directory_path(error);
  if (error) return RuntimeScoreReaderMath::IntegerOnly;
  const auto key = std::chrono::steady_clock::now().time_since_epoch().count();
  const auto name = "blue-stock-reader-" + std::to_string(key);
  auto directory = tmp / name;
  for (unsigned retry = 1; !std::filesystem::create_directory(directory, error); ++retry) {
    if (retry == 8 || (error && error != std::errc::file_exists)) return RuntimeScoreReaderMath::IntegerOnly;
    directory = tmp / (name + "-" + std::to_string(retry));
  }
  struct Cleanup {
    const std::filesystem::path &directory;
    ~Cleanup() {
      std::error_code error;
      std::filesystem::remove_all(directory, error);
    }
  } cleanup{directory};

  const auto file = directory / "reader.wav";
  RuntimeScorePreparedReader probe{2, sourceRate, RuntimeScoreReaderMath::IntegerOnly, {}};
  {
    std::ofstream out(file, std::ios::binary);
    const auto write = [&](uint32_t value, int bytes) {
      for (int i = 0; i < bytes; ++i) out.put(static_cast<char>((value >> (8 * i)) & 255u));
    };
    out.write("RIFF", 4);
    write(36 + frames * 4, 4);
    out.write("WAVEfmt ", 8);
    for (const auto value : {16u, 1u | 2u << 16, sourceRate, sourceRate * 4, 4u | 16u << 16}) write(value, 4);
    out.write("data", 4);
    write(frames * 4, 4);
    for (uint32_t index = 0; index < frames * 2; ++index) {
      const auto sample = static_cast<int32_t>((index * index * 521 + index * 29) % 29381) - 14690;
      write(static_cast<uint16_t>(sample), 2);
      probe.samples.push_back(sample / 32768.0);
    }
    out.close();
    if (!out) return RuntimeScoreReaderMath::IntegerOnly;
  }

  if (!CsoundLoader::csoundSetOpenSoundFileCallback || !CsoundLoader::csoundGetHostData)
    return RuntimeScoreReaderMath::IntegerOnly;

  // Stock diskin2 can use the descriptor without reopening a Unicode or long
  // temporary-directory path through its narrow filename API on Windows.
  std::unique_ptr<std::FILE, decltype(&std::fclose)> input(
#ifdef _WIN32
      _wfopen(file.c_str(), L"rb"), std::fclose);
#else
      std::fopen(file.c_str(), "rb"), std::fclose);
#endif
  if (!input) return RuntimeScoreReaderMath::IntegerOnly;
  std::unique_ptr<csound::CSOUND, csound::csoundDestroy_t> stock(
      CsoundLoader::csoundCreate(input.get(), nullptr), CsoundLoader::csoundDestroy);
  if (!stock) return RuntimeScoreReaderMath::IntegerOnly;
  auto *cs = stock.get();
  CsoundLoader::csoundSetOpenSoundFileCallback(cs,
      [](csound::CSOUND *instance, const char *name, int32_t mode, void *info) -> void * {
        if (!name || std::string_view(name) != "reader.wav" || mode != kSndfileRead) return nullptr;
        auto *sdk = reinterpret_cast<::CSOUND *>(instance);
        auto *file = static_cast<std::FILE *>(CsoundLoader::csoundGetHostData(instance));
        if (!file || !sdk->SndfileOpenFd) return nullptr;
#ifdef _WIN32
        const int fd = _fileno(file);
#else
        const int fd = fileno(file);
#endif
        return fd >= 0 ? sdk->SndfileOpenFd(sdk, fd, mode, static_cast<SFLIB_INFO *>(info), 0) : nullptr;
      });
  if (CsoundLoader::csoundSetMessageStringCallback) {
    CsoundLoader::csoundSetMessageStringCallback(cs, [](csound::CSOUND *, int, const char *) {});
  }
  const std::string orchestra = "sr = 44100\nksmps = 64\nnchnls = 2\n0dbfs = 1\n"
      "instr 1\n  aL, aR diskin2 \"reader.wav\", 1, p4, 1\n  outs aL, aR\nendin\n";
  if (CsoundLoader::csoundSetOption(cs, "-n -d -m0") != 0 ||
      CsoundLoader::csoundCompileOrc(cs, orchestra.c_str(), 0) != 0 || CsoundLoader::csoundStart(cs) != 0) {
    return RuntimeScoreReaderMath::IntegerOnly;
  }
  const double note[]{1, 0, 1, startSeconds};
  CsoundLoader::csoundEvent(cs, 0, note, 4, 0);
  std::array<double, blocks * quantum * 2> reference{};
  for (size_t block = 0; block < blocks; ++block) {
    if (CsoundLoader::csoundPerformKsmps(cs) != 0) return RuntimeScoreReaderMath::IntegerOnly;
    const auto *stockBlock = CsoundLoader::csoundGetSpout(cs);
    if (!stockBlock) return RuntimeScoreReaderMath::IntegerOnly;
    std::copy_n(stockBlock, quantum * 2, reference.begin() + block * quantum * 2);
  }
  RuntimeScoreReaderMath selected = RuntimeScoreReaderMath::IntegerOnly;
  std::array<double, quantum> left{}, right{};
  for (const auto arithmetic : {RuntimeScoreReaderMath::Fused, RuntimeScoreReaderMath::Uncontracted,
                               RuntimeScoreReaderMath::Reassociated, RuntimeScoreReaderMath::Contracted}) {
    probe.arithmetic = arithmetic;
    auto cursor = probe.entry(startSeconds, projectRate);
    if (!cursor) continue;
    bool matches = true;
    for (size_t block = 0; block < blocks && matches; ++block) {
      probe.read(*cursor, true, 1.0, left.data(), right.data(), 0, quantum, quantum);
      for (size_t frame = 0; frame < quantum && matches; ++frame) {
        const auto index = (block * quantum + frame) * 2;
        matches = reference[index] == left[frame] && reference[index + 1] == right[frame];
      }
    }
    if (matches) {
      if (selected != RuntimeScoreReaderMath::IntegerOnly) return RuntimeScoreReaderMath::IntegerOnly;
      selected = arithmetic;
    }
  }
  return selected;
#else
  return RuntimeScoreReaderMath::IntegerOnly;
#endif
}

} // namespace blue
