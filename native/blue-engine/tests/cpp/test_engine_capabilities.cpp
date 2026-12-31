#include "protocol/Capabilities.h"
#include "protocol/Protocol.h"
#include "csound/LiveMixerHost.h"
#include "csound/RuntimeScoreHost.h"

#include <cassert>
#include <cstring>
#include <iostream>
#include <string>

int main() {
  static_assert(static_cast<uint8_t>(blue::Command::GET_CAPABILITIES) == 0x09);
  assert(blue::BLUE_ENGINE_PROTOCOL_VERSION == 2);

  const std::string json = blue::engineCapabilitiesJson();
  assert(json.find("\"schemaVersion\":1") != std::string::npos);
  assert(json.find("\"protocolVersion\":2") != std::string::npos);
  assert(json.find("\"engine-state-v1\"") != std::string::npos);
  assert(json.find("\"channel-bridge-v1\"") != std::string::npos);
  assert(json.find("\"automation-v1\"") != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_AUTOMATION_DECIMAL_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_OWNER_LIVENESS_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_BATCH_CHANNELS_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_GATE_WRITE_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_CHANNEL_ORDER_FEATURE) != std::string::npos);
  static_assert(static_cast<uint8_t>(blue::Command::BATCH_SET_CHANNELS) == 0x14);
  static_assert(static_cast<uint8_t>(blue::Command::BATCH_GET_CHANNELS) == 0x15);
  assert(json.find(blue::BLUE_ENGINE_BATCH_AUTOMATIONS_FEATURE) != std::string::npos);
  static_assert(static_cast<uint8_t>(blue::Command::BATCH_CREATE_AUTOMATIONS) == 0x27);
  static_assert(static_cast<uint8_t>(blue::Command::BATCH_UPDATE_AUTOMATIONS) == 0x28);
  assert(json.find("\"csound-probe-v1\"") != std::string::npos);
  assert(json.find("\"csound-io-v1\"") != std::string::npos);
  assert(json.find("\"csound-utility-v1\"") != std::string::npos);
  assert(json.find("\"csound-performance-v1\"") != std::string::npos);
  assert(json.find("\"csound-confined-render-v5\"") != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_PENDING_FENCE_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_LAUNCHER_AUTOMATION_FEATURE) != std::string::npos);
  assert(json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE) != std::string::npos);
  static_assert(static_cast<uint8_t>(blue::Command::RUNTIME_SCORE_CLIPS_STATUS) == 0x34);
  static_assert(static_cast<uint8_t>(blue::Command::RUNTIME_SCORE_CLIPS_FEEDBACK) == 0x35);
  assert(json.find("\"runtime-score-wide-pfields-v1\"") != std::string::npos);
  assert(json.find("runtimeScoreHost") == std::string::npos);
  static_assert(static_cast<uint8_t>(blue::Command::PROJECT_EVALUATE) == 0x63);
  if ((json.find(blue::BLUE_ENGINE_PROJECT_EVALUATE_FEATURE) != std::string::npos) !=
      blue::runtimeScoreHostBuilt()) {
    std::cerr << "Project evaluation capability did not match the built shared host\n";
    return 1;
  }
  static_assert(static_cast<uint8_t>(blue::Command::SHARED_TRANSACTION_STAGE) == 0x65);
  static_assert(static_cast<uint8_t>(blue::Command::SHARED_TRANSACTION_DECIDE) == 0x66);
  static_assert(static_cast<uint8_t>(blue::Command::SHARED_TRANSACTION_READ) == 0x67);
  assert((json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_AUDITION_FEATURE) != std::string::npos) ==
         blue::runtimeScoreHostBuilt());
  assert((json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_PRIVATE_MACHINES_FEATURE) != std::string::npos) ==
         blue::runtimeScoreHostBuilt());
  assert((json.find(blue::BLUE_ENGINE_RUNTIME_SCORE_SHARED_MACHINE_AUTOMATION_FEATURE) != std::string::npos) ==
         blue::runtimeScoreHostBuilt());
  static_assert(static_cast<uint8_t>(blue::Command::MIXER_ROUTING_STATUS) == 0x47);
  static_assert(static_cast<uint8_t>(blue::Command::MIXER_ROUTING_CONTROL) == 0x4c);
  for (const auto *feature : {blue::BLUE_ENGINE_LIVE_ORCHESTRA_FEATURE,
                              blue::BLUE_ENGINE_LIVE_ORCHESTRA_STRUCTURAL_FEATURE,
                              blue::BLUE_ENGINE_LIVE_MIXER_ROUTING_FEATURE,
                              blue::BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_FEATURE,
                              blue::BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_HANDOFF_FEATURE,
                              blue::BLUE_ENGINE_LIVE_MIXER_STARTUP_SEND_AUTOMATION_FEATURE}) {
    if ((json.find(feature) != std::string::npos) != blue::liveMixerHostBuilt()) {
      std::cerr << feature << " capability did not match the built mixer host\n";
      return 1;
    }
  }

  if (blue::CsoundLoader::isLoaded() ||
      json.find(blue::BLUE_ENGINE_QUALIFIED_LIVE_MIXER_START_FEATURE) != std::string::npos) {
    std::cerr << "Qualified live mixer startup requires a compatible loaded Csound runtime\n";
    return 1;
  }

  blue::CsoundLoadReport loadReport;
  loadReport.status = blue::CsoundLoadStatus::READY;
  loadReport.versionRaw = 7000;
  loadReport.message = "ready";
  auto probeJson = blue::csoundProbeJson(loadReport);
  assert(probeJson.find("\"runtimeScoreHost\":\"not-present\"") != std::string::npos);
  loadReport.scoreHostStatus = blue::RuntimeScoreHostStatus::AVAILABLE;
  probeJson = blue::csoundProbeJson(loadReport);
  assert(probeJson.find("\"runtimeScoreHost\":\"available\"") != std::string::npos);
  // Opcode listing: capability follows the loaded functions, and the ordinary
  // report never carries a list.
  assert(json.find("\"csound-opcodes-v1\"") == std::string::npos);
  assert(probeJson.find("opcodes") == std::string::npos);
  blue::CsoundLoader::csoundNewOpcodeList =
      [](blue::csound::CSOUND *, blue::csound::OpcodeListEntry **) -> int32_t { return 0; };
  assert(blue::engineCapabilitiesJson().find("csound-opcodes-v1") == std::string::npos);
  blue::CsoundLoader::csoundDisposeOpcodeList =
      [](blue::csound::CSOUND *, blue::csound::OpcodeListEntry *) {};
  assert(blue::engineCapabilitiesJson().find("\"csound-opcodes-v1\"") != std::string::npos);
  blue::CsoundLoader::csoundNewOpcodeList = nullptr;
  blue::CsoundLoader::csoundDisposeOpcodeList = nullptr;
  const std::vector<blue::CsoundOpcodeInfo> opcodes = {
      {"a\"b", "\xc3\xa9\n", "\xff\xed\xa0\x80", true}};
  const std::string opcodeJson = blue::csoundProbeJson(loadReport, &opcodes);
  assert(opcodeJson.find(
             "\"opcodes\":[{\"name\":\"a\\\"b\",\"outputs\":\"\xc3\xa9\\n\","
             "\"inputs\":\"\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\xef\xbf\xbd\","
             "\"deprecated\":true}]}") != std::string::npos);
  const std::string failedJson = blue::csoundProbeJson(loadReport, &opcodes, "no list");
  assert(failedJson.find("\"opcodesError\":\"no list\"}") != std::string::npos);
  assert(failedJson.find("\"opcodes\":") == std::string::npos);

  blue::CsoundIoReport ioReport;
  ioReport.audioModules.push_back({"module\"name", "audio"});
  ioReport.audioOutputs.push_back({"audio", "output", "module\"name",
                                   "device", "display\nname", "", 2});
  const std::string ioJson = blue::csoundIoJson(loadReport, ioReport, true, "");
  assert(ioJson.find("module\\\"name") != std::string::npos);
  assert(ioJson.find("display\\nname") != std::string::npos);

  const auto response = blue::Response::ok(json).serialize();
  assert(response.front() == static_cast<uint8_t>(blue::Status::OK));
  uint32_t payloadLength = 0;
  std::memcpy(&payloadLength, response.data() + 1, sizeof(payloadLength));
  assert(payloadLength == json.size());
  assert(response.size() == 5 + json.size());

  std::cout << "Engine capability tests passed\n";
  return 0;
}
