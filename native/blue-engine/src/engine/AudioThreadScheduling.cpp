// SPDX-License-Identifier: MIT
#include "AudioThreadScheduling.h"
#include "../csound/CsoundLoader.h"

#include <cerrno>
#include <cmath>
#include <cstdio>
#include <string_view>

#if defined(__APPLE__)
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <pthread.h>
#elif defined(_WIN32)
#include <windows.h>
#include <avrt.h>
#elif defined(__linux__)
#include <pthread.h>
#include <sched.h>
#include <sys/resource.h>
#endif

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csound.h>
#endif

namespace blue {
namespace {
uint32_t deviceFrames(csound::CSOUND *instance) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (!CsoundLoader::csoundQueryGlobalVariable || !CsoundLoader::csoundGetParams ||
      !CsoundLoader::csoundGetChannels)
    return 0;

  const auto *name = static_cast<const char *>(
      CsoundLoader::csoundQueryGlobalVariable(instance, "_RTAUDIO"));
  const std::string_view backend = name ? name : "";
  // Csound can retain a missing plugin's name when opening the dummy timer.
  // Both dummy directions allocate the same per-instance global.
  if (backend.empty() || backend == "null" || backend == "Null" || backend == "NULL" ||
      CsoundLoader::csoundQueryGlobalVariable(instance, "__rtaudio_null_state"))
    return 0;

  const auto *params = static_cast<const OPARMS *>(CsoundLoader::csoundGetParams(instance));
  if (!params || params->realtime || params->numThreads > 1)
    return 0;

  // After csoundStart, stock device drivers populate their I/O slots. Flags
  // alone also match files, and a DAC name can remain configured with -n.
  // Prefer the output clock in duplex mode. Counts are interleaved samples.
  const auto *play = params->sfwrite && CsoundLoader::csoundGetRtPlayUserData
      ? CsoundLoader::csoundGetRtPlayUserData(instance) : nullptr;
  const bool input = !play || !*play;
  if (input) {
    const auto *record = params->sfread && CsoundLoader::csoundGetRtRecordUserData
        ? CsoundLoader::csoundGetRtRecordUserData(instance) : nullptr;
    if (!record || !*record)
      return 0;
  }
  const int samples = input ? params->inbufsamps : params->outbufsamps;
  const auto channels = CsoundLoader::csoundGetChannels(instance, input);
  if (samples > 0 && channels && samples % channels == 0)
    return samples / channels;
#else
  (void)instance;
#endif
  return 0;
}

#if defined(__APPLE__)
int priority() noexcept {
  thread_extended_info_data_t info{};
  mach_msg_type_number_t size = THREAD_EXTENDED_INFO_COUNT;
  const auto thread = pthread_mach_thread_np(pthread_self());
  return thread_info(thread, THREAD_EXTENDED_INFO, reinterpret_cast<thread_info_t>(&info),
                     &size) == KERN_SUCCESS ? info.pth_curpri : -1;
}
#endif
} // namespace

AudioThreadScheduling::AudioThreadScheduling(csound::CSOUND *instance, double sampleRate,
                                             bool enabled) noexcept {
  if (!enabled) {
    std::fputs("[ThreadPriority] perform thread elevation disabled\n", stderr);
    return;
  }
  if (!std::isfinite(sampleRate) || sampleRate <= 0)
    return;
  frames_ = deviceFrames(instance);
  if (!frames_)
    return;

#if defined(__APPLE__)
  mach_timebase_info_data_t scale{};
  if (mach_timebase_info(&scale) != KERN_SUCCESS || !scale.numer || !scale.denom)
    return;
  const double ticks = 1e9 * frames_ / sampleRate * scale.denom / scale.numer;
  if (ticks < 4 || ticks > UINT32_MAX)
    return;
  const auto period = static_cast<uint32_t>(ticks);
  // Csound's normalized software period may differ from the hardware grant.
  // The kernel can adjust this nominal computation allowance.
  thread_time_constraint_policy_data_t policy{period, period / 4, period, true};
  requestError_ = thread_policy_set(pthread_mach_thread_np(pthread_self()),
                                    THREAD_TIME_CONSTRAINT_POLICY,
                                    reinterpret_cast<thread_policy_t>(&policy),
                                    THREAD_TIME_CONSTRAINT_POLICY_COUNT);
  if (requestError_ != KERN_SUCCESS)
    handle_ = pthread_override_qos_class_start_np(pthread_self(), QOS_CLASS_USER_INTERACTIVE, 0);
  active_ = requestError_ == KERN_SUCCESS || handle_;
  priority_ = priority();
#elif defined(_WIN32)
  DWORD index = 0;
  handle_ = AvSetMmThreadCharacteristicsW(L"Pro Audio", &index);
  if (handle_) {
    // A rejected boost still leaves a valid registration to revert.
    active_ = true;
    if (!AvSetMmThreadPriority(handle_, AVRT_PRIORITY_HIGH))
      requestError_ = static_cast<int>(GetLastError());
  } else {
    requestError_ = static_cast<int>(GetLastError());
    priority_ = GetThreadPriority(GetCurrentThread());
    active_ = priority_ != THREAD_PRIORITY_ERROR_RETURN && priority_ < THREAD_PRIORITY_HIGHEST &&
              SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
  }
#elif defined(__linux__)
  int previous = 0;
  sched_param original{};
  if (pthread_getschedparam(pthread_self(), &previous, &original) != 0 || previous != SCHED_OTHER)
    return; // Preserve an inherited policy, including an existing RT priority.
  // Request the lowest RT priority so higher-priority device/server threads
  // can preempt us. Let the kernel enforce RLIMIT_RTPRIO and capabilities.
  sched_param param{};
  param.sched_priority = sched_get_priority_min(SCHED_RR);
  requestError_ = param.sched_priority < 0 ? errno :
      pthread_setschedparam(pthread_self(), SCHED_RR, &param);
  if (!requestError_) {
    active_ = true;
  } else {
    // Linux nice values are per-thread. Only change one we can restore.
    errno = 0;
    priority_ = getpriority(PRIO_PROCESS, 0);
    active_ = !errno && priority_ > -10 && setpriority(PRIO_PROCESS, 0, -10) == 0;
  }
#endif
  if (!active_)
    std::fprintf(stderr, "[ThreadPriority] audio scheduling unavailable (%d), keeping current policy\n",
                 requestError_);
}

void AudioThreadScheduling::restore() noexcept {
  if (!active_)
    return;
  active_ = false;
  // Defer diagnostic I/O until the processing loop and the restore attempt finish.
#if defined(__APPLE__)
  const int finalPriority = priority();
  thread_standard_policy_data_t standard{};
  const int status = handle_
      ? pthread_override_qos_class_end_np(static_cast<pthread_override_t>(handle_))
      : thread_policy_set(pthread_mach_thread_np(pthread_self()), THREAD_STANDARD_POLICY,
                          reinterpret_cast<thread_policy_t>(&standard), THREAD_STANDARD_POLICY_COUNT);
  std::fprintf(stderr, "[ThreadPriority] %s block=%u priorities=%d/%d request=%d restore=%d\n",
               handle_ ? "QoS fallback" : "Mach time constraint", frames_, priority_,
               finalPriority, requestError_, status);
#elif defined(_WIN32)
  const bool restored = handle_ ? AvRevertMmThreadCharacteristics(handle_)
                                : SetThreadPriority(GetCurrentThread(), priority_);
  const auto status = restored ? ERROR_SUCCESS : GetLastError();
  std::fprintf(stderr, "[ThreadPriority] %s block=%u request=%d restore=%lu\n",
               handle_ ? "MMCSS Pro Audio" : "thread priority fallback", frames_,
               requestError_, static_cast<unsigned long>(status));
#elif defined(__linux__)
  sched_param standard{};
  const int status = requestError_ ? (setpriority(PRIO_PROCESS, 0, priority_) == 0 ? 0 : errno)
                                   : pthread_setschedparam(pthread_self(), SCHED_OTHER, &standard);
  std::fprintf(stderr, "[ThreadPriority] %s block=%u request=%d restore=%d\n",
               requestError_ ? "nice fallback" : "SCHED_RR", frames_, requestError_, status);
#endif
}
} // namespace blue
