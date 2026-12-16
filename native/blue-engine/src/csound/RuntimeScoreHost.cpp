#include "RuntimeScoreHost.h"
#include "CsoundLoader.h"
#include "RuntimeScorePreparedReader.h"
#include "StockOrchestraRevision.h"
#include <algorithm>
#include <array>
#include <atomic>
#include <charconv>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <iterator>
#include <limits>
#include <memory>
#include <string_view>
#include <vector>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
#include <version.h>
#endif

namespace blue {
#ifdef BLUE_CSOUND_OPCODE_SDK
namespace {
using Instance = csound::CSOUND;
using Clock = std::chrono::steady_clock;
constexpr uint32_t pending = 4, sounding = 1, releasing = 2, finished = 3,
                   initFailed = 4;
constexpr std::string_view header = ";@blue-score-host-v1";
constexpr std::string_view clipsDeclaration = ";@blue-score-clips-v2";
constexpr std::string_view clipTargetsDeclaration = ";@blue-clip-targets";
constexpr std::string_view sharedDeclaration = ";@blue-score-shared-v1";
constexpr std::string_view sharedStockDeclaration = ";@blue-score-shared-stock-v1";
constexpr std::string_view sharedAutomationDeclaration = ";@blue-shared-automation-targets";
constexpr std::string_view sharedPreparedDeclaration = "\n;@blue-shared-prepared-readers";
constexpr std::string_view namedInputDeclaration = "\n;@blue-project-performance-targets";
constexpr std::string_view begin = ";@blue-score-voice ";
constexpr std::string_view end = ";@blue-score-end";
constexpr char releaseName[] = "BlueScoreControl_v1";
constexpr char beginCode[] = R"(
iBlueScoreTarget = p1
iBlueScoreClock = p2
blueScoreInstance:Instr = getinstance()
kBlueScoreTail = (isreleasing:B(blueScoreInstance) ? 1 : 0)
p1, p2, iBlueScoreSlot blueScoreBind iBlueScoreTarget, iBlueScoreClock, kBlueScoreTail
)";
constexpr char endCode[] =
    "p1, p2 blueScoreReady iBlueScoreSlot, iBlueScoreTarget, iBlueScoreClock\n";
constexpr double slotDivisor = 8192; // Exact binary fractions for 4096 slots.
std::string privateName(uint32_t target) {
  return "BlueScoreVoice_v1_" + std::to_string(target);
}

constexpr char releaseCode[] = R"(
instr BlueScoreControl_v1
  voice:Instr, present:i blueScoreControl p4, p5, p6
  if present == 1 then
    turnoff(voice)
  endif
endin
)";

struct Record {
  uint64_t trigger = 0, generation = 0;
  double p1 = 0, p2 = 0, dispatchP1 = 0, audibleDuration = 0;
  uint32_t outcome = pending, state = sounding;
  int32_t errorsAtInit = -1;
  const RuntimeScorePreparedReader *reader = nullptr;
  INSDS *instance =
      nullptr; // Valid only between this opcode's init and deinit.
  double leaseP1 = 0;
  bool owned = false;
  const RuntimeScorePrivateVoice *privateVoice = nullptr;
  double privateSeconds = 0;
  uint64_t privateStartFrame = 0;
  uint32_t privateBank = 0, privateAddress = 0;
};

struct Host {
  std::atomic<bool> qualified{true};
  size_t registeredOpcodes = 0;
  bool clips = false;
  bool shared = false;
  bool sharedStock = false;
  bool preparedReaders = false;
  std::unique_ptr<StockOrchestraRevision> orchestra;
  std::optional<RuntimeScoreReaderMath> readerArithmetic;
  Record *armedClip = nullptr;
  Record *boundShared = nullptr;
  struct Target {
    uint32_t authored;
    int32_t compiled = 0;
    bool automation = false;
    bool preparedReader = false;
  };
  std::vector<Target> targets;
  struct NamedTarget {
    std::string name;
    int32_t compiled = 0;
  };
  std::vector<NamedTarget> namedTargets;
  std::vector<Record> records;
  std::vector<double> packet; // Reused after each synchronous csoundEvent copy.
  std::vector<uint32_t> free, submitted, freeOwned, submittedOwned;
  size_t scoreRecords = 0;
  uint64_t epoch = 0, lastId = 0;
  uint32_t recent = 0;
  int32_t releaseInstrument = 0;
  bool profileInit = false;
  Clock::time_point firstInit{};
  size_t receipts = 0;
  int64_t initNs = -1;
  Record *lookup(uint64_t id) {
    if (!id || records.empty())
      return nullptr;
    if (recent < scoreRecords && records[recent].trigger == id)
      return &records[recent];
    const auto end = records.begin() + scoreRecords;
    const auto it = std::find_if(
        records.begin(), end,
        [id](const Record &record) { return record.trigger == id; });
    if (it == end)
      return nullptr;
    recent = static_cast<uint32_t>(it - records.begin());
    return &*it;
  }
  Record *lookup(const csound::ScoreActivation &handle) {
    if (handle.epoch != epoch || handle.slot >= records.size())
      return nullptr;
    auto &record = records[handle.slot];
    if (!record.trigger || record.generation != handle.generation)
      return nullptr;
    recent = handle.slot;
    return &record;
  }
};

Host *host(Instance *cs) {
  return static_cast<Host *>(CsoundLoader::csoundGetHostData(cs));
}

// Explicit opcode operands and the SDK's public instance reference are the
// only data exchanged with Csound. The registry belongs to one performance.
struct Bind {
  OPDS h;
  double *p1, *p2, *slot, *target, *clock, *tail;
  Record *record;
  uint64_t epoch;
};
struct Ready {
  OPDS h;
  double *p1, *p2, *slot, *target, *clock;
};
struct Control {
  OPDS h;
  INSTANCEREF *ref;
  double *present, *slot, *generation, *release;
};

int32_t bindNote(Instance *cs, void *data) {
  auto &op = *static_cast<Bind *>(data);
  op.record = nullptr;
  *op.slot = -1;
  auto *owner = host(cs);
  const double target = *op.target;
  const double slot = (target - std::trunc(target)) * slotDivisor - 1;
  if (!owner || !(slot >= 0 && slot < owner->records.size()) ||
      std::trunc(slot) != slot)
    return -1;
  auto &record = owner->records[static_cast<size_t>(slot)];
  if (!record.trigger || record.outcome != pending || record.instance ||
      record.dispatchP1 != target)
    return -1;
  if (owner->profileInit && owner->firstInit == Clock::time_point{})
    owner->firstInit = Clock::now();
  record.errorsAtInit = CsoundLoader::csoundErrCnt(cs);
  record.instance = op.h.insdshead;
  op.record = &record;
  op.epoch = owner->epoch;
  *op.p1 = record.p1;
  *op.p2 = record.p2;
  *op.slot = slot;
  return 0;
}
int32_t performNote(Instance *cs, void *data) {
  auto &op = *static_cast<Bind *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    *op.p1 = op.record->p1;
    *op.p2 = op.record->p2;
    if (*op.tail != 0)
      op.record->state = releasing;
  }
  return 0;
}
int32_t endNote(Instance *cs, void *data) {
  auto &op = *static_cast<Bind *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    op.record->instance = nullptr;
    op.record->state = finished;
    op.record = nullptr;
  }
  return 0;
}
int32_t restoreFields(Instance *, void *data) {
  auto &op = *static_cast<Ready *>(data);
  *op.p1 = *op.target;
  *op.p2 = *op.clock; // Csound computes the finite deadline after init.
  return 0;
}
int32_t readyNote(Instance *cs, void *data) {
  auto &op = *static_cast<Ready *>(data);
  auto *owner = host(cs);
  const double slot = *op.slot;
  if (owner && slot >= 0 && slot < owner->records.size() && std::trunc(slot) == slot) {
    auto &record = owner->records[static_cast<size_t>(slot)];
    if (record.instance == op.h.insdshead) record.outcome = 1;
  }
  return restoreFields(cs, data);
}
// The performance thread queues arm, the ordinary Csound note, then its
// receipt. Only the first matching instrument initialization in that interval
// belongs to Blue.
struct ClipVoice {
  OPDS h;
  double *target;
  Record *record;
  uint64_t epoch;
};

Record *bindOriginalVoice(Instance *cs, OPDS &head, double target) {
  auto *owner = host(cs);
  if (!owner || !owner->armedClip || owner->armedClip->dispatchP1 != target) return nullptr;
  auto *record = owner->armedClip;
  owner->armedClip = nullptr;
  record->instance = head.insdshead;
  record->errorsAtInit = CsoundLoader::csoundErrCnt(cs);
  record->outcome = 1;
  return record;
}

int32_t bindClip(Instance *cs, void *data) {
  auto &op = *static_cast<ClipVoice *>(data);
  op.record = bindOriginalVoice(cs, op.h, *op.target);
  if (op.record) op.epoch = host(cs)->epoch;
  return 0;
}
int32_t performClip(Instance *cs, void *data) {
  auto &op = *static_cast<ClipVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch &&
      GetReleaseFlag(&op))
    op.record->state = releasing;
  return 0;
}
int32_t endClip(Instance *cs, void *data) {
  auto &op = *static_cast<ClipVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    op.record->state = finished;
    op.record->instance = nullptr;
  }
  op.record = nullptr;
  return 0;
}

struct SharedVoice {
  OPDS h;
  double *p2, *p3, *target, *clock, *scheduledDuration;
  Record *record;
  uint64_t epoch;
};
struct SharedTime {
  OPDS h;
  double *p2, *p3, *clock, *scheduledDuration;
};
int32_t bindShared(Instance *cs, void *data) {
  auto &op = *static_cast<SharedVoice *>(data);
  op.record = bindOriginalVoice(cs, op.h, *op.target);
  if (auto *owner = host(cs)) {
    owner->boundShared = op.record;
    if (op.record) op.epoch = owner->epoch;
  }
  *op.p2 = op.record ? op.record->p2 : *op.clock;
  *op.p3 = op.record ? op.record->audibleDuration : *op.scheduledDuration;
  return 0;
}
int32_t performShared(Instance *cs, void *data) {
  auto &op = *static_cast<SharedVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    *op.p2 = op.record->p2;
    *op.p3 = op.record->audibleDuration;
    if (GetReleaseFlag(&op)) op.record->state = releasing;
  }
  return 0;
}
int32_t endShared(Instance *cs, void *data) {
  auto &op = *static_cast<SharedVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    op.record->state = finished;
    op.record->instance = nullptr;
  }
  op.record = nullptr;
  return 0;
}
int32_t restoreSharedTime(Instance *, void *data) {
  auto &op = *static_cast<SharedTime *>(data);
  *op.p2 = *op.clock;
  *op.p3 = *op.scheduledDuration;
  return 0;
}

struct OrchestraVoice {
  OPDS h;
  double *p1, *p2, *p3, *target, *clock, *scheduledDuration;
  Record *record;
  uint64_t epoch;
};
struct MachineControl {
  OPDS h;
  double *output, *index;
  Record *record;
  uint64_t epoch;
  size_t slot;
};

int32_t machineControl(Instance *cs, void *data) {
  auto &op = *static_cast<MachineControl *>(data);
  const auto *owner = host(cs);
  if (!owner || owner->epoch != op.epoch || !op.record ||
      op.record->instance != op.h.insdshead || !op.record->privateVoice) return -1;
  const auto frame = reinterpret_cast<CSOUND *>(cs)->GetCurrentTimeSamples(reinterpret_cast<CSOUND *>(cs));
  const auto elapsed = std::max(0.0, static_cast<double>(frame) - op.record->privateStartFrame) /
      CsoundLoader::csoundGetSr(cs);
  *op.output = op.record->privateVoice->valueAt(op.slot, op.record->privateSeconds + elapsed);
  return 0;
}

int32_t bindMachineControl(Instance *cs, void *data) {
  auto &op = *static_cast<MachineControl *>(data);
  auto *owner = host(cs);
  auto *record = owner ? owner->boundShared : nullptr;
  if (!record || record->instance != op.h.insdshead || !record->privateVoice) return -1;
  if (!op.index || !std::isfinite(*op.index) || *op.index < 0 ||
      *op.index >= record->privateVoice->occurrence.controls.size() ||
      *op.index != std::trunc(*op.index)) return -1;
  op.record = record;
  op.epoch = owner->epoch;
  op.slot = static_cast<size_t>(*op.index);
  return machineControl(cs, data);
}

struct OrchestraTime {
  OPDS h;
  double *p1, *p2, *p3, *target, *clock, *scheduledDuration;
};
int32_t bindOrchestra(Instance *cs, void *data) {
  auto &op = *static_cast<OrchestraVoice *>(data);
  auto *owner = host(cs);
  op.record = bindOriginalVoice(cs, op.h, *op.target);
  if (!owner || !owner->orchestra || !op.record) return -1;
  owner->boundShared = op.record;
  op.epoch = owner->epoch;
  if (op.record->privateVoice)
    op.record->privateStartFrame = static_cast<uint64_t>(reinterpret_cast<CSOUND *>(cs)->GetCurrentTimeSamples(reinterpret_cast<CSOUND *>(cs)));
  *op.p1 = op.record->p1;
  *op.p2 = op.record->p2;
  *op.p3 = op.record->audibleDuration;
  return 0;
}
int32_t performOrchestra(Instance *cs, void *data) {
  auto &op = *static_cast<OrchestraVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    *op.p1 = op.record->p1;
    *op.p2 = op.record->p2;
    *op.p3 = op.record->audibleDuration;
    if (GetReleaseFlag(&op)) op.record->state = releasing;
  }
  return 0;
}
int32_t endOrchestra(Instance *cs, void *data) {
  auto &op = *static_cast<OrchestraVoice *>(data);
  if (op.record && host(cs) && host(cs)->epoch == op.epoch) {
    op.record->state = finished;
    op.record->instance = nullptr;
  }
  op.record = nullptr;
  return 0;
}
int32_t restoreOrchestraTime(Instance *, void *data) {
  auto &op = *static_cast<OrchestraTime *>(data);
  // Stock inserts later voices using the stored dispatch p1. The body sees
  // the authored p1 during all of its init and performance work, including release.
  *op.p1 = *op.target;
  *op.p2 = *op.clock;
  *op.p3 = *op.scheduledDuration;
  return 0;
}

struct OrchestraClock {
  OPDS h;
  double *period;
};

int32_t orchestraClock(Instance *cs, void *data) {
  auto &op = *static_cast<OrchestraClock *>(data);
  const auto *owner = host(cs);
  const auto current = GetLocalKcounter(&op.h);
  const auto quantum = GetLocalKsmps(&op.h);
  const auto offset = owner && owner->orchestra && quantum ? owner->orchestra->clockOrigin() / quantum : 0;
  // The stock k-rate timek counts the active opcode's local control periods.
  // Preserve that rate and indexing while excluding device-only pre-roll.
  *op.period = static_cast<double>(current - std::min(current, offset));
  return 0;
}

int32_t orchestraHelperReady(Instance *cs, void *data) {
  const auto *head = static_cast<OPDS *>(data);
  auto *owner = host(cs);
  if (owner && owner->orchestra)
    owner->orchestra->acknowledgeHelperStartup(static_cast<uint32_t>(head->insdshead->insno));
  return 0;
}

const RuntimeScorePreparedReader *preparedReader(Instance *cs, const OPDS &head) {
  const auto *owner = host(cs);
  const auto *record = owner ? owner->boundShared : nullptr;
  return record && record->instance == head.insdshead ? record->reader : nullptr;
}

struct ReaderInfo {
  OPDS h;
  double *channels, *seconds, *wrap;
};

struct ReadPrepared {
  OPDS h;
  double *left, *right, *seconds, *wrap;
  const RuntimeScorePreparedReader *reader;
  RuntimeScorePreparedReader::Cursor cursor;
  double scale;
  bool wrapping;
};

int32_t readerInfo(Instance *cs, void *data) {
  auto &op = *static_cast<ReaderInfo *>(data);
  const auto *reader = preparedReader(cs, op.h);
  if (!reader || !reader->entry(*op.seconds, GetLocalSr(&op.h))) return -1;
  *op.channels = reader->channels;
  return 0;
}

int32_t initReader(Instance *cs, void *data) {
  auto &op = *static_cast<ReadPrepared *>(data);
  op.reader = preparedReader(cs, op.h);
  const auto cursor = op.reader ? op.reader->entry(*op.seconds, GetLocalSr(&op.h)) : std::nullopt;
  if (!cursor) return -1;
  op.cursor = *cursor;
  auto *instance = reinterpret_cast<::CSOUND *>(cs);
  op.scale = instance->Get0dBFS(instance);
  op.wrapping = *op.wrap != 0;
  return 0;
}

int32_t performReader(Instance *, void *data) {
  auto &op = *static_cast<ReadPrepared *>(data);
  const auto block = GetLocalKsmps(&op.h);
  op.reader->read(op.cursor, op.wrapping, op.scale, op.left, op.right,
                  GetKsmpsOffset(&op.h), block - GetEarlySmps(&op.h), block);
  return 0;
}

int32_t controlNote(Instance *cs, void *data) {
  auto &op = *static_cast<Control *>(data);
  op.ref->instance = nullptr;
  *op.present = 0;
  auto *owner = host(cs);
  if (!owner || !(*op.slot >= 0 && *op.slot < owner->records.size()) ||
      std::trunc(*op.slot) != *op.slot)
    return 0;
  auto &record = owner->records[static_cast<size_t>(*op.slot)];
  if (!record.trigger || record.generation != *op.generation)
    return 0;
  if (owner->clips && *op.release == 2) {
    record.errorsAtInit = CsoundLoader::csoundErrCnt(cs);
    owner->armedClip = &record;
    return 0;
  }
  if (*op.release == 0) {
    const bool skipped = owner->armedClip == &record && record.outcome == pending;
    owner->armedClip = nullptr;
    owner->boundShared = nullptr;
    // Csound can skip initialization for a valid event, such as when
    // maxalloc refuses another voice. A skipped event or an early
    // self-turnoff is terminal if Csound reported no performance error.
    if (record.outcome == pending || record.state == finished) {
      const bool completed =
          ((skipped && !record.owned) || record.state == finished) &&
          record.errorsAtInit == CsoundLoader::csoundErrCnt(cs);
      record.outcome = completed ? 3 : 2;
      record.state = completed ? finished : initFailed;
    }
    if (!record.owned && owner->profileInit && ++owner->receipts == owner->submitted.size() &&
        owner->firstInit != Clock::time_point{}) {
      owner->initNs = std::chrono::duration_cast<std::chrono::nanoseconds>(
                          Clock::now() - owner->firstInit)
                          .count();
    }
  } else if (record.instance && record.state == releasing) {
    op.ref->instance = record.instance;
    *op.present = 1;
  }
  return 0;
}

bool installOpcodes(Instance *cs, size_t &registered) {
  struct Opcode {
    const char *name;
    size_t size;
    const char *outputs, *inputs;
    CsoundLoader::OpcodeCallback init, perform, deinit;
  };
  static constexpr Opcode opcodes[] = {
      {"blueScoreBind", sizeof(Bind), "iii", "iik", bindNote, performNote,
       endNote},
      {"blueScoreReady", sizeof(Ready), "ii", "iii", readyNote, restoreFields,
       nullptr},
      {"blueScoreControl", sizeof(Control), ":Instr;i", "iii", controlNote,
       nullptr, nullptr},
      {"blueClipVoice", sizeof(ClipVoice), "", "i", bindClip, performClip,
       endClip},
      {"blueSharedVoice", sizeof(SharedVoice), "ii", "iii", bindShared,
       performShared, endShared},
      {"blueSharedTime", sizeof(SharedTime), "ii", "ii", restoreSharedTime,
       nullptr, nullptr},
      {"blueOrchestraVoice", sizeof(OrchestraVoice), "iii", "iii", bindOrchestra,
       performOrchestra, endOrchestra},
      {"blueOrchestraTime", sizeof(OrchestraTime), "iii", "iii", restoreOrchestraTime,
       restoreOrchestraTime, nullptr},
      {"blueMachineControl", sizeof(MachineControl), "k", "i", bindMachineControl, machineControl, nullptr},
      {"blueOrchestraClock", sizeof(OrchestraClock), "k", "", nullptr, orchestraClock, nullptr},
      {"blueOrchestraHelperReady", sizeof(OPDS), "", "", orchestraHelperReady, nullptr, nullptr},
      {"blueSharedReaderInfo", sizeof(ReaderInfo), "i", "ii", readerInfo, nullptr, nullptr},
      {"blueSharedReader", sizeof(ReadPrepared), "aa", "ii", initReader, performReader, nullptr}};
  for (; registered < std::size(opcodes); ++registered) {
    const auto &op = opcodes[registered];
    if (CsoundLoader::csoundAppendOpcode(cs, op.name, op.size, 0, op.outputs,
                                         op.inputs, op.init, op.perform,
                                         op.deinit) != 0)
      return false;
  }
  return true;
}

int32_t prepare(Instance *cs, uint32_t capacity) {
  auto *owner = host(cs);
  if (!owner || !owner->qualified || capacity == 0 || capacity > 4096 ||
      !owner->records.empty())
    return -2;
  const auto *params =
      static_cast<const OPARMS *>(CsoundLoader::csoundGetParams(cs));
  if (!params || params->realtime || params->numThreads > 1 ||
      params->Beatmode || params->sampleAccurate)
    return -2;
  owner->releaseInstrument =
      CsoundLoader::csoundGetInstrNumber(cs, releaseName);
  if (owner->releaseInstrument < 1 ||
      (owner->orchestra && (owner->releaseInstrument > INT16_MAX ||
                            owner->orchestra->occupies(owner->releaseInstrument)))) return -2;
  for (auto &target : owner->targets) {
    target.compiled = owner->clips
                          ? static_cast<int32_t>(target.authored)
                          : CsoundLoader::csoundGetInstrNumber(
                                cs, privateName(target.authored).c_str());
    if (target.compiled < 1)
      return -2;
  }
  for (auto &target : owner->namedTargets) {
    target.compiled = CsoundLoader::csoundGetInstrNumber(cs, target.name.c_str());
    if (target.compiled < 1 || target.compiled > INT16_MAX || target.compiled == owner->releaseInstrument) return -2;
  }
  static std::atomic<uint64_t> epochs{1};
  owner->epoch = epochs.fetch_add(1, std::memory_order_relaxed);
  const char *profile = std::getenv("BLUE_RUNTIME_SCORE_PROFILE_BLOCKS");
  owner->profileInit = profile && std::string_view(profile) == "1";
  owner->scoreRecords = capacity;
  const auto inputRecords = hasProjectInputHost(cs) ? csound::PROJECT_INPUT_VOICE_RECORDS : 0;
  owner->records.resize(capacity + inputRecords);
  owner->packet.resize(csound::MAX_EVENT_PFIELDS);
  owner->free.reserve(capacity);
  owner->submitted.reserve(capacity);
  for (uint32_t slot = capacity; slot > 0; --slot)
    owner->free.push_back(slot - 1);
  owner->freeOwned.reserve(inputRecords);
  owner->submittedOwned.reserve(inputRecords);
  for (size_t slot = owner->records.size(); slot > capacity; --slot)
    owner->freeOwned.push_back(static_cast<uint32_t>(slot - 1));
  return 0;
}

const Host::Target *findTarget(const Host &owner, double p1) {
  if (!(p1 >= 1 && p1 <= INT32_MAX))
    return nullptr;
  const auto number = static_cast<uint32_t>(p1);
  const auto target =
      std::lower_bound(owner.targets.begin(), owner.targets.end(), number,
                       [](const Host::Target &entry, uint32_t value) {
                         return entry.authored < value;
                       });
  return target != owner.targets.end() && target->authored == number ? &*target
                                                                     : nullptr;
}
bool supportsTarget(Instance *cs, double p1) {
  const auto *owner = host(cs);
  return owner && owner->qualified && findTarget(*owner, p1) &&
      (!owner->orchestra || owner->orchestra->admitsP1(p1));
}
bool isAutomationTarget(Instance *cs, double p1) {
  const auto *owner = host(cs);
  const auto *target = owner && owner->qualified && owner->shared ? findTarget(*owner, p1) : nullptr;
  return target && target->automation;
}
bool isPreparedReaderTarget(Instance *cs, double p1) {
  const auto *owner = host(cs);
  const auto *target = owner && owner->qualified && owner->shared ? findTarget(*owner, p1) : nullptr;
  return target && target->preparedReader;
}

bool resolveOwnedTarget(Instance *cs, uint32_t effective, double authored, const char *name,
                        csound::ScoreOwnedTarget *resolved) {
  if (!hasProjectInputHost(cs)) return false;
  const auto &owner = *host(cs);
  if (name && !effective) {
    const auto binding = std::lower_bound(owner.namedTargets.begin(), owner.namedTargets.end(), std::string_view(name),
        [](const auto &target, auto key) { return target.name < key; });
    if (binding == owner.namedTargets.end() || binding->name != name || binding->compiled <= 0) return false;
    const double p1 = binding->compiled;
    *resolved = {p1, p1, p1};
    return true;
  }

  if (!effective || effective > INT16_MAX || (!name && (!std::isfinite(authored) || !(authored >= 1)))) return false;
  const double fraction = name ? 0 : authored - std::trunc(authored);
  const double p1 = effective + fraction;
  const auto *target = findTarget(owner, p1);
  if (!target || target->automation || target->preparedReader || p1 - effective != fraction) return false;
  const double audible = name ? p1 : authored;
  if (!owner.orchestra) {
    if (audible != p1) return false;
    *resolved = {audible, p1, p1};
    return true;
  }
  const auto *binding = owner.orchestra->binding(effective);
  double active = 0;
  uint64_t revision = 0;
  // The owned record restores the exact authored p1 before running a private
  // wrapper. Only the private dispatch fraction can round at a larger address.
  // A pinned definition uses its original p1 directly and must keep it exact.
  if (!binding || !owner.orchestra->captureInputBinding(p1, active, revision) ||
      (binding->pinned && audible != active))
    return false;
  *resolved = {audible, p1, active, revision};
  return true;
}

int32_t startOwned(Instance *cs, const csound::ScoreOwnedStart &start, csound::ScoreActivation *handle) {
  auto &owner = *host(cs);
  if (owner.freeOwned.empty()) return -3;
  const auto &target = start.target;
  if (start.privateVoice && !owner.orchestra) return -2;
  if (owner.orchestra && !start.privateVoice) {
    double dispatch = 0;
    uint64_t revision = 0;
    if (!owner.orchestra->captureInputBinding(target.effectiveP1, dispatch, revision) ||
        dispatch != target.dispatchP1 || revision != target.bindingRevision) return -2;
  }
  auto *sdk = reinterpret_cast<CSOUND *>(cs);
  const auto *const *instruments = sdk->GetInstrumentList(sdk);
  const auto *definition = instruments ? instruments[static_cast<uint32_t>(target.dispatchP1)] : nullptr;
  if (!definition) return -1;
  // Stock Csound can tie any new note to a matching indefinite instance,
  // even one started by other code. Never let a managed attack reinit it.
  for (auto *voice = definition->instance; voice; voice = voice->nxtinstance)
    if (voice->actflg && voice->offtim < 0 && voice->p1.value == target.dispatchP1) return -1;

  const auto slot = owner.freeOwned.back();
  auto &record = owner.records[slot];
  if (record.generation >= (uint64_t{1} << 53) - 1) return -7;
  record = {1, record.generation + 1, target.audibleP1, start.audibleStart, target.dispatchP1, start.audibleDuration};
  record.owned = true;
  record.leaseP1 = target.effectiveP1;
  record.privateVoice = start.privateVoice;
  record.privateSeconds = start.privateSeconds;
  if (record.privateVoice) {
    const auto &definition = record.privateVoice->attackDefinition();
    record.privateBank = definition.routeTarget;
    record.privateAddress = definition.address;
    owner.orchestra->holdPrivate(record.privateBank, record.privateAddress);
  } else if (owner.orchestra) {
    owner.orchestra->hold(record.leaseP1, record.dispatchP1);
  }
  owner.freeOwned.pop_back();
  owner.submittedOwned.push_back(slot);
  *handle = {owner.epoch, record.generation, slot, 0};

  std::array<char, 96> control{};
  const auto submitControl = [&](int command) {
    std::snprintf(control.data(), control.size(), "i %d 0 0 %u %llu %d\n",
                  owner.releaseInstrument, slot, static_cast<unsigned long long>(record.generation), command);
    sdk->InputMessage(sdk, control.data());
  };
  // All three events use the same FIFO and zero relative start. The arm and
  // receipt delimit this one initialization, including a native string p-field.
  submitControl(2);
  sdk->InputMessage(sdk, start.scoreLine);
  submitControl(0);
  return 0;
}

int32_t ownedTrigger(Instance *cs, const csound::ScoreActivation *handle, uint32_t *outcome) {
  const auto *record = host(cs)->lookup(*handle);
  if (!record || !record->owned) return -4;
  *outcome = record->outcome;
  return 0;
}

int32_t acknowledgeOwned(Instance *cs, const csound::ScoreActivation *handle) {
  auto &owner = *host(cs);
  auto *record = owner.lookup(*handle);
  if (!record || !record->owned || record->instance ||
      (record->state != finished && record->state != initFailed)) return -4;
  if (record->privateVoice)
    owner.orchestra->retirePrivate(record->privateBank, record->privateAddress);
  else if (owner.orchestra)
    owner.orchestra->retire(record->leaseP1, record->dispatchP1);
  record->privateVoice = nullptr;
  record->trigger = 0;
  owner.freeOwned.push_back(handle->slot);
  return 0;
}

int32_t dispatchPrepared(Instance *cs, uint64_t id, const double *fields, uint32_t count,
                         double audibleDuration, double audibleStart, double scheduledDuration,
                         const RuntimeScorePreparedReader *reader,
                         const RuntimeScorePrivateVoice *privateVoice, double privateSeconds) {
  auto &owner = *host(cs);
  if (!fields || count < 3 || count > csound::MAX_EVENT_PFIELDS ||
      !(audibleDuration > 0) || !std::isfinite(audibleDuration) || !std::isfinite(audibleStart) ||
      !(scheduledDuration > 0) || !std::isfinite(scheduledDuration) || !(fields[2] > 0) ||
      !std::all_of(fields, fields + count,
                   [](double x) { return std::isfinite(x); }))
    return -1;
  const auto *target = findTarget(owner, fields[0]);
  if (privateVoice ? !owner.orchestra :
      (!target || (owner.orchestra && !owner.orchestra->admitsP1(fields[0])) || (target->preparedReader &&
       (!reader || count < 6 || !reader->entry(fields[4] + fields[5], CsoundLoader::csoundGetSr(cs)))))) return -1;
  if (!id || id <= owner.lastId)
    return -8;
  if (owner.free.empty())
    return -3;
  const auto slot = owner.free.back();
  auto &record = owner.records[slot];
  // Generation also travels through a Csound numeric operand on release.
  if (record.generation >= (uint64_t{1} << 53) - 1)
    return -7;
  const auto *definition = privateVoice ? &privateVoice->attackDefinition() : nullptr;
  const double dispatchP1 = definition
      ? definition->dispatchP1(fields[0])
      : owner.orchestra ? owner.orchestra->dispatchP1(fields[0]) :
        owner.clips ? fields[0] : target->compiled + (slot + 1) / slotDivisor;
  if (dispatchP1 == 0) return -1;
  record = {id, record.generation + 1, fields[0], audibleStart, dispatchP1, audibleDuration};
  record.reader = reader;
  record.privateVoice = privateVoice;
  record.privateSeconds = privateSeconds;
  if (definition) {
    record.privateBank = definition->routeTarget;
    record.privateAddress = definition->address;
    owner.orchestra->holdPrivate(record.privateBank, record.privateAddress);
  } else if (owner.orchestra) {
    owner.orchestra->hold(record.p1, dispatchP1);
  }
  owner.free.pop_back();
  owner.recent = slot;
  owner.lastId = id;
  owner.submitted.push_back(slot);
  if (owner.clips) {
    const double arm[]{static_cast<double>(owner.releaseInstrument),
                       0,
                       0,
                       static_cast<double>(slot),
                       static_cast<double>(record.generation),
                       2};
    CsoundLoader::csoundEvent(cs, 0, arm, 6, 0);
  }
  owner.packet[0] = dispatchP1;
  owner.packet[1] = 0;
  owner.packet[2] = scheduledDuration;
  std::copy(fields + 3, fields + count, owner.packet.begin() + 3);
  CsoundLoader::csoundEvent(cs, 0, owner.packet.data(),
                            static_cast<int32_t>(count), 0);
  const double receipt[]{static_cast<double>(owner.releaseInstrument),
                         0,
                         0,
                         static_cast<double>(slot),
                         static_cast<double>(record.generation),
                         0};
  CsoundLoader::csoundEvent(cs, 0, receipt, 6, 0);
  return 0;
}
int32_t dispatchWithReader(Instance *cs, uint64_t id, const double *fields, uint32_t count,
                           double audibleDuration, double audibleStart, double scheduledDuration,
                           const RuntimeScorePreparedReader *reader) {
  return dispatchPrepared(cs, id, fields, count, audibleDuration, audibleStart, scheduledDuration, reader, nullptr, 0);
}

int32_t dispatchPrivate(Instance *cs, uint64_t id, const double *fields, uint32_t count,
                        double audibleDuration, double audibleStart, double scheduledDuration,
                        const RuntimeScorePrivateVoice *voice, double occurrenceSeconds) {
  if (!voice) return -1;
  return dispatchPrepared(cs, id, fields, count, audibleDuration, audibleStart, scheduledDuration,
                          nullptr, voice, occurrenceSeconds);
}

int32_t dispatchWithTiming(Instance *cs, uint64_t id, const double *fields,
                           uint32_t count, double audibleDuration, double audibleStart, double scheduledDuration) {
  return dispatchWithReader(cs, id, fields, count, audibleDuration, audibleStart, scheduledDuration, nullptr);
}

int32_t dispatchWithStart(Instance *cs, uint64_t id, const double *fields,
                          uint32_t count, double duration, double audibleStart) {
  return dispatchWithTiming(cs, id, fields, count, duration, audibleStart, duration);
}
int32_t dispatch(Instance *cs, uint64_t id, const double *fields,
                 uint32_t count, double duration) {
  return dispatchWithStart(cs, id, fields, count, duration, fields && count > 1 ? fields[1] : 0);
}
int64_t performed(Instance *cs) {
  auto &owner = *host(cs);
  for (auto slot : owner.submitted) {
    auto &record = owner.records[slot];
    if (record.outcome == pending) {
      record.outcome = 2;
      record.state = initFailed;
    }
  }
  owner.submitted.clear();
  for (const auto slot : owner.submittedOwned) {
    auto &record = owner.records[slot];
    if (record.outcome == pending) {
      record.outcome = 2;
      record.state = initFailed;
    }
  }
  owner.submittedOwned.clear();
  const auto elapsed = owner.initNs;
  if (owner.profileInit) {
    owner.firstInit = {};
    owner.receipts = 0;
    owner.initNs = -1;
  }
  return elapsed;
}
int32_t trigger(Instance *cs, uint64_t id, csound::ScoreTriggerResult *out) {
  auto &owner = *host(cs);
  const auto *record = owner.lookup(id);
  if (!record)
    return -6;
  *out = {{owner.epoch, record->generation, owner.recent, 0},
          id,
          record->outcome,
          0};
  return 0;
}
int32_t activation(Instance *cs, const csound::ScoreActivation *handle,
                   uint32_t *state) {
  const auto *record = host(cs)->lookup(*handle);
  if (!record)
    return -4;
  *state = record->state;
  return 0;
}
int32_t release(Instance *cs, const csound::ScoreActivation *handle,
                uint32_t *state) {
  auto &owner = *host(cs);
  auto *record = owner.lookup(*handle);
  if (!record)
    return -4;
  if (record->state == sounding) {
    record->state = releasing;
    const double fields[]{static_cast<double>(owner.releaseInstrument),
                          0,
                          0,
                          static_cast<double>(handle->slot),
                          static_cast<double>(handle->generation),
                          1};
    CsoundLoader::csoundEvent(cs, 0, fields, 6, 0);
  }
  *state = record->state;
  return 0;
}
int32_t acknowledge(Instance *cs, uint64_t id) {
  auto &owner = *host(cs);
  auto *record = owner.lookup(id);
  if (!record)
    return -6;
  if (record->instance ||
      (record->state != finished && record->state != initFailed))
    return -5;
  if (record->privateVoice)
    owner.orchestra->retirePrivate(record->privateBank, record->privateAddress);
  else if (owner.orchestra)
    owner.orchestra->retire(record->p1, record->dispatchP1);
  record->privateVoice = nullptr;
  record->trigger = 0;
  owner.free.push_back(owner.recent);
  return 0;
}
std::string_view takeLine(std::string_view &source) {
  const auto next = source.find('\n');
  auto line = source.substr(0, next);
  source.remove_prefix(next == std::string_view::npos ? source.size() : next + 1);
  if (!line.empty() && line.back() == '\r') line.remove_suffix(1);
  return line;
}

template <typename Add>
bool collectTargets(std::string_view ids, Add add) {
  while (!ids.empty()) {
    if (ids.front() != ' ')
      return false;
    ids.remove_prefix(1);
    uint32_t target = 0;
    const auto parsed =
        std::from_chars(ids.data(), ids.data() + ids.size(), target);
    if (parsed.ec != std::errc{} || !target || target > INT32_MAX)
      return false;
    ids.remove_prefix(static_cast<size_t>(parsed.ptr - ids.data()));
    if (!add(target)) return false;
  }
  return true;
}

bool buildTimelineVoices(Host &owner, const std::string &source,
                         std::string &orc) {
  size_t bodyStart = 0;
  bool inside = false, declared = false;
  std::string_view remaining = source;
  while (!remaining.empty()) {
    const auto line = takeLine(remaining);
    if (line == header) {
      if (inside || declared)
        return false;
      declared = true;

    } else if (line.substr(0, begin.size()) == begin) {
      uint32_t target = 0;
      auto id = line.substr(begin.size());
      const auto parsed =
          std::from_chars(id.data(), id.data() + id.size(), target);
      if (!declared || inside || parsed.ec != std::errc{} ||
          parsed.ptr != id.data() + id.size() || !target || target > INT32_MAX)
        return false;
      owner.targets.push_back({target});
      bodyStart = orc.size();
      inside = true;
    } else if (line == end) {
      if (!inside)
        return false;
      // Give Blue its own instrument namespace. Legacy inputs still enter the
      // original definition, including held MIDI notes with the same p1.
      const auto body = orc.substr(bodyStart);
      orc +=
          "endin\ninstr " + privateName(owner.targets.back().authored) + "\n";
      orc += beginCode;
      orc += body;
      orc += endCode;
      inside = false;
    } else {
      orc.append(line);
      orc += '\n';
    }
  }
  return declared && !inside;
}

} // namespace
#endif

bool runtimeScoreHostBuilt() noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return CS_VERSION == 7 &&
         sizeof(cs_float) == sizeof(double) &&
         sizeof(cs_double) == sizeof(double);
#else
  return false;
#endif
}

csound::ScoreVoiceApi runtimeScoreHostApi() noexcept {
  csound::ScoreVoiceApi api;
#ifdef BLUE_CSOUND_OPCODE_SDK
  // Stock Csound 7.0 does not keep string offsets intact when its real-time
  // line reader grows the initial string p-field buffer. Stay below that edge.
  api.info.maxOwnedStringBytes = SSTRSIZ - 10;
  api.supportsTarget = supportsTarget;
  api.prepare = prepare;
  api.dispatch = dispatch;
  api.dispatchWithStart = dispatchWithStart;
  api.dispatchWithTiming = dispatchWithTiming;
  api.dispatchPrivate = dispatchPrivate;
  api.isAutomationTarget = isAutomationTarget;
  api.isPreparedReaderTarget = isPreparedReaderTarget;
  api.prepareReader = [](Instance *cs, const char *path, double sampleRate, size_t maxSamples) {
    auto *owner = host(cs);
    if (!owner || !owner->preparedReaders) return RuntimeScoreReaderLoad{};
    if (!owner->readerArithmetic) owner->readerArithmetic = qualifyRuntimeScoreReaderMath();
    return prepareRuntimeScoreReader(cs, path, sampleRate, maxSamples, *owner->readerArithmetic);
  };
  api.dispatchWithReader = dispatchWithReader;
  api.resolveOwnedTarget = resolveOwnedTarget;
  api.startOwned = startOwned;
  api.ownedTrigger = ownedTrigger;
  api.acknowledgeOwned = acknowledgeOwned;
  api.trigger = trigger;
  api.activation = activation;
  api.release = release;
  api.acknowledge = acknowledge;
  api.performed = performed;
#endif
  return api;
}

StockOrchestraRevision *stockOrchestraRevision(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return hasScoreHost(cs) ? host(cs)->orchestra.get() : nullptr;
#else
  return nullptr;
#endif
}

bool hasScoreHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return cs && CsoundLoader::csoundGetHostData && host(cs) &&
         host(cs)->qualified;
#else
  return false;
#endif
}

bool hasScoreClipsHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return hasScoreHost(cs) && host(cs)->clips;
#else
  return false;
#endif
}

bool hasSharedPlaybackHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return hasScoreHost(cs) && host(cs)->shared;
#else
  return false;
#endif
}

bool hasSharedStockScore(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  return hasSharedPlaybackHost(cs) && host(cs)->sharedStock;
#else
  return false;
#endif
}

bool hasProjectInputHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (!hasSharedPlaybackHost(cs) || hasSharedStockScore(cs)) return false;
  const auto *sdk = reinterpret_cast<CSOUND *>(cs);
  return sdk->InputMessage && sdk->GetInstrumentList;
#else
  return false;
#endif
}

int compileScoreOrchestra(csound::CSOUND *cs, const std::string &source) {
#ifdef BLUE_CSOUND_OPCODE_SDK
  Host *previous = cs && CsoundLoader::csoundGetHostData ? host(cs) : nullptr;
  if (previous)
    previous->qualified = false;
  const auto declaration = source.find(header);
  if (CsoundLoader::scoreHostApi() && declaration != std::string::npos &&
      (declaration == 0 || source[declaration - 1] == '\n') &&
      (source.size() == declaration + header.size() ||
       source[declaration + header.size()] == '\n' ||
       source[declaration + header.size()] == '\r')) {
    auto owner = std::make_unique<Host>();
    std::string orc;
    auto markers = std::string_view(source).substr(declaration + header.size());
    if (!takeLine(markers).empty()) return -1;
    std::string_view automationTargets, preparedTargets;
    if (takeLine(markers) == clipsDeclaration) {
      const auto targets = takeLine(markers);
      if (targets.substr(0, clipTargetsDeclaration.size()) != clipTargetsDeclaration ||
          !collectTargets(targets.substr(clipTargetsDeclaration.size()), [&](uint32_t target) {
            owner->targets.push_back({target});
            return true;
          }))
        return -1;
      // Launch directly into the compiled definitions, with their authored
      // instrument order and p1.
      owner->clips = true;
      owner->shared = takeLine(markers) == sharedDeclaration;
      if (owner->shared) {
        const auto line = takeLine(markers);
        owner->sharedStock = line == sharedStockDeclaration;
        if (owner->sharedStock && !owner->targets.empty()) return -1;
        if (line.substr(0, sharedAutomationDeclaration.size()) == sharedAutomationDeclaration) {
          automationTargets = line.substr(sharedAutomationDeclaration.size());
          if (automationTargets.empty()) return -1;
        }
        const auto marker = source.find(sharedPreparedDeclaration, declaration);
        if (marker != std::string::npos) {
          const auto start = marker + sharedPreparedDeclaration.size();
          auto remaining = std::string_view(source).substr(start);
          preparedTargets = takeLine(remaining);
          if (preparedTargets.empty() || source.find(sharedPreparedDeclaration, start) != std::string::npos)
            return -1;
          owner->preparedReaders = true;
        }
      }
      orc = source;
    } else if (!buildTimelineVoices(*owner, source, orc)) {
      return -1;
    }
    std::sort(owner->targets.begin(), owner->targets.end(),
              [](auto &a, auto &b) { return a.authored < b.authored; });
    if (std::adjacent_find(owner->targets.begin(), owner->targets.end(),
                           [](const auto &a, const auto &b) {
                             return a.authored == b.authored;
                           }) != owner->targets.end())
      return -1;
    if (!collectTargets(automationTargets, [&](uint32_t number) {
          const auto target = std::lower_bound(owner->targets.begin(), owner->targets.end(), number,
              [](const auto &entry, uint32_t value) { return entry.authored < value; });
          if (target == owner->targets.end() || target->authored != number || target->automation) return false;
          target->automation = true;
          return true;
        })) return -1;
    if (!collectTargets(preparedTargets, [&](uint32_t number) {
          const auto target = std::lower_bound(owner->targets.begin(), owner->targets.end(), number,
              [](const auto &entry, uint32_t value) { return entry.authored < value; });
          if (target == owner->targets.end() || target->authored != number ||
              target->automation || target->preparedReader) return false;
          target->preparedReader = true;
          return true;
        })) return -1;
    const auto orchestra = StockOrchestraRevision::readStartup(orc, owner->orchestra);
    if (orchestra == StockOrchestraRevision::Declaration::Invalid) return -1;
    if (owner->orchestra && (!owner->shared || owner->sharedStock ||
        owner->orchestra->bindingCount() != owner->targets.size() ||
        std::any_of(owner->targets.begin(), owner->targets.end(), [&](const auto &target) {
          return !owner->orchestra->binding(target.authored);
        }))) return -1;
    const auto named = source.find(namedInputDeclaration, declaration);
    if (named != std::string::npos) {
      if (!owner->shared || owner->sharedStock || owner->orchestra ||
          source.find(namedInputDeclaration, named + 1) != std::string::npos) return -1;
      auto rest = std::string_view(source).substr(named + namedInputDeclaration.size());
      auto names = takeLine(rest);
      while (!names.empty()) {
        if (names.front() != ' ') return -1;
        names.remove_prefix(1);
        const auto name = names.substr(0, names.find(' '));
        if (name.empty() || name.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_") !=
                                std::string_view::npos || (name.front() >= '0' && name.front() <= '9')) return -1;
        owner->namedTargets.push_back({std::string(name)});
        names.remove_prefix(name.size());
      }
      std::sort(owner->namedTargets.begin(), owner->namedTargets.end(), [](const auto &left, const auto &right) {
        return left.name < right.name;
      });
      if (std::adjacent_find(owner->namedTargets.begin(), owner->namedTargets.end(), [](const auto &left, const auto &right) {
            return left.name == right.name;
          }) != owner->namedTargets.end()) return -1;
    }
    if (!owner->sharedStock) orc += releaseCode;
    // Opcode registration survives even when Csound rejects this orchestra.
    // A retry on the same instance resumes after the last installed opcode.
    auto &installed =
        previous ? previous->registeredOpcodes : owner->registeredOpcodes;
    auto result = installOpcodes(cs, installed)
                            ? CsoundLoader::csoundCompileOrc(cs, orc.c_str(), 0)
                            : -1;
    if (result == 0 && owner->orchestra && !owner->orchestra->confirm(cs)) result = -1;
    if (!previous || result == 0) {
      owner->registeredOpcodes = installed;
      owner->qualified = result == 0;
      discardScoreHost(cs);
      CsoundLoader::csoundSetHostData(cs, owner.release());
    }
    return result;
  }
#endif
  return CsoundLoader::csoundCompileOrc(cs, source.c_str(), 0);
}

void resetScoreHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (cs && CsoundLoader::csoundGetHostData && host(cs)) {
    host(cs)->registeredOpcodes = 0;
    host(cs)->qualified = false;
  }
#endif
}

void discardScoreHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (cs && CsoundLoader::csoundGetHostData && host(cs)) {
    auto *owner = host(cs);
    CsoundLoader::csoundSetHostData(cs, nullptr);
    delete owner;
  }
#endif
}
} // namespace blue
