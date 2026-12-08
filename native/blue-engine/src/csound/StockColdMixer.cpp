#include "StockColdMixer.h"
#include "CsoundLoader.h"
#include "LiveMixerHost.h"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <iomanip>
#include <limits>
#include <locale>
#include <map>
#include <sstream>
#include <memory>
#include <string_view>

namespace blue {
namespace {
using Loader = CsoundLoader;
using Instance = csound::CSOUND;
using Rename = std::vector<std::pair<std::string, std::string>>;

struct InstallDiagnostics {
  Instance *instance;
  uint16_t rack;
  bool failed = false;
  bool complete = false;
};

thread_local InstallDiagnostics *currentInstall = nullptr;

void reportCsoundMessage(Instance *cs, int32_t attributes, const char *message) {
  // Stock Csound can report an init failure while returning success and
  // continuing the remainder of global initialization with csoundErrCnt unchanged.
  constexpr int32_t messageType = 0x7000;
  constexpr int32_t errorMessage = 0x1000;
  if (currentInstall && currentInstall->instance == cs &&
      ((attributes & messageType) == errorMessage ||
       std::strstr(message, "INIT ERROR") || std::strstr(message, "error:")))
    currentInstall->failed = true;
  std::fputs(message, stderr);
}

bool letter(char ch) {
  return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || ch == '_';
}

bool part(char ch) { return letter(ch) || (ch >= '0' && ch <= '9'); }

std::string_view nextWord(std::string_view &line) {
  const auto begin = line.find_first_not_of(" \r\t");
  line.remove_prefix(std::min(line.size(), begin));
  if (line.empty() || !letter(line.front()))
    return {};
  size_t count = 1;
  while (count < line.size() && part(line[count]))
    ++count;
  const auto word = line.substr(0, count);
  line.remove_prefix(count);
  return word;
}

bool collectDefinitions(const MixerColdDescriptor &effect, const std::string &stem, Rename &names) {
  if (effect.definition.empty() || effect.definition.size() > MixerMaxColdSourceBytes ||
      effect.definition.find('#') != std::string::npos ||
      effect.definition.find('\0') != std::string::npos)
    return false;
  bool inside = false, found = false;
  std::string_view source = effect.definition;
  while (!source.empty()) {
    const auto newline = source.find('\n');
    auto line = source.substr(0, newline);
    source.remove_prefix(newline == std::string_view::npos ? source.size() : newline + 1);
    const auto trimmed = line.find_first_not_of(" \r\t");
    if (trimmed == std::string_view::npos || line[trimmed] == ';')
      continue;
    auto remaining = line;
    const auto word = nextWord(remaining);
    if (word == "opcode") {
      const auto symbol = nextWord(remaining);
      if (inside || symbol.empty() || names.size() == 32 ||
          std::any_of(names.begin(), names.end(), [symbol](const auto &entry) { return entry.first == symbol; }))
        return false;
      inside = true;
      found |= symbol == effect.opcode;
      names.emplace_back(symbol, symbol == effect.opcode
                                     ? stem : stem + "Dep" + std::to_string(names.size()));
    } else if (word == "endop") {
      if (!inside)
        return false;
      inside = false;
    } else if (!inside) {
      return false;
    }
  }
  return !inside && found;
}

std::string renameDefinitions(std::string_view source, const Rename &names) {
  std::string result;
  result.reserve(source.size());
  while (!source.empty()) {
    if (source.front() == ';') {
      const auto count = source.find('\n');
      result.append(source.substr(0, count));
      source.remove_prefix(std::min(source.size(), count));
    } else if (source.front() == '"') {
      result += source.front();
      source.remove_prefix(1);
      while (!source.empty()) {
        const auto ch = source.front();
        result += ch;
        source.remove_prefix(1);
        if (ch == '"')
          break;
        if (ch == '\\' && !source.empty()) {
          result += source.front();
          source.remove_prefix(1);
        }
      }
    } else if (letter(source.front())) {
      const auto name = nextWord(source);
      const auto entry = std::find_if(names.begin(), names.end(),
                                      [name](const auto &definition) { return definition.first == name; });
      result += entry == names.end() ? name : std::string_view(entry->second);
    } else {
      result += source.front();
      source.remove_prefix(1);
    }
  }
  return result;
}

std::string csoundString(const std::string &text) {
  std::string escaped = "\"";
  for (const auto ch : text) {
    if (ch == '\\' || ch == '"')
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
  for (int32_t channel = 0; channel < count; ++channel) {
    for (size_t index = 0; index < ports.size(); ++index) {
      if (ports[index].second == channels[channel].name)
        existing[index] = true;
    }
  }
  if (channels)
    Loader::csoundDeleteChannelList(cs, channels);
  return true;
}

class ColdDefinitions {
public:
  explicit ColdDefinitions(Instance *cs) : cs_(cs) {}

  MixerOutcome install(uint16_t rack, const MixerColdDescriptor &effect, MixerColdPorts &bindings,
                       std::string &detail) {
    const auto id = std::to_string(rack);
    Rename ports;
    if (!declarePorts(effect, id, ports)) {
      detail = "The new effect declares invalid or overlapping owner control aliases";
      return MixerOutcome::Unsupported;
    }
    Rename names;
    if (!collectDefinitions(effect, "blueMixerCanonical", names)) {
      detail = "Cold installation requires private UDO definitions and no global orchestra statements";
      return MixerOutcome::Unsupported;
    }
    names.insert(names.end(), ports.begin(), ports.end());
    auto canonical = renameDefinitions(effect.definition, names);
    const auto cached = installed_.find(canonical);
    const bool newDefinition = cached == installed_.end();
    std::string voice;
    std::string orc;
    if (newDefinition) {
      if (definitionCount_ == MaxDefinitions) {
        detail = "The stock Csound private definition cache is full for this performance";
        return MixerOutcome::Capacity;
      }
      voice = "blueMixerPreparedDef" + std::to_string(++definitionCount_);
      names.clear();
      collectDefinitions(effect, voice, names);
      names.insert(names.end(), ports.begin(), ports.end());
      orc = renameDefinitions(effect.definition, names);
    } else {
      voice = cached->second;
    }

    const auto layout = Loader::csoundGetChannels(cs_, 0);
    if (layout == 0 || layout > 64) {
      detail = "Invalid stock mixer layout";
      return MixerOutcome::Unsupported;
    }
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
    const auto rackName = "blueMixerCold" + id;
    const std::string staged = "blueMixerPreparedObject";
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
    orc += "\n" + rackName + " = " + staged + "\nblueMixerColdInstalled " + id + "\n";

    InstallDiagnostics diagnostics{cs_, rack};
    currentInstall = &diagnostics;
    const auto compiled = Loader::csoundCompileOrc(cs_, orc.c_str(), 0);
    currentInstall = nullptr;
    if (compiled == 0 && newDefinition)
      installed_.emplace(std::move(canonical), std::move(voice));
    if (compiled != 0 || diagnostics.failed || !diagnostics.complete) {
      detail = "Stock Csound did not initialize the private effect processor";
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
      auto *pointer = reserveMixerString(cs_, port.second);
      if (!pointer) {
        detail = "Could not reserve the private string mixer control";
        return MixerOutcome::Failed;
      }
      bindings.strings.emplace_back(port.first, pointer);
    }
    return MixerOutcome::Prepared;
  }

private:
  // Older stock Csound retains the first UDO found under a redefined name.
  // Keep immutable private definitions session-scoped and reuse the DSP rack
  // independently. A future stock executable needs a qualified way to unload
  // unused opcode definitions before this cap can become a revolving budget.
  static constexpr size_t MaxDefinitions = 128;
  Instance *cs_;
  std::map<std::string, std::string> installed_;
  size_t definitionCount_ = 0;
};

} // namespace

void recordStockColdInitialization(csound::CSOUND *cs, uint16_t rack) noexcept {
  if (currentInstall && currentInstall->instance == cs && currentInstall->rack == rack)
    currentInstall->complete = true;
}

MixerRevisionPublication::PrepareCold openStockColdBank(csound::CSOUND *cs) {
  const auto *profile = std::getenv("BLUE_LIVE_MIXER_COLD_PROBE");
  if ((profile && std::string_view(profile) == "0") || !Loader::csoundSetMessageStringCallback ||
      !Loader::csoundSetStringChannel ||
      !Loader::csoundGetChannels || !Loader::csoundListChannels ||
      !Loader::csoundDeleteChannelList || !Loader::csoundGetChannelPtr)
    return {};
  Loader::csoundSetMessageStringCallback(cs, reportCsoundMessage);
  auto definitions = std::make_shared<ColdDefinitions>(cs);
  return [definitions](uint16_t rack, const MixerColdDescriptor &descriptor,
                       MixerColdPorts &bindings, std::string &detail) {
    return definitions->install(rack, descriptor, bindings, detail);
  };
}

} // namespace blue
