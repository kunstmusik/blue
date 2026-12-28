#include "Capabilities.h"
#include "../csound/LiveMixerHost.h"
#include "../csound/OrdinaryScore.h"
#include "../csound/RuntimeScoreHost.h"
#include "../csound/StockColdMixer.h"
#include "revision.h"

#include <string>
#include <vector>

namespace blue {
namespace {

std::string escapeJson(const std::string &value) {
  std::string escaped;
  escaped.reserve(value.size());
  for (const char character : value) {
    switch (character) {
    case '\\':
      escaped += "\\\\";
      break;
    case '"':
      escaped += "\\\"";
      break;
    case '\n':
      escaped += "\\n";
      break;
    case '\r':
      escaped += "\\r";
      break;
    case '\t':
      escaped += "\\t";
      break;
    default:
      if (static_cast<unsigned char>(character) < 0x20) {
        static constexpr char hex[] = "0123456789abcdef";
        escaped += "\\u00";
        escaped += hex[(static_cast<unsigned char>(character) >> 4) & 0x0f];
        escaped += hex[static_cast<unsigned char>(character) & 0x0f];
        break;
      }
      escaped += character;
      break;
    }
  }
  return escaped;
}

std::string nullableString(const std::string &value) {
  return value.empty() ? "null" : "\"" + escapeJson(value) + "\"";
}

std::string stringArray(const std::vector<std::string> &values) {
  std::string json = "[";
  for (size_t index = 0; index < values.size(); ++index) {
    if (index > 0) {
      json += ",";
    }
    json += "\"" + escapeJson(values[index]) + "\"";
  }
  return json + "]";
}

std::string integerArray(const std::vector<int> &values) {
  std::string json = "[";
  for (size_t index = 0; index < values.size(); ++index) {
    if (index > 0) {
      json += ",";
    }
    json += std::to_string(values[index]);
  }
  return json + "]";
}

std::string moduleArray(const std::vector<CsoundModuleInfo> &values) {
  std::string json = "[";
  for (size_t index = 0; index < values.size(); ++index) {
    if (index > 0) {
      json += ",";
    }
    json += "{\"name\":\"" + escapeJson(values[index].name) +
            "\",\"kind\":\"" + escapeJson(values[index].kind) + "\"}";
  }
  return json + "]";
}

std::string deviceArray(const std::vector<CsoundDeviceInfo> &values) {
  std::string json = "[";
  for (size_t index = 0; index < values.size(); ++index) {
    if (index > 0) {
      json += ",";
    }
    const auto &device = values[index];
    json += "{\"kind\":\"" + escapeJson(device.kind) +
            "\",\"direction\":\"" + escapeJson(device.direction) +
            "\",\"module\":\"" + escapeJson(device.module) +
            "\",\"deviceId\":\"" + escapeJson(device.deviceId) +
            "\",\"displayName\":\"" + escapeJson(device.displayName) +
            "\",\"interfaceName\":" + nullableString(device.interfaceName) +
            ",\"maxChannels\":" +
            (device.maxChannels < 0 ? "null" : std::to_string(device.maxChannels)) +
            "}";
  }
  return json + "]";
}

std::string diagnosticsArray(const CsoundIoReport &report,
                             const std::string &error) {
  std::string json = "[";
  bool first = true;
  for (const auto &diagnostic : report.diagnostics) {
    if (!first) {
      json += ",";
    }
    first = false;
    json += "\"" + escapeJson(diagnostic) + "\"";
  }
  if (!error.empty()) {
    if (!first) {
      json += ",";
    }
    json += "\"" + escapeJson(error) + "\"";
  }
  return json + "]";
}

// Plugin opcodes supply their own bytes. Replace anything that is not UTF-8.
std::string validUtf8(const std::string &value) {
  std::string result;
  result.reserve(value.size());
  for (size_t index = 0; index < value.size();) {
    const auto lead = static_cast<unsigned char>(value[index]);
    const size_t length = lead < 0x80 ? 1
                          : lead >= 0xc2 && lead <= 0xdf ? 2
                          : lead >= 0xe0 && lead <= 0xef ? 3
                          : lead >= 0xf0 && lead <= 0xf4 ? 4
                                                         : 0;
    bool valid = length != 0 && index + length <= value.size();
    for (size_t offset = 1; valid && offset < length; ++offset) {
      const auto byte = static_cast<unsigned char>(value[index + offset]);
      // The first continuation byte excludes overlong forms and surrogates.
      const unsigned char low = offset == 1 && lead == 0xe0   ? 0xa0
                                : offset == 1 && lead == 0xf0 ? 0x90
                                                              : 0x80;
      const unsigned char high = offset == 1 && lead == 0xed   ? 0x9f
                                 : offset == 1 && lead == 0xf4 ? 0x8f
                                                               : 0xbf;
      valid = byte >= low && byte <= high;
    }
    if (valid) {
      result.append(value, index, length);
      index += length;
    } else {
      result += "\xef\xbf\xbd";
      ++index;
    }
  }
  return result;
}

std::string opcodeArray(const std::vector<CsoundOpcodeInfo> &values) {
  const auto quoted = [](const std::string &value) {
    return "\"" + escapeJson(validUtf8(value)) + "\"";
  };
  std::string json = "[";
  for (size_t index = 0; index < values.size(); ++index) {
    if (index > 0) {
      json += ",";
    }
    const auto &opcode = values[index];
    json += "{\"name\":" + quoted(opcode.name) +
            ",\"outputs\":" + quoted(opcode.outputs) +
            ",\"inputs\":" + quoted(opcode.inputs) +
            ",\"deprecated\":" + (opcode.deprecated ? "true" : "false") + "}";
  }
  return json + "]";
}

std::string versionNumberOrNull(int value, bool hasVersion) {
  return hasVersion ? std::to_string(value) : "null";
}

} // namespace

std::string engineCapabilitiesJson() {
  return "{\"schemaVersion\":1,\"engineVersion\":\"0.1.0\","
         "\"protocolVersion\":" +
         std::to_string(BLUE_ENGINE_PROTOCOL_VERSION) +
         ",\"sourceRevision\":\"" + escapeJson(BLUE_ENGINE_SOURCE_REVISION) +
         "\",\"features\":[\"engine-state-v1\",\"channel-bridge-v1\","
         "\"automation-v1\",\"automation-decimal-v1\",\"owner-liveness-v1\",\"csound-probe-v1\","
         "\"csound-io-v1\",\"csound-utility-v1\",\"csound-performance-v1\","
         "\"csound-confined-render-v5\",\"qualified-ordinary-start-v1\"," +
         (CsoundLoader::csoundNewOpcodeList && CsoundLoader::csoundDisposeOpcodeList
              ? std::string("\"csound-opcodes-v1\",") : "") +
         (CsoundLoader::csoundErrCnt && canObserveOrdinaryScoreSubmission()
              ? std::string("\"ordinary-terminal-v1\",") : "") +
         (CsoundLoader::csoundGet0dBFS && CsoundLoader::csoundGetChannels
              ? std::string("\"ordinary-meter-windows-v1\",") : "") +
         "\"" + std::string(BLUE_ENGINE_BATCH_CHANNELS_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_GATE_WRITE_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_CHANNEL_ORDER_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_BATCH_AUTOMATIONS_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_MIXER_METERING_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_WIDE_PFIELDS_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_STOCK_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_PENDING_FENCE_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_LAUNCHER_AUTOMATION_FEATURE) + "\","
         "\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE) + "\"" +
         (runtimeScoreHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_PROJECT_INPUT_FEATURE) +
              "\",\"" + BLUE_ENGINE_PROJECT_EVALUATE_FEATURE + "\",\"" +
              BLUE_ENGINE_RUNTIME_SCORE_SHARED_AUDITION_FEATURE + "\"" : "") +
         (runtimeScoreHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_RUNTIME_SCORE_SHARED_PRIVATE_MACHINES_FEATURE) +
              "\",\"" + BLUE_ENGINE_RUNTIME_SCORE_SHARED_MACHINE_AUTOMATION_FEATURE + "\"" : "") +
         (liveMixerHostBuilt()
              ? ",\"" + std::string(BLUE_ENGINE_LIVE_ORCHESTRA_FEATURE) + "\",\"" +
                    BLUE_ENGINE_LIVE_ORCHESTRA_STRUCTURAL_FEATURE + "\"" : "") +
         (liveMixerHostAvailable() && stockColdBankAvailable() &&
                  CsoundLoader::csoundErrCnt && canObserveOrdinaryScoreSubmission()
              ? ",\"" + std::string(BLUE_ENGINE_QUALIFIED_LIVE_MIXER_START_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_ROUTING_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_HANDOFF_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_STARTUP_SEND_AUTOMATION_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_FAILURE_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_CAPACITY_FEATURE) + "\"" : "") +
         (liveMixerHostBuilt() && CsoundLoader::csoundGetInstrNumber && CsoundLoader::csoundEvent &&
                  CsoundLoader::csoundNewOpcodeList && CsoundLoader::csoundDisposeOpcodeList
              ? ",\"" + std::string(BLUE_ENGINE_LIVE_MIXER_INSTR_FEATURE) +
                    "\",\"" + BLUE_ENGINE_ORDERED_MIXER_PREVIEW_FEATURE + "\"" : "") + "]}";
}

std::string csoundProbeJson(const CsoundLoadReport &report,
                            const std::vector<CsoundOpcodeInfo> *opcodes,
                            const std::string &opcodesError) {
  const bool hasVersion = report.versionRaw != 0;
  std::string json =
      "{\"schemaVersion\":1,\"engine\":" + engineCapabilitiesJson() +
      ",\"csound\":{";
  json += "\"status\":\"";
  json += CsoundLoader::statusName(report.status);
  json += "\",\"requestedPath\":" + nullableString(report.requestedPath);
  json += ",\"loadedPath\":" + nullableString(report.loadedPath);
  json += ",\"versionRaw\":" +
          versionNumberOrNull(report.versionRaw, hasVersion);
  json += ",\"major\":" + versionNumberOrNull(report.major, hasVersion);
  json += ",\"minor\":" + versionNumberOrNull(report.minor, hasVersion);
  json += ",\"patch\":" + versionNumberOrNull(report.patch, hasVersion);
  json += ",\"supportedMajors\":" + integerArray(report.supportedMajors);
  json += ",\"missingSymbols\":" + stringArray(report.missingSymbols);
  json += ",\"runtimeScoreHost\":\"" +
          std::string(CsoundLoader::scoreHostStatusName(report.scoreHostStatus)) + "\"";
  json += ",\"message\":\"" + escapeJson(report.message) + "\"}";
  json += ",\"ready\":";
  json += report.ready() ? "true" : "false";
  if (!opcodesError.empty()) {
    json += ",\"opcodesError\":\"" + escapeJson(validUtf8(opcodesError)) + "\"";
  } else if (opcodes) {
    json += ",\"opcodes\":" + opcodeArray(*opcodes);
  }
  return json + "}";
}

std::string csoundIoJson(const CsoundLoadReport &report,
                         const CsoundIoReport &ioReport, bool ready,
                         const std::string &error) {
  const bool hasVersion = report.versionRaw != 0;
  std::string json =
      "{\"schemaVersion\":1,\"engine\":" + engineCapabilitiesJson() +
      ",\"csound\":{";
  json += "\"status\":\"" + std::string(CsoundLoader::statusName(report.status)) +
          "\",\"requestedPath\":" + nullableString(report.requestedPath);
  json += ",\"loadedPath\":" + nullableString(report.loadedPath);
  json += ",\"versionRaw\":" +
          versionNumberOrNull(report.versionRaw, hasVersion);
  json += ",\"major\":" + versionNumberOrNull(report.major, hasVersion);
  json += ",\"minor\":" + versionNumberOrNull(report.minor, hasVersion);
  json += ",\"patch\":" + versionNumberOrNull(report.patch, hasVersion);
  json += ",\"supportedMajors\":" + integerArray(report.supportedMajors);
  json += ",\"missingSymbols\":" + stringArray(report.missingSymbols);
  json += ",\"message\":\"" + escapeJson(report.message) + "\"}";
  json += ",\"selectedAudioModule\":" +
          nullableString(ioReport.selectedAudioModule);
  json += ",\"selectedMidiModule\":" +
          nullableString(ioReport.selectedMidiModule);
  json += ",\"audioModules\":" + moduleArray(ioReport.audioModules);
  json += ",\"midiModules\":" + moduleArray(ioReport.midiModules);
  json += ",\"audioInputs\":" + deviceArray(ioReport.audioInputs);
  json += ",\"audioOutputs\":" + deviceArray(ioReport.audioOutputs);
  json += ",\"midiInputs\":" + deviceArray(ioReport.midiInputs);
  json += ",\"midiOutputs\":" + deviceArray(ioReport.midiOutputs);
  json += ",\"diagnostics\":" + diagnosticsArray(ioReport, error);
  json += ",\"ready\":" + std::string(ready ? "true" : "false");
  return json + "}";
}

} // namespace blue
