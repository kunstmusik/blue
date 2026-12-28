#pragma once

#include "../csound/CsoundLoader.h"
#include "../csound/CsoundRuntimeServices.h"

#include <string>
#include <vector>

namespace blue {

// Protocol version 2: the automation create/update payload carries the
// authoritative Java-canonical decimal resolution text (see Protocol.h).
// The app, engine client, and bundled engine change atomically; version 2 is
// an incompatible schema marker so a mixed pairing fails the handshake.
constexpr int BLUE_ENGINE_PROTOCOL_VERSION = 2;
constexpr int BLUE_ENGINE_CAPABILITIES_SCHEMA_VERSION = 1;
constexpr const char* BLUE_ENGINE_AUTOMATION_DECIMAL_FEATURE = "automation-decimal-v1";
constexpr const char* BLUE_ENGINE_OWNER_LIVENESS_FEATURE = "owner-liveness-v1";
// Batch channel set/get commands (Protocol.h BATCH_SET/BATCH_GET_CHANNELS).
constexpr const char* BLUE_ENGINE_GATE_WRITE_FEATURE = "batch-gate-writes-v1";
constexpr const char* BLUE_ENGINE_BATCH_CHANNELS_FEATURE = "batch-channels-v1";
// Batch automation create/update commands (Protocol.h BATCH_CREATE/BATCH_UPDATE_AUTOMATIONS).
constexpr const char* BLUE_ENGINE_BATCH_AUTOMATIONS_FEATURE = "batch-automations-v1";
constexpr const char* BLUE_ENGINE_MIXER_METERING_FEATURE = "mixer-metering-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_CHANNEL_ORDER_FEATURE = "runtime-score-channel-order-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_WIDE_PFIELDS_FEATURE = "runtime-score-wide-pfields-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEATURE = "runtime-score-clips-v5";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_CLIPS_FEEDBACK_FEATURE = "runtime-score-clips-feedback-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_FEATURE = "runtime-score-shared-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_AUDITION_FEATURE = "runtime-score-shared-audition-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_PRIVATE_MACHINES_FEATURE = "runtime-score-shared-private-machines-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_MACHINE_AUTOMATION_FEATURE = "runtime-score-shared-machine-automation-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_STOCK_FEATURE = "runtime-score-shared-stock-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_CLEAR_END_FEATURE = "runtime-score-shared-clear-end-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_PENDING_FENCE_FEATURE = "runtime-score-shared-pending-fence-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_LAUNCHER_AUTOMATION_FEATURE = "runtime-score-shared-launcher-automation-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_SHARED_CLIP_PHASE_FEATURE = "runtime-score-shared-clip-phase-v1";
constexpr const char* BLUE_ENGINE_LIVE_ORCHESTRA_FEATURE = "live-orchestra-v1";
constexpr const char* BLUE_ENGINE_LIVE_ORCHESTRA_STRUCTURAL_FEATURE = "live-orchestra-structural-v1";
constexpr const char* BLUE_ENGINE_PROJECT_INPUT_FEATURE = "project-input-v1";
constexpr const char* BLUE_ENGINE_PROJECT_EVALUATE_FEATURE = "project-evaluate-v1";
constexpr const char* BLUE_ENGINE_RUNTIME_SCORE_FEATURE = "runtime-score-v6";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_ROUTING_FEATURE = "live-mixer-routing-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_FEATURE = "live-mixer-route-automation-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_ROUTE_AUTOMATION_HANDOFF_FEATURE = "live-mixer-route-automation-handoff-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_STARTUP_SEND_AUTOMATION_FEATURE = "live-mixer-startup-send-automation-v1";
constexpr const char* BLUE_ENGINE_QUALIFIED_LIVE_MIXER_START_FEATURE = "qualified-live-mixer-start-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_FEATURE = "live-mixer-v2";
constexpr const char* BLUE_ENGINE_ORDERED_MIXER_PREVIEW_FEATURE = "ordered-mixer-preview-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_INSTR_FEATURE = "live-mixer-instr-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_FAILURE_FEATURE = "live-mixer-failure-v1";
constexpr const char* BLUE_ENGINE_LIVE_MIXER_CAPACITY_FEATURE = "live-mixer-capacity-v1";

std::string engineCapabilitiesJson();
// A non-null opcodes adds the list; a non-empty error replaces it.
std::string csoundProbeJson(const CsoundLoadReport &report,
                            const std::vector<CsoundOpcodeInfo> *opcodes = nullptr,
                            const std::string &opcodesError = "");
std::string csoundIoJson(const CsoundLoadReport &loadReport,
                         const CsoundIoReport &ioReport,
                         bool ready,
                         const std::string &error = "");

} // namespace blue
