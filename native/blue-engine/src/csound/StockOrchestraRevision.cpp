#include "StockOrchestraRevision.h"
#include "CsoundLoader.h"
#include "LiveOrchestraScope.h"
#include "RuntimeScoreHost.h"

#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <iterator>
#include <map>
#include <unordered_map>
#include <unordered_set>

#ifdef BLUE_CSOUND_OPCODE_SDK
#include <csdl.h>
#endif

namespace blue {
#ifdef BLUE_CSOUND_OPCODE_SDK
static_assert(CsoundMaxAudioChannels == MAXCHNLS, "Update the Csound output bound with the SDK");
#endif

namespace {
using Outcome = OrchestraOutcome;
constexpr uint32_t maxAddress = 32767;
constexpr uint32_t privateCount = 15;
constexpr std::string_view header = ";@blue-live-orchestra-v1";
constexpr std::string_view sourceTag = ";@blue-live-orchestra-source ";
constexpr std::string_view coldTag = ";@blue-live-orchestra-cold ";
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
  if (text.empty() || (!letter(text.front()) && text.front() != '_' && !starts(text, "0dbfs")))
    return {};
  const auto end = std::find_if_not(text.begin(), text.end(), identifierPart);
  const auto result = text.substr(0, end - text.begin());
  text.remove_prefix(result.size());
  return result;
}

std::string_view routePrefix(std::string_view name, size_t index) {
  if (name.size() > 256) return {};
  const auto split = name.rfind('_');
  if (split == name.npos || name.substr(split + 1) != std::to_string(index)) return {};
  const auto prefix = name.substr(0, split);
  constexpr std::string_view source = "ga_bluemix_";
  if (prefix == "ga_bluesub_Master" ||
      (starts(prefix, source) && prefix.size() > source.size() &&
       std::all_of(prefix.begin() + source.size(), prefix.end(), digit))) return prefix;
  return {};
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

bool stockOutput(std::string_view name) {
  using liveOrchestraScope::directOutputs;
  return std::find(std::begin(directOutputs), std::end(directOutputs), name) !=
      std::end(directOutputs);
}

bool generatedWidgetName(std::string_view name) {
  for (const std::string_view prefix : {"gk_blue_auto", "gS_blue_str"}) {
    if (!starts(name, prefix)) continue;
    const auto index = name.substr(prefix.size());
    return !index.empty() && std::all_of(index.begin(), index.end(), digit);
  }
  return false;
}

bool runtimeGlobalName(std::string_view name) {
  return name.size() > 3 && name.front() == 'g' &&
      (starts(name.substr(2), "_blue") || starts(name.substr(2), "bluemixercold") ||
       starts(name.substr(2), "bluereference"));
}

std::string lowercaseName(std::string_view name) {
  std::string lowercase(name);
  for (auto &ch : lowercase)
    if (ch >= 'A' && ch <= 'Z') ch = static_cast<char>(ch - 'A' + 'a');
  return lowercase;
}

bool lexicalSource(std::string_view text, bool allowForSeparator = false) {
  constexpr std::string_view symbols = " \t\r_+-*/%<>=&|!~^?:(),[].";
  while (!text.empty()) {
    if (letter(text.front()) || text.front() == '_' || starts(text, "0dbfs")) {
      const auto end = std::find_if_not(text.begin(), text.end(), identifierPart);
      const auto name = text.substr(0, end - text.begin());
      const auto lowercase = lowercaseName(name);
      if (reservedHostName(lowercase) ||
          (runtimeGlobalName(lowercase) && !generatedWidgetName(name)) ||
          knownExternalOperation(lowercase)) return false;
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

// Match the writable positions checked by checkVoiceOutputs in @blue/data.
// Check the iterator of a counter opcode, but allow reads in the loop bound.
bool writesProtectedOutput(std::string_view line, std::string_view remaining) {
  using namespace liveOrchestraScope;
  auto name = word(line);
  if (name == "for") {
    line = trim(line);
    name = word(line);
  } else if (std::find(std::begin(counterOperations), std::end(counterOperations), name) !=
             std::end(counterOperations)) {
    line = trim(line);
    if (starts(line, ":") || starts(line, ".")) {
      line.remove_prefix(1);
      word(line);
    }
    // A parenthesized counter can start on the next physical line.
    auto begin = line.find_first_not_of(" \t\r,(+");
    if (begin == line.npos) {
      line = remaining;
      begin = line.find_first_not_of(" \t\r\n,(+");
      if (begin == line.npos) return false;
    }
    line.remove_prefix(begin);
    name = word(line);
    line = {};
  }
  for (; !name.empty(); name = word(line)) {
    // Reject legacy global destinations before Csound can register one from
    // a rejected draft. The lexical guard also excludes @global declarations.
    const bool global = name.size() >= 2 && name.front() == 'g' &&
        std::string_view("aikSfwbBt").find(name[1]) != std::string_view::npos;
    if (global || (name.front() == 'p' && number(name.substr(1))) ||
        std::find(std::begin(readOnlyGlobals), std::end(readOnlyGlobals), name) !=
            std::end(readOnlyGlobals)) return true;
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

bool writesProtectedValue(std::string_view line, std::string_view remaining) {
  auto afterLabel = line;
  if (!word(afterLabel).empty() && (starts(afterLabel, ": ") || starts(afterLabel, ":\t")))
    line = trim(afterLabel.substr(1));
  if (writesProtectedOutput(line, remaining)) return true;
  // Csound permits a statement on the same line after these keywords.
  while (!line.empty()) {
    const auto token = word(line);
    if (token.empty()) line.remove_prefix(1);
    else if ((token == "do" || token == "else" || token == "elseif" || token == "then" ||
              token == "ithen" || token == "kthen" || token == "break" || token == "continue") &&
             writesProtectedOutput(trim(line), remaining)) return true;
  }
  return false;
}

size_t outputExpressionCount(std::string_view text) {
  // A statement can use an argument list in parentheses. Preserve any
  // parentheses belonging to the first expression of an ordinary statement.
  if (starts(text, "(")) {
    int depth = 1;
    for (size_t i = 1; i < text.size(); ++i) {
      if (text[i] == '(') ++depth;
      if (text[i] == ')' && --depth == 0) {
        if (i + 1 == text.size()) text = text.substr(1, i - 1);
        break;
      }
    }
  }
  int depth = 0;
  size_t start = 0, arguments = 1;
  for (size_t i = 0; i < text.size(); ++i) {
    switch (text[i]) {
    case '(':
    case '[': ++depth; break;
    case ')':
    case ']':
      if (--depth < 0) return 0;
      break;
    case ',':
      if (depth == 0) {
        if (trim(text.substr(start, i - start)).empty()) return 0;
        ++arguments;
        start = i + 1;
      }
      break;
    }
  }
  return depth == 0 && !trim(text.substr(start)).empty() ? arguments : 0;
}

bool voiceBody(std::string_view text, const OrchestraTargetBinding &binding,
               const OpcodeNames &declaredOpcodes) {
  if (text.empty()) return false;
  const bool direct = binding.mixerRoute.empty();
  size_t outputs = 0;
  int parens = 0;
  while (!text.empty()) {
    const auto line = trim(take(text, '\n'));
    if (line.empty()) continue;
    const bool continued = parens > 0;
    for (const char ch : line) {
      if (ch == '(') ++parens;
      if (ch == ')') --parens;
    }
    auto args = line;
    const auto name = word(args);
    args = trim(args);
    if (direct && stockOutput(name)) {
      const bool paired = name == "outch";
      const auto count = outputExpressionCount(args);
      // Stock outch checks for a trailing unmatched selector during performance.
      if (declaredOpcodes.count(std::string(name)) || count == 0 ||
          (paired && count % 2 != 0) || !lexicalSource(args)) return false;
      ++outputs;
    } else if (outputs < binding.mixerRoute.size() && name == binding.mixerRoute[outputs]) {
      if (!starts(args, "+=") || trim(args.substr(2)).empty() ||
          !lexicalSource(args.substr(2))) return false;
      ++outputs;
    } else if ((!direct && outputs) || (!continued && writesProtectedValue(line, text)) ||
               !lexicalSource(line, name == "for")) {
      return false;
    }
  }
  return outputs != 0;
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

std::string_view argumentName(const ARG &arg) {
  if ((arg.type == ARG_GLOBAL || arg.type == ARG_LOCAL) && arg.argPtr) {
    const auto *variable = static_cast<const CS_VARIABLE *>(arg.argPtr);
    if (variable->varName) return variable->varName;
  }
  return {};
}

bool mutatesFirstInput(std::string_view name) {
  using liveOrchestraScope::counterOperations;
  return starts(name, "##array_set") || name == "##array_init" ||
      name == "trim" || name == "trim_i" || name == "trimi" || name == "vincr" ||
      std::find(std::begin(counterOperations), std::end(counterOperations), name) !=
          std::end(counterOperations);
}

using InstalledUdos = std::unordered_map<const void *, const INSTRTXT *>;

bool compatibleCompiledVoice(const INSTRTXT *voice, const OrchestraTargetBinding &binding,
                             const InstalledUdos &installed) {
  // Csound's compiled templates expose the selected opcode overload and the
  // actual storage of its operands. UDO inputs can alias their caller, so
  // carry protected operands through the resolved call graph.
  struct Invocation {
    const INSTRTXT *definition;
    std::string protectedInputs;
  };
  std::unordered_map<const void *, std::unordered_set<std::string>> visited;
  std::vector<Invocation> pending{{voice, {}}};
  while (!pending.empty()) {
    auto invocation = std::move(pending.back());
    pending.pop_back();
    const bool udo = invocation.definition != voice;
    std::unordered_set<const void *> protectedLocals;
    const auto protectedValue = [&](const ARG &arg) {
      using liveOrchestraScope::readOnlyGlobals;
      const auto name = argumentName(arg);
      return arg.type == ARG_GLOBAL || arg.type == ARG_PFIELD ||
          (arg.type == ARG_LOCAL && protectedLocals.count(arg.argPtr)) ||
          std::find(std::begin(readOnlyGlobals), std::end(readOnlyGlobals), name) !=
              std::end(readOnlyGlobals);
    };
    for (auto *op = invocation.definition->nxtop; op; op = op->nxtop) {
      const auto &text = op->t;
      if (!text.oentry || !text.oentry->opname) return false;
      const auto resolved = std::string_view(text.oentry->opname);
      const auto name = resolved.substr(0, resolved.find('.'));
      if (const auto *identity = text.oentry->useropinfo) {
        const auto dependency = installed.find(identity);
        if (dependency == installed.end()) return false;
        std::string mask;
        for (auto *arg = text.inArgs; arg; arg = arg->next)
          mask.push_back(protectedValue(*arg) ? '1' : '0');
        if (visited[identity].insert(mask).second)
          pending.push_back({dependency->second, std::move(mask)});
      } else if (name == "endin" || name == "endop") {
        break;
      } else if (!udo && (name == "blueOrchestraVoice" || name == "blueOrchestraTime")) {
        // Solely the generated private wrapper may write p1, p2 and p3.
        continue;
      } else if (udo && name == "xin") {
        size_t index = 0;
        for (auto *arg = text.outArgs; arg; arg = arg->next, ++index) {
          if (protectedValue(*arg)) return false;
          if (index < invocation.protectedInputs.size() && invocation.protectedInputs[index] == '1')
            protectedLocals.insert(arg->argPtr);
        }
        continue;
      } else if (!(udo && (name == "xout" || name == "setksmps")) &&
                 !(!udo && binding.mixerRoute.empty() && stockOutput(name))) {
        const auto lowercase = lowercaseName(name);
        // Managed Opcode objects dispatch through runtime state. There is no
        // resolved declaration here whose dependencies we can verify.
        const bool managedCall = (name == "init" || name == "run") && text.oentry->intypes &&
            starts(text.oentry->intypes, ":Opcode;");
        if (managedCall || (text.oentry->flags & (TW | ZW | _CW)) || reservedHostName(lowercase) ||
            knownExternalOperation(lowercase)) return false;
      }
      for (auto *arg = text.outArgs; arg; arg = arg->next) {
        if (!protectedValue(*arg)) continue;
        const auto output = argumentName(*arg);
        if (udo || name != "##addin" ||
            std::find(binding.mixerRoute.begin(), binding.mixerRoute.end(), output) ==
                binding.mixerRoute.end()) return false;
      }
      for (auto *arg = text.inArgs; arg; arg = arg->next) {
        const auto input = argumentName(*arg);
        if (arg->type == ARG_GLOBAL && runtimeGlobalName(lowercaseName(input)) &&
            !generatedWidgetName(input)) return false;
        if (((text.oentry->flags & WI) || name == "clear" ||
             (arg == text.inArgs && mutatesFirstInput(name))) && protectedValue(*arg)) return false;
      }
    }
  }
  return true;
}

#endif
} // namespace

struct StockOrchestraRevision::StartupDependencies {
#ifdef BLUE_CSOUND_OPCODE_SDK
  InstalledUdos udos;
#endif
};

struct StockOrchestraRevision::Target {
  OrchestraTargetBinding binding{};
  std::atomic<uint64_t> owner{0};
  std::atomic<uint64_t> lastOwner{0};
  // The worker must never combine a pre-rollback current address with a
  // post-rollback predecessor and overwrite the restored instrument.
  std::atomic<uint64_t> addresses{0};
  std::atomic<uint64_t> inputBindingRevision{0};
  std::pair<uint32_t, uint32_t> activeAddresses(std::memory_order order) const noexcept {
    const auto pair = addresses.load(order);
    return {static_cast<uint32_t>(pair), static_cast<uint32_t>(pair >> 32)};
  }
  void setAddresses(uint32_t current, uint32_t previous = 0) noexcept {
    inputBindingRevision.fetch_add(1, std::memory_order_acq_rel);
    addresses.store((uint64_t{previous} << 32) | current, std::memory_order_release);
    inputBindingRevision.fetch_add(1, std::memory_order_release);
  }
  uint64_t replacementRequest = 0; // Performer publishes and restores only.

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
      mixerAddress_(mixerAddress), helpers_(std::move(helpers)), helperReady_(helpers_.size()),
      coldHelpers_(std::move(coldHelpers)),
      declaredOpcodes_(std::move(declaredOpcodes)) {
  for (size_t index = 0; index < count_; ++index) {
    auto &target = targets_[index];
    target.binding = std::move(bindings[index]);
    target.lastOwner.store(target.binding.target, std::memory_order_relaxed);
    if (!target.binding.dormant) {
      target.owner.store(target.binding.target, std::memory_order_relaxed);
      target.setAddresses(target.binding.address);
    }
  }
}

StockOrchestraRevision::~StockOrchestraRevision() = default;

StockOrchestraRevision::Declaration StockOrchestraRevision::readStartup(
    std::string &orchestra, std::unique_ptr<StockOrchestraRevision> &plan) {
  const auto marker = orchestra.find(header);
  if (marker == std::string::npos) return Declaration::Absent;
  auto scan = std::string_view(orchestra);
  bool hasManifest = false;
  while (!scan.empty() && !hasManifest) hasManifest = trim(take(scan, '\n')) == header;
  if (!hasManifest) return Declaration::Absent;
  bool declared = false;
  uint32_t mix = 0, mixerTarget = 0;
  std::map<uint32_t, OrchestraTargetBinding> bindings;
  std::map<uint32_t, uint32_t> helpers;
  std::map<uint32_t, std::vector<std::string>> routes;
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
    } else if (starts(line, sourceTag) || starts(line, coldTag) || starts(line, fixedTag) || starts(line, pinnedTag)) {
      const bool dormant = starts(line, coldTag);
      const bool editable = dormant || starts(line, sourceTag);
      const bool pinned = starts(line, pinnedTag);
      line.remove_prefix(dormant ? coldTag.size() : editable ? sourceTag.size() : pinned ? pinnedTag.size() : fixedTag.size());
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
      bindings.emplace(target, OrchestraTargetBinding{target, address, last, {}, pinned, dormant});
    } else if (starts(line, helperTag)) {
      line.remove_prefix(helperTag.size());
      const auto target = number(take(line));
      const auto address = number(take(line));
      if (!target || !address || !line.empty() || !helpers.emplace(target, address).second)
        return Declaration::Invalid;
    } else if (starts(line, routeTag)) {
      line.remove_prefix(routeTag.size());
      const auto target = number(take(line));
      if (!target || routes.count(target)) return Declaration::Invalid;
      std::vector<std::string> route;
      std::string_view prefix;
      while (!line.empty()) {
        if (route.size() >= CsoundMaxAudioChannels) return Declaration::Invalid;
        const auto name = take(line);
        const auto next = routePrefix(name, route.size());
        if (next.empty() || (!prefix.empty() && prefix != next)) return Declaration::Invalid;
        prefix = next;
        route.emplace_back(name);
      }
      if (route.empty()) return Declaration::Invalid;
      routes.emplace(target, std::move(route));
    } else if (starts(line, mixerTag)) {
      line.remove_prefix(mixerTag.size());
      const bool publicTarget = line.find(' ') != line.npos;
      if (mix || !(mix = number(take(line)))) return Declaration::Invalid;
      if (publicTarget && !(mixerTarget = number(line))) return Declaration::Invalid;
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
  std::vector<size_t> helperEndOffsets;
  for (const auto &[target, address] : helpers) {
    const auto body = instruments.find(address);
    if (body == instruments.end()) return Declaration::Invalid;
    order.emplace(target, std::pair{address, address});
    helperAddresses.push_back(address);
    helperEndOffsets.push_back(static_cast<size_t>(body->second.data() +
        body->second.size() - orchestra.data()));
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
        binding.mixerRoute = std::move(route->second);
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
  if (mixerTarget && !order.emplace(mixerTarget, std::pair{mix, mix}).second)
    return Declaration::Invalid;
  uint32_t previous = 0;
  for (const auto &[target, addresses] : order) {
    if (addresses.first <= previous) return Declaration::Invalid;
    // Legacy manifests only claim a physical mixer address. It must be
    // outside the source banks, but has no public target to order against.
    if (!mixerTarget && mix >= addresses.first && mix <= addresses.second)
      return Declaration::Invalid;
    previous = addresses.second;
  }
  plan.reset(new StockOrchestraRevision(std::move(validated), mix, std::move(helperAddresses),
                                         std::move(coldHelpers), std::move(declaredOpcodes)));
  // This marker runs at i-time only if this helper reaches the end of init.
  // It attributes completion to its own instance even when a scheduled voice
  // fails in the same control block.
  std::sort(helperEndOffsets.rbegin(), helperEndOffsets.rend());
  for (const auto offset : helperEndOffsets)
    orchestra.insert(offset, "blueOrchestraHelperReady\n");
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

bool StockOrchestraRevision::confirm(csound::CSOUND *cs) {
#ifdef BLUE_CSOUND_OPCODE_SDK
  const auto list = instrumentList(cs);
  if (!list) return false;
  const auto channels = CsoundLoader::csoundGetChannels(cs, 0);
  for (size_t index = 0; index < count_; ++index) {
    const auto &binding = targets_[index].binding;
    if (!binding.mixerRoute.empty() && binding.mixerRoute.size() != channels) return false;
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
  auto dependencies = std::make_unique<StartupDependencies>();
  // Capture immutable UDO templates before starting performance. Csound
  // owns them until session reset. Private source and mixer revisions use
  // distinct definitions, so validation never walks a mutable instrument list.
  for (const auto *definition = list[0]; definition; definition = definition->nxtinstxt) {
    if (definition->opcode_info)
      dependencies->udos.emplace(definition->opcode_info, definition);
  }
  dependencies_ = std::move(dependencies);
  // CsoundLoader already requires Csound 7. A verified address layout still
  // supports scheduled playback on audio profiles outside live editing.
  const auto rate = CsoundLoader::csoundGetSr(cs);
  const auto quantum = CsoundLoader::csoundGetKsmps(cs);
  ready_ = CsoundLoader::csoundGetSizeOfMYFLT() == sizeof(double) &&
      std::isfinite(rate) && rate > 0 && supportsRuntimeScoreOutput(channels, quantum);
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

void StockOrchestraRevision::startHelpers(csound::CSOUND *cs) noexcept {
  std::fill(helperReady_.begin(), helperReady_.end(), 0);
  helperStartupArmed_ = true;
  for (const auto address : helpers_) {
    const double note[]{static_cast<double>(address), 0, -1};
    CsoundLoader::csoundEvent(cs, 0, note, 3, 0);
  }
}

void StockOrchestraRevision::acknowledgeHelperStartup(uint32_t address) noexcept {
  if (!helperStartupArmed_) return;
  const auto helper = std::lower_bound(helpers_.begin(), helpers_.end(), address);
  if (helper != helpers_.end() && *helper == address)
    helperReady_[helper - helpers_.begin()] = 1;
}

bool StockOrchestraRevision::finishHelperStartup() noexcept {
  if (!helperStartupArmed_) return true;
  helperStartupArmed_ = false;
  return std::all_of(helperReady_.begin(), helperReady_.end(), [](auto ready) { return ready != 0; });
}

OrchestraPreparation StockOrchestraRevision::prepare(csound::CSOUND *cs, const OrchestraRevisionRequest &intent,
      const std::function<int(const char *)> &compile) {
  if (!ready_) return {Outcome::Unsupported, 0, "This session has no ordered private addresses"};
  const auto *install = intent.operations.empty() ? nullptr : &intent.operations.back();
  if (!intent.operations.empty()) {
    if (!validOrchestraOperations(intent.operations))
      return {Outcome::Invalid, 0, "Invalid source owner operation"};
    const auto &first = intent.operations.front();
    if (first.kind == OrchestraOperationKind::Withdraw) {
      const auto *leaving = find(first.target);
      if (!leaving || !leaving->binding.editable())
        return {Outcome::Unsupported, 0, "This source cannot retire without reopening audio"};
      if (leaving->owner.load(std::memory_order_acquire) != first.ownerKey)
        return {Outcome::Stale, 0, "The source owner changed"};
      if (intent.operations.size() == 1) return {Outcome::Ready, 0, {}};
    }
  }
  auto *target = find(install ? install->target : intent.target);
  if (!target || !target->binding.editable())
    return {Outcome::Unsupported, 0, "This source has no ordered private addresses"};
  if (target->owner.load(std::memory_order_acquire) !=
      (install ? install->expectedOwnerKey : intent.target))
    return {Outcome::Stale, 0, "The source owner changed"};
  const auto &source = install ? install->source : intent.source;
  const auto remainingBytes = OrchestraMaxCompiledBytes - bytes_.load(std::memory_order_relaxed);
  if (programs_.load(std::memory_order_relaxed) >= OrchestraMaxPrograms ||
      source.size() >= remainingBytes)
    return {Outcome::Capacity, 0, "The source compiler budget is full for this performance"};
  if (!voiceBody(source, target->binding, declaredOpcodes_))
    return {Outcome::Invalid, 0, "Source changes the startup mixer route or uses a dependency outside the instrument"};
  const auto &binding = target->binding;
  const auto addresses = target->activeAddresses(std::memory_order_acquire);
  const auto current = addresses.first;
  const auto predecessor = addresses.second;
  uint32_t lastLeased = 0;
  for (auto address = binding.address; address <= binding.last; ++address) {
    if (target->slots[address - binding.address].leases.load(std::memory_order_acquire)) lastLeased = address;
  }
  uint32_t address = 0;
  const auto choose = [&](uint32_t first, uint32_t last) {
    for (auto candidate = first; candidate <= last; ++candidate) {
      if (candidate != current && candidate != predecessor &&
          !target->slots[candidate - binding.address].quarantined.load(std::memory_order_relaxed) &&
          !target->slots[candidate - binding.address].leases.load(std::memory_order_acquire))
        return candidate;
    }
    return uint32_t{0};
  };
  // Prefer a later address so a note established while this body compiles
  // cannot reorder the old and new definitions at the claim boundary.
  address = choose(std::max({binding.address, lastLeased + 1, current + 1}), binding.last);
  if (!address && !lastLeased && current > binding.address) address = choose(binding.address, current - 1);
  if (!address) {
    if (lastLeased && choose(binding.address, binding.last))
      return {Outcome::Stale, 0, OrchestraLeaseBusy};
    return {Outcome::Capacity, 0, "No private address can precede the following source and follow every active version"};
  }
  const auto prefix = "instr " + std::to_string(address) + "\n" + std::string(OrchestraVoicePrefix);
  const auto suffix = "\n" + std::string(OrchestraVoiceSuffix) + "endin\n";
  if (prefix.size() + suffix.size() > remainingBytes - source.size())
    return {Outcome::Capacity, 0, "The source compiler budget is full for this performance"};
  const auto orc = prefix + source + suffix;
#ifdef BLUE_CSOUND_OPCODE_SDK
  reserved_.store(address, std::memory_order_release);
  programs_.fetch_add(1, std::memory_order_relaxed);
  bytes_.fetch_add(static_cast<uint32_t>(orc.size()), std::memory_order_relaxed);
  const auto before = instrumentList(cs);
  const auto *prior = before ? before[address] : nullptr;
  const auto compiled = compile ? compile(orc.c_str()) : CsoundLoader::csoundCompileOrc(cs, orc.c_str(), 0);
  const auto after = instrumentList(cs);
  if (compiled != 0 || !after || !after[address] || after[address] == prior) {
    // A syntax or type error leaves the original private template intact.
    // Keep that address reusable so correcting the instrument can succeed.
    // If the compiler changed the entry despite failure, quarantine it.
    releaseReservation(address, !after || !prior || after[address] != prior || compiled == 0);
    return {Outcome::CompileFailure, 0, "Csound could not prepare the private source. See Csound output"};
  }
  try {
    if (compatibleCompiledVoice(after[address], binding, dependencies_->udos))
      return {Outcome::Ready, address, {}};
  } catch (...) {
    releaseReservation(address, false);
    throw;
  }
  releaseReservation(address, false);
  return {Outcome::Invalid, 0, "Source writes shared state or uses an incompatible opcode"};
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
    const auto [current, predecessor] = target.activeAddresses(std::memory_order_acquire);
    for (auto address = target.binding.address; address <= target.binding.last; ++address) {
      const auto &slot = target.slots[address - target.binding.address];
      const auto leases = slot.leases.load(std::memory_order_acquire);
      if (current == address) status.active += leases;
      else if (leases) status.draining += leases;
      else if (reserved != address && predecessor != address && !slot.quarantined.load(std::memory_order_relaxed)) ++status.available;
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
  const auto address = target->activeAddresses(std::memory_order_relaxed).first;
  return address == 0 ? 0 : address + (p1 - integer);
}

bool StockOrchestraRevision::captureInputBinding(double p1, double &dispatch, uint64_t &revision) const noexcept {
  const auto integer = std::trunc(p1);
  const auto *target = integer > 0 && integer <= maxAddress ? find(static_cast<uint32_t>(integer)) : nullptr;
  if (!target) return false;
  revision = target->inputBindingRevision.load(std::memory_order_acquire);
  const auto address = target->activeAddresses(std::memory_order_acquire).first;
  if ((revision & 1) || !address || revision != target->inputBindingRevision.load(std::memory_order_acquire))
    return false;
  dispatch = address + (p1 - integer);
  return true;
}

uint64_t StockOrchestraRevision::bindingOwner(double p1) const noexcept {
  const auto integer = std::trunc(p1);
  const auto *target = integer > 0 && integer <= maxAddress ? find(static_cast<uint32_t>(integer)) : nullptr;
  return target ? target->lastOwner.load(std::memory_order_acquire) : 0;
}

bool StockOrchestraRevision::acceptsOwner(double p1, uint64_t ownerKey) const noexcept {
  const auto integer = std::trunc(p1);
  const auto *target = integer > 0 && integer <= maxAddress ? find(static_cast<uint32_t>(integer)) : nullptr;
  return target && ownerKey != 0 && target->owner.load(std::memory_order_relaxed) == ownerKey;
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
  if (!address) {
    address = target->activeAddresses(std::memory_order_relaxed).first;
    if (!address) return true;
  }
  for (auto earlier = binding.address; earlier <= binding.last; ++earlier) {
    const auto &slot = target->slots[earlier - binding.address];
    if (earlier != address && slot.leases.load(std::memory_order_relaxed) &&
        (earlier > address || slot.greatestP1 > lowestPossibleP1)) return false;
  }
  return true;
}

bool StockOrchestraRevision::canAdopt(uint32_t key, uint32_t address, double lowestPossibleP1) noexcept {
  return adoptOwnerChange({key, address, 0, key, key}, lowestPossibleP1);
}

bool StockOrchestraRevision::adoptOwnerChange(const OrchestraRevisionPublication::Claim &claim,
                                             double lowestPossibleP1, bool *orderBlocked) noexcept {
  if (orderBlocked) *orderBlocked = false;
  if (!claim.ownerKey || (!claim.target && !claim.withdrawTarget)) return false;
  auto *leaving = claim.withdrawTarget ? find(claim.withdrawTarget) : nullptr;
  if (claim.withdrawTarget &&
      (!leaving || !leaving->binding.editable() ||
       leaving->owner.load(std::memory_order_relaxed) != claim.ownerKey))
    return false;
  auto *target = claim.target ? find(claim.target) : nullptr;
  const auto address = claim.address;
  if (claim.target) {
    if (!target || target == leaving || !target->binding.editable() ||
        target->owner.load(std::memory_order_relaxed) != claim.expectedOwnerKey ||
        reserved_.load(std::memory_order_acquire) != address ||
        address < target->binding.address || address > target->binding.last) return false;
    if (!canUse(claim.target, address, lowestPossibleP1)) {
      if (orderBlocked) *orderBlocked = true;
      return false;
    }
    const auto &slot = target->slots[address - target->binding.address];
    if (slot.leases.load(std::memory_order_relaxed) || slot.quarantined.load(std::memory_order_acquire))
      return false;
    // Without a matching withdrawal, this owner cannot occupy two sites.
    if (claim.ownerKey != claim.expectedOwnerKey &&
        std::any_of(targets_.get(), targets_.get() + count_, [&](const auto &other) {
          return &other != target && &other != leaving &&
              other.owner.load(std::memory_order_relaxed) == claim.ownerKey;
        })) return false;
  }

  const bool structural = leaving || claim.ownerKey != claim.expectedOwnerKey;
  if (structural) bindingEpoch_.fetch_add(1, std::memory_order_acq_rel);
  if (leaving) {
    leaving->replacementRequest = 0;
    leaving->owner.store(0, std::memory_order_relaxed);
    leaving->setAddresses(0);
  }
  if (target) {
    const auto predecessor = structural ? 0 : target->activeAddresses(std::memory_order_relaxed).first;
    target->replacementRequest = structural ? 0 : claim.requestId;
    target->lastOwner.store(claim.ownerKey, std::memory_order_release);
    target->owner.store(claim.ownerKey, std::memory_order_relaxed);
    target->setAddresses(address, predecessor);
    releaseReservation(address, false);
  }
  if (structural) bindingEpoch_.fetch_add(1, std::memory_order_release);
  return true;
}

uint64_t StockOrchestraRevision::recoverInitializationFailure(double authoredP1,
                                                               double dispatchedP1) noexcept {
  auto *target = find(static_cast<uint32_t>(authoredP1));
  if (!target || !target->replacementRequest) return 0;
  const auto [active, predecessor] = target->activeAddresses(std::memory_order_relaxed);
  if (!predecessor || active != static_cast<uint32_t>(dispatchedP1)) return 0;
  // Earlier versions can remain leased across the bad attack. Only restore
  // if the predecessor fits their processing order at the next onset.
  if (!canUse(target->binding.target, predecessor, target->binding.target) ||
      target->slots[active - target->binding.address].leases.load(std::memory_order_relaxed))
    return 0;
  const auto request = target->replacementRequest;
  target->setAddresses(predecessor);
  target->replacementRequest = 0;
  return request;
}

} // namespace blue
