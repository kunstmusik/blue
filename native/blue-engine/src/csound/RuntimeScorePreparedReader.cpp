#include "RuntimeScorePreparedReader.h"
#include "CsoundLoader.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <string>
#include <string_view>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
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
  if (!instance || !CsoundLoader::scoreHostApi()) return {};
  if (!path) return {nullptr, RuntimeScoreReaderIssue::INVALID_BINDING};
  auto *cs = reinterpret_cast<::CSOUND *>(instance);
  if (!cs->SndfileOpen || !cs->SndfileRead || !cs->SndfileClose) return {};
  SFLIB_INFO info{};
  const auto close = [cs](void *file) { cs->SndfileClose(cs, file); };
  std::unique_ptr<void, decltype(close)> file(cs->SndfileOpen(cs, path, kSndfileRead, &info), close);
  if (!file) return {nullptr, RuntimeScoreReaderIssue::UNREADABLE};
  if (info.samplerate <= 0 ||
      (info.samplerate != sampleRate && arithmetic == RuntimeScoreReaderMath::IntegerOnly) ||
      (info.channels != 1 && info.channels != 2) || info.frames <= 0 ||
      info.frames > std::numeric_limits<int32_t>::max()) return {};
  if (static_cast<uint64_t>(info.frames) > maxSamples / info.channels) {
    return {nullptr, RuntimeScoreReaderIssue::CAPACITY};
  }
  auto reader = std::make_unique<RuntimeScorePreparedReader>();
  reader->channels = info.channels;
  reader->sourceRate = info.samplerate;
  reader->arithmetic = arithmetic;
  if (!reader->entry(0, sampleRate)) return {};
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
  if (!CsoundLoader::scoreHostApi() || !CsoundLoader::csoundSetOpenSoundFileCallback ||
      !CsoundLoader::csoundSetSndfileCallbacks || !CsoundLoader::csoundGetHostData ||
      !CsoundLoader::csoundGetSpout) return RuntimeScoreReaderMath::IntegerOnly;

  RuntimeScorePreparedReader probe{2, sourceRate, RuntimeScoreReaderMath::IntegerOnly, {}};
  probe.samples.reserve(frames * 2);
  for (uint32_t index = 0; index < frames * 2; ++index) {
    const auto sample = static_cast<int32_t>((index * index * 521 + index * 29) % 29381) - 14690;
    probe.samples.push_back(sample / 32768.0);
  }
  struct ProbeInput {
    const RuntimeScorePreparedReader &pcm;
    size_t position = 0;
  } input{probe};

  // Feed stock diskin2 decoded PCM without exchanging descriptors between C runtimes.
  std::unique_ptr<csound::CSOUND, csound::csoundDestroy_t> stock(
      CsoundLoader::csoundCreate(&input, nullptr), CsoundLoader::csoundDestroy);
  if (!stock) return RuntimeScoreReaderMath::IntegerOnly;
  auto *cs = stock.get();
  // The Csound 7.0 setter installs no-op stubs for omitted callbacks.
  SNDFILE_CALLBACKS callbacks{};
  callbacks.SndfileClose = [](::CSOUND *, void *) -> int32_t { return 0; };
  callbacks.SndfileSeek = [](::CSOUND *, void *file, int64_t offset, int32_t whence) -> int64_t {
    if (!file) return -1;
    auto &source = *static_cast<ProbeInput *>(file);
    if (whence != SEEK_SET || offset < 0 ||
        static_cast<uint64_t>(offset) > source.pcm.samples.size() / source.pcm.channels) return -1;
    source.position = static_cast<size_t>(offset) * source.pcm.channels;
    return offset;
  };
  callbacks.SndfileReadSamples = [](::CSOUND *, void *file, cs_float *output, int64_t count) -> int64_t {
    if (!file || !output || count <= 0) return 0;
    auto &source = *static_cast<ProbeInput *>(file);
    const auto &samples = source.pcm.samples;
    const auto size = std::min<uint64_t>(count, samples.size() - source.position);
    std::copy_n(samples.data() + source.position, size, output);
    source.position += size;
    return static_cast<int64_t>(size);
  };
  CsoundLoader::csoundSetSndfileCallbacks(cs, &callbacks);
  CsoundLoader::csoundSetOpenSoundFileCallback(cs,
      [](csound::CSOUND *instance, const char *name, int32_t mode, void *info) -> void * {
        if (!name || std::string_view(name) != "reader.wav" || mode != kSndfileRead || !info) return nullptr;
        auto *source = static_cast<ProbeInput *>(CsoundLoader::csoundGetHostData(instance));
        if (!source) return nullptr;
        constexpr int32_t pcm16Wave = 0x010002; // libsndfile's WAV | PCM_16.
        *static_cast<SFLIB_INFO *>(info) = {
          static_cast<long>(source->pcm.samples.size() / source->pcm.channels),
          static_cast<int32_t>(source->pcm.sourceRate), static_cast<int32_t>(source->pcm.channels), pcm16Wave
        };
        source->position = 0;
        return source;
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
  if (CsoundLoader::csoundGetKsmps(cs) != quantum || CsoundLoader::csoundGetChannels(cs, 0) != 2 ||
      CsoundLoader::csoundGetSr(cs) != projectRate) return RuntimeScoreReaderMath::IntegerOnly;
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
