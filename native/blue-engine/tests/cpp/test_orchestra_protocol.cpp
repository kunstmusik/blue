#include "protocol/OrchestraRevisionProtocol.h"
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <iterator>

using namespace blue;
namespace {
void check(bool ok) {
  if (!ok) throw std::runtime_error("Orchestra wire fixture failed");
}

std::string vectorBytes(const std::string &json, const std::string &key) {
  const auto name = json.find("\"" + key + "\"");
  check(name != std::string::npos);
  const auto start = json.find('"', json.find(':', name)) + 1;
  const auto end = json.find('"', start);
  check(start > 0 && end < json.size() && (end-start)%2 == 0);
  std::string bytes;
  for (size_t i = start; i < end; i+=2)
    bytes.push_back(static_cast<char>(std::stoi(json.substr(i,2), nullptr, 16)));
  return bytes;
}
}
int main(int argc, char **argv) {
  check(argc == 2);
  std::ifstream in(argv[1]);
  const std::string json{std::istreambuf_iterator<char>(in), {}};
  OrchestraRevisionRequest request;
  std::string error;
  const auto decode = [&](Command cmd, const std::string &payload) {
    return decodeOrchestraRevision(cmd, payload, request, error);
  };
  check(decode(Command::ORCHESTRA_REVISION_STATUS, vectorBytes(json, "status")));
  check(request.generation == 2 && request.sessionId == 1);
  check(!decode(Command::ORCHESTRA_REVISION_STATUS, vectorBytes(json, "badVersion")));
  for (auto cmd : {Command::ORCHESTRA_REVISION_PUBLISH, Command::ORCHESTRA_REVISION_CANCEL,
                   Command::ORCHESTRA_REVISION_INSPECT}) {
    check(decode(cmd, vectorBytes(json, "fence")));
    check(request.requestId == 3 && request.desiredRevision == 5 && request.baseRevision == 4);
    check(!decode(cmd, vectorBytes(json, "stale")));
  }
  constexpr auto prepare = Command::ORCHESTRA_REVISION_PREPARE;
  const auto bytes = vectorBytes(json, "prepare");
  check(decode(prepare, bytes));
  check(request.source == "aSig = p4\nouts aSig, aSig" && request.target == 7 &&
        request.definition == 9 && request.scoreRevision == 6);
  for (size_t i = 0; i < bytes.size(); ++i) check(!decode(prepare, bytes.substr(0,i)));
  for (const auto &key : {"badText", "duplicate"}) check(!decode(prepare, vectorBytes(json, key)));
  for (auto index : {1,9,17,41,57,65,73,81,89}) {
    auto bad = bytes;
    bad[index] = 0;
    check(!decode(prepare, bad));
  }
  auto bad = bytes;
  bad[88] = 1;
  check(!decode(prepare, bad));
  const auto cold = vectorBytes(json, "coldInstall");
  const auto move = vectorBytes(json, "renumber");
  check(decode(prepare, cold));
  check(request.operations.size() == 1 &&
        request.operations[0].kind == OrchestraOperationKind::Install &&
        request.operations[0].target == 8 && request.operations[0].ownerKey == 40001 &&
        request.operations[0].expectedOwnerKey == 0 && request.operations[0].definition == 9 &&
        request.operations[0].route == 8 && request.operations[0].source == "aSig = p4\nouts aSig, aSig");
  check(decode(prepare, move));
  check(request.operations.size() == 2 && request.operations[0].kind == OrchestraOperationKind::Withdraw &&
        request.operations[0].target == 7 && request.operations[0].ownerKey == 40001 &&
        request.operations[1].target == 8);
  for (const auto &key : {"duplicateTarget", "mismatchedOwner"}) check(!decode(prepare, vectorBytes(json, key)));
  for (size_t i = 0; i < move.size(); ++i) check(!decode(prepare, move.substr(0, i)));
  check(!decode(prepare, move + "x"));
  auto badMove = move;
  badMove[58] = 2;
  check(!decode(prepare, badMove));
  const auto withSource = [](const std::string &packet, size_t lengthOffset, const std::string &source) {
    const auto length = static_cast<uint32_t>(source.size());
    auto expanded = packet.substr(0, lengthOffset + sizeof(length));
    for (size_t byte = 0; byte < sizeof(length); ++byte)
      expanded[lengthOffset + byte] = static_cast<char>((length >> (byte * 8)) & 0xff);
    expanded += source;
    return expanded;
  };
  const std::string large(80'000, 'a');
  check(decode(prepare, withSource(bytes, 85, large)) && request.source == large);
  check(decode(prepare, withSource(move, 108, large)) && request.operations[1].source == large);
  const std::string oversized(OrchestraMaxCompiledBytes + 1, 'a');
  check(!decode(prepare, withSource(bytes, 85, oversized)));
  check(!decode(prepare, withSource(cold, 95, oversized)));
  OrchestraRevisionReceipt r;
  r.sessionId = 1;
  r.generation = 2;
  r.requestId = 3;
  r.appliedRevision = 5;
  r.frame = 64;
  r.scoreRevision = 6;
  r.order = 2;
  r.active = r.draining = r.programs = 1;
  r.available = 3;
  r.sourceBytes = static_cast<uint32_t>(bytes.size()-89);
  r.outcome = OrchestraOutcome::Applied;
  check(encodeOrchestraRevision(r) == vectorBytes(json,"applied"));
  const auto extendedStatus = vectorBytes(json, "failureStatus");
  check(decode(Command::ORCHESTRA_REVISION_STATUS, extendedStatus) && request.initializationAfter == 0);
  check(!decode(Command::ORCHESTRA_REVISION_STATUS, extendedStatus + "x"));
  check(!decode(Command::ORCHESTRA_REVISION_STATUS, extendedStatus.substr(0, 24)));
  r.requestId = 0;
  r.outcome = OrchestraOutcome::Ready;
  r.includesInitializationFailure = true;
  r.initializationFailure = OrchestraInitializationFailure{1, 7, 64, 8};
  check(encodeOrchestraRevision(r) == vectorBytes(json, "reportedFailure"));
  std::cout << "Orchestra protocol vectors passed\n";
}
