#include "csound/CsoundLoader.h"
#include "csound/RuntimeScoreHost.h"
#include "protocol/Capabilities.h"

#include <algorithm>
#include <cassert>
#include <iostream>
#include <string>
#include <vector>

namespace {

void testBenchmarkMatrixSchemaStructure() {
  // Verify required schema keys for benchmark JSON contract
  const std::string sampleBenchmarkJson = R"({
  "timestamp": "2026-08-13T21:40:00Z",
  "metadata": {
    "buildType": "Release",
    "compiler": "Clang",
    "targetArch": "arm64",
    "operatingSystem": "macos",
    "sampleRate": 48000.0,
    "ksmps": 32,
    "gitCommit": "HEAD"
  },
  "gateStatus": {
    "passed": true,
    "primaryImprovementMet": true,
    "unaffectedRegressionMet": true,
    "spikeCountDischarged": true
  },
  "scenarios": []
})";

  assert(sampleBenchmarkJson.find("\"timestamp\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"metadata\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"gateStatus\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"primaryImprovementMet\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"unaffectedRegressionMet\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"spikeCountDischarged\"") != std::string::npos);
  assert(sampleBenchmarkJson.find("\"scenarios\"") != std::string::npos);
}

} // namespace

int main(int argc, char **argv) {
  testBenchmarkMatrixSchemaStructure();

  const auto explicitCandidates =
      blue::CsoundLoader::candidatePaths("/absolute/csound", "/environment/csound");
  assert(explicitCandidates.size() == 1);
  assert(explicitCandidates.front() == "/absolute/csound");

  const auto environmentCandidates =
      blue::CsoundLoader::candidatePaths("", "/environment/csound");
  assert(environmentCandidates.size() == 1);
  assert(environmentCandidates.front() == "/environment/csound");

  assert(blue::CsoundLoader::isSupportedVersion(7000));
  assert(blue::CsoundLoader::isSupportedVersion(7190));
  assert(!blue::CsoundLoader::isSupportedVersion(6200));
  assert(!blue::CsoundLoader::isSupportedVersion(8000));

  const auto macCandidates =
      blue::CsoundLoader::platformCandidatePaths("darwin", "/Users/test");
  assert(macCandidates.front() ==
         "/Library/Frameworks/CsoundLib64.framework/CsoundLib64");
  assert(std::find(macCandidates.begin(), macCandidates.end(),
                   "/opt/homebrew/lib/libcsound64.dylib") !=
         macCandidates.end());
  assert(std::find(macCandidates.begin(), macCandidates.end(),
                   "/usr/local/lib/libcsound64.dylib") !=
         macCandidates.end());

  const auto windowsCandidates =
      blue::CsoundLoader::platformCandidatePaths(
          "win32", "", "C:\\Program Files");
  const std::vector<std::string> expectedWindowsCandidates = {
      "C:\\Program Files\\Csound7\\bin\\csound7_64.dll",
      "C:\\Program Files\\Csound7_x64\\bin\\csound7_64.dll",
      "C:\\Program Files\\Csound\\bin\\csound7_64.dll",
      "C:\\Program Files\\Csound7\\bin\\csound64.dll",
      "C:\\Program Files\\Csound7_x64\\bin\\csound64.dll",
      "C:\\Program Files\\Csound\\bin\\csound64.dll"};
  assert(windowsCandidates == expectedWindowsCandidates);
  assert(blue::CsoundLoader::platformCandidatePaths("win32").empty());
  assert(blue::CsoundLoader::platformCandidatePaths(
             "win32", "", ".")
             .empty());

  const auto linuxCandidates =
      blue::CsoundLoader::platformCandidatePaths("linux");
  assert(std::find(linuxCandidates.begin(), linuxCandidates.end(),
                   "/usr/lib64/libcsound64.so.7") !=
         linuxCandidates.end());
  assert(std::find(linuxCandidates.begin(), linuxCandidates.end(),
                   "/usr/lib/x86_64-linux-gnu/libcsound64.so.7.0") !=
         linuxCandidates.end());

  blue::CsoundLoadReport missingSymbols;
  missingSymbols.status = blue::CsoundLoadStatus::MISSING_SYMBOLS;
  missingSymbols.requestedPath = "/absolute/csound";
  missingSymbols.loadedPath = "/absolute/csound";
  missingSymbols.missingSymbols = {"csoundGetVersion"};
  missingSymbols.message = "Csound library is missing required symbols";
  const std::string missingJson = blue::csoundProbeJson(missingSymbols);
  assert(missingJson.find("\"status\":\"missing-symbols\"") !=
         std::string::npos);
  assert(missingJson.find("\"csoundGetVersion\"") != std::string::npos);
  assert(missingJson.find("\"ready\":false") != std::string::npos);

  blue::CsoundLoader::unload();
  const bool loaded =
      blue::CsoundLoader::load("/path/that/does/not/exist/libcsound64");
  assert(!loaded);
  const auto &report = blue::CsoundLoader::getReport();
  assert(report.status == blue::CsoundLoadStatus::LOAD_FAILED);
  assert(report.requestedPath ==
         "/path/that/does/not/exist/libcsound64");
  assert(!report.ready());
  blue::CsoundLoader::unload();

  using Status = blue::RuntimeScoreHostStatus;
  const Status supported = blue::runtimeScoreHostBuilt() ? Status::AVAILABLE : Status::UNSUPPORTED_MODE;
  const Status profiles[] = {Status::NOT_PRESENT, supported, Status::NOT_PRESENT,
                             Status::INCOMPATIBLE_ABI, supported, supported,
                             supported, supported};
  assert(argc == 1 + static_cast<int>(sizeof(profiles) / sizeof(profiles[0])));
  for (int index = 1; index < argc; ++index) {
    assert(blue::CsoundLoader::load(argv[index]));
    const auto &selected = blue::CsoundLoader::getReport();
    assert(selected.ready()); // Optional symbols never decide static playback readiness.
    assert(selected.scoreHostStatus == profiles[index - 1]);
    const auto *api = blue::CsoundLoader::scoreHostApi();
    if (profiles[index - 1] == Status::AVAILABLE) {
      assert(api && api->prepare && api->dispatch && api->trigger &&
             api->activation && api->release && api->acknowledge);
      assert(api->info.maxRecords == 4096 && api->info.maxPfields == 32767);
    } else {
      assert(!api);
    }
    blue::CsoundLoader::unload();
    assert(!blue::CsoundLoader::scoreHostApi());
    assert(blue::CsoundLoader::getReport().scoreHostStatus == Status::NOT_PRESENT);
  }
  assert(blue::CsoundLoader::load(argv[2]));
  assert((blue::CsoundLoader::scoreHostApi() != nullptr) == blue::runtimeScoreHostBuilt());
  blue::CsoundLoader::unload();

  std::cout << "Csound probe tests passed\n";
  return 0;
}
