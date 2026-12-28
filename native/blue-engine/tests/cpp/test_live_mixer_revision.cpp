#include "automation/AutomationManager.h"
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

// Publish only between performed blocks. Predict the first eligible frame
// from this driver rather than from the receipt or the output correction.
void testFirstEligibleStereoMove() {
  MixerStartup startup;
  startup.chains = {{0, 1, 2}};
  startup.stereo[0] = startup.stereo[2] = true;
  startup.coldBank = true;
  auto mixer = std::make_unique<MixerRevisionPublication>(31, std::move(startup));
  unsigned compilations = 0;
  require(mixer->start(48000, {}, {}, [&](auto, const auto &, auto &, auto &) {
    ++compilations;
    return MixerOutcome::Failed;
  }) && mixer->bind(), "could not bind the stereo move study");
  const auto block = [&](uint64_t frame, const MixerChains &expected, bool correction) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    require(mixer->smoothTopology() == correction, "missing or repeated move correction");
    require(mixer->count(0) == 3, "lost or duplicated a processor");
    for (unsigned i = 0; i < 3; ++i)
      require(mixer->entry(0, i).slot == expected[0][i], "wrong order on the eligible block");
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };

  const MixerChains original{{0, 1, 2}}, moved{{1, 0, 2}};
  block(0, original, false);
  for (uint64_t id = 1; id <= 3; ++id) {
    const MixerRevisionFence fence{"delay", 31, id, id - 1, id + 1};
    const auto &order = id % 2 ? moved : original;
    const uint64_t frame = (id * 3 - 1) * 64;
    require(mixer->prepare({fence, order}).outcome == MixerOutcome::Prepared, "prepare move");
    block(frame - 64, id % 2 ? original : moved, false);
    require(mixer->publish(fence).outcome == MixerOutcome::Pending, "publish move");
    require(block(frame, order, true) == id, "move missed the first eligible block");
    const auto receipt = mixer->inspect(fence);
    require(receipt.outcome == MixerOutcome::Applied && receipt.sampleFrame == frame &&
            receipt.audibleRevision == id, "incorrect move receipt");
    block(frame + 64, order, false);
  }
  const auto status = mixer->status();
  require(compilations == 0 && status.activeOwners == 3 && status.released == 0 &&
          status.highWater == 3, "a pure move replaced or retired a processor");
}

// A later placement can replace the active plan while the knob backlog
// still contains older values. Only the superseded port should be silenced.
void testQueuedPreviewAcrossAdoptions(bool complete) {
  MixerStartup startup;
  startup.chains = {{0, 1}};
  startup.controls[0] = {"gain", "other"};
  startup.strings[0] = {"label"};
  auto mixer = std::make_unique<MixerRevisionPublication>(32, std::move(startup));
  double gain = 0.75, other = 1;
  char buffer[128] = "start";
  char *data = buffer;
  const size_t capacity = sizeof(buffer);
  require(mixer->start(48000, [&](const auto &name) { return name == "gain" ? &gain : &other; },
                       [&](const auto &) { return MixerStringChannel{&data, &capacity}; }) &&
          mixer->bind(), "could not bind the preview fixture");
  uint64_t frame = 0;
  const auto block = [&](bool visited = true) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    if (visited)
      mixer->markMixerComplete();
    frame += 64;
    return mixer->completeBlock(true);
  };
  block();
  const auto enqueue = [&](uint64_t request, const char *port, double value, const char *text = nullptr) {
    const MixerRevisionFence fence{"preview", 32, request, 0, request};
    require(mixer->writeControl({fence, 0, port, text != nullptr, text ? text : "", value}).outcome ==
                MixerOutcome::Pending, "could not queue preview");
  };
  if (!complete) {
    enqueue(1, "gain", 0.25);
    block();
    require(gain == 0.25, "the preview did not sound before cancellation");
    enqueue(2, "gain", 0.75);
    const MixerRevisionFence decline{"preview", 32, 3, 0, 3};
    require(mixer->prepare({decline, {{1, 0}}}).outcome == MixerOutcome::Prepared &&
            mixer->writeControl({decline, 0, "gain", false, "", 0.5}).outcome == MixerOutcome::Prepared &&
            mixer->publish(decline).outcome == MixerOutcome::Pending, "could not stage the declined gain");
    block(false);
    require(mixer->inspect(decline).outcome == MixerOutcome::Unsupported && gain == 0.25,
            "the declined gain did not roll back");
    block();
    require(gain == 0.75, "failed adoption consumed a queued cancellation");
    return;
  }
  enqueue(1, "other", 0.625);
  enqueue(2, "gain", 0.125);
  enqueue(3, "label", 0, "older");
  enqueue(4, "gain", 0.375);
  const MixerRevisionFence change{"preview", 32, 5, 0, 5};
  require(mixer->prepare({change, {{1, 0}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({change, 0, "gain", false, "", 0.5}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({change, 0, "label", true, "current"}).outcome == MixerOutcome::Prepared &&
          mixer->publish(change).outcome == MixerOutcome::Pending, "could not stage gain and label");
  block();
  require(other == 0.625, "an unrelated queued control was dropped");
  require(mixer->inspect(change).outcome == MixerOutcome::Applied && gain == 0.5 &&
          std::string(data) == "current", "prepared values were not applied");
  const MixerRevisionFence move{"preview", 32, 6, 1, 6};
  require(mixer->prepare({move, {{0, 1}}}).outcome == MixerOutcome::Prepared &&
          mixer->publish(move).outcome == MixerOutcome::Pending, "could not move the confirmed effect");
  for (int i = 0; i < 3; ++i) {
    block();
    require(gain == 0.5 && std::string(data) == "current",
            "an obsolete queued preview overwrote the confirmed value after a move");
  }
  const MixerRevisionFence next{"preview", 32, 7, 2, 7};
  require(mixer->writeControl({next, 0, "gain", false, "", 0.25}).outcome == MixerOutcome::Pending,
          "could not queue the new preview");
  block();
  require(gain == 0.25, "a current preview was dropped after a move");

  // A gate can open on the first block, before the queued cancellation
  // drains. Stage its baseline even though the authored scalar is unchanged.
  for (uint64_t request = 8; request <= 10; ++request) {
    const MixerRevisionFence drag{"preview", 32, request, 2, request};
    require(mixer->writeControl({drag, 0, "gain", false, "", request == 10 ? 0.5 : 0.9}).outcome ==
                MixerOutcome::Pending, "could not queue the gesture and its cancellation");
  }
  const MixerRevisionFence restore{"preview", 32, 11, 2, 11};
  require(mixer->prepare({restore, {{0, 1}}}).outcome == MixerOutcome::Prepared &&
          mixer->writeControl({restore, 0, "gain", false, "", 0.5}).outcome == MixerOutcome::Prepared &&
          mixer->publish(restore).outcome == MixerOutcome::Pending, "could not stage the restoration");
  for (int i = 0; i < 3; ++i) {
    block();
    require(gain == 0.5, "the first audible block exposed a cancelled preview");
  }
}

void testFencesAndFade() {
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
  require(mixer.prepare({remove, {{MixerBypassFlag, MixerSendOffset}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(remove).outcome == MixerOutcome::Pending,
          "adjacent detach and one move were not prepared");
  feedback = 0.75; // A write after the prior performed block.
  begin(64);
  require(mixer.count(0) == 3 && mixer.entry(0, 0).slot == 0 &&
          mixer.entry(0, 0).mode == 1 && mixer.entry(0, 1).slot == 1 &&
          mixer.entry(0, 2).slot == MixerSendOffset && mixer.entry(1, 0).slot == 2,
          "tail order, send position or cross-strip move changed incorrectly");
  require(mixer.smoothTopology() && mixer.stereo(0, 1) && feedback == 0.5,
          "cross-strip move was not smoothed or the fading stereo owner did not freeze controls");
  require(mixer.gain(1, mixer.entry(0, 0).elapsed, 1) == 1 &&
          mixer.gain(1, mixer.entry(0, 0).elapsed + 1, 1) == 439.0 / 440.0 &&
          mixer.gain(1, 440, 1) == 0 && mixer.gain(1, 441, 1) == 0,
          "wet-to-dry fade did not start at the edit or reach its exact 10 ms limit");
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
          removalState.released == 0 && removalState.activeChains == MixerChains{{MixerBypassFlag, MixerSendOffset}, {2}} &&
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
  const MixerRevisionFence restore{"project", 29, 7, 1, 8};
  require(mixer.prepare({restore, {{MixerSendOffset, 0}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(restore).outcome == MixerOutcome::Pending, "active drain did not reserve restoration");
  begin(320);
  const auto restorative = mixer.entry(0, 2);
  require(restorative.slot == 0 && restorative.mode == 2 && restorative.elapsed == 0 &&
          restorative.initialGain == 184.0 / 440.0 && feedback == 0.625,
          "restoration did not attach original owner with current controls and inherited gain");
  finish();

  const MixerRevisionFence redo{"project", 29, 8, 2, 9};
  require(mixer.prepare({redo, {{MixerSendOffset}, {2}}}).outcome == MixerOutcome::Prepared &&
          mixer.publish(redo).outcome == MixerOutcome::Pending, "redo did not reserve a new drain");
  begin(384);
  const auto removedAgain = mixer.entry(0, 2);
  require(removedAgain.slot == 0 && removedAgain.mode == 1 && removedAgain.elapsed == 0 &&
          removedAgain.initialGain == mixer.gain(2, 64, restorative.initialGain),
          "redo reset restoration gain");
  finish();

  const MixerRevisionFence expired{"project", 29, 9, 3, 10};
  require(mixer.prepare({expired, {{MixerSendOffset, 0}, {2}}}).outcome == MixerOutcome::Unsupported,
          "removal allowed a stateful effect to undo without fresh processor storage");
  begin(384 + 441);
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

void testBypassedColdStorageAndFreshUndo() {
  MixerStartup startup;
  startup.coldBank = true;
  startup.chains = {{}};
  auto mixer = std::make_unique<MixerRevisionPublication>(15, startup);
  std::vector<uint16_t> racks;
  require(mixer->start(48000, {}, {}, [&](auto rack, const auto &, auto &, auto &) {
    racks.push_back(rack);
    return MixerOutcome::Prepared;
  }) && mixer->bind(), "could not start bypass fixture");
  const auto complete = [&] {
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  const auto edit = [&](uint64_t request, uint64_t frame, MixerChains chains, bool fresh = false) {
    const MixerRevisionFence fence{"test", 15, request, request - 1, request};
    MixerRevisionCandidate candidate{fence, std::move(chains)};
    if (fresh)
      candidate.cold = {{0, false, "Probe", "fixture"}};
    require(mixer->prepare(std::move(candidate)).outcome == MixerOutcome::Prepared &&
            mixer->publish(fence).outcome == MixerOutcome::Pending, "edit did not prepare and queue");
    mixer->beginBlock(frame);
  };
  mixer->beginBlock(0);
  complete();
  edit(1, 64, {{0}}, true);
  require(mixer->entry(0, 0).mode == 2 && mixer->entry(0, 0).initialGain == 0,
          "new effect did not fade in");
  complete();
  edit(2, 600, {{MixerBypassFlag}});
  const auto fading = mixer->entry(0, 0);
  require(fading.mode == 1 && fading.initialGain == 1, "bypass did not start from the current wet signal");
  complete();
  mixer->beginBlock(96000);
  require(mixer->entry(0, 0).slot == -1, "bypassed effect still runs after the fade");
  complete();
  const auto bypassed = mixer->status();
  require(bypassed.activeOwners == 0 && bypassed.coldOwned == 1 &&
          bypassed.draining == 0 && bypassed.released == 0 &&
          bypassed.activeChains == MixerChains{{MixerBypassFlag}},
          "bypass discarded or misreported the installed processor");
  edit(3, 96064, {{0}});
  const auto enabled = mixer->entry(0, 0);
  require(enabled.slot == fading.slot && enabled.mode == 2 && enabled.initialGain == 0 && racks.size() == 1,
          "enabling did not fade in the same DSP");
  complete();
  edit(4, 97024, {{}});
  require(mixer->entry(0, 0).mode == 1, "removing did not start a fade");
  complete();
  edit(5, 97088, {{0}}, true);
  const auto restored = mixer->entry(0, 0);
  require(restored.slot != enabled.slot && restored.mode == 2 && restored.initialGain == 0 &&
          racks.size() == 2 && mixer->smoothTopology(),
          "Undo while the old effect was fading did not use fresh DSP and smooth the handoff");
  complete();
  edit(6, 98048, {{MixerBypassFlag}});
  complete();
  // Removal is prepared while the bypass fade still sounds, then adopted in
  // the first block after it expires. The held rack must count as released.
  edit(7, 98048 + 480, {{}});
  complete();
  const auto removed = mixer->status();
  require(removed.released == 2 && removed.coldOwned == 0 && removed.draining == 0,
          "a bypass that expired at the removal boundary leaked its processor");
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
  mixer->beginBlock(128 + 480);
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

void testShutdownSupersedesColdRetirementFailure() {
  MixerStartup startup;
  startup.coldBank = true;
  startup.chains = {{}};
  auto mixer = std::make_unique<MixerRevisionPublication>(9, std::move(startup));
  require(mixer->start(48000, {}, {}, [&](auto, const auto &, auto &, auto &detail) {
    // Model shutdown landing between a cleanup timeout and its publication.
    detail = "The private stock instrument did not reach its cleanup boundary";
    mixer->end();
    return MixerOutcome::Failed;
  }) && mixer->bind(), "could not start the cold retirement fixture");
  mixer->beginBlock(0);
  mixer->markMixerComplete();
  mixer->completeBlock(true);

  const MixerRevisionFence stopped{"project", 9, 1, 0, 1};
  const auto receipt = mixer->prepare({stopped, {{0}}, {{0, true, "Probe", "fixture"}}, true, true});
  require(receipt.outcome == MixerOutcome::SessionEnded && receipt.detail.empty() &&
          !receipt.failedColdSlot && receipt.capacityReason == MixerCapacityReason::None,
          "an ended session inherited the cold cleanup failure");
  const auto retained = mixer->inspect(stopped);
  require(retained.outcome == MixerOutcome::SessionEnded && retained.detail.empty(),
          "shutdown stored a stale cold cleanup diagnostic");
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

void testRoutingBlockAndControlFences() {
  MixerStartup startup;
  startup.routeChannels = 3;
  startup.chains.resize(MixerMaxSites);
  startup.routes.strips = {{0, MixerRouteRole::Source, 1, 1}, {1, MixerRouteRole::Master, MixerNoDestination, 1}};
  auto mixer = std::make_unique<MixerRevisionPublication>(92, startup);
  require(mixer->bindRouteAudio(3, 17) && mixer->start(96000, {}) && mixer->bind(),
          "valid wide, non-power-of-two layout was refused");
  const auto begin = [&](auto frame) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    mixer->routeBegin();
  };
  const auto finish = [&] {
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  begin(0);
  finish();
  require(mixer->routingStatus().ingressEpoch == 1 && mixer->routeCount() == 2,
          "routing did not begin with the exact compiled source and Master");

  MixerRoutingCandidate route;
  route.ingressEpoch = 1;
  route.mixer = {{"mix", 92, 1, 0, 10}, startup.chains};
  route.graph = startup.routes;
  route.graph.strips.push_back({2, MixerRouteRole::Return, 1, 1});
  route.graph.sends.push_back({MixerSendOffset, 2, 1, true, 0.45, 1});
  route.mixer.chains[1] = {MixerSendOffset};
  const auto first = route.mixer.fence;
  require(mixer->prepareRouting(route, "first").outcome == MixerOutcome::Prepared &&
          mixer->prepareRouting(route, "first").outcome == MixerOutcome::Prepared &&
          mixer->prepareRouting(route, "different").outcome == MixerOutcome::Failed &&
          mixer->routeCount() == 2 && mixer->publish(first).outcome == MixerOutcome::Pending,
          "route preparation leaked, or duplicate payload verification changed");
  require(!mixer->findColdControl("blue_route_send_1024_1"), "pending Send resolved before adoption");
  begin(17);
  require(mixer->routeCount() == 3 && mixer->routeSlot(0) == 0 &&
          mixer->routeSlot(1) == 2 && mixer->routeSlot(2) == 1 &&
          mixer->orchestraMixerFence() == 1 && !mixer->changingThisBlock(),
          "routing did not preserve the Orchestra ingress fence or render order");
  require(mixer->count(1) == 1 && mixer->routeSend(MixerSendOffset).destination == 2 &&
          mixer->routeSend(MixerSendOffset).amount == 0.45 &&
          mixer->routeSend(MixerSendOffset).gate == 17.0 / (0.005 * 96000),
          "Send did not enter its exact authored site");
  require(mixer->performedDynamicSend(MixerSendOffset).incarnation == 0,
          "A prepared route appeared in the trace before the mixer executed");
  std::array<double, 17> original, cancellation, contribution, samples;
  original.fill(1e16);
  cancellation.fill(-1e16);
  contribution.fill(1.0);
  mixer->routeSeed(2, 2, original.data(), original.size());
  mixer->routeAdd(2, 2, cancellation.data(), cancellation.size());
  mixer->routeAdd(2, 2, contribution.data(), contribution.size());
  mixer->routeRead(2, 2, samples.data(), samples.size());
  require(samples == contribution, "mixer regrouped cancellation-sensitive additions");
  require(mixer->inspect(first).outcome == MixerOutcome::Pending && finish() == 1 &&
          mixer->inspect(first).sampleFrame == 17 && mixer->inspect(first).audibleRevision == 1,
          "audio adopted an incorrect route acknowledgement boundary");
  require(mixer->performedDynamicSend(MixerSendOffset).incarnation == 1 &&
          mixer->performedDynamicSend(MixerSendOffset).amount == 0.45,
          "The first performed dynamic Send was missing from the observation");

  auto *amount = mixer->findColdControl("blue_route_send_1024_1");
  auto *level = mixer->findColdControl("blue_route_level_2_1");
  auto *pan = mixer->findColdControl("blue_route_pan_2_1");
  require(amount && level && pan && !mixer->findColdControl("blue_route_level_0_1"),
          "dynamic automation ports must belong only to runtime owners");
  *amount = 0.625;
  *level = -6;
  *pan = 0.75;
  require(mixer->routeSend(MixerSendOffset).amount == 0.625 &&
          mixer->routeControls(2).levelDb == -6 && mixer->routeControls(2).pan == 0.75,
          "automation did not reach live controls");
  const MixerRevisionFence writeFence{"mix", 92, 2, 1, 11};
  const MixerRoutingWrite sendWrite{writeFence, MixerSendOffset, 1, 2, MixerRouteControl::Send, 0.25};
  require(mixer->writeRoutingControl(sendWrite).outcome == MixerOutcome::Pending &&
          mixer->writeRoutingControl(sendWrite).outcome == MixerOutcome::StaleBase,
          "routing control sequence was not fenced");
  const MixerRoutingWrite gateWrite{writeFence, MixerSendOffset, 1, 1, MixerRouteControl::SendGate, 0};
  require(mixer->writeRoutingControl(gateWrite).outcome == MixerOutcome::Pending,
          "live Send gate change did not queue");
  begin(34);
  require(mixer->routeSend(MixerSendOffset).amount == 0.25, "owned Send write was not consumed");
  require(mixer->routeSend(MixerSendOffset).gate == 0,
          "a gate write skipped its owner-scoped ramp");
  mixer->routeRead(2, 2, samples.data(), samples.size());
  require(samples == std::array<double, 17>{}, "return input leaked into the next block");
  finish();
  require(mixer->performedDynamicSend(MixerSendOffset).amount == 0.25,
          "The observation missed the restored fixed control");

  auto remove = route;
  remove.mixer.fence = {"mix", 92, 3, 1, 12};
  remove.mixer.chains = startup.chains;
  remove.graph = startup.routes;
  require(mixer->prepareRouting(remove, "cancel").outcome == MixerOutcome::Prepared &&
          mixer->cancel(remove.mixer.fence).outcome == MixerOutcome::Cancelled &&
          mixer->publish(remove.mixer.fence).outcome == MixerOutcome::Cancelled,
          "cancelled route unexpectedly adopted");
  remove.mixer.fence.requestId = 4;
  require(mixer->prepareRouting(remove, "remove").outcome == MixerOutcome::Prepared &&
          mixer->publish(remove.mixer.fence).outcome == MixerOutcome::Pending,
          "empty Room could not be removed");
  begin(51);
  require(finish() == 4 && mixer->routeCount() == 2, "empty Room removal was not heard");
  require(mixer->performedDynamicSend(MixerSendOffset).incarnation == 0,
          "The observation retained a removed Send");

  route.mixer.fence = {"mix", 92, 5, 2, 13};
  require(mixer->prepareRouting(route, "old").outcome == MixerOutcome::Unsupported,
          "removed strip or Send incarnation was accepted again");
  route.mixer.fence.requestId = 6;
  route.graph.strips.back().incarnation = 2;
  route.graph.sends.back().incarnation = 2;
  require(mixer->prepareRouting(route, "new").outcome == MixerOutcome::Prepared &&
          mixer->publish(route.mixer.fence).outcome == MixerOutcome::Pending,
          "fresh Room incarnation could not be prepared");
  begin(68);
  require(!mixer->findColdControl("blue_route_send_1024_1") && mixer->findColdControl("blue_route_send_1024_2") &&
          mixer->routeSend(MixerSendOffset).amount == 0.45, "fresh Send inherited old automation");
  require(mixer->completeBlock(false) == 0 && mixer->routeCount() == 2 &&
          mixer->inspect(route.mixer.fence).outcome == MixerOutcome::SessionEnded,
          "unperformed routing adoption left candidate state or a successful receipt");
}

void testStartupSendAutomation() {
  constexpr uint16_t pre = MixerSendOffset, post = MixerSendOffset + 1;
  constexpr auto name = "blue_route_send_1025_1";
  MixerStartup startup;
  startup.chains.resize(MixerMaxSites);
  startup.chains[0] = {pre};
  startup.chains[1] = {post};
  {
    auto legacy = std::make_unique<MixerRevisionPublication>(91, startup);
    require(!legacy->hasColdControls() && !legacy->findColdControl(name),
            "a non-routing chain acquired a Send automation port");
  }
  startup.routeChannels = 2;
  startup.routes.strips = {{0, MixerRouteRole::Source, 1, 1}, {1, MixerRouteRole::Master, MixerNoDestination, 1}};
  // Reverse declaration order to exercise both token lookup and the sorted port index.
  startup.routes.sends = {{post, 1, 1, true, 0.375, 1}, {pre, 1, 1, true, 0.125, 1}};
  auto mixer = std::make_unique<MixerRevisionPublication>(92, startup);
  require(mixer->bindRouteAudio(2, 64) && mixer->start(48000, {}) && mixer->bind(),
          "could not bind the startup Send mixer");
  auto *initial = mixer->findColdControl(name);
  auto *sibling = mixer->findColdControl("blue_route_send_1024_1");
  require(mixer->hasColdControls() && initial && sibling && initial != sibling &&
          !mixer->findColdControl("blue_route_send_1025_2") && !mixer->findColdControl("blue_route_level_0_1"),
          "startup Send ports did not match the initial owners");
  auto store = std::make_shared<AutomationStore>();
  AutomationManager manager(store, {}, [&](const auto &channel) { return mixer->findColdControl(channel); },
                            [&] { return mixer->bindingEpoch(); });
  const auto write = [&](uint64_t base, uint64_t incarnation, uint64_t sequence, double value) {
    return mixer->writeRoutingControl({{"mix", 92, 1, base, 1}, post, incarnation, sequence,
                                       MixerRouteControl::Send, value}).outcome;
  };
  require(write(0, 1, 1, 0.25) == MixerOutcome::Unsupported, "manual write bypassed Mixer readiness");
  require(store->createAutomations({
      {name, AutomationCurve::LINEAR, {{0, 0.625}, {1, 0.875}}, true, "-1"},
  }) == AutomationPrepareError::Ok, "could not stage the startup curve");
  const auto perform = [&](double beat, double expected) {
    manager.processAtProjectBeat(beat);
    mixer->prepareControls();
    mixer->routeBegin();
    require(mixer->routeSend(pre).amount == 0.125, "a Post curve changed the manual Pre Send");
    require(mixer->routeSend(post).amount == expected, "incorrect startup Post Send amount");
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  mixer->beginBlock(0);
  perform(0, 0.625);
  mixer->beginBlock(64);
  // A manual restore may already be queued when the envelope completes.
  require(write(0, 1, 1, 0.25) == MixerOutcome::Pending, "first manual restore was refused");
  perform(1, 0.875);
  mixer->beginBlock(128);
  require(mixer->routeSend(post).amount == 0.25, "the queued restore did not reach its owner");
  perform(1, 0.875);

  MixerRoutingCandidate route{1, {{"mix", 92, 1, 0, 10}, startup.chains}, startup.routes};
  route.graph.sends.front().destination = 0;
  require(mixer->prepareRouting(route, "bad target").outcome == MixerOutcome::Unsupported &&
          mixer->findColdControl(name) == initial, "invalid revision replaced the startup port");
  mixer->beginBlock(192);
  perform(1, 0.875);
  const auto publish = [&](const char *payload) {
    require(mixer->prepareRouting(route, payload).outcome == MixerOutcome::Prepared &&
            mixer->publish(route.mixer.fence).outcome == MixerOutcome::Pending,
            "could not publish the startup Send successor");
  };
  route.mixer.fence = {"mix", 92, 2, 0, 11};
  route.graph = startup.routes;
  route.graph.sends.front().amount = 0.5;
  publish("retain");
  require(mixer->findColdControl(name) == initial, "pending revision exposed a successor port");
  mixer->beginBlock(256);
  require(mixer->findColdControl(name) && mixer->findColdControl(name) != initial,
          "successor reused the prior plan's Send storage");
  require(perform(1, 0.875) == 2, "the retained Send revision was not applied");
  require(store->deleteAutomation(name) && write(1, 1, 2, 0.5) == MixerOutcome::Pending,
          "could not hand the startup Send back to its manual owner");
  mixer->beginBlock(320);
  perform(1, 0.5);

  // Leave a definition installed through retirement. Reusing the numeric
  // token must not bind that definition or revive a queued manual write.
  require(store->createAutomations({
      {name, AutomationCurve::LINEAR, {{0, 0.75}}, true, "-1"},
  }) == AutomationPrepareError::Ok, "could not reassign the startup Send");
  mixer->beginBlock(384);
  perform(0, 0.75);
  route.mixer.fence = {"mix", 92, 3, 1, 12};
  route.mixer.chains[1].clear();
  route.graph.sends.erase(route.graph.sends.begin());
  publish("retire");
  require(write(1, 1, 3, 0.25) == MixerOutcome::Pending, "could not queue old-owner write");
  mixer->beginBlock(448);
  require(!mixer->findColdControl(name) && perform(0, 0) == 3, "retired Send remained bound");
  route.mixer.fence = {"mix", 92, 4, 2, 13};
  route.mixer.chains = startup.chains;
  route.graph = startup.routes;
  route.graph.sends.front().incarnation = 2;
  publish("replace");
  mixer->beginBlock(512);
  require(!mixer->findColdControl(name) && mixer->findColdControl("blue_route_send_1025_2") &&
          perform(0, 0.375) == 4, "new Send inherited an obsolete curve or manual value");
  require(write(3, 1, 4, 0.875) == MixerOutcome::Unsupported &&
          write(3, 2, 1, 0.625) == MixerOutcome::Pending, "Send incarnation did not fence the old writer");
  mixer->beginBlock(576);
  perform(0, 0.625);
}

void testRoutingAutomationHandoff() {
  MixerStartup startup;
  startup.routeChannels = 2;
  startup.chains.resize(MixerMaxSites);
  startup.routes.strips = {{0, MixerRouteRole::Source, 1, 1}, {1, MixerRouteRole::Master, MixerNoDestination, 1}};
  auto mixer = std::make_unique<MixerRevisionPublication>(92, startup);
  require(mixer->bindRouteAudio(2, 64) && mixer->start(48000, {}) && mixer->bind(),
          "could not bind the automation handoff mixer");
  auto store = std::make_shared<AutomationStore>();
  AutomationManager manager(store, {}, [&](const auto &name) { return mixer->findColdControl(name); },
                            [&] { return mixer->bindingEpoch(); });
  const auto perform = [&](int64_t frame) {
    manager.process(frame, 48000);
    mixer->prepareControls();
    mixer->routeBegin();
    mixer->markMixerComplete();
    mixer->completeBlock(true);
  };
  mixer->beginBlock(0);
  perform(0);
  MixerRoutingCandidate route{1, {{"mix", 92, 1, 0, 10}, startup.chains}, startup.routes};
  route.graph.strips.push_back({2, MixerRouteRole::Return, 1, 1});
  route.graph.sends.push_back({MixerSendOffset, 2, 1, true, 0.45, 1});
  route.mixer.chains[1] = {MixerSendOffset};
  require(mixer->prepareRouting(route, "add").outcome == MixerOutcome::Prepared &&
          mixer->publish(route.mixer.fence).outcome == MixerOutcome::Pending, "could not add the Send");
  mixer->beginBlock(64);
  perform(64);

  const MixerRevisionFence fence{"mix", 92, 2, 1, 11};
  const auto write = [&](uint16_t token, MixerRouteControl kind, double value, uint64_t sequence) {
    require(mixer->writeRoutingControl({fence, token, 1, sequence, kind, value}).outcome ==
            MixerOutcome::Pending, "routing write refused");
  };
  const auto fixed = [&](uint64_t sequence) {
    write(MixerSendOffset, MixerRouteControl::Send, 0.25, sequence);
    write(2, MixerRouteControl::Level, -3, sequence);
    write(2, MixerRouteControl::Pan, -0.5, sequence);
  };
  const auto values = [&](double send, double level, double pan) {
    return mixer->routeSend(MixerSendOffset).amount == send &&
           mixer->routeControls(2).levelDb == level && mixer->routeControls(2).pan == pan;
  };
  const auto epoch = mixer->bindingEpoch();
  fixed(1);
  mixer->beginBlock(128);
  require(mixer->bindingEpoch() == epoch, "preview of empty lanes invalidated bindings");

  // The previous manual owner queues its restore after the block has drained
  // writes. Automation is then installed before this same block evaluates it.
  fixed(2);
  require(store->createAutomations({
      {"blue_route_send_1024_1", AutomationCurve::LINEAR, {{0, 0.625}}, true, "-1"},
      {"blue_route_level_2_1", AutomationCurve::LINEAR, {{0, -6}}, true, "-1"},
      {"blue_route_pan_2_1", AutomationCurve::LINEAR, {{0, 0.75}}, true, "-1"},
  }) == AutomationPrepareError::Ok, "could not install held automation");
  perform(128);
  require(values(0.625, -6, 0.75), "automation did not take ownership");
  mixer->beginBlock(192);
  require(values(0.25, -3, -0.5), "queued writes did not clear the automation lanes");
  perform(192);
  require(values(0.625, -6, 0.75) && mixer->bindingEpoch() == epoch + 1,
          "completed automation lost to a queued restore or rebound more than once");

  write(MixerSendOffset, MixerRouteControl::SendGate, 0, 1);
  write(2, MixerRouteControl::Gate, 0, 1);
  mixer->beginBlock(256);
  perform(256);
  require(values(0.625, -6, 0.75) && mixer->bindingEpoch() == epoch + 1,
          "gates disturbed automation bindings");

  require(store->deleteAutomation("blue_route_send_1024_1") &&
          store->deleteAutomation("blue_route_level_2_1") &&
          store->deleteAutomation("blue_route_pan_2_1"), "could not release automation");
  // A quick Undo can assign a second definition before the release drains.
  mixer->beginBlock(320);
  fixed(3);
  require(store->createAutomations({
      {"blue_route_send_1024_1", AutomationCurve::LINEAR, {{0, 0.25}, {0.001, 0.875}}, true, "-1"},
  }) == AutomationPrepareError::Ok, "could not reassign the released Send");
  perform(320);
  mixer->beginBlock(384);
  perform(384);
  require(values(0.875, -3, -0.5), "an earlier release displaced the reassigned Send");
  require(store->deleteAutomation("blue_route_send_1024_1"), "could not release the reassigned Send");
  fixed(4);
  mixer->beginBlock(448);
  perform(448);
  require(values(0.25, -3, -0.5), "deleted automation reclaimed fixed controls");
}

void testRoutingDependencySchedule() {
  MixerChains chains(MixerMaxSites);
  MixerRouteGraph graph;
  graph.strips = {{0, MixerRouteRole::Source, 1, 1},
                  {1, MixerRouteRole::Master, MixerNoDestination, 1},
                  {2, MixerRouteRole::Return, 1, 1},
                  {3, MixerRouteRole::Return, 2, 1}};
  std::string error;
  auto route = prepareMixerRoutingPlan(graph, chains, MixerMaxStrips, nullptr, error);
  require(route && route->schedule == std::vector<uint16_t>{0, 3, 2, 1},
          "return display order replaced topology order");
  chains[4].push_back(MixerSendOffset);
  graph.sends = {{MixerSendOffset, 3, 1, false, 1, 0}};
  require(!prepareMixerRoutingPlan(graph, chains, MixerMaxStrips, nullptr, error),
          "disabled Send hid a cycle");
  graph.sends[0].destination = 1;
  require(prepareMixerRoutingPlan(graph, chains, MixerMaxStrips, nullptr, error) != nullptr,
          "valid disabled tap was refused");

  // A diamond fans into two returns, then converges at the last return before
  // Master. A separate branch is unconstrained by the diamond. Display order
  // and output-before-Send traversal break those ties, not numeric slots.
  graph.strips = {{0, MixerRouteRole::Source, 4, 1},
                  {1, MixerRouteRole::Master, MixerNoDestination, 1},
                  {2, MixerRouteRole::Return, 1, 1},
                  {5, MixerRouteRole::Return, 2, 1},
                  {3, MixerRouteRole::Return, 2, 1},
                  {4, MixerRouteRole::Return, 5, 1},
                  {7, MixerRouteRole::Return, 2, 1}};
  chains[4].clear();
  chains[8] = {MixerSendOffset};
  graph.sends = {{MixerSendOffset, 3, 1, true, 1, 1}};
  route = prepareMixerRoutingPlan(graph, chains, 8, nullptr, error);
  require(route && route->schedule == std::vector<uint16_t>{0, 7, 4, 3, 5, 2, 1},
          "diamond producers, independent ties or Master were evaluated out of order");
  std::swap(graph.strips[3], graph.strips[4]);
  route = prepareMixerRoutingPlan(graph, chains, 8, nullptr, error);
  require(route && route->schedule == std::vector<uint16_t>{0, 7, 4, 5, 3, 2, 1},
          "changing display order did not deterministically break the diamond tie");
  require(!prepareMixerRoutingPlan(graph, chains, 7, nullptr, error),
          "a strip outside allocated capacity was accepted");
  auto conflicting = graph;
  conflicting.strips.back().slot = graph.strips.front().slot;
  require(!prepareMixerRoutingPlan(conflicting, chains, 8, nullptr, error),
          "conflicting strip slots were accepted");
  auto repeatedTap = chains;
  repeatedTap[9] = repeatedTap[8];
  require(!prepareMixerRoutingPlan(graph, repeatedTap, 8, nullptr, error),
          "a single Send owner could write twice");
  auto backwards = graph;
  backwards.strips[2].output = 4;
  require(!prepareMixerRoutingPlan(backwards, chains, 8, nullptr, error),
          "the diamond could feed an upstream producer");
}

void testRoutingReturnRemoval() {
  MixerStartup startup;
  startup.routeChannels = 3;
  startup.coldBank = true;
  startup.chains.resize(MixerMaxSites);
  startup.routes.strips = {{0, MixerRouteRole::Source, 1, 1}, {1, MixerRouteRole::Master, MixerNoDestination, 1}};
  auto mixer = std::make_unique<MixerRevisionPublication>(26, startup);
  require(mixer->bindRouteAudio(3, 17) && mixer->start(96000, {}, {}, [](auto, const auto &, auto &, auto &) {
    return MixerOutcome::Prepared;
  }) && mixer->bind(), "could not start a routed processor fixture");
  const auto block = [&](uint64_t frame) {
    mixer->beginBlock(frame);
    mixer->prepareControls();
    mixer->routeBegin();
    mixer->markMixerComplete();
    return mixer->completeBlock(true);
  };
  block(0);
  MixerRoutingCandidate insert{1, {{"mix", 26, 1, 0, 1}, startup.chains}, startup.routes};
  insert.graph.strips.push_back({2, MixerRouteRole::Return, 1, 1});
  insert.mixer.chains[4].push_back(0);
  insert.mixer.cold = {{0, true, "Probe", "fixture"}};
  const auto publish = [&](const MixerRoutingCandidate &candidate, uint64_t frame, const char *name) {
    require(mixer->prepareRouting(candidate, name).outcome == MixerOutcome::Prepared &&
            mixer->publish(candidate.mixer.fence).outcome == MixerOutcome::Pending &&
            block(frame) == candidate.mixer.fence.requestId, "routed processor edit did not publish");
  };
  publish(insert, 17, "insert");

  auto removeEffect = insert;
  removeEffect.mixer.fence = {"mix", 26, 2, 1, 2};
  removeEffect.mixer.chains = startup.chains;
  removeEffect.mixer.cold.clear();
  publish(removeEffect, 34, "remove effect");
  require(mixer->entry(4, 0).mode == 1, "effect did not keep its live return to finish the tail");

  MixerRoutingCandidate removeRoom{1, {{"mix", 26, 3, 2, 3}, startup.chains}, startup.routes};
  require(mixer->prepareRouting(removeRoom, "Room removal during a fade").outcome == MixerOutcome::Prepared &&
          mixer->publish(removeRoom.mixer.fence).outcome == MixerOutcome::Pending,
          "a return with a fading insert blocked removal");
  mixer->beginBlock(51);
  require(mixer->smoothTopology() && mixer->routeCount() == 2 && mixer->count(4) == 0,
          "removing a return did not smooth the graph change and discard its remaining insert");
  mixer->prepareControls();
  mixer->markMixerComplete();
  require(mixer->completeBlock(true) == 3 && mixer->routingStatus().mixer.draining == 0,
          "removed return held its discarded processor");

  insert.graph.strips.back().incarnation = 2;
  insert.mixer.fence = {"mix", 26, 4, 3, 4};
  publish(insert, 68, "restore Room with fresh storage");
  const MixerRevisionFence controlFence{"mix", 26, 5, 4, 5};
  const MixerRoutingWrite stalePan{controlFence, 2, 1, 8, MixerRouteControl::Pan, 0.75};
  require(mixer->writeRoutingControl(stalePan).outcome == MixerOutcome::Unsupported,
          "the removed Room's control address was accepted by its replacement");
  const MixerRoutingWrite restoredPan{controlFence, 2, 2, 1, MixerRouteControl::Pan, 0.25};
  require(mixer->writeRoutingControl(restoredPan).outcome == MixerOutcome::Pending,
          "the replacement Room could not acquire its controls");
  require(block(85) == 0 && mixer->routeControls(2).pan == 0.25,
          "the old lifetime overrode the replacement Room");
}

} // namespace

int main() {
  testWire();
  testRoutingDependencySchedule();
  testRoutingBlockAndControlFences();
  testStartupSendAutomation();
  testRoutingAutomationHandoff();
  testRoutingReturnRemoval();
  testFirstEligibleStereoMove();
  testQueuedPreviewAcrossAdoptions(false);
  testQueuedPreviewAcrossAdoptions(true);
  testFencesAndFade();
  testBypassedColdStorageAndFreshUndo();
  testOccupiedColdRacks();
  testColdBatchFailureLeavesDormantRackReusable();
  testShutdownSupersedesColdRetirementFailure();
}
