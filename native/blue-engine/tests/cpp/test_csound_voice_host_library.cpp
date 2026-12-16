#include "csound/CsoundTypes.h"

#if defined(_WIN32)
#define PROBE_TEST_EXPORT __declspec(dllexport)
#else
#define PROBE_TEST_EXPORT __attribute__((visibility("default")))
#endif

using namespace blue::csound;

extern "C" {

PROBE_TEST_EXPORT int csoundGetVersion() {
  switch (BLUE_VOICE_HOST_TEST_PROFILE) {
  case 4: return 7010;
  case 5: return 7011;
  case 6: return 7020;
  case 7: return 7030;
  default: return 7000;
  }
}

// The probe calls only the version and numeric-size queries.
// Keep the rest as symbol-only fixtures so no test can accidentally use them.
#define CORE_SYMBOL(name) PROBE_TEST_EXPORT void name() {}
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

#if BLUE_VOICE_HOST_TEST_PROFILE > 0
PROBE_TEST_EXPORT int csoundGetSizeOfCsFloat() {
  return BLUE_VOICE_HOST_TEST_PROFILE == 3 ? 4 : 8;
}
PROBE_TEST_EXPORT int csoundGetSizeOfCsDouble() { return 8; }
PROBE_TEST_EXPORT void csoundErrCnt() {}
PROBE_TEST_EXPORT void csoundGetChannels() {}
PROBE_TEST_EXPORT void csoundEvent() {}
PROBE_TEST_EXPORT void csoundGetParams() {}
PROBE_TEST_EXPORT void csoundGetInstrNumber() {}
PROBE_TEST_EXPORT void csoundAppendOpcode() {}
PROBE_TEST_EXPORT void csoundGetHostData() {}
#if BLUE_VOICE_HOST_TEST_PROFILE != 2
PROBE_TEST_EXPORT void csoundSetHostData() {}
#endif
#endif
} // extern "C"
