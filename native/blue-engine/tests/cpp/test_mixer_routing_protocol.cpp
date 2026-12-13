#include "protocol/MixerRoutingProtocol.h"

#include <cstdlib>
#include <fstream>
#include <iostream>
#include <map>

namespace {
using namespace blue;

void require(bool condition, const char *detail) {
  if (!condition) {
    std::cerr << detail << '\n';
    std::exit(1);
  }
}

std::map<std::string, std::string> readWireFixtures() {
  std::ifstream source(BLUE_MIXER_ROUTING_FIXTURES);
  require(source.good(), "missing shared mixer routing wire fixture");
  std::map<std::string, std::string> fixtures;
  std::string line;
  while (std::getline(source, line)) {
    const auto tab = line.find('\t');
    if (tab == std::string::npos || line.empty() || line.front() == '#')
      continue;
    if (line.back() == '\r')
      line.pop_back();
    auto &bytes = fixtures[line.substr(0, tab)];
    for (auto index = tab + 1; index < line.size(); index += 2)
      bytes.push_back(static_cast<char>(std::stoul(line.substr(index, 2), nullptr, 16)));
  }
  return fixtures;
}
}

int main() {
  using namespace blue;
  const auto fixtures = readWireFixtures();
  const auto &prepare = fixtures.at("prepare");
  MixerRoutingCandidate candidate;
  require(parseMixerRoutingCandidate(prepare, candidate), "shared Prepare was rejected");
  require(candidate.graph.strips.size() == 3 && candidate.graph.sends.size() == 1,
          "shared Prepare graph counts changed");
  require(candidate.graph.strips[2].slot == 2 && candidate.graph.strips[2].role == MixerRouteRole::Return,
          "shared Prepare strip layout changed");
  const MixerRoutingStatus status{1, MixerMaxStrips, MixerSendOffset, {3, 2, 4}, candidate.graph};
  require(serializeMixerRoutingStatus(status) == fixtures.at("status"), "shared Status bytes changed");
  MixerRevisionFence fence;
  require(parseMixerFence(fixtures.at("fence"), fence) && fence == candidate.mixer.fence,
          "routing revision fence changed the legacy representation");
  for (size_t i = 0; i < prepare.size(); ++i)
    require(!parseMixerRoutingCandidate(std::string_view(prepare).substr(0, i), candidate),
            "truncated Prepare was accepted");
  require(!parseMixerRoutingCandidate(prepare + '\0', candidate), "trailing Prepare bytes were accepted");
  auto unknown = prepare;
  unknown[0] = 2;
  require(!parseMixerRoutingCandidate(unknown, candidate), "unknown routing version accepted");
  MixerRoutingWrite control;
  const auto &write = fixtures.at("control");
  require(parseMixerRoutingWrite(write, control) && control.kind == MixerRouteControl::Send,
          "invalid shared Control");
  require(!parseMixerRoutingWrite(write + '\0', control), "trailing Control bytes were accepted");
  auto malformedSend = prepare;
  malformedSend[malformedSend.size() - 17] = 2;
  require(!parseMixerRoutingCandidate(malformedSend, candidate), "noncanonical Send enabled flag accepted");
  auto malformedValue = write;
  malformedValue[malformedValue.size() - 2] = static_cast<char>(0xf8);
  malformedValue.back() = 0x7f;
  require(!parseMixerRoutingWrite(malformedValue, control), "nonfinite Send value accepted");
}
