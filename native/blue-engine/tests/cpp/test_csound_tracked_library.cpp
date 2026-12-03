#include "csound/CsoundTypes.h"

#if defined(_WIN32)
#define TRACKED_TEST_EXPORT __declspec(dllexport)
#else
#define TRACKED_TEST_EXPORT __attribute__((visibility("default")))
#endif

using namespace blue::csound;

extern "C" {

TRACKED_TEST_EXPORT int csoundGetVersion() { return 7000; }

// The probe resolves these entry points but calls only version and discovery.
// Keep the rest as symbol-only fixtures so no test can accidentally use them.
#define CORE_SYMBOL(name) TRACKED_TEST_EXPORT void name() {}
CORE_SYMBOL(csoundInitialize)
CORE_SYMBOL(csoundCreate)
CORE_SYMBOL(csoundDestroy)
CORE_SYMBOL(csoundReset)
CORE_SYMBOL(csoundSetOption)
CORE_SYMBOL(csoundCompileOrc)
CORE_SYMBOL(csoundCompile)
CORE_SYMBOL(csoundStart)
CORE_SYMBOL(csoundPerformKsmps)
CORE_SYMBOL(csoundEventString)
CORE_SYMBOL(csoundGetModule)
CORE_SYMBOL(csoundSetRTAudioModule)
CORE_SYMBOL(csoundSetMIDIModule)
CORE_SYMBOL(csoundGetAudioDevList)
CORE_SYMBOL(csoundGetMIDIDevList)
CORE_SYMBOL(csoundRunUtility)
CORE_SYMBOL(csoundListUtilities)
CORE_SYMBOL(csoundDeleteUtilityList)
CORE_SYMBOL(csoundCreateMessageBuffer)
CORE_SYMBOL(csoundGetFirstMessage)
CORE_SYMBOL(csoundPopFirstMessage)
CORE_SYMBOL(csoundGetMessageCnt)
CORE_SYMBOL(csoundDestroyMessageBuffer)
CORE_SYMBOL(csoundGetSr)
CORE_SYMBOL(csoundGetKsmps)
CORE_SYMBOL(csoundGetChannelPtr)
CORE_SYMBOL(csoundListChannels)
CORE_SYMBOL(csoundDeleteChannelList)
CORE_SYMBOL(csoundGetControlChannel)
CORE_SYMBOL(csoundSetControlChannel)
#undef CORE_SYMBOL

#if BLUE_TRACKED_TEST_PROFILE != 0
TRACKED_TEST_EXPORT int32_t csoundGetTrackedEventInfo(uint32_t infoSize,
                                                      TrackedEventInfo *info) {
  if (infoSize != sizeof(*info)) {
    return -1;
  }
  *info = {1, sizeof(TrackedEventInfo), sizeof(TrackedActivation),
           sizeof(TrackedTriggerResult), 8, 8, 0x7, 4096, 1998, 0};
#if BLUE_TRACKED_TEST_PROFILE == 3
  info->abiVersion = 2;
#elif BLUE_TRACKED_TEST_PROFILE == 4
  info->triggerResultSize = 32;
#elif BLUE_TRACKED_TEST_PROFILE == 5
  info->calculationBytes = 4;
#elif BLUE_TRACKED_TEST_PROFILE == 6
  info->capabilities = 0x3;
#endif
  return 0;
}

TRACKED_TEST_EXPORT int32_t csoundPrepareTrackedEvents(CSOUND *, uint32_t) {
  return 0;
}
TRACKED_TEST_EXPORT int32_t csoundDispatchTrackedEvent(CSOUND *, uint64_t,
                                                      const double *, uint32_t) {
  return 0;
}
TRACKED_TEST_EXPORT int32_t csoundGetTrackedTrigger(CSOUND *, uint64_t,
                                                    TrackedTriggerResult *) {
  return 0;
}
TRACKED_TEST_EXPORT int32_t csoundGetTrackedActivation(CSOUND *,
    const TrackedActivation *, uint32_t *) { return 0; }
TRACKED_TEST_EXPORT int32_t csoundReleaseTrackedActivation(CSOUND *,
    const TrackedActivation *, uint32_t *) { return 0; }
#if BLUE_TRACKED_TEST_PROFILE != 2
TRACKED_TEST_EXPORT int32_t csoundAcknowledgeTrackedEvent(CSOUND *, uint64_t) {
  return 0;
}
#endif
#endif

} // extern "C"
