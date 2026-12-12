#include "StockOrchestraRevision.h"
#include "CsoundLoader.h"
#include "LiveOrchestraScope.h"

#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <cstdlib>
#include <iterator>
#include <map>
#include <unordered_set>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
#endif

namespace blue {
namespace {
using Outcome = OrchestraOutcome;
constexpr uint32_t maxAddress = 32767;
constexpr uint32_t privateCount = 15;
constexpr std::string_view header = ";@blue-live-orchestra-v1";
constexpr std::string_view sourceTag = ";@blue-live-orchestra-source ";
constexpr std::string_view fixedTag = ";@blue-live-orchestra-fixed ";
constexpr std::string_view pinnedTag = ";@blue-live-orchestra-pinned ";
constexpr std::string_view helperTag = ";@blue-live-orchestra-helper ";
constexpr std::string_view PinnedVoicePrefix =
    "iBlueSharedClock = p2\niBlueSharedDuration = p3\n"
    "p2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n";
constexpr std::string_view PinnedVoiceSuffix = "p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\n";
constexpr std::string_view routeTag = ";@blue-live-orchestra-route ";
constexpr std::string_view mixerTag = ";@blue-live-orchestra-mixer ";

std::string_view trim(std::string_view text) {
  const auto begin = text.find_first_not_of(" \t\r");
  if (begin == text.npos) return {};
  return text.substr(begin, text.find_last_not_of(" \t\r") - begin + 1);
}

std::string_view take(std::string_view &text, char separator = ' ') {
  const auto split = text.find(separator);
  const auto head = text.substr(0, split);
  text.remove_prefix(split == text.npos ? text.size() : split + 1);
  return head;
}

bool starts(std::string_view text, std::string_view prefix) {
  return text.substr(0, prefix.size()) == prefix;
}

uint32_t number(std::string_view text) {
  uint32_t result = 0;
  if (text.empty() || text.front() == '0') return 0;
  const auto parsed = std::from_chars(text.data(), text.data() + text.size(), result);
  return parsed.ec == std::errc{} && parsed.ptr == text.data() + text.size() && result <= maxAddress
      ? result : 0;
}

bool digit(char ch) { return ch >= '0' && ch <= '9'; }
bool letter(char ch) { return (ch >= 'A' && ch <= 'Z') || (ch >= 'a' && ch <= 'z'); }
bool identifierPart(char ch) { return letter(ch) || digit(ch) || ch == '_'; }

std::string_view word(std::string_view &text) {
  if (text.empty() || !letter(text.front())) return {};
  const auto end = std::find_if_not(text.begin(), text.end(), identifierPart);
  const auto result = text.substr(0, end - text.begin());
  text.remove_prefix(result.size());
  return result;
}

bool routeName(std::string_view name, char index) {
  return name.size() > 4 && name.size() <= 256 && name[name.size() - 2] == '_' && name.back() == index &&
      std::all_of(name.begin(), name.end(), identifierPart) &&
      (starts(name, "ga_bluemix_") || name == (index == '0' ? "ga_bluesub_Master_0" : "ga_bluesub_Master_1"));
}

using OpcodeNames = std::unordered_set<std::string>;

bool reservedHostName(std::string_view name) {
  return starts(name, "blue") ||
      (name.size() >= 5 && starts(name.substr(1), "blue") &&
       std::string_view("aikbsfw").find(name[0]) != name.npos);
}

bool knownExternalOperation(std::string_view name) {
  using namespace liveOrchestraScope;
  return std::find(std::begin(externalOperations), std::end(externalOperations), name) !=
      std::end(externalOperations) ||
      std::any_of(std::begin(externalPrefixes), std::end(externalPrefixes),
                  [name](auto prefix) { return starts(name, prefix); });
}

bool authoredGlobal(std::string_view name) {
  using liveOrchestraScope::globalRateOpcodeNames;
  return name.size() >= 2 && name.front() == 'g' &&
      std::string_view("aikSfwbBt").find(name[1]) != name.npos &&
      std::find(std::begin(globalRateOpcodeNames), std::end(globalRateOpcodeNames), name) ==
          std::end(globalRateOpcodeNames);
}

bool lexicalSource(std::string_view text, const OpcodeNames &declaredOpcodes,
                   bool allowForSeparator = false) {
  constexpr std::string_view symbols = " \t\r_+-*/%<>=&|!~^?:(),[].";
  while (!text.empty()) {
    if (letter(text.front()) || text.front() == '_') {
      const auto end = std::find_if_not(text.begin(), text.end(), identifierPart);
      const auto name = text.substr(0, end - text.begin());
      std::string lowercase(name);
      for (auto &ch : lowercase)
        if (ch >= 'A' && ch <= 'Z') ch = static_cast<char>(ch - 'A' + 'a');
      if (reservedHostName(lowercase) || authoredGlobal(name) ||
          knownExternalOperation(lowercase) || declaredOpcodes.count(std::string(name))) return false;
      if (name == "in") {
        if (!allowForSeparator) return false;
        allowForSeparator = false;
      }
      text.remove_prefix(name.size());
    } else {
      if ((!digit(text.front()) && symbols.find(text.front()) == symbols.npos) ||
          starts(text, "//") || starts(text, "/*") || starts(text, "*/")) return false;
      text.remove_prefix(1);
    }
  }
  return true;
}

bool writesPfield(std::string_view line) {
  // Look only for protected p-fields in the leading opcode output tuple.
  // Csound owns validation of the remaining instruction.
  for (auto name = word(line); !name.empty(); name = word(line)) {
    if (name.front() == 'p' && number(name.substr(1))) return true;
    line = trim(line);
    // A Csound output can be a typed local, structure member or array element.
    if (!line.empty() && line.front() == ':') {
      line.remove_prefix(1);
      word(line);
      line = trim(line);
    }
    while (!line.empty() && (line.front() == '.' || line.front() == '[')) {
      if (line.front() == '.') {
        line.remove_prefix(1);
        if (word(line).empty()) return false;
      } else {
        size_t depth = 1;
        line.remove_prefix(1);
        while (!line.empty() && depth > 0) {
          if (line.front() == '[') ++depth;
          if (line.front() == ']') --depth;
          line.remove_prefix(1);
        }
      }
      line = trim(line);
    }
    if (line.empty() || line.front() != ',') break;
    line = trim(line.substr(1));
  }
  return false;
}

bool stereoExpressions(std::string_view text) {
  int depth = 0;
  size_t comma = text.npos;
  for (size_t i = 0; i < text.size(); ++i) {
    switch (text[i]) {
    case '(':
    case '[': ++depth; break;
    case ')':
    case ']': --depth; break;
    case ',':
      if (depth == 0) {
        if (comma != text.npos) return false;
        comma = i;
      }
      break;
    }
  }
  return comma != text.npos && !trim(text.substr(0, comma)).empty() &&
      !trim(text.substr(comma + 1)).empty();
}

bool voiceBody(std::string_view text, const OrchestraTargetBinding &binding,
               const OpcodeNames &declaredOpcodes) {
  if (text.empty() || text.size() > OrchestraMaxSourceBytes) return false;
  unsigned outputs = 0;
  while (!text.empty()) {
    const auto line = trim(take(text, '\n'));
    if (line.empty()) continue;
    if (line.size() > 512) return false;
    auto args = line;
    const auto name = word(args);
    args = trim(args);
    if (binding.left.empty() && name == "outc") {
      if (declaredOpcodes.count("outc") || outputs != 0 || !stereoExpressions(args) ||
          !lexicalSource(args, declaredOpcodes)) return false;
      outputs = 2;
    } else if (!binding.left.empty() && (name == binding.left || name == binding.right)) {
      if (outputs > 1 || name != (outputs == 0 ? binding.left : binding.right) ||
          !starts(args, "+=") || trim(args.substr(2)).empty() ||
          !lexicalSource(args.substr(2), declaredOpcodes)) return false;
      ++outputs;
    } else if (outputs || writesPfield(line) ||
               !lexicalSource(line, declaredOpcodes, name == "for")) {
      return false;
    }
  }
  return outputs == 2;
}

bool coldHelper(std::string_view name) {
  for (const std::string_view prefix : {"+blueMixerColdRunner", "+blueMixerColdCleanup"}) {
    if (starts(name, prefix)) {
      name.remove_prefix(prefix.size());
      return name == "0" || (number(name) > 0 && number(name) < 16);
    }
  }
  return false;
}

#ifdef BLUE_CSOUND_OPCODE_SDK
INSTRTXT **instrumentList(csound::CSOUND *cs) noexcept {
  auto *sdk = reinterpret_cast<::CSOUND *>(cs);
  return sdk->GetInstrumentList ? sdk->GetInstrumentList(sdk) : nullptr;
}
#endif
} // namespace

struct StockOrchestraRevision::Target {
  OrchestraTargetBinding binding{};
  std::atomic<uint32_t> active{0};
  struct Slot {
    std::atomic<uint32_t> leases{0};
    std::atomic<bool> quarantined{false};
    double greatestP1 = 0; // Performer only. Conservatively kept until final deinit.
  };
  std::array<Slot, privateCount + 1> slots;
};

StockOrchestraRevision::StockOrchestraRevision(std::vector<OrchestraTargetBinding> bindings,
                                               uint32_t mixerAddress, std::vector<uint32_t> helpers,
                                               std::vector<std::string> coldHelpers,
                                               OpcodeNames declaredOpcodes)
    : targets_(std::make_unique<Target[]>(bindings.size())), count_(bindings.size()),
      mixerAddress_(mixerAddress), helpers_(std::move(helpers)), coldHelpers_(std::move(coldHelpers)),
      declaredOpcodes_(std::move(declaredOpcodes)) {
  for (size_t index = 0; index < count_; ++index) {
    targets_[index].binding = std::move(bindings[index]);
    targets_[index].active.store(targets_[index].binding.address, std::memory_order_relaxed);
  }
}

StockOrchestraRevision::~StockOrchestraRevision() = default;

bool liveOrchestraQualificationEnabled() noexcept {
  const char *setting = std::getenv("BLUE_TEST_LIVE_ORCHESTRA");
  return !setting || std::string_view(setting) != "0";
}

StockOrchestraRevision::Declaration StockOrchestraRevision::readStartup(
    std::string &orchestra, std::unique_ptr<StockOrchestraRevision> &plan) {
  const auto marker = orchestra.find(header);
  if (marker == std::string::npos) return Declaration::Absent;
  auto scan = std::string_view(orchestra);
  bool hasManifest = false;
  while (!scan.empty() && !hasManifest) hasManifest = trim(take(scan, '\n')) == header;
  if (!hasManifest) return Declaration::Absent;
  if (!liveOrchestraQualificationEnabled()) return Declaration::Invalid;
  bool declared = false;
  uint32_t mix = 0;
  std::map<uint32_t, OrchestraTargetBinding> bindings;
  std::map<uint32_t, uint32_t> helpers;
  std::map<uint32_t, std::pair<std::string, std::string>> routes;
  std::map<uint32_t, std::string_view> instruments;
  std::vector<std::string> coldHelpers;
  OpcodeNames declaredOpcodes;
  uint32_t current = 0;
  auto remaining = std::string_view(orchestra);
  while (!remaining.empty()) {
    const auto lineStart = remaining.data();
    auto line = trim(take(remaining, '\n'));
    if (line == header) {
      if (declared) return Declaration::Invalid;
      declared = true;
    } else if (starts(line, sourceTag) || starts(line, fixedTag) || starts(line, pinnedTag)) {
      const bool editable = starts(line, sourceTag);
      const bool pinned = starts(line, pinnedTag);
      line.remove_prefix(editable ? sourceTag.size() : pinned ? pinnedTag.size() : fixedTag.size());
      const auto target = number(take(line));
      const auto address = pinned ? target : number(take(line));
      if (!target || !address || bindings.count(target)) return Declaration::Invalid;
      uint32_t last = address;
      if (editable) {
        if (number(take(line)) != address + 1 || number(take(line)) != address + privateCount)
          return Declaration::Invalid;
        last += privateCount;
      }
      if (!line.empty()) return Declaration::Invalid;
      bindings.emplace(target, OrchestraTargetBinding{target, address, last, {}, {}, pinned});
    } else if (starts(line, helperTag)) {
      line.remove_prefix(helperTag.size());
      const auto target = number(take(line));
      const auto address = number(take(line));
      if (!target || !address || !line.empty() || !helpers.emplace(target, address).second)
        return Declaration::Invalid;
    } else if (starts(line, routeTag)) {
      line.remove_prefix(routeTag.size());
      const auto target = number(take(line));
      const auto left = take(line), right = take(line);
      if (!target || !line.empty() || routes.count(target) || !routeName(left, '0') || !routeName(right, '1') ||
          left.substr(0, left.size() - 1) != right.substr(0, right.size() - 1)) return Declaration::Invalid;
      routes.emplace(target, std::pair<std::string, std::string>{left, right});
    } else if (starts(line, mixerTag)) {
      line.remove_prefix(mixerTag.size());
      if (mix || !(mix = number(line))) return Declaration::Invalid;
    } else {
      line = trim(line.substr(0, line.find(';')));
      auto tokens = line;
      const auto first = word(tokens);
      tokens = trim(tokens);
      if (first == "instr") {
        if (current != 0) return Declaration::Invalid;
        if (const auto address = number(tokens); address != 0) {
          if (!instruments.emplace(address, remaining).second) return Declaration::Invalid;
          current = address;
        } else if (coldHelper(tokens)) {
          const auto name = tokens.substr(1);
          if (std::find(coldHelpers.begin(), coldHelpers.end(), name) != coldHelpers.end())
            return Declaration::Invalid;
          coldHelpers.emplace_back(name);
        } else return Declaration::Invalid;
      } else if (first == "endin" && current != 0) {
        auto &body = instruments.at(current);
        body = body.substr(0, static_cast<size_t>(lineStart - body.data()));
        current = 0;
      } else if (first == "opcode") {
        const auto name = word(tokens);
        if (name.empty() || starts(name, "blueOrchestra") ||
            name == "blueSharedVoice" || name == "blueSharedTime")
          return Declaration::Invalid;
        declaredOpcodes.emplace(name);
      }
    }
  }
  if (!declared || current != 0 || bindings.empty() ||
      instruments.size() != bindings.size() + helpers.size() + (mix != 0)) return Declaration::Invalid;
  std::map<uint32_t, std::pair<uint32_t, uint32_t>> order;
  std::vector<uint32_t> helperAddresses;
  for (const auto &[target, address] : helpers) {
    if (!instruments.count(address)) return Declaration::Invalid;
    order.emplace(target, std::pair{address, address});
    helperAddresses.push_back(address);
  }
  std::vector<OrchestraTargetBinding> validated;
  std::string stubs;
  for (auto &[target, binding] : bindings) {
    const auto address = binding.address;
    const auto body = instruments.find(address);
    const auto prefix = binding.pinned ? PinnedVoicePrefix : OrchestraVoicePrefix;
    const auto suffix = binding.pinned ? PinnedVoiceSuffix : OrchestraVoiceSuffix;
    if (body == instruments.end() || !starts(body->second, prefix) ||
        !order.emplace(target, std::pair{address, binding.last}).second) return Declaration::Invalid;
    const auto end = body->second.rfind(suffix);
    if (end == std::string_view::npos || end < prefix.size() ||
        !trim(body->second.substr(end + suffix.size())).empty()) return Declaration::Invalid;
    if (binding.editable()) {
      const auto route = routes.find(target);
      if ((route != routes.end()) != (mix != 0)) return Declaration::Invalid;
      if (route != routes.end()) {
        binding.left = route->second.first;
        binding.right = route->second.second;
        routes.erase(route);
      }
      if (!voiceBody(body->second.substr(prefix.size(), end - prefix.size()), binding, declaredOpcodes))
        return Declaration::Invalid;
      for (auto address = binding.address + 1; address <= binding.last; ++address)
        stubs += "\ninstr " + std::to_string(address) + "\nendin\n";
    }
    validated.push_back(std::move(binding));
  }
  // A fully fixed orchestra still uses the address and clock projection for
  // shared playback. Only replacement preparation needs an editable target.
  if (!routes.empty() || (mix && !instruments.count(mix))) return Declaration::Invalid;
  if (mix) {
    uint32_t publicMixer = 1;
    while (order.count(publicMixer)) ++publicMixer;
    order.emplace(publicMixer, std::pair{mix, mix});
  }
  uint32_t previous = 0;
  for (const auto &[target, addresses] : order) {
    if (addresses.first <= previous) return Declaration::Invalid;
    previous = addresses.second;
  }
  plan.reset(new StockOrchestraRevision(std::move(validated), mix, std::move(helperAddresses),
                                         std::move(coldHelpers), std::move(declaredOpcodes)));
  orchestra += stubs;
  return Declaration::Valid;
}

const OrchestraTargetBinding *StockOrchestraRevision::binding(uint32_t target) const noexcept {
  const auto *match = find(target);
  return match ? &match->binding : nullptr;
}

StockOrchestraRevision::Target *StockOrchestraRevision::find(uint32_t target) const noexcept {
  auto *end = targets_.get() + count_;
  auto *match = std::lower_bound(targets_.get(), end, target, [](const auto &entry, uint32_t key) {
    return entry.binding.target < key;
  });
  return match != end && match->binding.target == target ? match : nullptr;
}

bool StockOrchestraRevision::confirm(csound::CSOUND *cs) noexcept {
#ifdef BLUE_CSOUND_OPCODE_SDK
  const auto list = instrumentList(cs);
  if (!list) return false;
  for (size_t index = 0; index < count_; ++index) {
    const auto &binding = targets_[index].binding;
    for (auto address = binding.address; address <= binding.last; ++address) {
      if (!list[address]) return false;
    }
  }
  for (const auto helper : helpers_) {
    if (!list[helper]) return false;
  }
  for (const auto &helper : coldHelpers_) {
    const auto address = CsoundLoader::csoundGetInstrNumber(cs, helper.c_str());
    if (address <= 0 || address > maxAddress || occupies(address)) return false;
  }
  if (mixerAddress_ && !list[mixerAddress_]) return false;
  // Address verification also protects ordinary scheduled playback on stock
  // versions or audio profiles that have not qualified for private compilation.
  const auto rate = CsoundLoader::csoundGetSr(cs);
  const auto quantum = CsoundLoader::csoundGetKsmps(cs);
  ready_ = CsoundLoader::csoundGetVersion() == 7010 && CsoundLoader::csoundGetSizeOfMYFLT() == sizeof(double) &&
      (rate == 44100 || rate == 48000) && CsoundLoader::csoundGetChannels(cs, 0) == 2 &&
      quantum >= 1 && quantum <= 1024 && (quantum & (quantum - 1)) == 0;
  return true;
#else
  return false;
#endif
}

bool StockOrchestraRevision::occupies(uint32_t address) const noexcept {
  if (address == mixerAddress_ || std::find(helpers_.begin(), helpers_.end(), address) != helpers_.end())
    return true;
  for (size_t index = 0; index < count_; ++index) {
    const auto &binding = targets_[index].binding;
    if (address >= binding.address && address <= binding.last) return true;
  }
  return false;
}

int32_t StockOrchestraRevision::startHelpers(csound::CSOUND *cs) const noexcept {
  const auto errors = CsoundLoader::csoundErrCnt(cs);
  for (const auto address : helpers_) {
    const double note[]{static_cast<double>(address), 0, -1};
    CsoundLoader::csoundEvent(cs, 0, note, 3, 0);
  }
  return errors;
}

bool StockOrchestraRevision::helpersStartedWithoutError(csound::CSOUND *cs,
                                                        int32_t previousErrors) const noexcept {
  return CsoundLoader::csoundErrCnt(cs) == previousErrors;
}

OrchestraPreparation StockOrchestraRevision::prepare(csound::CSOUND *cs, const OrchestraRevisionRequest &intent) {
  auto *target = find(intent.target);
  if (!ready_ || !target || !target->binding.editable())
    return {Outcome::Unsupported, 0, "This source has no ordered private addresses"};
  if (!voiceBody(intent.source, target->binding, declaredOpcodes_))
    return {Outcome::Invalid, 0, "Source changes the startup mixer route or uses a dependency outside the instrument"};
  const auto &binding = target->binding;
  const auto current = target->active.load(std::memory_order_acquire);
  uint32_t lastLeased = 0;
  for (auto address = binding.address; address <= binding.last; ++address) {
    if (target->slots[address - binding.address].leases.load(std::memory_order_acquire)) lastLeased = address;
  }
  uint32_t address = 0;
  const auto first = lastLeased ? std::max(lastLeased, current) + 1 : binding.address;
  for (auto candidate = first; candidate <= binding.last; ++candidate) {
    if (candidate != current && !target->slots[candidate - binding.address].quarantined.load(std::memory_order_relaxed)) {
      address = candidate;
      break;
    }
  }
  if (!address) return {Outcome::Capacity, 0, "No private address can precede the following source and follow every active version"};
  const auto orc = "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix) +
      intent.source + "\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  if (programs_.load(std::memory_order_relaxed) >= OrchestraMaxPrograms ||
      bytes_.load(std::memory_order_relaxed) > OrchestraMaxCompiledBytes - orc.size())
    return {Outcome::Capacity, 0, "The source compiler budget is full for this performance"};
#ifdef BLUE_CSOUND_OPCODE_SDK
  reserved_.store(address, std::memory_order_release);
  programs_.fetch_add(1, std::memory_order_relaxed);
  bytes_.fetch_add(static_cast<uint32_t>(orc.size()), std::memory_order_relaxed);
  const auto before = instrumentList(cs);
  const auto *prior = before ? before[address] : nullptr;
  const auto compiled = CsoundLoader::csoundCompileOrc(cs, orc.c_str(), 0);
  const auto after = instrumentList(cs);
  if (compiled != 0 || !after || !after[address] || after[address] == prior) {
    // A syntax or type error leaves the original private template intact.
    // Keep that address reusable so correcting the instrument can succeed.
    // If the compiler changed the entry despite failure, quarantine it.
    releaseReservation(address, !after || !prior || after[address] != prior || compiled == 0);
    return {Outcome::CompileFailure, 0, "Csound could not prepare the private source. See Csound output"};
  }
  return {Outcome::Ready, address, {}};
#else
  return {Outcome::Unsupported, 0, "The stock instrument compiler is unavailable"};
#endif
}

void StockOrchestraRevision::releaseReservation(uint32_t address, bool quarantine) noexcept {
  if (quarantine) {
    for (size_t n = 0; n < count_; ++n) {
      auto &target = targets_[n];
      if (address < target.binding.address || address > target.binding.last) continue;
      target.slots[address - target.binding.address].quarantined.store(true, std::memory_order_release);
      break;
    }
  }
  reserved_.compare_exchange_strong(address, 0, std::memory_order_acq_rel);
}

void StockOrchestraRevision::reportBudget(OrchestraRevisionReceipt &status) const noexcept {
  status.programs = programs_.load(std::memory_order_relaxed);
  status.sourceBytes = bytes_.load(std::memory_order_relaxed);
  const auto reserved = reserved_.load(std::memory_order_acquire);
  for (size_t n = 0; n < count_; ++n) {
    auto &target = targets_[n];
    if (!target.binding.editable()) continue;
    const auto current = target.active.load(std::memory_order_acquire);
    for (auto address = target.binding.address; address <= target.binding.last; ++address) {
      const auto &slot = target.slots[address - target.binding.address];
      const auto leases = slot.leases.load(std::memory_order_acquire);
      if (current == address) status.active += leases;
      else if (leases) status.draining += leases;
      else if (reserved != address && !slot.quarantined.load(std::memory_order_relaxed)) ++status.available;
    }
  }
}

bool StockOrchestraRevision::admitsP1(double p1) const noexcept {
  const auto integer = std::trunc(p1);
  const auto *target = integer > 0 && integer <= maxAddress ? find(static_cast<uint32_t>(integer)) : nullptr;
  if (!target) return false;
  const auto fraction = p1 - integer;
  const auto address = static_cast<double>(target->binding.last);
  return (address + fraction) - address == fraction;
}

double StockOrchestraRevision::dispatchP1(double p1) const noexcept {
  const auto integer = std::trunc(p1);
  const auto *target = integer > 0 && integer <= maxAddress ? find(static_cast<uint32_t>(integer)) : nullptr;
  if (!target) return 0;
  return target->active.load(std::memory_order_relaxed) + (p1 - integer);
}

void StockOrchestraRevision::hold(double p1, double dispatched) noexcept {
  auto *target = find(static_cast<uint32_t>(p1));
  if (!target || !target->binding.editable()) return;
  auto &slot = target->slots[static_cast<uint32_t>(dispatched) - target->binding.address];
  slot.greatestP1 = std::max(slot.greatestP1, p1);
  slot.leases.fetch_add(1, std::memory_order_release);
}

void StockOrchestraRevision::retire(double p1, double dispatched) noexcept {
  auto *target = find(static_cast<uint32_t>(p1));
  if (!target || !target->binding.editable()) return;
  auto &slot = target->slots[static_cast<uint32_t>(dispatched) - target->binding.address];
  if (slot.leases.fetch_sub(1, std::memory_order_release) == 1) slot.greatestP1 = 0;
}

bool StockOrchestraRevision::canUse(uint32_t key, uint32_t address, double lowestPossibleP1) const noexcept {
  const auto *target = find(key);
  if (!target || !target->binding.editable()) return true;
  const auto &binding = target->binding;
  if (!address) address = target->active.load(std::memory_order_relaxed);
  for (auto earlier = binding.address; earlier <= binding.last; ++earlier) {
    const auto &slot = target->slots[earlier - binding.address];
    if (earlier != address && slot.leases.load(std::memory_order_relaxed) &&
        (earlier > address || slot.greatestP1 > lowestPossibleP1)) return false;
  }
  return true;
}

bool StockOrchestraRevision::canAdopt(uint32_t key, uint32_t address, double lowestPossibleP1) noexcept {
  auto *target = find(key);
  if (!target || !target->binding.editable() || reserved_.load(std::memory_order_acquire) != address ||
      address < target->binding.address ||
      address > target->binding.last || !canUse(key, address, lowestPossibleP1)) return false;
  auto &slot = target->slots[address - target->binding.address];
  if (slot.leases.load(std::memory_order_relaxed) || slot.quarantined.load(std::memory_order_acquire))
    return false;
  target->active.store(address, std::memory_order_release);
  releaseReservation(address, false);
  return true;
}

} // namespace blue
