// SPDX-License-Identifier: MIT
#include "engine/AudioThreadScheduling.h"
#include "csound/CsoundLoader.h"
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <thread>

#if defined(__APPLE__)
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <pthread.h>
#elif defined(_WIN32)
#include <windows.h>
#elif defined(__linux__)
#include <pthread.h>
#include <sched.h>
#include <sys/resource.h>
#endif
#include <csound.h>

namespace {
using Instance = blue::csound::CSOUND;
using blue::AudioThreadScheduling;
OPARMS params{};
uint32_t channels = 2, inputChannels = 1;
const char *backend = "auhal";
int driver, dummy;
void *output = &driver, *input = nullptr;
bool dummyOpened = false;

void check(bool ok, const char *label) {
  if (!ok) {
    std::fprintf(stderr, "Failed: %s\n", label);
    std::exit(1);
  }
}

void skipped(const char *label, double rate = 48000, bool enabled = true) {
  AudioThreadScheduling scheduling(nullptr, rate, enabled);
  check(scheduling.blockFrames() == 0, label);
}

// Exercise the real platform policy on a disposable performer. A runner can
// deny the OS request. The device clock and cleanup are still deterministic.
void playback(uint32_t frames, bool explicitStop = true) {
  std::thread performer([=] {
#if defined(__APPLE__)
    auto period = [] {
      thread_time_constraint_policy_data_t policy{};
      mach_msg_type_number_t size = THREAD_TIME_CONSTRAINT_POLICY_COUNT;
      boolean_t defaultPolicy = false;
      const auto status = thread_policy_get(pthread_mach_thread_np(pthread_self()),
          THREAD_TIME_CONSTRAINT_POLICY, reinterpret_cast<thread_policy_t>(&policy),
          &size, &defaultPolicy);
      check(status == KERN_SUCCESS, "read Mach policy");
      return defaultPolicy ? 0u : policy.period;
    };
    const auto original = period();
#elif defined(_WIN32)
    const int original = GetThreadPriority(GetCurrentThread());
#elif defined(__linux__)
    const int original = sched_getscheduler(0);
    const int niceValue = getpriority(PRIO_PROCESS, 0);
#endif
    {
      AudioThreadScheduling scheduling(nullptr, 48000, true);
      check(scheduling.blockFrames() == frames, "normalized device block");
#if defined(__APPLE__)
      mach_timebase_info_data_t scale{};
      mach_timebase_info(&scale);
      const auto ticks = static_cast<uint32_t>(1e9 * frames / 48000 * scale.denom / scale.numer);
      const auto actual = period();
      check(actual == original || actual == ticks, "Mach period or fallback");
#elif defined(__linux__)
      if (original == SCHED_OTHER && sched_getscheduler(0) != original) {
        sched_param request{};
        check(sched_getscheduler(0) == SCHED_RR && sched_getparam(0, &request) == 0 &&
              request.sched_priority == sched_get_priority_min(SCHED_RR), "low round-robin priority");
      }
#endif
      if (explicitStop) {
        scheduling.restore();
        scheduling.restore();
      }
    }
#if defined(__APPLE__)
    check(period() == original, "Mach policy restored");
#elif defined(_WIN32)
    check(GetThreadPriority(GetCurrentThread()) == original, "Windows priority restored");
#elif defined(__linux__)
    check(sched_getscheduler(0) == original && getpriority(PRIO_PROCESS, 0) == niceValue,
          "Linux scheduling restored");
#endif
  });
  performer.join();
}
} // namespace

// Device-free substitutes for Csound's optional runtime bindings.
namespace blue {
decltype(CsoundLoader::csoundGetParams) CsoundLoader::csoundGetParams =
    [](Instance *) -> const void * { return &params; };
decltype(CsoundLoader::csoundGetChannels) CsoundLoader::csoundGetChannels =
    [](Instance *, int32_t in) { return in ? inputChannels : channels; };
decltype(CsoundLoader::csoundGetRtPlayUserData) CsoundLoader::csoundGetRtPlayUserData =
    [](Instance *) { return &output; };
decltype(CsoundLoader::csoundGetRtRecordUserData) CsoundLoader::csoundGetRtRecordUserData =
    [](Instance *) { return &input; };
decltype(CsoundLoader::csoundQueryGlobalVariable) CsoundLoader::csoundQueryGlobalVariable =
    [](Instance *, const char *key) -> void * {
      if (!std::strcmp(key, "_RTAUDIO")) return const_cast<char *>(backend);
      if (!std::strcmp(key, "__rtaudio_null_state") && dummyOpened) return &dummy;
      return nullptr;
    };
} // namespace blue

int main() {
  params.sfwrite = 1;
  params.outbufsamps = 512;
  params.inbufsamps = 128;
  skipped("explicitly disabled", 48000, false);
  for (auto name : {"null", "Null", "NULL", ""}) {
    backend = name;
    skipped("null backend");
  }
  backend = nullptr;
  skipped("no module");
  backend = "auhal";
  output = nullptr;
  skipped("disk output");
  output = &driver;
  dummyOpened = true;
  skipped("missing module fallback");
  dummyOpened = false;
  auto getOutput = blue::CsoundLoader::csoundGetRtPlayUserData;
  blue::CsoundLoader::csoundGetRtPlayUserData = nullptr;
  skipped("missing optional binding");
  blue::CsoundLoader::csoundGetRtPlayUserData = getOutput;
  params.sfwrite = 0;
  skipped("disabled output");
  params.sfwrite = 1;
  params.numThreads = 2;
  skipped("parallel Csound");
  params.numThreads = 1;
  params.realtime = 1;
  skipped("Csound real-time mode");
  params.realtime = 0;
  channels = 0;
  skipped("no channels");
  channels = 3;
  skipped("fractional frames");
  channels = 2;
  skipped("zero rate", 0);
  skipped("nonfinite rate", std::numeric_limits<double>::quiet_NaN());
  for (auto name : {"auhal", "pa_cb", "pa_bl", "jack", "alsa", "pipewire",
                    "pulse", "wasapi", "winmm", "custom-driver"}) {
    backend = name;
    playback(256);
  }
  params.sfread = 1;
  params.outbufsamps = 1024;
  playback(512); // file source, physical output
  input = &driver;
  playback(512, false); // duplex, automatic cleanup
  output = nullptr;
  params.sfwrite = 0;
  playback(128);
  dummyOpened = true;
  skipped("dummy capture");
  dummyOpened = false;
  input = nullptr;
  skipped("file input with -n");
}
