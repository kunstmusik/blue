#include "protocol/ProjectPerformanceProtocol.h"
#include "protocol/Protocol.h"

#include <cstdlib>
#include <fstream>
#include <iostream>
#include <map>
#include <string>

namespace {
using namespace blue;

void require(bool condition, const char *detail) {
    if (condition)
        return;
    std::cerr << detail << '\n';
    std::exit(1);
}

std::map<std::string, std::string> readVectors() {
    std::ifstream source(BLUE_PROJECT_PERFORMANCE_FIXTURES);
    require(source.good(), "missing project performance wire vectors");
    std::map<std::string, std::string> vectors;
    std::string line;
    while (std::getline(source, line)) {
        const auto tab = line.find('\t');
        if (tab == std::string::npos || line.front() == '#')
            continue;
        if (line.back() == '\r')
            line.pop_back();
        auto &bytes = vectors[line.substr(0, tab)];
        for (auto i = tab + 1; i < line.size(); i += 2)
            bytes.push_back(static_cast<char>(std::stoul(line.substr(i, 2), nullptr, 16)));
    }
    return vectors;
}
}

int main() {
    using namespace blue;
    const auto vectors = readVectors();
    const ProjectPerformanceIdentity identity{0x0102030405060708u, 9, 10};
    const auto &batchBytes = vectors.at("batch");
    std::string error;
    ProjectInputBatch batch;
    require(decodeProjectInputBatch(batchBytes, batch, error), "bad cross-peer batch");
    require(matchesProjectPerformanceRequest(batch.identity, identity) && batch.owner == 11 &&
                batch.epoch == 12 && batch.revision == 13 && batch.rows.size() == 1,
            "batch identity or row count changed");
    const auto &row = batch.rows.front();
    require(row.token == 14 && row.onsetFrames == 120 && row.duration == -2 &&
                row.target == 5 && std::get<double>(row.instrument) == 5.125 &&
                row.pfields.size() == 3 && std::get<double>(row.pfields[0]) == 1.5 &&
                std::get<std::string>(row.pfields[1]) == "\xc3\xa9" &&
                std::get<std::string>(row.pfields[2]).empty(),
            "batch event representation changed");
    for (size_t i = 0; i < batchBytes.size(); ++i)
        require(!decodeProjectInputBatch(std::string_view(batchBytes).substr(0, i), batch, error),
                "truncated batch accepted");
    require(!decodeProjectInputBatch(batchBytes + '\0', batch, error), "trailing byte accepted");
    auto badCount = batchBytes;
    badCount[49] = badCount[50] = static_cast<char>(0xff);
    require(!decodeProjectInputBatch(badCount, batch, error), "overflow row count accepted");
    auto duplicateToken = batchBytes + batchBytes.substr(51);
    duplicateToken[49] = 2;
    require(!decodeProjectInputBatch(duplicateToken, batch, error), "duplicate token accepted");

    require(decodeProjectInputBatch(vectors.at("batch-named"), batch, error) &&
                batch.rows.size() == 1 && batch.rows.front().target == 0 &&
                std::get<std::string>(batch.rows.front().instrument) == "Voice",
            "named batch target changed");
    ProjectInputRelease release;
    require(decodeProjectInputRelease(vectors.at("release"), release, error) && release.owner == 11 &&
                release.token == std::optional<uint64_t>(14),
            "token release changed");
    require(decodeProjectInputRelease(vectors.at("release-owner"), release, error) && !release.token,
            "owner release changed");
    ProjectPerformanceIdentity control;
    require(decodeProjectInputPanic(vectors.at("panic"), control, error) &&
                matchesProjectPerformanceRequest(control, identity),
            "panic identity changed");
    require(decodeProjectInputRead(vectors.at("panic"), control, error), "receipt read identity changed");
    require(!matchesProjectPerformanceSession(control, {identity.session, 10, 10}),
            "stale generation accepted");
    require(!matchesProjectPerformanceRequest(control, {identity.session, 9, 11}),
            "stale request identity accepted");

    ProjectEvaluate evaluate;
    const auto &evaluateBytes = vectors.at("evaluate");
    require(decodeProjectEvaluate(evaluateBytes, evaluate, error) &&
                evaluate.language == ProjectEvaluateLanguage::Score &&
                evaluate.text == "  i1 0 1\r\n\t\xc3\xa9  \n",
            "evaluation text changed");
    auto malformedEvaluate = evaluateBytes;
    malformedEvaluate[26] = malformedEvaluate[27] = malformedEvaluate[28] =
        malformedEvaluate[29] = static_cast<char>(0xff);
    require(!decodeProjectEvaluate(malformedEvaluate, evaluate, error), "overflow text length accepted");
    malformedEvaluate = evaluateBytes;
    malformedEvaluate.back() = '\0';
    require(!decodeProjectEvaluate(malformedEvaluate, evaluate, error), "embedded NUL accepted");

    const ProjectPerformanceReceipt cancelled{identity, ProjectPerformanceDisposition::Cancelled,
                                               {}, {14}, ""};
    const ProjectPerformanceReceipt failure{identity, ProjectPerformanceDisposition::RuntimeFailure,
                                             {}, {}, "failed!"};
    require(encodeProjectPerformanceReceipt(cancelled) == vectors.at("cancelled"),
            "cancelled receipt layout changed");
    require(encodeProjectPerformanceReceipt(failure) == vectors.at("runtime-failure"),
            "runtime failure receipt layout changed");
    const ProjectPerformanceReceipt started{identity, ProjectPerformanceDisposition::Started,
                                             {0}, {14}, ""};
    require(encodeProjectPerformanceReceipt(started) == vectors.at("started"),
            "start receipt lost a zero applied frame");
    const ProjectPerformanceIdentity readIdentity{identity.session, identity.generation, 15};
    require(encodeProjectPerformanceReceipts(readIdentity, {cancelled}) == vectors.at("receipts"),
            "read receipt layout changed");
    static_assert(static_cast<uint8_t>(Command::PROJECT_INPUT_BATCH) == 0x60);
    static_assert(static_cast<uint8_t>(Command::PROJECT_EVALUATE) == 0x63);
    static_assert(static_cast<uint8_t>(Command::PROJECT_INPUT_READ) == 0x64);
}
