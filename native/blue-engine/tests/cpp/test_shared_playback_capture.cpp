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
}
