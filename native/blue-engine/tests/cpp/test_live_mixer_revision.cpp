#include "engine/MixerRevisionPublication.h"
#include "protocol/MixerRevisionProtocol.h"

#include <array>
#include <cstdlib>
#include <iostream>
#include <string>

namespace {

using namespace blue;

void require(bool condition, const char *message) {
  if (!condition) {
    std::cerr << message << '\n';
    std::exit(1);
  }
}

void testFencesAndTail() {
  MixerStartup startup;
  startup.chains = {{0, 1, MixerSendOffset, 2}, {}};
  startup.stereo[0] = true;
  startup.controls[0] = {"feedback"};
  auto storage = std::make_unique<MixerRevisionPublication>(29, std::move(startup));
  auto &mixer = *storage;
  double feedback = 0.5;
  require(mixer.start(44100, [&](const std::string &) { return &feedback; }), "could not bind controls");
  require(mixer.bind() && !mixer.bind(), "one dispatcher per mixer");
  require(mixer.status().flags == MixerConfigured, "advertised a runtime before processing");
  const auto begin = [&](uint64_t frame) {
    mixer.beginBlock(frame);
    mixer.prepareControls();
  };
  const auto finish = [&] {
    mixer.markMixerComplete();
    return mixer.completeBlock(true);
  };
  begin(0);
  finish();
  require((mixer.status().flags & (MixerReady | MixerTails)) == (MixerReady | MixerTails),
          "mixer was not ready after real processing");
  const auto initial = mixer.status();
  require((initial.flags & MixerCold) == 0 &&
          (initial.flags & (MixerResourceStatus | MixerOwnerStatus)) ==
              (MixerResourceStatus | MixerOwnerStatus), "warm status capability is wrong");
  require(initial.activeOwners == 3 && initial.residentOwners == 3 && initial.highWater == 3 &&
          initial.draining == 0 && initial.released == 0 && initial.currentFrame == 0 &&
          initial.activeChains == MixerChains{{0, 1, MixerSendOffset, 2}, {}},
          "initial native owner snapshot does not describe the audible graph");

  const MixerRevisionFence stale{"project", 28, 1, 0, 1};
  require(mixer.prepare({stale, {{0, 1, MixerSendOffset, 2}, {}}}).outcome == MixerOutcome::SessionEnded,
          "stale engine generation accepted");
  const MixerRevisionFence first{"project", 29, 1, 0, 2};
  const MixerRevisionFence extra{"project", 29, 2, 0, 3};
  require(mixer.prepare({first, {{1, 0, MixerSendOffset, 2}, {}}}).outcome == MixerOutcome::Prepared,
          "prepare failed");
  require(mixer.prepare({extra, {{1, 0, MixerSendOffset}, {2}}}).outcome == MixerOutcome::Capacity,
          "second prepared graph should encounter backpressure");
  require(mixer.cancel(first).outcome == MixerOutcome::Cancelled &&
          mixer.publish(first).outcome == MixerOutcome::Cancelled,
          "cancelled work published");
  require(mixer.prepare({extra, {{1, 0, MixerSendOffset}, {2}}}).outcome == MixerOutcome::Capacity,
          "terminal receipt changed on retry");

  const MixerRevisionFence remove{"project", 29, 3, 0, 4};
  require(mixer.prepare({remove, {{MixerSendOffset}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(remove).outcome == MixerOutcome::Pending,
          "adjacent detach and one move were not prepared");
  feedback = 0.75; // A write after the prior performed block.
  begin(64);
  require(mixer.count(0) == 3 && mixer.entry(0, 0).slot == 0 &&
          mixer.entry(0, 0).mode == 1 && mixer.entry(0, 1).slot == 1 &&
          mixer.entry(0, 2).slot == MixerSendOffset && mixer.entry(1, 0).slot == 2,
          "tail order, send position or cross-strip move changed incorrectly");
  require(mixer.stereo(0, 1) && feedback == 0.5,
          "stereo tail did not freeze its controls");
  mixer.markMixerComplete();
  require(feedback == 0.75, "the mixer did not restore controls at its exit");
  require(mixer.inspect(remove).outcome == MixerOutcome::Pending,
          "success acknowledged before Csound returned");
  feedback = 0.875;
  require(mixer.completeBlock(true) == remove.requestId && feedback == 0.875,
          "post-block publication overwrote a later control write");
  const auto receipt = mixer.inspect(remove);
  const auto removalState = mixer.status();
  require(removalState.documentId == "project" && removalState.audibleRevision == 1 &&
          removalState.activeOwners == 1 && removalState.draining == 2 &&
          removalState.currentFrame == 64 && removalState.highWater == 3 &&
          removalState.released == 0 && removalState.activeChains == MixerChains{{MixerSendOffset}, {2}} &&
          removalState.lastApplied.requestId == 3 && removalState.lastApplied.desiredRevision == 4 &&
          removalState.lastApplied.sampleFrame == 64, "removal receipt and owner counters disagree");
  require(receipt.outcome == MixerOutcome::Applied && receipt.audibleRevision == 1 &&
          receipt.sampleFrame == 64 && receipt.order == 0 &&
          mixer.publish(remove).sampleFrame == 64, "receipt was not retained");

  begin(128);
  require(feedback == 0.5 && mixer.completeBlock(true) == 0 && feedback == 0.875,
          "an incomplete mixer block left its frozen value installed");
  begin(192);
  require(feedback == 0.5, "an incomplete mixer block changed the last heard value");
  feedback = 0.625;
  require(mixer.completeBlock(true) == 0 && feedback == 0.625,
          "an incomplete mixer block overwrote a later control write");
  begin(256);
  finish();

  const MixerRevisionFence staleBase{"project", 29, 4, 0, 5};
  require(mixer.prepare({staleBase, {{MixerSendOffset}, {2}}}).outcome == MixerOutcome::StaleBase,
          "stale audible base accepted");
  const MixerRevisionFence differentDocument{"other", 29, 5, 1, 6};
  require(mixer.prepare({differentDocument, {{MixerSendOffset}, {2}}}).outcome == MixerOutcome::SessionEnded,
          "different document generation reused an audible graph");
  const MixerRevisionFence missingSend{"project", 29, 5, 1, 6};
  require(mixer.prepare({missingSend, {{}, {2}}}).outcome == MixerOutcome::Unsupported,
          "native accepted a missing startup send");
  const MixerRevisionFence unknownEffect{"project", 29, 6, 1, 7};
  require(mixer.prepare({unknownEffect, {{MixerSendOffset}, {7}}}).outcome == MixerOutcome::Unsupported,
          "native accepted unprepared DSP storage");
  const auto fadeStart = uint64_t{64 + 441000 - 441};
  const auto end = uint64_t{64 + 441000};
  begin(fadeStart);
  require(mixer.gain(1, mixer.entry(0, 0).elapsed, 1) == 1 &&
          mixer.gain(1, mixer.entry(0, 0).elapsed + 1, 1) == 439.0 / 440.0 &&
          mixer.gain(1, end - 64 - 1, 1) == 0 &&
          mixer.gain(1, end - 64, 1) == 0, "fade did not use exact sample limits");
  finish();

  const MixerRevisionFence restore{"project", 29, 7, 1, 8};
  require(mixer.prepare({restore, {{MixerSendOffset, 0}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(restore).outcome == MixerOutcome::Pending, "active drain did not reserve restoration");
  begin(fadeStart + 176);
  const auto restorative = mixer.entry(0, 2);
  require(restorative.slot == 0 && restorative.mode == 2 && restorative.elapsed == 0 &&
          restorative.initialGain == 264.0 / 440.0 && feedback == 0.625,
          "restoration did not attach original owner with current controls and inherited gain");
  finish();

  const MixerRevisionFence redo{"project", 29, 8, 2, 9};
  require(mixer.prepare({redo, {{MixerSendOffset}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(redo).outcome == MixerOutcome::Pending, "redo did not reserve a new drain");
  begin(fadeStart + 240);
  const auto removedAgain = mixer.entry(0, 2);
  require(removedAgain.slot == 0 && removedAgain.mode == 1 && removedAgain.elapsed == 0 &&
          removedAgain.initialGain == mixer.gain(2, 64, restorative.initialGain),
          "redo reset restoration gain");
  finish();

  const MixerRevisionFence expired{"project", 29, 9, 3, 10};
  require(mixer.prepare({expired, {{MixerSendOffset, 0}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(expired).outcome == MixerOutcome::Pending, "could not reserve boundary expiry case");
  begin(fadeStart + 240 + 441000);
  require(mixer.entry(0, 2).slot == -1 && !mixer.stereo(0, 1), "expired stereo changed the next block layout");
  finish();
  const auto retired = mixer.status();
  require(mixer.inspect(expired).outcome == MixerOutcome::Unsupported &&
          retired.audibleRevision == 3 && retired.activeOwners == 1 &&
          retired.draining == 0 && retired.released == 2 && retired.residentOwners == 3 &&
          retired.lastApplied.requestId == redo.requestId,
          "expired owner was reused or reported as still audible during late restoration");

  const MixerRevisionFence shutdown{"project", 29, 10, 3, 11};
  require(mixer.prepare({shutdown, {{MixerSendOffset, 2}, {}}}).outcome == MixerOutcome::Prepared,
          "independent move could not recover after a refusal");
  mixer.end();
  require(mixer.publish(shutdown).outcome == MixerOutcome::SessionEnded, "terminal owner accepted late publish");
  require(mixer.inspect(remove).outcome == MixerOutcome::Applied, "shutdown changed already heard receipt");
}

void testOccupiedColdRacks() {
  MixerStartup startup;
  startup.coldBank = true;
  startup.chains = {{}};
  auto mixer = std::make_unique<MixerRevisionPublication>(9, std::move(startup));
  require(mixer->start(48000, {}, {}, [](auto, const auto &, auto &, auto &) {
    return MixerOutcome::Prepared;
  }) && mixer->bind(), "could not start a cold publication fixture");
  const auto block = [&](uint64_t frame) {
    mixer->beginBlock(frame);
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  block(0);
  MixerChains full{{}};
  std::vector<MixerColdDescriptor> original;
  for (uint16_t slot = 0; slot < MixerMaxColdStages; ++slot) {
    full[0].push_back(slot);
    original.push_back({slot, true, "SameDefinition", "test fixture"});
  }
  const MixerRevisionFence fill{"project", 9, 1, 0, 1};
  require(mixer->prepare({fill, full, original}).outcome == MixerOutcome::Prepared &&
          mixer->publish(fill).outcome == MixerOutcome::Pending && block(64) == 1,
          "could not fill the cold racks");
  auto remaining = full;
  remaining[0].erase(remaining[0].begin());
  const MixerRevisionFence remove{"project", 9, 2, 1, 2};
  require(mixer->prepare({remove, remaining}).outcome == MixerOutcome::Prepared &&
          mixer->publish(remove).outcome == MixerOutcome::Pending && block(128) == 2,
          "could not detach the first processor to drain");
  const MixerRevisionFence refused{"project", 9, 3, 2, 3};
  const MixerRevisionFence legacy{"project", 9, 4, 2, 3};
  constexpr uint16_t next = MixerMaxColdStages;
  const std::vector<MixerColdDescriptor> insert{{next, true, "NewEffect", "test fixture"}};
  auto wanted = remaining;
  wanted[0].push_back(next);
  const auto capacity = mixer->prepare({refused, wanted, insert, true, true});
  const auto oldReceipt = mixer->prepare({legacy, wanted, insert, true});
  const auto status = mixer->status();
  require(capacity.outcome == MixerOutcome::Capacity &&
          capacity.capacityReason == MixerCapacityReason::ProcessorSlots &&
          !capacity.failedColdSlot &&
          oldReceipt.outcome == MixerOutcome::Capacity && oldReceipt.capacityReason == MixerCapacityReason::None &&
          status.audibleRevision == 2 && status.activeChains == remaining && status.draining == 1,
          "a full draining bank did not report recoverable capacity or changed the current mix");
  mixer->beginBlock(128 + 480000);
  const MixerRevisionFence expiryBlock{"project", 9, 5, 2, 3};
  require(mixer->prepare({expiryBlock, wanted, insert, true, true}).capacityReason ==
              MixerCapacityReason::ProcessorSlots,
          "cold preparation reused a rack before the expiry block completed");
  mixer->markMixerComplete();
  mixer->completeBlock(true);
  const MixerRevisionFence retry{"project", 9, 6, 2, 3};
  require(mixer->prepare({retry, wanted, insert, true, true}).outcome == MixerOutcome::Prepared &&
          mixer->publish(retry).outcome == MixerOutcome::Pending && block(128 + 480064) == 6 &&
          mixer->status().activeChains == wanted,
          "a cold Add could not retry after an occupied processor finished draining");
}

void testColdBatchFailureLeavesDormantRackReusable() {
  MixerStartup startup;
  startup.coldBank = true;
  startup.chains = {{}};
  auto mixer = std::make_unique<MixerRevisionPublication>(9, std::move(startup));
  std::vector<uint16_t> installations;
  require(mixer->start(48000, {}, {}, [&](auto rack, const auto &effect, auto &, auto &) {
    installations.push_back(rack);
    return effect.opcode == "Broken" ? MixerOutcome::Failed : MixerOutcome::Prepared;
  }) && mixer->bind(), "could not start the cold batch fixture");
  const auto block = [&](uint64_t frame) {
    mixer->beginBlock(frame);
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  block(0);
  const MixerRevisionFence failed{"project", 9, 1, 0, 1};
  auto failure = mixer->prepare({failed, {{0, 1}},
      {{0, true, "Valid", "first"}, {1, true, "Broken", "second"}}, true, true});
  auto status = mixer->status();
  require(failure.outcome == MixerOutcome::Failed && failure.failedColdSlot == 1 &&
          status.audibleRevision == 0 && status.coldOwned == 0 && status.coldReserved == 0 &&
          status.residentOwners == 1 && installations == std::vector<uint16_t>{0, 1},
          "a partial cold failure preserves resident costs and publishes no rack ownership");
  const MixerRevisionFence retry{"project", 9, 2, 0, 2};
  require(mixer->prepare({retry, {{2}}, {{2, true, "Valid", "retry"}}}).outcome == MixerOutcome::Prepared &&
          installations.back() == 0 && mixer->publish(retry).outcome == MixerOutcome::Pending &&
          block(64) == 2 && mixer->status().activeChains == MixerChains{{2}},
          "a later owner can reuse the dormant rack left by a partial failure");
}

template <typename T> void encode(std::string &bytes, T value) {
  for (size_t byte = 0; byte < sizeof(T); ++byte)
    bytes.push_back(static_cast<char>((value >> (8 * byte)) & 255));
}

void testWire() {
  std::string bytes;
  encode<uint16_t>(bytes, 7);
  bytes += "project";
  encode<uint64_t>(bytes, 3);
  encode<uint64_t>(bytes, 254);
  encode<uint64_t>(bytes, 0);
  encode<uint64_t>(bytes, 17);
  MixerRevisionFence fence;
  require(parseMixerFence(bytes, fence) && fence.engineGeneration == 3 && fence.requestId == 254 &&
          fence.baseRevision == 0 && fence.desiredRevision == 17, "failed to parse valid fences");
  require(!parseMixerFence(bytes + '\0', fence), "accepted trailing bytes");
  MixerRevisionFence invalid;
  auto invalidDocument = bytes;
  invalidDocument[2] = ' ';
  require(!parseMixerFence(invalidDocument, invalid), "accepted a malformed document identity");
  auto invalidGeneration = bytes;
  invalidGeneration[9] = '\0';
  require(!parseMixerFence(invalidGeneration, invalid), "accepted a missing engine generation");
  auto scoped = bytes;
  encode<uint16_t>(scoped, 2);
  const std::string alias = "fixture-file";
  encode<uint16_t>(scoped, static_cast<uint16_t>(alias.size()));
  scoped += alias;
  auto numeric = scoped;
  encode<uint64_t>(numeric, 0x3fd0000000000000ull); // IEEE double 0.25.
  MixerScopedWrite write;
  require(parseMixerScopedWrite(numeric, write, false) && !write.string &&
          write.slot == 2 && write.channel == alias && write.number == 0.25,
          "invalid scoped numeric value");
  encode<uint16_t>(scoped, 4);
  scoped += "file";
  require(parseMixerScopedWrite(scoped, write, true) && write.string && write.text == "file" &&
          write.fence == fence, "invalid scoped string value");
  scoped.back() = '\0';
  require(!parseMixerScopedWrite(scoped, write, true), "accepted embedded NUL in a mixer string");
  encode<uint16_t>(bytes, 2);
  encode<uint16_t>(bytes, 2);
  encode<uint16_t>(bytes, 1024);
  encode<uint16_t>(bytes, 7);
  encode<uint16_t>(bytes, 1);
  encode<uint16_t>(bytes, 0);
  MixerRevisionCandidate request;
  require(parseMixerCandidate(bytes, request) && request.chains == MixerChains{{1024, 7}, {0}},
          "failed to parse valid chains");
  auto cold = bytes;
  encode<uint8_t>(cold, 1);
  encode<uint16_t>(cold, 7);
  encode<uint8_t>(cold, 1);
  encode<uint16_t>(cold, 4);
  cold += "Test";
  encode<uint32_t>(cold, 6);
  cold += "source";
  encode<uint16_t>(cold, 0);
  encode<uint16_t>(cold, 0);
  require(parseMixerCandidate(cold, request) && request.cold.size() == 1 && !request.reportColdFailure,
          "legacy cold Prepare unexpectedly opted in to failure metadata");
  require(parseMixerCandidate(cold + '\1', request) && request.reportColdFailure,
          "failed cold-owner metadata opt-in did not parse");
  require(!parseMixerCandidate(cold + '\2', request) &&
              !parseMixerCandidate(cold + '\1' + '\1', request) &&
              parseMixerCandidate(cold + '\3', request) && request.reportCapacityReason,
          "accepted unknown or duplicate cold-owner metadata flags");
  const MixerRevisionReceipt failed{MixerOutcome::Failed, 3, 0, 254, 17, 0, 0, "illegal delay time", 7};
  const auto diagnostic = serializeMixerReceipt(failed);
  require(diagnostic[41] == 8 && diagnostic.substr(47) == failed.detail,
          "failed slot did not use the negotiated receipt field");
  auto malformed = bytes.substr(0, bytes.size() - 1);
  require(!parseMixerCandidate(malformed, request), "accepted truncated chain");
  bytes[bytes.size() - 2] = 7;
  require(!parseMixerCandidate(bytes, request), "accepted a duplicate owner across strips");
  const auto bare = serializeMixerStatus({7, 4, 2});
  MixerRevisionStatus rich{static_cast<uint8_t>(7 | MixerResourceStatus | MixerOwnerStatus), 4, 2,
                            128, 44100, 0, 0, 1, 2, 3, 3, 0, "project"};
  rich.activeChains = {{1024}, {0, 1}};
  const auto snapshot = serializeMixerStatus(rich);
  require(bare.size() == 23 && snapshot.size() == 41 + 6 + 8 + 2 + 7 + 28 + 2 + 4 + 6 &&
          serializeMixerReceipt({MixerOutcome::Applied, 4, 2, 254, 17, 128, 0, ""}).size() == 47,
          "unexpected status or receipt wire length");
}

} // namespace

int main() {
  testWire();
  testFencesAndTail();
  testOccupiedColdRacks();
  testColdBatchFailureLeavesDormantRackReusable();
}
