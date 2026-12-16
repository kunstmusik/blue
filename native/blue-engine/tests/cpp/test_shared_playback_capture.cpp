#include "engine/SharedPlaybackCapture.h"

#include <cstdlib>
#include <iostream>
#include <limits>
#include <vector>

namespace {
void check(bool condition, const char *message) {
  if (condition) return;
  std::cerr << message << '\n';
  std::exit(1);
}
}

int main() {
  constexpr double first[]{0.125, -0.125, 0.25, -0.25};
  constexpr double second[]{0.5, -0.5, 1, -1};
  blue::SharedPlaybackCapture capture(2, 2, 2);
  capture.observeBlock(0, first);
  capture.observeReceipt({0, 0, 8});
  capture.observeReceipt({0, 1, 9});
  auto head = capture.read(0, 0);
  check(head.samples == std::vector<double>(first, first + 4), "Native master samples changed");
  check(head.receipts.size() == 2 && head.receipts[0].identity == 8 && head.receipts[1].identity == 9,
        "Receipts in one audio block lost their order");
  capture.observeBlock(2, second);
  capture.close();
  auto tail = capture.read(1, 2);
  check(tail.closed && !tail.overflow && tail.receipts.empty(), "Clean capture did not close");
  check(tail.samples == std::vector<double>(second, second + 4), "Capture tail was shifted");

  blue::SharedPlaybackCapture tooSmall(2, 2, 1);
  tooSmall.observeBlock(0, first);
  tooSmall.observeBlock(2, second);
  check(tooSmall.read(0, 0).overflow, "Dropped master block was not reported");

  blue::SharedPlaybackCapture corrupted(2, 2, 1);
  const double nonFinite[]{0, std::numeric_limits<double>::quiet_NaN(), 0, 0};
  corrupted.observeBlock(0, nonFinite);
  check(corrupted.read(0, 0).overflow, "Corrupted master block was accepted");

  blue::SharedPlaybackCapture reordered(2, 2, 1);
  reordered.observeBlock(0, first);
  reordered.observeReceipt({0, 1, 8});
  reordered.observeReceipt({0, 0, 9});
  check(reordered.read(0, 0).overflow, "Misordered receipts were accepted");

  constexpr uint16_t token = 1024;
  blue::SharedPlaybackCapture traced(2, 2, 6, token);
  check(traced.sendToken() == token && !capture.sendToken(), "Unexpected Send selection");
  traced.observeBlock(0, first, {0, 0});
  traced.observeBlock(2, second, {1, 0.5});
  traced.observeBlock(4, second, {1, 0.5});
  traced.observeBlock(6, second, {1, 0.375});
  traced.observeBlock(8, second, {2, 0.375});
  traced.observeBlock(10, second, {0, 0});
  check(traced.read(0, 0).sendChanges.empty(), "An incomplete Send observation became visible");
  traced.close();
  const auto sendChanges = traced.read(0, 0).sendChanges;
  check(sendChanges.size() == 5 &&
        sendChanges[0].frame == 0 && sendChanges[0].incarnation == 0 && sendChanges[0].amount == 0 &&
        sendChanges[1].frame == 2 && sendChanges[1].incarnation == 1 && sendChanges[1].amount == 0.5 &&
        sendChanges[2].frame == 6 && sendChanges[2].incarnation == 1 && sendChanges[2].amount == 0.375 &&
        sendChanges[3].frame == 8 && sendChanges[3].incarnation == 2 && sendChanges[3].amount == 0.375 &&
        sendChanges[4].frame == 10 && sendChanges[4].incarnation == 0 && sendChanges[4].amount == 0,
        "Send changes lost their effective block, incarnation or amount");

  blue::SharedPlaybackCapture shortTrace(2, 2, 1, token);
  shortTrace.observeBlock(0, first, {1, 0.5});
  shortTrace.observeBlock(2, second, {1, 0.375});
  shortTrace.close();
  const auto incomplete = shortTrace.read(0, 0);
  check(incomplete.overflow && incomplete.sendChanges.empty(),
        "Overflow published a partial Send observation");
}
