#include "LiveMixerHost.h"
#include "CsoundLoader.h"
#include "RuntimeScoreHost.h"
#include "StockColdMixer.h"

#include <algorithm>
#include <charconv>
#include <limits>
#include <locale>
#include <sstream>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
#endif

namespace blue {
namespace {
constexpr std::string_view header = ";@blue-live-mixer-v1";
constexpr std::string_view coldBankMarker = ";@blue-live-mixer-cold-bank-v1";
constexpr std::string_view coldInstrumentMarker = ";@blue-live-mixer-instr-v1";
constexpr std::string_view siteMarker = ";@blue-live-mixer-site";
constexpr std::string_view stereoMarker = ";@blue-live-mixer-stereo";
constexpr std::string_view reactivateMarker = ";@blue-live-mixer-reactivate";
constexpr std::string_view controlsMarker = ";@blue-live-mixer-controls";
constexpr std::string_view routingMarker = ";@blue-live-mixer-routing-v1";
constexpr std::string_view routeStripMarker = ";@blue-live-mixer-route-strip";
constexpr std::string_view routeSendMarker = ";@blue-live-mixer-route-send";
constexpr std::string_view stringsMarker = ";@blue-live-mixer-strings";
constexpr size_t maxControls = 4096;
constexpr size_t maxStrings = 256;

bool isMarker(std::string_view line, std::string_view marker) {
  return line.substr(0, marker.size()) == marker &&
         (line.size() == marker.size() || line[marker.size()] == ' ' || line[marker.size()] == '\t');
}

std::string_view word(std::string_view &line) {
  while (!line.empty() && (line.front() == ' ' || line.front() == '\t'))
    line.remove_prefix(1);
  const auto delimiter = line.find_first_of(" \t");
  auto token = line.substr(0, delimiter);
  line.remove_prefix(token.size());
  return token;
}

bool number(std::string_view token, uint16_t &result, uint16_t limit) {
  const auto end = token.data() + token.size();
  const auto parsed = std::from_chars(token.data(), end, result);
  return parsed.ec == std::errc{} && parsed.ptr == end && result < limit;
}

bool readSite(std::string_view line, MixerStartup &startup,
              std::array<bool, MixerMaxEntries> &seen) {
  if (startup.chains.size() >= MixerMaxSites)
    return false;
  auto &chain = startup.chains.emplace_back();
  for (auto token = word(line); !token.empty(); token = word(line)) {
    uint16_t slot = 0;
    if (!number(token, slot, MixerMaxEntries) || seen[slot])
      return false;
    seen[slot] = true;
    chain.push_back(slot);
  }
  return true;
}

bool readSlots(std::string_view line, std::array<bool, MixerSendOffset> &marked) {
  for (auto token = word(line); !token.empty(); token = word(line)) {
    uint16_t slot = 0;
    if (!number(token, slot, MixerSendOffset) || marked[slot])
      return false;
    marked[slot] = true;
  }
  return true;
}

bool readControls(std::string_view line,
                  std::array<std::vector<std::string>, MixerSendOffset> &controls,
                  size_t &controlCount, size_t limit) {
  uint16_t slot = 0;
  if (!number(word(line), slot, MixerSendOffset) || !controls[slot].empty())
    return false;
  auto &ports = controls[slot];
  for (auto token = word(line); !token.empty(); token = word(line)) {
    if (!isMixerProtocolName(token) || ++controlCount > limit)
      return false;
    ports.emplace_back(token);
  }
  return !ports.empty();
}

bool readRouteStrip(std::string_view line, MixerStartup &startup) {
  if (startup.routes.strips.size() == MixerMaxStrips)
    return false;
  std::istringstream fields{std::string(line)};
  fields.imbue(std::locale::classic());
  MixerRouteStrip strip;
  uint16_t role = 0;
  std::string level;
  if (!(fields >> strip.slot >> role >> strip.output >> strip.incarnation >> level >> strip.pan >> strip.gate) ||
      role > static_cast<uint16_t>(MixerRouteRole::Master) || !strip.incarnation)
    return false;
  if (level == "-inf" || level == "-Infinity") {
    strip.levelDb = -std::numeric_limits<double>::infinity();
  } else {
    std::istringstream number{level};
    number.imbue(std::locale::classic());
    if (!(number >> strip.levelDb) || number.peek() != std::char_traits<char>::eof())
      return false;
  }
  if (fields >> std::ws && !fields.eof())
    return false;
  strip.role = static_cast<MixerRouteRole>(role);
  startup.routes.strips.push_back(strip);
  return true;
}

bool readRouteSend(std::string_view line, MixerStartup &startup) {
  if (startup.routes.sends.size() == MixerSendOffset)
    return false;
  std::istringstream fields{std::string(line)};
  fields.imbue(std::locale::classic());
  MixerRouteSend send;
  uint16_t enabled = 0;
  if (!(fields >> send.token >> send.destination >> send.incarnation >> enabled >> send.amount >> send.gate) ||
      enabled > 1 || !send.incarnation)
    return false;
  if (fields >> std::ws && !fields.eof())
    return false;
  send.enabled = enabled != 0;
  startup.routes.sends.push_back(send);
  return true;
}

#ifdef BLUE_CSOUND_OPCODE_SDK
constexpr char hostKey[] = "_BLUE_LIVE_MIXER_V1";
using Instance = csound::CSOUND;

MixerRevisionPublication **hostSlot(Instance *cs) {
  return static_cast<MixerRevisionPublication **>(CsoundLoader::csoundQueryGlobalVariable(cs, hostKey));
}

MixerRevisionPublication *host(Instance *cs) {
  const auto slot = hostSlot(cs);
  return slot ? *slot : nullptr;
}

struct Bind {
  OPDS h;
  double *attached;
};
struct ColdInstalled {
  OPDS h;
  double *rack;
};

struct Completed {
  OPDS h;
  double *output;
  MixerRevisionPublication *owner;
};
struct Count {
  OPDS h;
  double *output, *siteInput;
  MixerRevisionPublication *owner;
  size_t site;
};
struct Entry {
  OPDS h;
  double *token, *mode, *elapsed, *initialGain, *siteInput, *index;
  MixerRevisionPublication *owner;
  size_t site;
};
struct Stereo {
  OPDS h;
  double *output, *preInput, *postInput;
  MixerRevisionPublication *owner;
  size_t pre, post;
};
struct Gain {
  OPDS h;
  double *output, *mode, *elapsed, *initialGain;
  MixerRevisionPublication *owner;
};

bool validIndex(double value, size_t limit) {
  return value >= 0 && value < limit && value == static_cast<size_t>(value);
}

int32_t initError(Instance *cs, const char *message) {
  auto *sdk = reinterpret_cast<CSOUND *>(cs);
  return sdk->InitError(sdk, "%s", message);
}

int32_t bind(Instance *cs, void *data) {
  auto &op = *static_cast<Bind *>(data);
  const auto owner = host(cs);
  *op.attached = owner && owner->bind() ? 1 : 0;
  return *op.attached == 1 ? 0 : initError(cs, "Duplicate or missing Blue live mixer");
}

template <typename Op> int32_t initSite(Instance *cs, void *data) {
  auto &op = *static_cast<Op *>(data);
  op.owner = host(cs);
  if (!op.owner || !validIndex(*op.siteInput, op.owner->siteCount()))
    return initError(cs, "Uncompiled Blue live mixer site");
  op.site = static_cast<size_t>(*op.siteInput);
  return 0;
}

int32_t coldInstalled(Instance *cs, void *data) {
  const auto rack = *static_cast<ColdInstalled *>(data)->rack;
  if (validIndex(rack, MixerMaxColdStages))
    recordStockColdInitialization(cs, static_cast<uint16_t>(rack));
  return 0;
}

int32_t coldReleased(Instance *cs, void *data) {
  const auto rack = *static_cast<ColdInstalled *>(data)->rack;
  auto *owner = host(cs);
  if (owner && validIndex(rack, MixerMaxColdStages))
    owner->markColdReleased(static_cast<size_t>(rack));
  return 0;
}

int32_t initCompleted(Instance *cs, void *data) {
  auto &op = *static_cast<Completed *>(data);
  op.owner = host(cs);
  return op.owner ? 0 : initError(cs, "Missing Blue live mixer completion owner");
}

int32_t smoothTopology(Instance *, void *data) {
  auto &op = *static_cast<Completed *>(data);
  *op.output = op.owner->smoothTopology() ? 1 : 0;
  return 0;
}

int32_t complete(Instance *, void *data) {
  auto &op = *static_cast<Completed *>(data);
  op.owner->markMixerComplete();
  *op.output = 1;
  return 0;
}

int32_t count(Instance *, void *data) {
  auto &op = *static_cast<Count *>(data);
  op.owner->prepareControls();
  *op.output = op.owner->count(op.site);
  return 0;
}

int32_t entry(Instance *, void *data) {
  auto &op = *static_cast<Entry *>(data);
  const auto selected = validIndex(*op.index, MixerMaxEntries)
                            ? op.owner->entry(op.site, static_cast<size_t>(*op.index))
                            : MixerRenderEntry{};
  *op.token = selected.slot;
  *op.mode = selected.mode;
  *op.elapsed = static_cast<double>(selected.elapsed);
  *op.initialGain = selected.initialGain;
  return 0;
}

int32_t initStereo(Instance *cs, void *data) {
  auto &op = *static_cast<Stereo *>(data);
  op.owner = host(cs);
  if (!op.owner || !validIndex(*op.preInput, op.owner->siteCount()) ||
      !validIndex(*op.postInput, op.owner->siteCount()))
    return initError(cs, "Uncompiled Blue live mixer panner site");
  op.pre = static_cast<size_t>(*op.preInput);
  op.post = static_cast<size_t>(*op.postInput);
  return 0;
}

int32_t stereo(Instance *, void *data) {
  auto &op = *static_cast<Stereo *>(data);
  *op.output = op.owner->stereo(op.pre, op.post) ? 1 : 0;
  return 0;
}

int32_t initGain(Instance *cs, void *data) {
  auto &op = *static_cast<Gain *>(data);
  op.owner = host(cs);
  return op.owner ? 0 : initError(cs, "Missing Blue live mixer gain owner");
}

int32_t gain(Instance *, void *data) {
  auto &op = *static_cast<Gain *>(data);
  const auto size = op.h.insdshead->ksmps;
  const bool timed = (*op.mode == 1 || *op.mode == 2) &&
                     *op.elapsed >= 0 && *op.elapsed <= static_cast<double>(UINT64_MAX / 2);
  if (!timed) {
    std::fill_n(op.output, size, 1);
    return 0;
  }
  const auto mode = static_cast<uint8_t>(*op.mode);
  const auto relative = static_cast<uint64_t>(*op.elapsed);
  for (uint32_t index = 0; index < size; ++index)
    op.output[index] = op.owner->gain(mode, relative + index, *op.initialGain);
  return 0;
}
struct RouteBegin {
  OPDS h;
  double *changed;
  MixerRevisionPublication *owner;
};

struct RouteCount {
  OPDS h;
  double *count;
  MixerRevisionPublication *owner;
};

struct RouteSlot {
  OPDS h;
  double *slot, *ordinal;
  MixerRevisionPublication *owner;
};

struct RouteOutput {
  OPDS h;
  double *target, *slot;
  MixerRevisionPublication *owner;
};

struct RouteStripControls {
  OPDS h;
  double *role, *level, *pan, *gate, *slot;
  MixerRevisionPublication *owner;
};

struct RouteSendControls {
  OPDS h;
  double *slot, *amount, *gate, *token;
  MixerRevisionPublication *owner;
};

struct RouteRead {
  OPDS h;
  double *audio, *slot, *lane;
  MixerRevisionPublication *owner;
};

struct RouteWrite {
  OPDS h;
  double *slot, *lane, *audio;
  MixerRevisionPublication *owner;
};

struct RouteMeter {
  OPDS h;
  double *slot, *lane, *audio, *trigger;
  MixerRevisionPublication *owner;
};

template <typename Op> int32_t initRoute(Instance *cs, void *data) {
  auto &op = *static_cast<Op *>(data);
  op.owner = host(cs);
  return op.owner && op.owner->hasRouting() ? 0 : initError(cs, "Missing Blue mixer routing owner");
}

int32_t routeBegin(Instance *, void *data) {
  auto &op = *static_cast<RouteBegin *>(data);
  op.owner->prepareControls();
  *op.changed = op.owner->routeBegin() ? 1 : 0;
  return 0;
}

int32_t routeCount(Instance *, void *data) {
  auto &op = *static_cast<RouteCount *>(data);
  *op.count = op.owner->routeCount();
  return 0;
}

int32_t routeSlot(Instance *, void *data) {
  auto &op = *static_cast<RouteSlot *>(data);
  *op.slot = validIndex(*op.ordinal, MixerMaxStrips)
      ? op.owner->routeSlot(static_cast<size_t>(*op.ordinal)) : -1;
  return 0;
}

int32_t routeOutput(Instance *, void *data) {
  auto &op = *static_cast<RouteOutput *>(data);
  const auto output = validIndex(*op.slot, MixerMaxStrips)
      ? op.owner->routeControls(static_cast<size_t>(*op.slot)).output : MixerNoDestination;
  *op.target = output == MixerNoDestination ? -1 : output;
  return 0;
}

int32_t routeStripControls(Instance *, void *data) {
  auto &op = *static_cast<RouteStripControls *>(data);
  const auto strip = validIndex(*op.slot, MixerMaxStrips)
      ? op.owner->routeControls(static_cast<size_t>(*op.slot)) : MixerRouteStrip{};
  *op.role = static_cast<uint8_t>(strip.role);
  *op.level = strip.levelDb;
  *op.pan = strip.pan;
  *op.gate = strip.gate;
  return 0;
}

int32_t routeSendControls(Instance *, void *data) {
  auto &op = *static_cast<RouteSendControls *>(data);
  const auto send = validIndex(*op.token, MixerMaxEntries)
      ? op.owner->routeSend(static_cast<size_t>(*op.token))
      : MixerRouteSend{0, MixerNoDestination, 0, false, 0, 0};
  *op.slot = send.destination == MixerNoDestination ? -1 : send.destination;
  *op.amount = send.amount;
  *op.gate = send.gate;
  return 0;
}

template <typename Op> bool validLane(const Op &op) {
  return validIndex(*op.slot, MixerMaxStrips) && validIndex(*op.lane, CsoundMaxAudioChannels);
}

int32_t routeRead(Instance *, void *data) {
  auto &op = *static_cast<RouteRead *>(data);
  const auto samples = op.h.insdshead->ksmps;
  if (validLane(op))
    op.owner->routeRead(static_cast<size_t>(*op.slot), static_cast<size_t>(*op.lane), op.audio, samples);
  else
    std::fill_n(op.audio, samples, 0.0);
  return 0;
}

int32_t routeSeed(Instance *, void *data) {
  auto &op = *static_cast<RouteWrite *>(data);
  if (validLane(op))
    op.owner->routeSeed(static_cast<size_t>(*op.slot), static_cast<size_t>(*op.lane),
                       op.audio, op.h.insdshead->ksmps);
  return 0;
}

int32_t routeAdd(Instance *, void *data) {
  auto &op = *static_cast<RouteWrite *>(data);
  if (validLane(op))
    op.owner->routeAdd(static_cast<size_t>(*op.slot), static_cast<size_t>(*op.lane),
                      op.audio, op.h.insdshead->ksmps);
  return 0;
}

int32_t routeMeter(Instance *, void *data) {
  auto &op = *static_cast<RouteMeter *>(data);
  if (validLane(op))
    op.owner->routeMeter(static_cast<size_t>(*op.slot), static_cast<size_t>(*op.lane),
                        op.audio, op.h.insdshead->ksmps, *op.trigger == 1);
  return 0;
}

int32_t routeChainCount(Instance *, void *data) {
  auto &op = *static_cast<Count *>(data);
  *op.output = validIndex(*op.siteInput, MixerMaxSites)
      ? op.owner->count(static_cast<size_t>(*op.siteInput)) : 0;
  return 0;
}

int32_t routeChainEntry(Instance *, void *data) {
  auto &op = *static_cast<Entry *>(data);
  const auto selected = validIndex(*op.siteInput, MixerMaxSites) && validIndex(*op.index, MixerMaxEntries)
      ? op.owner->entry(static_cast<size_t>(*op.siteInput), static_cast<size_t>(*op.index))
      : MixerRenderEntry{};
  *op.token = selected.slot;
  *op.mode = selected.mode;
  *op.elapsed = static_cast<double>(selected.elapsed);
  *op.initialGain = selected.initialGain;
  return 0;
}

#endif
} // namespace

MixerStartupResult readMixerStartup(std::string_view orchestra, MixerStartup &startup) {
  bool declared = false;
  size_t controlCount = 0, stringCount = 0;
  std::array<bool, MixerMaxEntries> seen{};
  while (!orchestra.empty()) {
    const auto end = orchestra.find('\n');
    auto line = orchestra.substr(0, end);
    if (end == std::string_view::npos)
      orchestra = {};
    else
      orchestra.remove_prefix(end + 1);
    if (!line.empty() && line.back() == '\r')
      line.remove_suffix(1);
    if (line == header) {
      if (declared)
        return MixerStartupResult::Invalid;
      declared = true;
      continue;
    }
    if (line == coldBankMarker) {
      if (!declared || startup.coldBank)
        return MixerStartupResult::Invalid;
      startup.coldBank = true;
    } else if (line == coldInstrumentMarker) {
      if (!declared || startup.coldInstruments)
        return MixerStartupResult::Invalid;
      startup.coldInstruments = true;
    } else if (isMarker(line, siteMarker)) {
      if (!declared || !readSite(line.substr(siteMarker.size()), startup, seen))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, stereoMarker)) {
      if (!declared || !readSlots(line.substr(stereoMarker.size()), startup.stereo))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, reactivateMarker)) {
      if (!declared || !readSlots(line.substr(reactivateMarker.size()), startup.historyFree))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, controlsMarker)) {
      if (!declared || !readControls(line.substr(controlsMarker.size()), startup.controls,
                                    controlCount, maxControls))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, stringsMarker)) {
      if (!declared || !readControls(line.substr(stringsMarker.size()), startup.strings,
                                    stringCount, maxStrings))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, routingMarker)) {
      auto fields = line.substr(routingMarker.size());
      if (!declared || startup.routeChannels != 0 ||
          !number(word(fields), startup.routeChannels, CsoundMaxAudioChannels + 1) ||
          !startup.routeChannels || !word(fields).empty())
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, routeStripMarker)) {
      if (!startup.routeChannels || !readRouteStrip(line.substr(routeStripMarker.size()), startup))
        return MixerStartupResult::Invalid;
    } else if (isMarker(line, routeSendMarker)) {
      if (!startup.routeChannels || !readRouteSend(line.substr(routeSendMarker.size()), startup))
        return MixerStartupResult::Invalid;
    }
  }
  if (!declared)
    return MixerStartupResult::Absent;
  if (startup.chains.empty() || (startup.coldInstruments && !startup.coldBank))
    return MixerStartupResult::Invalid;
  std::vector<std::string_view> ports;
  ports.reserve(controlCount + stringCount);
  for (size_t token = 0; token < startup.stereo.size(); ++token) {
    if ((startup.stereo[token] || startup.historyFree[token] || !startup.controls[token].empty() ||
         !startup.strings[token].empty()) && !seen[token])
      return MixerStartupResult::Invalid;
    for (const auto &name : startup.controls[token])
      ports.push_back(name);
    for (const auto &name : startup.strings[token])
      ports.push_back(name);
  }
  std::sort(ports.begin(), ports.end());
  if (std::adjacent_find(ports.begin(), ports.end()) != ports.end())
    return MixerStartupResult::Invalid;
  if (startup.routeChannels) {
    if (startup.chains.size() != startup.routes.strips.size() * 2 ||
        std::any_of(startup.routes.strips.begin(), startup.routes.strips.end(), [&](const auto &strip) {
          return strip.slot >= startup.routes.strips.size();
        }))
      return MixerStartupResult::Invalid;
    startup.chains.resize(MixerMaxSites);
    std::string diagnostic;
    if (!prepareMixerRoutingPlan(startup.routes, startup.chains, MixerMaxStrips, nullptr, diagnostic))
      return MixerStartupResult::Invalid;
  }
  return MixerStartupResult::Valid;
}

bool liveMixerHostBuilt() noexcept {
  // Use the Score host's plugin SDK and precision requirements.
  return runtimeScoreHostBuilt();
}

bool liveMixerHostAvailable() noexcept {
  return liveMixerHostBuilt() && CsoundLoader::scoreHostApi() &&
         CsoundLoader::csoundQueryGlobalVariable && CsoundLoader::csoundCreateGlobalVariable;
}

bool installLiveMixerHost(csound::CSOUND *cs, MixerRevisionPublication *publication,
                          size_t &installedOpcodes) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (!liveMixerHostAvailable())
    return false;
  auto slot = hostSlot(cs);
  if (!slot) {
    if (CsoundLoader::csoundCreateGlobalVariable(cs, hostKey, sizeof(*slot)) != 0)
      return false;
    slot = hostSlot(cs);
  }
  if (!slot)
    return false;
  struct Opcode {
    const char *name;
    size_t size;
    const char *outputs;
    const char *inputs;
    CsoundLoader::OpcodeCallback init;
    CsoundLoader::OpcodeCallback perform;
    CsoundLoader::OpcodeCallback deinit = nullptr;
  };
  const Opcode opcodes[] = {
      {"blueMixerBind", sizeof(Bind), "i", "", bind, nullptr},
      {"blueMixerColdInstalled", sizeof(ColdInstalled), "", "i", coldInstalled, nullptr},
      {"blueMixerColdReleased", sizeof(ColdInstalled), "", "i", nullptr, nullptr, coldReleased},
      {"blueMixerCount", sizeof(Count), "k", "i", initSite<Count>, count},
      {"blueMixerTopologyChanged", sizeof(Completed), "k", "", initCompleted, smoothTopology},
      {"blueMixerEnd", sizeof(Completed), "k", "", initCompleted, complete},
      {"blueMixerEntry", sizeof(Entry), "kkkk", "ik", initSite<Entry>, entry},
      {"blueMixerStereo", sizeof(Stereo), "k", "ii", initStereo, stereo},
      {"blueMixerGain", sizeof(Gain), "a", "kkk", initGain, gain},
      {"blueMixerRouteBegin", sizeof(RouteBegin), "k", "", initRoute<RouteBegin>, routeBegin},
      {"blueMixerRouteCount", sizeof(RouteCount), "k", "", initRoute<RouteCount>, routeCount},
      {"blueMixerRouteSlot", sizeof(RouteSlot), "k", "k", initRoute<RouteSlot>, routeSlot},
      {"blueMixerRouteOutput", sizeof(RouteOutput), "k", "k", initRoute<RouteOutput>, routeOutput},
      {"blueMixerRouteControls", sizeof(RouteStripControls), "kkkk", "k", initRoute<RouteStripControls>, routeStripControls},
      {"blueMixerRouteSend", sizeof(RouteSendControls), "kkk", "k", initRoute<RouteSendControls>, routeSendControls},
      {"blueMixerRouteRead", sizeof(RouteRead), "a", "ki", initRoute<RouteRead>, routeRead},
      {"blueMixerRouteSeed", sizeof(RouteWrite), "", "iia", initRoute<RouteWrite>, routeSeed},
      {"blueMixerRouteAdd", sizeof(RouteWrite), "", "kia", initRoute<RouteWrite>, routeAdd},
      {"blueMixerRouteMeter", sizeof(RouteMeter), "", "kiak", initRoute<RouteMeter>, routeMeter},
      {"blueMixerRouteChainCount", sizeof(Count), "k", "k", initRoute<Count>, routeChainCount},
      {"blueMixerRouteChainEntry", sizeof(Entry), "kkkk", "kk", initRoute<Entry>, routeChainEntry},
  };
  for (; installedOpcodes < std::size(opcodes); ++installedOpcodes) {
    const auto &op = opcodes[installedOpcodes];
    if (CsoundLoader::csoundAppendOpcode(cs, op.name, op.size, 0, op.outputs, op.inputs,
                                         op.init, op.perform, op.deinit) != 0)
      return false;
  }
  *slot = publication;
  return true;
#else
  (void)cs;
  (void)publication;
  (void)installedOpcodes;
  return false;
#endif
}

void clearLiveMixerHost(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (CsoundLoader::csoundQueryGlobalVariable) {
    if (auto slot = hostSlot(cs))
      *slot = nullptr;
  }
#else
  (void)cs;
#endif
}

MixerStringChannel reserveMixerString(csound::CSOUND *cs, const std::string &channel) {
#ifdef BLUE_CSOUND_OPCODE_SDK
  if (!CsoundLoader::csoundSetStringChannel)
    return {};
  void *raw = nullptr;
  constexpr auto kind = csound::CSOUND_STRING_CHANNEL | csound::CSOUND_INPUT_CHANNEL;
  if (CsoundLoader::csoundGetChannelPtr(cs, &raw, channel.c_str(), kind) != 0 || !raw)
    return {};
  auto &slot = *static_cast<STRINGDAT *>(raw);
  if (!slot.data || slot.size == 0)
    return {};
  const auto *end = std::find(slot.data, slot.data + std::min<size_t>(slot.size, MixerMaxStringBytes + 1), '\0');
  if (end == slot.data + std::min<size_t>(slot.size, MixerMaxStringBytes + 1))
    return {};
  if (slot.size <= MixerMaxStringBytes) {
    const std::string initial(slot.data, static_cast<size_t>(end - slot.data));
    const std::string reserved(MixerMaxStringBytes, ' ');
    CsoundLoader::csoundSetStringChannel(cs, channel.c_str(), reserved.c_str());
    CsoundLoader::csoundSetStringChannel(cs, channel.c_str(), initial.c_str());
  }
  // Stock Csound can grow the value without changing the channel's slot.
  return slot.data && slot.size > MixerMaxStringBytes ? MixerStringChannel{&slot.data, &slot.size}
                                                       : MixerStringChannel{};
#else
  (void)cs;
  (void)channel;
  return {};
#endif
}

} // namespace blue
