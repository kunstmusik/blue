# Unit tests for CTest

add_executable(test_curve_server test_curve_server.cpp)
target_include_directories(test_curve_server PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_curve_server PRIVATE blue-curve)
add_test(NAME CurveServerTests COMMAND test_curve_server)
set_tests_properties(CurveServerTests PROPERTIES TIMEOUT 10)

# All test targets that include the production automation evaluator must use
# the same Java-order floating-point controls as the engine target. Applying
# the options at directory scope is intentional: CMake may compile the same
# AutomationManager.cpp source independently for each test target, so a
# source-file property from the parent directory is not sufficient here.
if(CMAKE_CXX_COMPILER_ID MATCHES "Clang|GNU")
    add_compile_options(-ffp-contract=off -fno-associative-math)
elseif(MSVC)
    add_compile_options(/fp:precise)
endif()

add_executable(test_project_input
    test_project_input.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/ProjectPerformance.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
)
target_include_directories(test_project_input PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_project_input PRIVATE Boost::boost)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_project_input PRIVATE dl)
endif()
add_test(NAME ProjectInput-BatchReservation COMMAND test_project_input reservation)
add_test(NAME ProjectInput-SaturatedCancellation COMMAND test_project_input saturation)
add_test(NAME ProjectInput-OwnedActivations COMMAND test_project_input activations)
add_test(NAME ProjectInput-PrivateLiveActivations COMMAND test_project_input private-live)
set_tests_properties(ProjectInput-OwnedActivations ProjectInput-PrivateLiveActivations PROPERTIES
    LABELS "integration;requires-csound" SKIP_RETURN_CODE 77 TIMEOUT 15)

add_executable(test_project_performance_protocol
    test_project_performance_protocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/ProjectPerformanceProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/RuntimeScoreProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
)
target_include_directories(test_project_performance_protocol PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_compile_definitions(test_project_performance_protocol PRIVATE
    BLUE_PROJECT_PERFORMANCE_FIXTURES="${CMAKE_CURRENT_SOURCE_DIR}/../fixtures/project-performance-v1.tsv")
target_link_libraries(test_project_performance_protocol PRIVATE Boost::boost)
add_test(NAME ProjectPerformanceProtocolTests COMMAND test_project_performance_protocol)

# Exact-decimal arithmetic tests (Boost.Multiprecision behind private modules,
# hard-fail upstream allocator, allocation-contract instrumentation).
add_executable(test_java_bigdecimal
    test_java_bigdecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
)
target_include_directories(test_java_bigdecimal PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_java_bigdecimal PRIVATE Boost::boost)
set_target_properties(test_java_bigdecimal PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
add_test(NAME JavaBigDecimalTests COMMAND test_java_bigdecimal)

# Java parity fixture corpus consumers: exact output bits for the production
# evaluators plus the shared TSV reader. The canonical corpus is copied into
# the build tree by the root CMakeLists and its path injected here; tests never
# keep an independent expected-result copy.
add_executable(test_java_bigdecimal_parity
    test_java_bigdecimal_parity.cpp
    java_parity_fixtures.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_java_bigdecimal_parity PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_java_bigdecimal_parity PRIVATE Boost::boost)
target_compile_definitions(test_java_bigdecimal_parity PRIVATE
    BLUE_ENGINE_PARITY_FIXTURES_DIR="${BLUE_ENGINE_PARITY_FIXTURES_DIR}"
    BLUE_ENGINE_TESTING=1)
set_target_properties(test_java_bigdecimal_parity PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
add_test(NAME JavaBigDecimalParityTests COMMAND test_java_bigdecimal_parity)

# Automation protocol v2 payload parsing through the ZMQ handler boundary.
add_executable(test_automation_protocol
    test_automation_protocol.cpp
    java_parity_fixtures.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_automation_protocol PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_automation_protocol PRIVATE blue-audio-scheduling blue-curve Boost::boost)
target_compile_definitions(test_automation_protocol PRIVATE
    BLUE_ENGINE_PARITY_FIXTURES_DIR="${BLUE_ENGINE_PARITY_FIXTURES_DIR}")
set_target_properties(test_automation_protocol PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_automation_protocol PRIVATE dl)
endif()
add_test(NAME AutomationProtocolTests COMMAND test_automation_protocol)

# The former FixedPoint/quantization fixtures and their duplicated native
# expectation tables were replaced by the canonical corpus consumers above
# (test_java_bigdecimal, test_java_bigdecimal_parity) per Spec 073.

# AutomationManager state invalidation tests
add_executable(test_automation_manager
    test_automation_manager.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_automation_manager PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_automation_manager PRIVATE Boost::boost)
target_compile_definitions(test_automation_manager PRIVATE BLUE_ENGINE_TESTING=1)
set_target_properties(test_automation_manager PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
add_test(NAME AutomationManagerTests COMMAND test_automation_manager)

if(blue_csound_major)
    add_executable(test_audio_thread_scheduling test_audio_thread_scheduling.cpp)
    target_include_directories(test_audio_thread_scheduling PRIVATE
        ${CMAKE_SOURCE_DIR}/src "${BLUE_CSOUND_INCLUDE_DIR}")
    target_link_libraries(test_audio_thread_scheduling PRIVATE blue-audio-scheduling)
    add_test(NAME AudioThreadSchedulingTests COMMAND test_audio_thread_scheduling)

    add_executable(test_project_performance_probe
        test_project_performance_probe.cpp
        ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
        $<TARGET_OBJECTS:blue-score-host>
    )
    target_include_directories(test_project_performance_probe PRIVATE
        ${CMAKE_SOURCE_DIR}/src "${BLUE_CSOUND_INCLUDE_DIR}")
    if(UNIX AND NOT APPLE)
        target_link_libraries(test_project_performance_probe PRIVATE dl)
    endif()
    foreach(mode parked-named exact-release diagnostics-bindings child-exit)
        add_test(NAME ProjectPerformanceProbe-${mode} COMMAND test_project_performance_probe ${mode})
        set_tests_properties(ProjectPerformanceProbe-${mode} PROPERTIES
            LABELS "integration;requires-csound" SKIP_RETURN_CODE 77 TIMEOUT 15)
    endforeach()
endif()

# Csound loader/probe tests do not require an installed Csound library.
add_executable(test_csound_probe
    test_csound_probe.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_csound_probe PRIVATE ${CMAKE_SOURCE_DIR}/src)
set_target_properties(test_csound_probe PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_csound_probe PRIVATE dl)
endif()
set(runtime_score_mock_libraries)
foreach(profile RANGE 0 7)
    set(mock_target test_csound_voice_host_library_${profile})
    add_library(${mock_target} SHARED test_csound_voice_host_library.cpp)
    target_include_directories(${mock_target} PRIVATE ${CMAKE_SOURCE_DIR}/src)
    target_compile_definitions(${mock_target} PRIVATE BLUE_VOICE_HOST_TEST_PROFILE=${profile})
    set_target_properties(${mock_target} PROPERTIES WINDOWS_EXPORT_ALL_SYMBOLS ON)
    add_dependencies(test_csound_probe ${mock_target})
    list(APPEND runtime_score_mock_libraries $<TARGET_FILE:${mock_target}>)
endforeach()
add_test(NAME CsoundProbeTests COMMAND test_csound_probe ${runtime_score_mock_libraries})

add_executable(test_realtime_channel_mailbox
    test_realtime_channel_mailbox.cpp
)
target_include_directories(test_realtime_channel_mailbox PRIVATE ${CMAKE_SOURCE_DIR}/src)
set_target_properties(test_realtime_channel_mailbox PROPERTIES
    CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
add_test(NAME RealtimeChannelMailboxTests COMMAND test_realtime_channel_mailbox)

add_executable(test_csound_runtime_services
    test_csound_runtime_services.cpp
    ${BLUE_CSOUND_RUNTIME_SERVICE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
)
target_include_directories(test_csound_runtime_services PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_csound_runtime_services PRIVATE Threads::Threads)
set_target_properties(test_csound_runtime_services PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_csound_runtime_services PRIVATE dl)
endif()
add_test(NAME CsoundRuntimeServicesTests COMMAND test_csound_runtime_services)

if(UNIX)
    add_executable(test_one_shot_meter_process test_one_shot_meter_process.cpp)
    add_dependencies(test_one_shot_meter_process blue-engine)
    add_test(NAME OneShotMeterProcessTests COMMAND test_one_shot_meter_process $<TARGET_FILE:blue-engine>)
    set_tests_properties(OneShotMeterProcessTests PROPERTIES
        LABELS "integration;requires-csound" SKIP_RETURN_CODE 77 TIMEOUT 30)
endif()

if(UNIX)
    add_executable(test_opcode_probe_process test_opcode_probe_process.cpp)
    set_target_properties(test_opcode_probe_process PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
    add_dependencies(test_opcode_probe_process blue-engine)
    add_test(NAME OpcodeProbeOptionTests COMMAND test_opcode_probe_process $<TARGET_FILE:blue-engine> options)
    add_test(NAME OpcodeProbeListingTests COMMAND test_opcode_probe_process $<TARGET_FILE:blue-engine> listing)
    set_tests_properties(OpcodeProbeListingTests PROPERTIES
        LABELS "integration;requires-csound" SKIP_RETURN_CODE 77 TIMEOUT 30)
endif()

add_executable(test_engine_capabilities
    test_engine_capabilities.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
)
target_include_directories(test_engine_capabilities PRIVATE ${CMAKE_SOURCE_DIR}/src)
set_target_properties(test_engine_capabilities PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_engine_capabilities PRIVATE dl)
endif()
add_test(NAME EngineCapabilitiesTests COMMAND test_engine_capabilities)

if(USE_PERFORMANCE_TRACKING)
    add_executable(test_editor_open_diagnostics
        test_editor_open_diagnostics.cpp
    )
    target_include_directories(test_editor_open_diagnostics PRIVATE ${CMAKE_SOURCE_DIR}/src)
    target_compile_definitions(test_editor_open_diagnostics PRIVATE
        BLUE_ENGINE_USE_PERFORMANCE_TRACKING=1)
    set_target_properties(test_editor_open_diagnostics PROPERTIES
        CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
    add_test(NAME EditorOpenDiagnosticsTests COMMAND test_editor_open_diagnostics)
    set_tests_properties(EditorOpenDiagnosticsTests PROPERTIES LABELS "profiling")
endif()

# Native channel bridge integration test
add_executable(test_channel_bridge
    test_channel_bridge.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_channel_bridge PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_channel_bridge PRIVATE blue-audio-scheduling Boost::boost blue-curve)
target_compile_definitions(test_channel_bridge PRIVATE BLUE_ENGINE_TESTING=1)
set_target_properties(test_channel_bridge PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_channel_bridge PRIVATE dl)
endif()
add_test(NAME ChannelBridgeTests COMMAND test_channel_bridge)
set_tests_properties(ChannelBridgeTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
)

add_test(NAME OrdinaryPlaybackObservations COMMAND test_channel_bridge ordinary-playback)
set_tests_properties(OrdinaryPlaybackObservations PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)

add_executable(test_csound_integration
    test_csound_integration.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${BLUE_CSOUND_RUNTIME_SERVICE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_csound_integration PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_csound_integration PRIVATE blue-audio-scheduling Boost::boost Threads::Threads)
set_target_properties(test_csound_integration PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_csound_integration PRIVATE dl)
endif()
add_executable(test_project_evaluate
    test_project_evaluate.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_project_evaluate PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_compile_definitions(test_project_evaluate PRIVATE
    BLUE_ENGINE_TESTING=1
    BLUE_EVALUATION_MIXER_FIXTURES="${CMAKE_CURRENT_SOURCE_DIR}/../fixtures/live-mixer")
target_link_libraries(test_project_evaluate PRIVATE blue-audio-scheduling Boost::boost)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_project_evaluate PRIVATE dl)
endif()
foreach(mode shared stock private-stage private-identity exit stock-exit sync-exit stock-sync-exit negative-exit orchestra-exit mixer-exit ordinary-mixer-exit ordinary-score-exit runtime-score-exit mixer-initializer-exit mixer)
    add_test(NAME ProjectEvaluate-${mode} COMMAND test_project_evaluate ${mode})
    set_tests_properties(ProjectEvaluate-${mode} PROPERTIES
        LABELS "integration;requires-csound" ENVIRONMENT "BLUE_SHARED_PLAYBACK_TEST_PROFILE=1;BLUE_RUNTIME_SCORE_TEST_PROFILE=1"
        SKIP_RETURN_CODE 77 TIMEOUT 15)
endforeach()

add_test(NAME CsoundIntegrationTests COMMAND test_csound_integration)
set_tests_properties(CsoundIntegrationTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
)

add_test(NAME RuntimeScoreCsoundIntegrationTests
    COMMAND test_csound_integration --runtime-score-only)
set_tests_properties(RuntimeScoreCsoundIntegrationTests PROPERTIES
    LABELS "integration;requires-csound"
    ENVIRONMENT "BLUE_RUNTIME_SCORE_TEST_PROFILE=1"
    SKIP_RETURN_CODE 77
)

add_test(NAME RuntimeScoreClipsCsoundIntegrationTests
    COMMAND test_csound_integration --runtime-score-clips-only)
set_tests_properties(RuntimeScoreClipsCsoundIntegrationTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
)

# Lifecycle stress target used by AddressSanitizer/ThreadSanitizer runs. The
# default CTest invocation keeps it short; the documented stress command
# passes --duration-seconds 600 for the full soak.
add_executable(test_csound_stress
    test_csound_stress.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
)
target_include_directories(test_csound_stress PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_csound_stress PRIVATE blue-audio-scheduling Boost::boost)
set_target_properties(test_csound_stress PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_csound_stress PRIVATE dl)
endif()
option(ENABLE_SANITIZERS "Enable ASan/UBSan for native stress targets" OFF)
option(ENABLE_TSAN "Enable ThreadSanitizer for native stress targets" OFF)
if(ENABLE_SANITIZERS)
    target_compile_options(test_csound_stress PRIVATE -fsanitize=address,undefined -fno-omit-frame-pointer)
    target_link_options(test_csound_stress PRIVATE -fsanitize=address,undefined)
endif()
if(ENABLE_TSAN)
    target_compile_options(test_csound_stress PRIVATE -fsanitize=thread -fno-omit-frame-pointer)
    target_link_options(test_csound_stress PRIVATE -fsanitize=thread)
endif()
add_test(NAME CsoundLifecycleStress COMMAND test_csound_stress --duration-seconds 2)
set_tests_properties(CsoundLifecycleStress PROPERTIES
    LABELS "stress;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)

# Race-safe meter sampling coverage: a real Csound performance with active
# meter taps, concurrent perform-thread snapshot handoffs, and sustained
# engine.meters publication (Spec 104 T048). Sanitizer-capable like the
# lifecycle stress target above.
add_executable(test_meter_sampling
    test_meter_sampling.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_meter_sampling PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_meter_sampling PRIVATE blue-audio-scheduling Boost::boost blue-curve)
set_target_properties(test_meter_sampling PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_meter_sampling PRIVATE dl)
endif()
if(ENABLE_SANITIZERS)
    target_compile_options(test_meter_sampling PRIVATE -fsanitize=address,undefined -fno-omit-frame-pointer)
    target_link_options(test_meter_sampling PRIVATE -fsanitize=address,undefined)
endif()
if(ENABLE_TSAN)
    target_compile_options(test_meter_sampling PRIVATE -fsanitize=thread -fno-omit-frame-pointer)
    target_link_options(test_meter_sampling PRIVATE -fsanitize=thread)
endif()
add_test(NAME MeterSamplingTests COMMAND test_meter_sampling --duration-seconds 2)
set_tests_properties(MeterSamplingTests PROPERTIES
    LABELS "integration;requires-csound;stress"
    SKIP_RETURN_CODE 77
    TIMEOUT 60
)

# Paired metering-enabled vs metering-disabled playback soak with
# underrun/dropout diagnostics from the engine's realtime instrumentation
# (Spec 104 T046, FR-014, SC-004). Requires performance tracking for the
# spike/gap summaries.
add_executable(test_metering_benchmark
    test_metering_benchmark.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_metering_benchmark PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_metering_benchmark PRIVATE blue-audio-scheduling Boost::boost blue-curve)
target_compile_definitions(test_metering_benchmark PRIVATE
    BLUE_ENGINE_USE_PERFORMANCE_TRACKING=1)
set_target_properties(test_metering_benchmark PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_metering_benchmark PRIVATE dl)
endif()
add_test(NAME MeteringBenchmarkSoak COMMAND test_metering_benchmark --duration-seconds 3 --rounds 4)
set_tests_properties(MeteringBenchmarkSoak PROPERTIES
    LABELS "integration;requires-csound;benchmark"
    SKIP_RETURN_CODE 77
    TIMEOUT 120
)

# Control-plane idle behavior does not require Csound or a bound TCP port.
add_executable(test_zmq_idle_wakeup
    test_zmq_idle_wakeup.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_zmq_idle_wakeup PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_zmq_idle_wakeup PRIVATE blue-audio-scheduling Boost::boost)
set_target_properties(test_zmq_idle_wakeup PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
target_link_libraries(test_zmq_idle_wakeup PRIVATE blue-curve)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_zmq_idle_wakeup PRIVATE dl)
endif()
add_test(NAME ZmqIdleWakeupTests COMMAND test_zmq_idle_wakeup)

# Owner lifetime monitor unit tests
add_executable(test_owner_monitor
    test_owner_monitor.cpp
    ${CMAKE_SOURCE_DIR}/src/process/OwnerMonitor.cpp
)
target_include_directories(test_owner_monitor PRIVATE ${CMAKE_SOURCE_DIR}/src .)
set_target_properties(test_owner_monitor PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_owner_monitor PRIVATE pthread)
endif()
add_test(NAME OwnerMonitorTests COMMAND test_owner_monitor)

# Concurrent independent endpoint binding test
add_executable(test_engine_concurrency
    test_engine_concurrency.cpp
    ${CMAKE_SOURCE_DIR}/src/ipc/ZmqHandler.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/Capabilities.cpp
)
target_include_directories(test_engine_concurrency PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_engine_concurrency PRIVATE blue-audio-scheduling Boost::boost blue-curve)
set_target_properties(test_engine_concurrency PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_engine_concurrency PRIVATE dl pthread)
endif()
add_test(NAME EngineConcurrencyTests COMMAND test_engine_concurrency)
set_tests_properties(EngineConcurrencyTests PROPERTIES
    FAIL_REGULAR_EXPRESSION "listening on .*tcp://(\\*|0\\.0\\.0\\.0):")

# Short-lived owner termination integration test
add_executable(test_owner_monitor_integration
    test_owner_monitor_integration.cpp
    ${CMAKE_SOURCE_DIR}/src/process/OwnerMonitor.cpp
)
target_include_directories(test_owner_monitor_integration PRIVATE ${CMAKE_SOURCE_DIR}/src .)
set_target_properties(test_owner_monitor_integration PROPERTIES CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_owner_monitor_integration PRIVATE pthread)
endif()
add_test(NAME OwnerMonitorIntegrationTests COMMAND test_owner_monitor_integration)

if(WIN32)
    add_executable(test_windows_confined_render_lock test_windows_confined_render_lock.cpp)
    add_test(NAME WindowsConfinedRenderLockTests COMMAND test_windows_confined_render_lock)
endif()

add_executable(test_runtime_score_transport
    test_runtime_score_transport.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/RuntimeScoreTransport.cpp
)
target_include_directories(test_runtime_score_transport PRIVATE ${CMAKE_SOURCE_DIR}/src)
add_test(NAME RuntimeScoreTransportTests COMMAND test_runtime_score_transport)

add_executable(test_runtime_score_publication test_runtime_score_publication.cpp)
target_include_directories(test_runtime_score_publication PRIVATE ${CMAKE_SOURCE_DIR}/src)
add_test(NAME RuntimeScorePublicationTests COMMAND test_runtime_score_publication)

add_executable(test_runtime_score_reconciliation
    test_runtime_score_reconciliation.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
)
target_include_directories(test_runtime_score_reconciliation PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_runtime_score_reconciliation PRIVATE Boost::boost)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_runtime_score_reconciliation PRIVATE dl pthread)
endif()
add_test(NAME RuntimeScoreReconciliationTests COMMAND test_runtime_score_reconciliation)

add_executable(test_shared_playback_capture test_shared_playback_capture.cpp)
target_include_directories(test_shared_playback_capture PRIVATE ${CMAKE_SOURCE_DIR}/src)
add_test(NAME SharedPlaybackCaptureTests COMMAND test_shared_playback_capture)
add_test(NAME SharedPlaybackOriginalHostTests COMMAND test_csound_integration --shared-playback-host-only)
set_tests_properties(SharedPlaybackOriginalHostTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77)

add_executable(test_runtime_score_protocol
    test_runtime_score_protocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/ProjectPerformanceProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/RuntimeScoreProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
)
target_include_directories(test_runtime_score_protocol PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_runtime_score_protocol PRIVATE Boost::boost)
target_compile_definitions(test_runtime_score_protocol PRIVATE
    BLUE_RUNTIME_SCORE_WIRE_FIXTURES="${CMAKE_SOURCE_DIR}/tests/fixtures/runtime-score-wire.tsv"
    BLUE_SHARED_PLAYBACK_WIRE_FIXTURES="${CMAKE_SOURCE_DIR}/tests/fixtures/shared-playback-wire.tsv"
    BLUE_SHARED_TRANSACTION_WIRE_FIXTURES="${CMAKE_SOURCE_DIR}/tests/fixtures/shared-transactions-v1.tsv")
add_test(NAME RuntimeScoreProtocolTests COMMAND test_runtime_score_protocol)

add_executable(test_live_mixer_revision
    test_live_mixer_revision.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/MixerRevisionPublication.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/MixerRevisionProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/MixerRoutingProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/MixerRoutingPlan.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/MixerRoutingPublication.cpp
)
target_include_directories(test_live_mixer_revision PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_live_mixer_revision PRIVATE Boost::boost)
add_test(NAME LiveMixerRevisionTests COMMAND test_live_mixer_revision)

add_executable(test_mixer_routing_protocol
    test_mixer_routing_protocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/MixerRevisionProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/MixerRoutingProtocol.cpp
)
target_include_directories(test_mixer_routing_protocol PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_compile_definitions(test_mixer_routing_protocol PRIVATE
    BLUE_MIXER_ROUTING_FIXTURES="${CMAKE_SOURCE_DIR}/tests/fixtures/mixer-routing-wire.tsv")
add_test(NAME MixerRoutingProtocolTests COMMAND test_mixer_routing_protocol)

add_executable(test_live_mixer_audio
    test_live_mixer_audio.cpp
    test_live_mixer_rack_audio.cpp
    test_live_mixer_routing_audio.cpp
    test_live_mixer_coincident_audio.cpp
    test_live_mixer_retirement_audio.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/CsoundEngine.cpp
    ${BLUE_RUNTIME_SCORE_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/ipc/SharedMemory.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationStore.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/AutomationManager.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
    ${CMAKE_SOURCE_DIR}/src/automation/ExactDecimalQuantizer.cpp
)
target_include_directories(test_live_mixer_audio PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_live_mixer_audio PRIVATE blue-audio-scheduling Boost::boost)
target_compile_definitions(test_live_mixer_audio PRIVATE
    BLUE_LIVE_MIXER_FIXTURES="${CMAKE_SOURCE_DIR}/tests/fixtures/live-mixer")
if(UNIX AND NOT APPLE)
    target_link_libraries(test_live_mixer_audio PRIVATE dl)
endif()
add_test(NAME LiveMixerAudioTests COMMAND test_live_mixer_audio)
add_test(NAME LiveMixerRoutingAudioTests COMMAND test_live_mixer_audio --routing)
set_tests_properties(LiveMixerRoutingAudioTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
set_tests_properties(LiveMixerAudioTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
add_test(NAME LiveMixerTailTests COMMAND test_live_mixer_audio --tail)
set_tests_properties(LiveMixerTailTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
add_test(NAME LiveMixerRetirementTests COMMAND test_live_mixer_audio --retirement)
set_tests_properties(LiveMixerRetirementTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
add_test(NAME LiveMixerColdBankTests COMMAND test_live_mixer_audio --cold)
set_tests_properties(LiveMixerColdBankTests PROPERTIES
    LABELS "integration;requires-csound"
    ENVIRONMENT "BLUE_RUNTIME_SCORE_TEST_PROFILE=1"
    SKIP_RETURN_CODE 77
    TIMEOUT 20
)
add_test(NAME LiveMixerColdRackTests COMMAND test_live_mixer_audio --cold-racks)
set_tests_properties(LiveMixerColdRackTests PROPERTIES
    LABELS "integration;requires-csound"
    ENVIRONMENT "BLUE_RUNTIME_SCORE_TEST_PROFILE=1"
    SKIP_RETURN_CODE 77
    TIMEOUT 20
)
add_test(NAME LiveMixerColdExpiryTests COMMAND test_live_mixer_audio --cold-expiry)
set_tests_properties(LiveMixerColdExpiryTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
add_test(NAME LiveMixerColdInstrumentTests COMMAND test_live_mixer_audio --cold-instrument)
set_tests_properties(LiveMixerColdInstrumentTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)
add_test(NAME LiveMixerColdWideTests COMMAND test_live_mixer_audio --cold-wide)
set_tests_properties(LiveMixerColdWideTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 20
)

add_executable(test_orchestra_order
    test_orchestra_order.cpp
    ${CMAKE_SOURCE_DIR}/src/csound/CsoundLoader.cpp
    $<TARGET_OBJECTS:blue-score-host>
)
target_include_directories(test_orchestra_order PRIVATE ${CMAKE_SOURCE_DIR}/src)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_orchestra_order PRIVATE dl)
endif()
add_test(NAME OrchestraOrderTests COMMAND test_orchestra_order)
add_test(NAME OrchestraPinnedScoreTests COMMAND test_orchestra_order --pinned)
set_tests_properties(OrchestraOrderTests OrchestraPinnedScoreTests PROPERTIES
    LABELS "integration;requires-csound"
    SKIP_RETURN_CODE 77
    TIMEOUT 30
)

add_executable(test_orchestra_protocol
    test_orchestra_protocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/ProjectPerformanceProtocol.cpp
    ${CMAKE_SOURCE_DIR}/src/protocol/RuntimeScoreProtocol.cpp
    ${BLUE_COMMAND_CODEC_SOURCES}
    ${CMAKE_SOURCE_DIR}/src/automation/JavaBigDecimal.cpp
)
target_include_directories(test_orchestra_protocol PRIVATE ${CMAKE_SOURCE_DIR}/src)
target_link_libraries(test_orchestra_protocol PRIVATE Boost::boost)
add_test(NAME OrchestraProtocolTests COMMAND test_orchestra_protocol
    "${CMAKE_SOURCE_DIR}/tests/fixtures/orchestra-revisions/v1.json")

add_executable(test_orchestra_revision
    test_orchestra_revision.cpp
    ${CMAKE_SOURCE_DIR}/src/engine/OrchestraRevisionPublication.cpp
)
target_include_directories(test_orchestra_revision PRIVATE ${CMAKE_SOURCE_DIR}/src)
if(UNIX AND NOT APPLE)
    target_link_libraries(test_orchestra_revision PRIVATE pthread)
endif()
add_test(NAME OrchestraRevisionTests COMMAND test_orchestra_revision)

option(BLUE_EXPERIMENT_MIXER_STORAGE "Provide explicit test-only Mixer storage experiments" OFF)
if(BLUE_EXPERIMENT_MIXER_STORAGE)
    include(MixerStorageExperiment.cmake)
endif()
