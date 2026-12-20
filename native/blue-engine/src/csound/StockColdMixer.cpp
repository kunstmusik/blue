#include "StockColdMixer.h"
#include "CsoundLoader.h"
#include "LiveMixerHost.h"
#include "RuntimeScoreHost.h"

#include <algorithm>
#include <array>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <iomanip>
#include <limits>
#include <locale>
#include <map>
#include <optional>
#include <sstream>
#include <memory>
#include <string_view>
#include <thread>

namespace blue {

struct StockMixerMacros {
  bool verified = false;
  // Empty text means the macro is undefined or could execute unverified text.
  std::map<std::string, std::string, std::less<>> values;
};

namespace {
using Loader = CsoundLoader;
using Instance = csound::CSOUND;
using Rename = std::vector<std::pair<std::string, std::string>>;

struct InstallDiagnostics {
  Instance *instance;
  uint16_t rack;
  bool failed = false;
  bool complete = false;
  bool initializerError = false;
  bool parserError = false;
  std::string reason;
};

thread_local InstallDiagnostics *currentInstall = nullptr;

struct EvaluationDiagnostics {
  Instance *instance;
  bool initializerError = false;
};

thread_local EvaluationDiagnostics *currentEvaluation = nullptr;

struct OptionMacroCapture {
  Instance *instance;
  StockMixerMacros &macros;
};

thread_local OptionMacroCapture *currentOptionMacros = nullptr;

void recordOptionMacro(StockMixerMacros &macros, std::string_view message);

std::string coldFailureReason(std::string_view message) {
  constexpr std::string_view missingOpcode = "unable to find opcode with name: ";
  auto line = message.substr(std::min(message.size(), message.find_first_not_of(" \t\r\n")));
  line = line.substr(0, line.find('\n'));
  std::string reason;
  if (const auto start = line.find(missingOpcode); start != std::string_view::npos) {
    line.remove_prefix(start + missingOpcode.size());
    line = line.substr(0, line.find(','));
    reason = "Csound could not find opcode ";
  } else if (line.find("INIT ERROR") != std::string_view::npos) {
    const auto description = line.find(": ");
    if (description == std::string_view::npos)
      return {};
    line.remove_prefix(description + 2);
  } else if (const auto location = line.find(",  line "); location != std::string_view::npos) {
    line = line.substr(0, location);
  }
  line = line.substr(0, line.find_last_not_of(" \t\r") + 1);
  if (line == "syntax error," || line == "syntax error" ||
      line == "Parsing failed due to syntax errors" || line == "Stopping on parser failure")
    return {};
  // Keep a short valid UTF-8 receipt even if the runtime emits locale-specific bytes.
  for (const unsigned char byte : line.substr(0, 200))
    reason += byte >= 0x20 && byte <= 0x7e ? static_cast<char>(byte) : ' ';
  return reason;
}

void reportCsoundMessage(Instance *cs, int32_t attributes, const char *message) {
  if (!message) return;
  // Stock Csound can report an init failure while returning success and
  // continuing the remainder of global initialization with csoundErrCnt unchanged.
  constexpr int32_t messageType = 0x7000;
  constexpr int32_t errorMessage = 0x1000;
  if (currentOptionMacros && currentOptionMacros->instance == cs) {
    recordOptionMacro(currentOptionMacros->macros, message);
    return;
  }
  if (currentEvaluation && currentEvaluation->instance == cs &&
      std::string_view(message).find("INIT ERROR") != std::string_view::npos)
    currentEvaluation->initializerError = true;
  if (currentInstall && currentInstall->instance == cs) {
    // Both stock Csound releases send this allocation report through ErrorMsg
    // when the range-message flag is enabled.
    constexpr std::string_view allocation = "new free alloc for instr ";
    const std::string_view line(message);
    const bool allocationReport = line.substr(0, allocation.size()) == allocation &&
                                  line.size() >= 2 && line.substr(line.size() - 2) == ":\n";
    const bool reportedError = (attributes & messageType) == errorMessage ||
                               line.find("INIT ERROR") != std::string_view::npos ||
                               line.find("syntax error") != std::string_view::npos ||
                               line.find("error:") != std::string_view::npos;
    if (!allocationReport && (reportedError ||
        line.find("unable to find opcode with name: ") != std::string_view::npos)) {
      currentInstall->failed = true;
      currentInstall->initializerError |= line.find("INIT ERROR") != std::string_view::npos;
      currentInstall->parserError |= line.find("syntax error") != std::string_view::npos;
      if (currentInstall->reason.empty())
        currentInstall->reason = coldFailureReason(line);
    }
  }
  std::fputs(message, stderr);
}

size_t markerLineSize(std::string_view source, std::string_view marker) {
  if (source.substr(0, marker.size()) != marker) return 0;
  source.remove_prefix(marker.size());
  if (source.substr(0, 2) == "\r\n") return marker.size() + 2;
  return !source.empty() && source.front() == '\n' ? marker.size() + 1 : 0;
}

bool letter(char ch) {
  return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || ch == '_';
}

bool part(char ch) { return letter(ch) || (ch >= '0' && ch <= '9'); }

struct MathConstant {
  std::string_view name, value;
};

std::string_view stockMathConstant(std::string_view name) {
  constexpr MathConstant constants[]{
      {"M_E", "2.718281828459045"}, {"M_LOG2E", "1.4426950408889634"},
      {"M_LOG10E", "0.4342944819032518"}, {"M_LN2", "0.6931471805599453"},
      {"M_LN10", "2.302585092994046"}, {"M_PI", "3.141592653589793"},
      {"M_PI_2", "1.5707963267948966"}, {"M_PI_4", "0.7853981633974483"},
      {"M_1_PI", "0.3183098861837907"}, {"M_2_PI", "0.6366197723675814"},
      {"M_2_SQRTPI", "1.1283791670955126"}, {"M_SQRT2", "1.4142135623730951"},
      {"M_SQRT1_2", "0.7071067811865476"}, {"M_INF", "800000000000.0"},
      {"M_MAX_VALUE", "1.7976931348623157e308"}, {"M_MIN_VALUE", "2.2250738585072014e-308"},
  };
  for (const auto &constant : constants)
    if (constant.name == name)
      return constant.value;
  return {};
}

std::string_view trimSpace(std::string_view text) {
  const auto first = text.find_first_not_of(" \t\r");
  return first == std::string_view::npos
      ? std::string_view{} : text.substr(first, text.find_last_not_of(" \t\r") - first + 1);
}

std::string verifiedNumber(std::string_view body) {
  body = trimSpace(body);
  if (body.empty() || body.size() > 128 || body.find_first_not_of("0123456789+-.eE") != std::string_view::npos)
    return {};
  std::istringstream input{std::string(body)};
  input.imbue(std::locale::classic());
  double number;
  if (!(input >> number) || !input.eof() || !std::isfinite(number))
    return {};
  return std::string(body);
}

void recordOptionMacro(StockMixerMacros &macros, std::string_view message) {
  constexpr std::string_view marker = "omacro:";
  const auto start = message.find(marker);
  if (start == std::string_view::npos)
    return;
  message.remove_prefix(start + marker.size());
  if (message.empty() || message.back() != '\n') {
    // A truncated callback can hide trailing content in a macro body.
    macros.verified = false;
    return;
  }
  message.remove_suffix(1);
  const auto equal = message.find('=');
  const auto name = message.substr(0, equal);
  if (name.empty() || !letter(name.front()) ||
      !std::all_of(name.begin(), name.end(), part)) {
    macros.verified = false;
    return;
  }
  // Stock reports the actual option records in its application order.
  macros.values[std::string(name)] = equal == std::string_view::npos
      ? std::string{} : verifiedNumber(message.substr(equal + 1));
}

std::string_view resolveMacro(const StockMixerMacros &macros, std::string_view name) {
  if (!macros.verified)
    return {};
  const auto project = macros.values.find(name);
  return project == macros.values.end() ? stockMathConstant(name) : std::string_view(project->second);
}

std::string_view takeIdentifier(std::string_view &line) {
  if (line.empty() || !letter(line.front()))
    return {};
  size_t count = 1;
  while (count < line.size() && part(line[count]))
    ++count;
  const auto word = line.substr(0, count);
  line.remove_prefix(count);
  return word;
}

std::string_view nextWord(std::string_view &line) {
  const auto begin = line.find_first_not_of(" \r\t");
  line.remove_prefix(std::min(line.size(), begin));
  return takeIdentifier(line);
}

// Skip comments and literals while keeping byte positions for stock source rewriting.
size_t orchestraTrivia(std::string_view source, bool &literal) {
  literal = false;
  if (source.front() == ';' || source.substr(0, 2) == "//")
    return std::min(source.find('\n'), source.size());
  if (source.substr(0, 2) == "/*" || source.substr(0, 2) == "{{") {
    literal = source.front() == '{';
    const auto end = source.find(literal ? "}}" : "*/", 2);
    return end == std::string_view::npos ? end : end + 2;
  }
  if (source.front() == '"') {
    literal = true;
    for (size_t end = 1; end < source.size(); ++end) {
      if (source[end] == '\\')
        ++end;
      else if (source[end] == '"')
        return end + 1;
    }
    return std::string_view::npos;
  }
  return 0;
}

bool containsMacro(std::string_view literal) {
  for (size_t i = 0; i < literal.size(); ++i) {
    if (literal[i] == '\\')
      ++i;
    else if (literal[i] == '$')
      return true;
  }
  return false;
}

// Interpret the supported preprocessor syntax before trusting project numbers
// or checking a new effect for shared writes. Each scan has its own definitions.
class ColdMacroExpansion {
public:
  explicit ColdMacroExpansion(const StockMixerMacros &project) : project_(project) {}

  bool read(std::string_view source, std::string &expanded, std::string &detail) {
    if (source.size() > MixerMaxColdSourceBytes || source.find('\0') != std::string_view::npos)
      return false;
    expanded.reserve(source.size());
    output_ = &expanded;
    const bool ok = expand(source, nullptr, 0);
    if (!ok)
      detail = detail_;
    return ok;
  }

  bool recordProject(std::string_view source, StockMixerMacros &result) {
    // Scan the full orchestra without copying it. Bound each independent
    // startup replacement, while cold edits use one budget for the source.
    if (!expand(source, nullptr, 0))
      return false;
    for (const auto &[name, local] : definitions_) {
      if (!local.layers.empty()) {
        const auto &definition = local.layers.back();
        result.values[std::string(name)] = definition.names.empty()
            ? verifiedNumber(definition.body) : std::string{};
      } else if (local.removedAmbient) {
        result.values[std::string(name)].clear();
      }
    }
    return true;
  }

private:
  struct Definition {
    std::vector<std::string_view> names;
    std::string_view body;
  };

  struct DefinitionStack {
    std::vector<Definition> layers;
    bool removedAmbient = false;
  };

  struct Arguments {
    const Definition &definition;
    std::vector<std::string_view> values;
    const Arguments *caller;
  };

  bool readDirective(std::string_view &source) {
    source.remove_prefix(1);
    const auto kind = nextWord(source);
    const auto name = nextWord(source);
    if (name.empty())
      return false;
    if (kind == "undef") {
      auto &local = definitions_[name];
      if (!local.layers.empty()) {
        local.layers.pop_back();
      } else if (!output_) {
        // A startup #undef can expose an earlier option or default layer.
        // Track the name but do not infer that layer's value.
        local.removedAmbient = true;
      } else {
        return false;
      }
      return true;
    }
    if (kind != "define")
      return false;
    Definition definition;
    if (!source.empty() && source.front() == '(') {
      do {
        source.remove_prefix(1);
        const auto parameter = nextWord(source);
        if (parameter.empty() || definition.names.size() == 32 ||
            std::find(definition.names.begin(), definition.names.end(), parameter) != definition.names.end())
          return false;
        definition.names.push_back(parameter);
        source.remove_prefix(std::min(source.size(), source.find_first_not_of(" \t\r")));
        if (source.empty())
          return false;
      } while (source.front() == '\'' || source.front() == '#');
      if (source.front() != ')')
        return false;
      source.remove_prefix(1);
    }
    source.remove_prefix(std::min(source.size(), source.find_first_not_of(" \t\r\n")));
    if (source.empty() || source.front() != '#')
      return false;
    source.remove_prefix(1);
    const auto delimiter = source.find('#');
    if (delimiter == std::string_view::npos ||
        (delimiter && source[delimiter - 1] == '\\'))
      return false;
    definition.body = source.substr(0, delimiter);
    if (output_ && !append(std::string(std::count(definition.body.begin(), definition.body.end(), '\n'), '\n')))
      return false;
    definitions_[name].layers.push_back(std::move(definition));
    source.remove_prefix(delimiter + 1);
    return true;
  }

  bool readArguments(std::string_view &source, Arguments &call) {
    if (source.empty() || source.front() != '(')
      return false;
    source.remove_prefix(1);
    const auto expected = call.definition.names.size();
    size_t start = 0;
    size_t level = 0;
    for (size_t i = 0; i < source.size(); ++i) {
      const char ch = source[i];
      if (ch == '\\')
        return false;
      const bool separator = call.values.size() + 1 < expected && (ch == '\'' || ch == '#');
      if (!level && (ch == ')' || separator)) {
        call.values.push_back(source.substr(start, i - start));
        if (ch == ')') {
          source.remove_prefix(i + 1);
          return call.values.size() == expected;
        }
        start = i + 1;
      } else if (ch == '(') {
        ++level;
      } else if (ch == ')') {
        --level;
      }
    }
    return false;
  }

  bool append(std::string_view text) {
    if (!output_)
      return true;
    if (text.size() > MixerMaxColdSourceBytes - output_->size()) {
      detail_ = "Csound effect macro expansion exceeds the live source size limit";
      return false;
    }
    *output_ += text;
    return true;
  }

  bool expand(std::string_view source, const Arguments *args, unsigned depth) {
    if (output_ || depth) {
      if (depth > 32 || source.size() > remaining_) {
        detail_ = "Csound effect macro expansion is recursive or exceeds the live preparation limit";
        return false;
      }
      remaining_ -= source.size();
    }
    while (!source.empty()) {
      bool literal;
      const auto trivia = orchestraTrivia(source, literal);
      if (trivia == std::string_view::npos)
        return false;
      if (trivia) {
        if (literal && containsMacro(source.substr(0, trivia))) {
          detail_ = "An unescaped Csound macro in a string could change the prepared effect";
          return false;
        }
        // A line comment at the end of a replacement ends with that
        // replacement. Preserve its newline, when present, in the next pass.
        const bool lineComment = !literal && (source.front() == ';' || source.substr(0, 2) == "//");
        if ((!depth || !lineComment) && !append(source.substr(0, trivia)))
          return false;
        source.remove_prefix(trivia);
      } else if (source.front() == '#') {
        if (depth || !readDirective(source)) {
          if (detail_.empty())
            detail_ = "Use standalone #define and #undef directives for local Csound effect macros";
          return false;
        }
      } else if (source.front() == '$') {
        if (!output_ && !depth)
          remaining_ = maxExpansionWork;
        source.remove_prefix(1);
        const auto name = takeIdentifier(source);
        if (!source.empty() && source.front() == '`')
          return false;
        if (!source.empty() && source.front() == '.')
          source.remove_prefix(1);
        if (!expandReference(name, source, args, depth))
          return false;
      } else {
        if (!append(source.substr(0, 1)))
          return false;
        source.remove_prefix(1);
      }
    }
    return true;
  }

  bool expandReference(std::string_view name, std::string_view &source,
                       const Arguments *args, unsigned depth) {
    const bool called = !source.empty() && source.front() == '(';
    if (args) {
      const auto &names = args->definition.names;
      const auto parameter = std::find(names.begin(), names.end(), name);
      if (parameter != names.end())
        return !called && expand(args->values[parameter - names.begin()], args->caller, depth + 1);
    }
    const auto local = definitions_.find(name);
    if (local != definitions_.end() && !local->second.layers.empty()) {
      const auto &definition = local->second.layers.back();
      Arguments call{definition, {}, args};
      if (called != !definition.names.empty() || (called && !readArguments(source, call))) {
        detail_ = "Csound effect macro $" + std::string(name.substr(0, 128)) + " has invalid arguments";
        return false;
      }
      return expand(definition.body, called ? &call : nullptr, depth + 1);
    }
    const bool removedAmbient = local != definitions_.end() && local->second.removedAmbient;
    const auto value = called || removedAmbient ? std::string_view{} : resolveMacro(project_, name);
    if (value.empty()) {
      detail_ = "Could not verify the numeric value of Csound macro $" +
                std::string(name.substr(0, 128)) + " for this project";
      return false;
    }
    return append(value);
  }

  const StockMixerMacros &project_;
  std::map<std::string_view, DefinitionStack> definitions_;
  std::string *output_ = nullptr;
  static constexpr size_t maxExpansionWork = 4 * MixerMaxColdSourceBytes;
  size_t remaining_ = maxExpansionWork;
  std::string detail_;
};

bool maskOrchestra(std::string_view source, std::string &code) {
  if (source.empty() || source.size() > MixerMaxColdSourceBytes)
    return false;
  code = source;
  for (size_t i = 0; i < code.size();) {
    const auto rest = source.substr(i);
    bool literal;
    const auto size = orchestraTrivia(rest, literal);
    if (size == std::string_view::npos)
      return false;
    if (!size) {
      if (rest.front() == '#' || rest.front() == '$')
        return false;
      ++i;
      continue;
    }
    for (size_t end = i + size; i < end; ++i)
      if (code[i] != '\n')
        code[i] = ' ';
    if (literal)
      code[i - size] = '0';
  }
  return true;
}

bool projectWrite(std::string_view line, const Rename &buses = {}) {
  // These operations have effects beyond a dormant processor's own storage.
  // Private Csound code may read project control globals, channels and tables.
  constexpr std::array sharedOperations{
      "chnclear", "chnexport", "chnmix", "chnset", "chnseti", "event", "event_i", "eventi",
      "ftfree", "ftgen", "ftgenonce", "ftgentmp", "fout", "fouti", "foutir", "fprintks", "fprints",
      "out", "outc", "outch", "outq", "outs", "outvalue", "schedule", "schedulek", "schedkwhen",
      "seed", "scoreline", "scoreline_i", "tablecopy", "tablegpw", "tablemix", "tablew", "tablewa",
      "tablewkt", "tableiw", "turnoff2", "turnoff2_i", "turnoff3", "unschedule", "unscheduleall",
      "zacl", "zaw", "zawm", "ziw", "ziwm", "zkw", "zkwm"};
  if (line.find("@global") != std::string_view::npos)
    return true;
  auto tokens = line;
  while (!tokens.empty()) {
    if (!letter(tokens.front())) {
      tokens.remove_prefix(1);
      continue;
    }
    const auto word = nextWord(tokens);
    if (std::find(sharedOperations.begin(), sharedOperations.end(), word) != sharedOperations.end())
      return true;
  }

  // An output tuple precedes the opcode or assignment. A typed global in
  // this position is a write even in legacy Csound opcode-call syntax.
  for (auto first = nextWord(line); !first.empty(); first = nextWord(line)) {
    if (first.size() >= 2 && first.front() == 'g' &&
        std::string_view("aikSfwt").find(first[1]) != std::string_view::npos &&
        std::none_of(buses.begin(), buses.end(), [first](const auto &bus) { return bus.first == first; }))
      return true;
    line.remove_prefix(std::min(line.size(), line.find_first_not_of(" \r\t")));
    if (!line.empty() && line.front() == '[') {
      const auto end = line.find(']');
      if (end == std::string_view::npos)
        break;
      line.remove_prefix(end + 1);
      line.remove_prefix(std::min(line.size(), line.find_first_not_of(" \r\t")));
    }
    if (line.empty() || line.front() != ',')
      break;
    line.remove_prefix(1);
  }
  return false;
}

bool collectDefinitions(std::string_view source, std::string_view effectName, const std::string &stem,
                        Rename &names, std::string &detail) {
  bool inside = false, found = false;
  while (!source.empty()) {
    const auto newline = source.find('\n');
    auto line = source.substr(0, newline);
    source.remove_prefix(newline == std::string_view::npos ? source.size() : newline + 1);
    const auto trimmed = line.find_first_not_of(" \r\t");
    if (trimmed == std::string_view::npos)
      continue;
    auto remaining = line;
    const auto word = nextWord(remaining);
    if (word == "opcode") {
      const auto symbol = nextWord(remaining);
      if (inside || symbol.empty() || names.size() == 32 ||
          std::any_of(names.begin(), names.end(), [symbol](const auto &entry) { return entry.first == symbol; }))
        return false;
      inside = true;
      found |= symbol == effectName;
      names.emplace_back(symbol, symbol == effectName
                                     ? stem : stem + "Dep" + std::to_string(names.size()));
    } else if (word == "endop") {
      if (!inside)
        return false;
      inside = false;
    } else if (!inside) {
      return false;
    } else if (projectWrite(line)) {
      detail = "An effect writes to shared Csound state outside its processor";
      return false;
    }
  }
  return !inside && found;
}

std::string renameDefinitions(std::string_view source, std::string_view code, const Rename &names) {
  std::string result;
  result.reserve(source.size());
  while (!source.empty()) {
    if (letter(code.front())) {
      const auto name = nextWord(code);
      const auto entry = std::find_if(names.begin(), names.end(),
                                      [name](const auto &definition) { return definition.first == name; });
      result += entry == names.end() ? name : std::string_view(entry->second);
      source.remove_prefix(name.size());
    } else {
      result += source.front();
      source.remove_prefix(1);
      code.remove_prefix(1);
    }
  }
  return result;
}

std::string csoundString(const std::string &text) {
  std::string escaped = "\"";
  for (const auto ch : text) {
    if (ch == '\\' || ch == '"' || ch == '$')
      escaped += '\\';
    if (ch == '\n')
      escaped += "\\n";
    else if (ch == '\r')
      escaped += "\\r";
    else if (ch == '\t')
      escaped += "\\t";
    else
      escaped += ch;
  }
  return escaped + '"';
}

std::string decimal(double value) {
  std::ostringstream out;
  out.imbue(std::locale::classic());
  out << std::setprecision(std::numeric_limits<double>::max_digits10) << value;
  return out.str();
}

bool declarePorts(const MixerColdDescriptor &effect, const std::string &rack, Rename &ports) {
  const auto assign = [&](const auto &entries, const std::string &prefix) {
    const auto required = prefix + effect.opcode + "_";
    for (size_t index = 0; index < entries.size(); ++index) {
      const auto &name = entries[index].first;
      if (name.size() <= required.size() || name.size() > MixerMaxPortBytes ||
          name.compare(0, required.size(), required) != 0 ||
          !std::all_of(name.begin() + required.size(), name.end(),
                       [](char c) { return c >= '0' && c <= '9'; }) ||
          std::any_of(ports.begin(), ports.end(), [&](const auto &port) { return port.first == name; }))
        return false;
      ports.emplace_back(name, prefix + "BlueMixerRack" + rack + "_" + std::to_string(index));
    }
    return true;
  };
  return effect.numeric.size() <= MixerMaxNumericPorts && effect.strings.size() <= MixerMaxStringPorts &&
         assign(effect.numeric, "gk_") && assign(effect.strings, "gS_");
}

bool existingChannels(Instance *cs, const Rename &ports, std::vector<bool> &existing) {
  if (ports.empty())
    return true;
  csound::controlChannelInfo_t *channels = nullptr;
  const auto count = Loader::csoundListChannels(cs, &channels);
  if (count < 0)
    return false;
  if (!channels)
    return count == 0;
  for (int32_t channel = 0; channel < count; ++channel) {
    if (!channels[channel].name) {
      Loader::csoundDeleteChannelList(cs, channels);
      return false;
    }
    for (size_t index = 0; index < ports.size(); ++index) {
      if (ports[index].second == channels[channel].name)
        existing[index] = true;
    }
  }
  Loader::csoundDeleteChannelList(cs, channels);
  return true;
}

size_t failedRegistrations(Instance *cs, const Rename &names, size_t count) {
  csound::OpcodeListEntry *entries = nullptr;
  const auto length = Loader::csoundNewOpcodeList(cs, &entries);
  if (length < 0)
    return count;
  if (!entries)
    return length == 0 ? 0 : count;
  size_t retained = 0;
  for (int32_t index = 0; index < length; ++index) {
    if (!entries[index].name) {
      Loader::csoundDisposeOpcodeList(cs, entries);
      return count;
    }
    if (std::any_of(names.begin(), names.begin() + count, [&](const auto &name) {
          return name.second == entries[index].name;
        }))
      ++retained;
  }
  Loader::csoundDisposeOpcodeList(cs, entries);
  return retained;
}

class ColdDefinitions {
public:
  ColdDefinitions(Instance *cs, MixerRevisionPublication *publication,
                  std::shared_ptr<const StockMixerMacros> macros, LiveSourceCompiler compile)
      : cs_(cs), mixer_(publication), macros_(std::move(macros)), compile_(std::move(compile)),
        trace_(std::getenv("BLUE_LIVE_MIXER_PREP_TIMING") != nullptr) {
    if (mixer_)
      mixer_->setCompileBudget(budget_);
  }

  MixerOutcome install(uint16_t rack, const MixerColdDescriptor &effect, MixerColdPorts &bindings,
                       std::string &detail) {
    const auto started = Clock::now();
    const auto id = std::to_string(rack);
    Rename ports;
    if (!declarePorts(effect, id, ports)) {
      detail = "The new effect declares invalid or overlapping owner control aliases";
      return MixerOutcome::Unsupported;
    }
    const auto layout = Loader::csoundGetChannels(cs_, 0);
    if (layout == 0 || layout > CsoundMaxAudioChannels) {
      detail = "Invalid stock mixer output channel count";
      return MixerOutcome::Unsupported;
    }
    if (effect.definition.size() > MixerMaxColdSourceBytes) {
      detail = "Invalid stock mixer processor definition size";
      return MixerOutcome::Unsupported;
    }
    constexpr std::string_view instrumentMarker = ";@blue-live-mixer-instr-v1";
    constexpr std::string_view bodyMarker = ";@blue-live-mixer-body";
    static const StockMixerMacros unverifiedMacros;
    std::string expanded;
    if (!ColdMacroExpansion(macros_ ? *macros_ : unverifiedMacros).read(effect.definition, expanded, detail)) {
      if (detail.empty())
        detail = "Could not read the effect's Csound source";
      return MixerOutcome::Unsupported;
    }
    std::string_view source = expanded;
    const auto instrumentMarkerSize = markerLineSize(source, instrumentMarker);
    const bool instrument = instrumentMarkerSize != 0;
    std::string_view body;
    std::string bodyCode;
    Rename buses;
    if (instrument) {
      if (!mixer_ || !mixer_->hasColdInstruments() || !Loader::csoundGetInstrNumber || !Loader::csoundEvent) {
        detail = "This performance has no reusable stock instrument rack";
        return MixerOutcome::Unsupported;
      }
      source.remove_prefix(instrumentMarkerSize);
      const auto split = source.find(bodyMarker);
      const auto bodyMarkerSize = split == std::string_view::npos ? 0 :
          markerLineSize(source.substr(split), bodyMarker);
      if (!bodyMarkerSize || (split && source[split - 1] != '\n')) {
        detail = "The reusable stock processor body is missing";
        return MixerOutcome::Unsupported;
      }
      body = source.substr(split + bodyMarkerSize);
      source = source.substr(0, split);
      for (uint32_t channel = 1; channel <= layout; ++channel) {
        for (const auto *direction : {"In", "Out"}) {
          const auto name = "gaBlueMixerCold" + std::string(direction) + std::to_string(channel);
          buses.emplace_back(name, name + "_" + id);
        }
      }
      if (!validateInstrument(body, bodyCode, buses)) {
        detail = "The reusable stock processor writes to shared state or declares an unsafe orchestra body";
        return MixerOutcome::Unsupported;
      }
    }
    std::string code;
    Rename names;
    constexpr std::string_view canonicalName = "blueMixerCanonical";
    if (instrument) {
      if (!source.empty() && (!maskOrchestra(source, code) || code.find_first_not_of(" \t\r\n") != std::string::npos)) {
        detail = "A reusable stock instrument requires a leaf processor";
        return MixerOutcome::Unsupported;
      }
    } else {
      if (!maskOrchestra(source, code) ||
          !collectDefinitions(code, effect.opcode, std::string(canonicalName), names, detail)) {
        if (detail.empty())
          detail = "Cold installation requires private UDO definitions and no global orchestra statements";
        return MixerOutcome::Unsupported;
      }
    }
    const auto count = names.size();
    names.insert(names.end(), ports.begin(), ports.end());
    auto canonical = renameDefinitions(source, code, names);
    auto rejectionKey = instrument ? canonical + std::string(body) : canonical;
    const auto priorRejection = std::find_if(rejected_.begin(), rejected_.end(), [&](const auto &entry) {
      return entry.first == rejectionKey;
    });
    if (priorRejection != rejected_.end()) {
      detail = priorRejection->second;
      return MixerOutcome::Failed;
    }
    const auto cached = installed_.find(canonical);
    const bool newDefinition = count > 0 && cached == installed_.end();
    std::string voice;
    std::string orc;
    if (newDefinition) {
      if (count > MaxDefinitions - std::min(MaxDefinitions, definitionCount_)) {
        detail = "The stock Csound private definition cache is full for this performance";
        return MixerOutcome::Capacity;
      }
      voice = "blueMixerPreparedDef" + std::to_string(++definitionSerial_);
    } else if (cached != installed_.end()) {
      voice = cached->second;
    }
    for (size_t index = 0; index < count; ++index)
      names[index].second.replace(0, canonicalName.size(), voice);
    if (newDefinition)
      orc = renameDefinitions(source, code, names);
    std::vector<bool> existing(ports.size());
    if (!existingChannels(cs_, ports, existing)) {
      detail = "The project Csound instance could not list its private mixer controls";
      return MixerOutcome::Failed;
    }
    std::string controls;
    for (size_t index = 0; index < effect.numeric.size(); ++index) {
      const auto &name = ports[index].second;
      if (!existing[index])
        controls += name + " chnexport " + csoundString(name) + ", 3\n";
      controls += name + " init " + decimal(effect.numeric[index].second) + "\n";
    }
    for (size_t index = 0; index < effect.strings.size(); ++index) {
      const auto combined = effect.numeric.size() + index;
      const auto &name = ports[combined].second;
      const auto &initial = effect.strings[index].second;
      if (initial.size() > MixerMaxStringBytes || initial.find('\0') != std::string::npos) {
        detail = "A private mixer string exceeds its storage limit";
        return MixerOutcome::Unsupported;
      }
      controls += name + " = " + csoundString(initial) + "\n";
      if (!existing[combined])
        controls += name + " chnexport " + csoundString(name) + ", 3\n";
    }
    orc.insert(0, controls);
    const std::string staged = "blueMixerPreparedObject";
    std::string remove;
    if (instrument) {
      if (!locateInstrument(rack, id)) {
        detail = "The private stock instrument or cleanup instrument was not found";
        return MixerOutcome::Unsupported;
      }
      names.insert(names.end(), buses.begin(), buses.end());
      const auto number = std::to_string(instruments_[rack].number);
      orc += "\ninstr " + number + "\n" + renameDefinitions(body, bodyCode, names) + "\nendin\n";
      orc += "blueMixerPreparedDefinition:InstrDef init " + number + "\n";
      orc += "blueMixerPreparedInstr:Instr create blueMixerPreparedDefinition\n";
      orc += "iBlueMixerPreparedStatus init blueMixerPreparedInstr\n";
      orc += "blueMixerColdInstr" + id + " = blueMixerPreparedInstr\n";
      if (instruments_[rack].hasTemplate)
        remove = "remove " + number + "\n";
    } else {
      appendOpcodeRack(orc, id, staged, voice, layout);
    }
    orc += "blueMixerColdInstalled " + id + "\n";

    const auto programs = remove.empty() ? 1u : 2u;
    if (programs > budget_.maxCompilerPrograms - budget_.compilerProgramsUsed ||
        orc.size() + remove.size() > budget_.maxCompiledSourceBytes - budget_.compiledSourceBytes) {
      detail = "The stock Csound compiler allocation budget is full for this performance";
      return MixerOutcome::Capacity;
    }
    const auto beforeCleanup = Clock::now();
    if (!remove.empty()) {
      const auto retired = retireInstrument(rack, remove);
      if (retired == MixerOutcome::Failed)
        detail = "The private stock instrument did not reach its cleanup boundary";
      if (retired != MixerOutcome::Prepared) return retired;
    }
    const auto cleanupTime = Clock::now() - beforeCleanup;
    InstallDiagnostics diagnostics{cs_, rack};
    currentInstall = &diagnostics;
    const auto beforeCompile = Clock::now();
    const auto result = compile_(orc.c_str());
    const auto afterCompile = Clock::now();
    currentInstall = nullptr;
    if (!result) return MixerOutcome::SessionEnded;
    charge(orc);
    if (mixer_ && mixer_->ended()) return MixerOutcome::SessionEnded;
    const int compiled = *result;
    // A stock initializer runs after the new instrument template has merged.
    if (instrument)
      instruments_[rack].hasTemplate = compiled == 0 || diagnostics.initializerError;
    if (newDefinition) {
      if (compiled == 0) {
        definitionCount_ += count;
        installed_.emplace(std::move(canonical), std::move(voice));
      } else if (compiled == csound::CSOUND_ERROR) {
        // Only recoverable failures can leave registrations in a usable
        // instance. A fatal initializer may have exited holding the API lock.
        definitionCount_ += failedRegistrations(cs_, names, count);
      }
    }
    if (compiled != 0 || diagnostics.failed || !diagnostics.complete) {
      if (trace_) {
        std::fprintf(stderr, "LiveMixerCold rack=%u stock_compile=%d init_error=%d init_marker=%d\n",
                     static_cast<unsigned>(rack), compiled, diagnostics.failed, diagnostics.complete);
      }
      if (!diagnostics.reason.empty()) {
        detail = std::move(diagnostics.reason);
      } else {
        detail = compiled != 0 ? "Csound rejected the effect definition"
                               : "Csound did not complete effect initialization";
      }
      if (compiled != 0 && diagnostics.parserError && !diagnostics.initializerError)
        rejected_[nextRejection_++ % rejected_.size()] = {std::move(rejectionKey), detail};
      return MixerOutcome::Failed;
    }
    constexpr auto numericKind = csound::CSOUND_CONTROL_CHANNEL | csound::CSOUND_INPUT_CHANNEL;
    for (size_t index = 0; index < effect.numeric.size(); ++index) {
      const auto &port = ports[index];
      void *pointer = nullptr;
      if (Loader::csoundGetChannelPtr(cs_, &pointer, port.second.c_str(), numericKind) != 0 || !pointer) {
        detail = "Could not bind the private numeric mixer control";
        return MixerOutcome::Failed;
      }
      bindings.numeric.emplace_back(port.first, static_cast<double *>(pointer));
    }
    for (size_t index = effect.numeric.size(); index < ports.size(); ++index) {
      const auto &port = ports[index];
      auto channel = reserveMixerString(cs_, port.second);
      if (!channel) {
        detail = "Could not reserve the private string mixer control";
        return MixerOutcome::Failed;
      }
      bindings.strings.emplace_back(port.first, channel);
    }
    bindings.instrument = instrument;
    if (trace_) {
      const auto micros = [](Clock::duration duration) {
        return std::chrono::duration<double, std::micro>(duration).count();
      };
      std::fprintf(stderr, "LiveMixerCold rack=%u instrument=%u cleanup_us=%.1f csound_compile_us=%.1f total_us=%.1f\n",
                   static_cast<unsigned>(rack), instrument ? 1u : 0u, micros(cleanupTime),
                   micros(afterCompile - beforeCompile), micros(Clock::now() - started));
    }
    return MixerOutcome::Prepared;
  }

private:
  using Clock = std::chrono::steady_clock;
  struct InstrumentRack {
    int32_t number = 0;
    int32_t cleanup = 0;
    bool hasTemplate = true;
    std::optional<uint64_t> releaseCount;
  };

  static bool validateInstrument(std::string_view body, std::string &code, const Rename &buses) {
    if (!maskOrchestra(body, code))
      return false;
    std::string_view lines = code;
    while (!lines.empty()) {
      const auto end = lines.find('\n');
      const auto line = lines.substr(0, end);
      lines.remove_prefix(end == std::string_view::npos ? lines.size() : end + 1);
      auto remainder = line;
      const auto word = nextWord(remainder);
      if (word == "instr" || word == "endin" || word == "opcode" || word == "endop" ||
          projectWrite(line, buses))
        return false;
    }
    return true;
  }

  static void appendOpcodeRack(std::string &orc, const std::string &id, const std::string &staged,
                               const std::string &voice, uint32_t layout) {
    const auto silent = "gaBlueMixerColdInput" + id;
    orc += "\n" + silent + " init 0\n";
    orc += staged + ":Opcode create opcoderef(\"" + voice + "\")\n";
    for (uint32_t channel = 0; channel < layout; ++channel) {
      if (channel != 0)
        orc += ", ";
      orc += "gaBlueMixerColdOutput" + id + "_" + std::to_string(channel);
    }
    orc += " init " + staged;
    for (uint32_t channel = 0; channel < layout; ++channel)
      orc += ", " + silent;
    orc += "\nblueMixerCold" + id + " = " + staged + "\n";
  }

  template <typename Ready> bool waitForBoundary(Ready ready) {
    const auto deadline = std::chrono::steady_clock::now() + std::chrono::milliseconds(500);
    do {
      if (ready())
        return true;
      std::this_thread::sleep_for(std::chrono::microseconds(200));
    } while (!mixer_->ended() && std::chrono::steady_clock::now() < deadline);
    return false;
  }

  bool locateInstrument(uint16_t rack, const std::string &id) {
    auto &prior = instruments_[rack];
    if (!prior.number) {
      const auto number = Loader::csoundGetInstrNumber(cs_, ("blueMixerColdRunner" + id).c_str());
      const auto cleanup = Loader::csoundGetInstrNumber(cs_, ("blueMixerColdCleanup" + id).c_str());
      if (number <= 0 || cleanup <= 0 || number == cleanup)
        return false;
      prior.number = number;
      prior.cleanup = cleanup;
    }
    return true;
  }

  void charge(std::string_view program) noexcept {
    ++budget_.compilerProgramsUsed;
    budget_.compiledSourceBytes += static_cast<uint32_t>(program.size());
    if (mixer_)
      mixer_->setCompileBudget(budget_);
  }

  MixerOutcome retireInstrument(uint16_t rack, const std::string &remove) {
    auto &prior = instruments_[rack];
    const auto quantum = Loader::csoundGetKsmps(cs_);
    const double rate = Loader::csoundGetSr(cs_);
    if (quantum <= 0 || rate <= 0)
      return MixerOutcome::Failed;
    if (!prior.releaseCount) {
      prior.releaseCount = mixer_->coldReleaseCount(rack);
      const double fields[]{static_cast<double>(prior.cleanup), 0, quantum / rate};
      Loader::csoundEvent(cs_, 0, fields, 3, 1);
    }
    if (!waitForBoundary([&] { return mixer_->coldReleaseCount(rack) != *prior.releaseCount; }))
      return mixer_->ended() ? MixerOutcome::SessionEnded : MixerOutcome::Failed;
    // On stock Csound the deinit can queue a deferred turnoff. Let a full
    // later control cycle consume it before removing the inactive template.
    const auto frame = mixer_->completedFrame();
    if (!waitForBoundary([&] { return mixer_->completedFrame() - frame >= 2 * static_cast<uint64_t>(quantum); }))
      return mixer_->ended() ? MixerOutcome::SessionEnded : MixerOutcome::Failed;
    InstallDiagnostics diagnostics{cs_, rack};
    currentInstall = &diagnostics;
    const auto removed = compile_(remove.c_str());
    currentInstall = nullptr;
    if (!removed) return MixerOutcome::SessionEnded;
    charge(remove);
    if (*removed != 0 || diagnostics.failed)
      return MixerOutcome::Failed;
    prior.releaseCount.reset();
    prior.hasTemplate = false;
    return MixerOutcome::Prepared;
  }

  // Stock Csound retains every UDO definition until reset. Count both the
  // processor and its transitive private UDOs against this registry bound.
  static constexpr size_t MaxDefinitions = 256;
  Instance *cs_;
  MixerRevisionPublication *mixer_;
  std::shared_ptr<const StockMixerMacros> macros_;
  LiveSourceCompiler compile_;
  bool trace_;
  // The original Csound compiler retains allocations beyond template removal.
  // Count every actual compile, including parse failures and cleanup programs.
  MixerCompileBudget budget_{0, 1024, 0, 16 * 1024 * 1024};
  std::array<InstrumentRack, MixerMaxColdStages> instruments_{};
  std::map<std::string, std::string> installed_;
  std::array<std::pair<std::string, std::string>, 16> rejected_;
  size_t nextRejection_ = 0;
  size_t definitionCount_ = 0;
  uint64_t definitionSerial_ = 0;
};

} // namespace

void recordStockColdInitialization(csound::CSOUND *cs, uint16_t rack) noexcept {
  if (currentInstall && currentInstall->instance == cs && currentInstall->rack == rack)
    currentInstall->complete = true;
}

std::shared_ptr<const StockMixerMacros> readStockMixerMacros(Instance *cs, std::string_view orchestra) {
  auto macros = std::make_shared<StockMixerMacros>();
  if (!cs || !Loader::csoundParseOrc || !Loader::csoundDeleteTree || !Loader::csoundGetMessageLevel ||
      !Loader::csoundSetMessageLevel || !Loader::csoundSetMessageStringCallback ||
      !Loader::csoundSetMessageCallback)
    return macros;

  // Read the effective option macros before parsing any authored orchestra.
  // This fixed parse has no opcode body or initializer to execute.
  const auto level = Loader::csoundGetMessageLevel(cs);
  macros->verified = true;
  OptionMacroCapture capture{cs, *macros};
  currentOptionMacros = &capture;
  Loader::csoundSetMessageStringCallback(cs, reportCsoundMessage);
  Loader::csoundSetMessageLevel(cs, level | 1);
  auto *tree = Loader::csoundParseOrc(cs, "ksmps = 32\n");
  Loader::csoundSetMessageLevel(cs, level);
  Loader::csoundSetMessageCallback(cs, nullptr);
  currentOptionMacros = nullptr;
  if (tree)
    Loader::csoundDeleteTree(cs, tree);
  else
    macros->verified = false;
  macros->verified = macros->verified && ColdMacroExpansion(*macros).recordProject(orchestra, *macros);
  return macros;
}

void installProjectEvaluationMessages(Instance *cs) {
  if (Loader::csoundSetMessageStringCallback)
    Loader::csoundSetMessageStringCallback(cs, reportCsoundMessage);
}

OrchestraEvaluation evaluateProjectOrchestra(Instance *cs, const std::string &text) {
  EvaluationDiagnostics diagnostics{cs};
  auto *previous = currentEvaluation;
  currentEvaluation = &diagnostics;
  const auto compiled = Loader::csoundCompileOrc(cs, text.c_str(), 0);
  currentEvaluation = previous;
  return {compiled, diagnostics.initializerError};
}

bool stockColdBankAvailable() noexcept {
  return Loader::csoundCompileOrc && Loader::csoundSetMessageStringCallback &&
         Loader::csoundSetStringChannel && Loader::csoundGetChannels &&
         Loader::csoundListChannels && Loader::csoundDeleteChannelList &&
         Loader::csoundGetChannelPtr && Loader::csoundNewOpcodeList &&
         Loader::csoundDisposeOpcodeList;
}

MixerRevisionPublication::PrepareCold openStockColdBank(
    Instance *cs, MixerRevisionPublication *publication, std::shared_ptr<const StockMixerMacros> macros,
    LiveSourceCompiler compile) {
  if (!cs || !stockColdBankAvailable())
    return {};
  installProjectEvaluationMessages(cs);
  if (!compile)
    compile = [cs](const char *source) { return Loader::csoundCompileOrc(cs, source, 0); };
  auto definitions = std::make_shared<ColdDefinitions>(cs, publication, std::move(macros), std::move(compile));
  return [definitions](uint16_t rack, const MixerColdDescriptor &descriptor,
                       MixerColdPorts &bindings, std::string &detail) {
    return definitions->install(rack, descriptor, bindings, detail);
  };
}

} // namespace blue
