// SPDX-License-Identifier: GPL-3.0-or-later
// Standalone diagnostic dylib. Build it separately from Blue and load it only
// into the fixture's own unsigned/ad-hoc blue-engine process.
#include <AudioToolbox/AudioToolbox.h>
#include <CoreAudio/CoreAudio.h>
#include <dlfcn.h>
#include <limits.h>
#include <math.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

enum { maxRows = 65536, maxFrames = 2097152 + 16384, maxOverloads = 4096 };

typedef struct {
  uint64_t frame, host, enter, stockExit, exit;
  uint32_t frames, sampleOffset;
  int32_t status;
  uint32_t flags;
} Row;

typedef struct {
  char magic[8];
  uint32_t device, sampleRate, deviceBufferFrames, safetyFrames, latencyFrames;
  uint32_t rows, frames, overloads, dropped, complete;
} Header;

_Static_assert(sizeof(Header) == 48, "File header layout");
_Static_assert(sizeof(Row) == 56, "Callback row layout");
_Static_assert(ATOMIC_INT_LOCK_FREE == 2 && ATOMIC_LLONG_LOCK_FREE == 2 &&
                   ATOMIC_LONG_LOCK_FREE == 2, "Recorder counters must be lock-free");

typedef struct {
  Row rows[maxRows];
  _Atomic(uint64_t) overloads[maxOverloads];
  float pcm[maxFrames * 2];
} Capture;

static Capture *capture;
static AudioUnit unit;
static AURenderCallbackStruct stock;
static Header header;
static char path[PATH_MAX];
static atomic_uint overloadCount, lost;
static atomic_flag rendering = ATOMIC_FLAG_INIT;
static const AudioObjectPropertyAddress overloadAddress = {
    kAudioDeviceProcessorOverload, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};

static OSStatus overload(AudioObjectID device, UInt32 count,
                         const AudioObjectPropertyAddress addresses[], void *context) {
  (void)device;
  (void)count;
  (void)addresses;
  (void)context;
  const unsigned index = atomic_fetch_add_explicit(&overloadCount, 1, memory_order_relaxed);
  if (index < maxOverloads)
    atomic_store_explicit(&capture->overloads[index], AudioGetCurrentHostTime(), memory_order_release);
  else
    atomic_fetch_add_explicit(&lost, 1, memory_order_relaxed);
  return noErr;
}

static bool copyAudio(const AudioBufferList *data, UInt32 frames, float *dest) {
  if (!data) return false;
  if (!data->mNumberBuffers) return false;
  const AudioBuffer *left = &data->mBuffers[0];
  if (data->mNumberBuffers == 1 && left->mNumberChannels == 2 && left->mData &&
      left->mDataByteSize == frames * 2 * sizeof(float)) {
    memcpy(dest, left->mData, left->mDataByteSize);
    return true;
  }
  if (data->mNumberBuffers != 2) return false;
  const AudioBuffer *right = &data->mBuffers[1];
  if (!left->mData || !right->mData || left->mNumberChannels != 1 || right->mNumberChannels != 1 ||
      left->mDataByteSize != frames * sizeof(float) || right->mDataByteSize != left->mDataByteSize)
    return false;
  for (UInt32 i = 0; i < frames; ++i) {
    dest[2 * i] = ((const float *)left->mData)[i];
    dest[2 * i + 1] = ((const float *)right->mData)[i];
  }
  return true;
}

static OSStatus render(void *context, AudioUnitRenderActionFlags *flags, const AudioTimeStamp *time,
                       UInt32 bus, UInt32 frames, AudioBufferList *data) {
  (void)context;
  const uint64_t enter = AudioGetCurrentHostTime();
  const OSStatus status = stock.inputProc(stock.inputProcRefCon, flags, time, bus, frames, data);
  const uint64_t stockExit = AudioGetCurrentHostTime();
  if (atomic_flag_test_and_set_explicit(&rendering, memory_order_acquire)) {
    atomic_fetch_add_explicit(&lost, 1, memory_order_relaxed);
    return status;
  }
  if (header.rows < maxRows && frames > 0 && frames <= maxFrames - header.frames && time &&
      (time->mFlags & kAudioTimeStampSampleHostTimeValid) == kAudioTimeStampSampleHostTimeValid &&
      time->mSampleTime >= 0 && time->mSampleTime < 0x1p53 &&
      floor(time->mSampleTime) == time->mSampleTime &&
      copyAudio(data, frames, capture->pcm + header.frames * 2)) {
    Row *row = &capture->rows[header.rows++];
    *row = (Row){(uint64_t)time->mSampleTime, time->mHostTime, enter, stockExit, 0, frames,
                 header.frames, status, flags ? *flags : 0};
    header.frames += frames;
    row->exit = AudioGetCurrentHostTime();
  } else {
    atomic_fetch_add_explicit(&lost, 1, memory_order_relaxed);
  }
  atomic_flag_clear_explicit(&rendering, memory_order_release);
  return status;
}

static bool outputProperty(AudioDeviceID device, AudioObjectPropertySelector selector, void *value,
                           UInt32 length) {
  AudioObjectPropertyAddress address = {
      selector, kAudioDevicePropertyScopeOutput, kAudioObjectPropertyElementMain};
  return AudioObjectGetPropertyData(device, &address, 0, NULL, &length, value) == noErr;
}

static OSStatus setProperty(AudioUnit candidate, AudioUnitPropertyID property, AudioUnitScope scope,
                            AudioUnitElement bus, const void *value, UInt32 length) {
  const char *destination = getenv("BLUE_COREAUDIO_FIXTURE_CAPTURE_PATH");
  if (!capture && destination && destination[0] == '/' && strlen(destination) < sizeof(path) &&
      strcmp(getprogname(), "blue-engine") == 0 &&
      property == kAudioUnitProperty_SetRenderCallback && scope == kAudioUnitScope_Input &&
      bus == 0 && length == sizeof(stock)) {
    Dl_info provider;
    const AURenderCallbackStruct *callback = value;
    AudioComponentDescription component;
    AudioStreamBasicDescription format;
    AudioDeviceID device = 0;
    UInt32 size = sizeof(device);
    if (!callback || !callback->inputProc || dladdr((const void *)callback->inputProc, &provider) == 0 ||
        !provider.dli_fname || !strrchr(provider.dli_fname, '/') ||
        strcmp(strrchr(provider.dli_fname, '/') + 1, "librtauhal.dylib") != 0 ||
        AudioComponentGetDescription(AudioComponentInstanceGetComponent(candidate), &component) != noErr ||
        component.componentSubType != kAudioUnitSubType_HALOutput ||
        AudioUnitGetProperty(candidate, kAudioOutputUnitProperty_CurrentDevice, kAudioUnitScope_Global,
                             0, &device, &size) != noErr)
      return AudioUnitSetProperty(candidate, property, scope, bus, value, length);

    size = sizeof(format);
    Float64 nominal = 0;
    UInt32 transport = 0;
    AudioObjectPropertyAddress transportAddress = {
        kAudioDevicePropertyTransportType, kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyElementMain};
    UInt32 transportSize = sizeof(transport);
    if (AudioUnitGetProperty(candidate, kAudioUnitProperty_StreamFormat, scope, bus, &format, &size) != noErr ||
        format.mFormatID != kAudioFormatLinearPCM || !(format.mFormatFlags & kAudioFormatFlagIsFloat) ||
        format.mFormatFlags & kAudioFormatFlagIsBigEndian || format.mBitsPerChannel != 32 ||
        format.mChannelsPerFrame != 2 ||
        (format.mSampleRate != 44100 && format.mSampleRate != 48000) ||
        AudioObjectGetPropertyData(device, &transportAddress, 0, NULL, &transportSize, &transport) != noErr ||
        transport != kAudioDeviceTransportTypeBuiltIn ||
        !outputProperty(device, kAudioDevicePropertyNominalSampleRate, &nominal, sizeof(nominal)) ||
        nominal != format.mSampleRate ||
        !outputProperty(device, kAudioDevicePropertyBufferFrameSize, &header.deviceBufferFrames,
                        sizeof(header.deviceBufferFrames)) ||
        !outputProperty(device, kAudioDevicePropertySafetyOffset, &header.safetyFrames,
                        sizeof(header.safetyFrames)) ||
        !outputProperty(device, kAudioDevicePropertyLatency, &header.latencyFrames,
                        sizeof(header.latencyFrames))) {
      fprintf(stderr, "Blue CoreAudio fixture observer: built-in stereo 44.1 or 48 kHz output could not be verified\n");
      return AudioUnitSetProperty(candidate, property, scope, bus, value, length);
    }

    void *pages = mmap(NULL, sizeof(Capture), PROT_READ | PROT_WRITE, MAP_ANON | MAP_PRIVATE, -1, 0);
    if (pages == MAP_FAILED)
      return AudioUnitSetProperty(candidate, property, scope, bus, value, length);
    // Fault in the bounded recorder on the registering thread, before AudioUnit starts.
    for (size_t byte = 0; byte < sizeof(Capture); byte += (size_t)getpagesize())
      ((volatile char *)pages)[byte] = 0;
    capture = pages;
    for (size_t i = 0; i < maxOverloads; ++i) atomic_init(&capture->overloads[i], 0);
    header.device = device;
    header.sampleRate = (uint32_t)nominal;
    memcpy(header.magic, "BLUEAU01", 8);
    stock = *callback;
    strcpy(path, destination);
    const AURenderCallbackStruct observer = {render, NULL};
    if (AudioObjectAddPropertyListener(device, &overloadAddress, overload, NULL) == noErr) {
      const OSStatus result = AudioUnitSetProperty(candidate, property, scope, bus, &observer, sizeof(observer));
      if (result == noErr) {
        unit = candidate;
        return result;
      }
      AudioObjectRemovePropertyListener(device, &overloadAddress, overload, NULL);
    }
    // Keep the mapping valid for any outstanding notification, then use stock audio.
    fprintf(stderr, "Blue CoreAudio fixture observer: could not attach the output/overload callbacks\n");
  }
  return AudioUnitSetProperty(candidate, property, scope, bus, value, length);
}

static OSStatus stopUnit(AudioUnit candidate) {
  const OSStatus result = AudioOutputUnitStop(candidate);
  if (candidate == unit && result == noErr) {
    unit = NULL;
    header.complete = AudioObjectRemovePropertyListener(header.device, &overloadAddress, overload, NULL) == noErr;
    if (atomic_flag_test_and_set_explicit(&rendering, memory_order_acquire)) {
      fprintf(stderr, "Blue CoreAudio fixture observer: render still in progress after stop\n");
      return result;
    }
    header.dropped = atomic_load_explicit(&lost, memory_order_acquire);
    header.overloads = atomic_load_explicit(&overloadCount, memory_order_acquire);
    if (header.overloads > maxOverloads) header.overloads = maxOverloads;
    // On disk all clock values are ns on the CoreAudio host clock. The live
    // callback records host ticks and never does synchronous IO.
    for (unsigned i = 0; i < header.rows; ++i) {
      Row *row = &capture->rows[i];
      row->host = AudioConvertHostTimeToNanos(row->host);
      row->enter = AudioConvertHostTimeToNanos(row->enter);
      row->stockExit = AudioConvertHostTimeToNanos(row->stockExit);
      row->exit = AudioConvertHostTimeToNanos(row->exit);
    }
    uint64_t overloads[maxOverloads];
    for (unsigned i = 0; i < header.overloads; ++i) {
      const uint64_t ticks = atomic_load_explicit(&capture->overloads[i], memory_order_acquire);
      if (ticks == 0) header.complete = 0;
      overloads[i] = AudioConvertHostTimeToNanos(ticks);
    }
    FILE *trace = fopen(path, "wbx");
    if (!trace) {
      perror("Blue CoreAudio fixture observer");
    } else {
      const bool written =
          fwrite(&header, sizeof(header), 1, trace) == 1 &&
          fwrite(capture->rows, sizeof(Row), header.rows, trace) == header.rows &&
          fwrite(overloads, sizeof(uint64_t), header.overloads, trace) == header.overloads &&
          fwrite(capture->pcm, 2 * sizeof(float), header.frames, trace) == header.frames;
      const int closed = fclose(trace);
      if (!written || closed != 0)
        fprintf(stderr, "Blue CoreAudio fixture observer: incomplete capture %s\n", path);
    }
  }
  return result;
}

// dyld resolves calls from the observer itself to the unchanged API.
__attribute__((used, section("__DATA,__interpose")))
static const struct { const void *replacement, *original; } hooks[] = {
    {(const void *)setProperty, (const void *)AudioUnitSetProperty},
    {(const void *)stopUnit, (const void *)AudioOutputUnitStop},
};
