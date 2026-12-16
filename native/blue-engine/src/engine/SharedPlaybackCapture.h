#pragma once

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <vector>

namespace blue {

// Optional finite verification capture. Storage is allocated before performance;
// the sole writer appends immutable data and the control thread drains it by index.
class SharedPlaybackCapture {
public:
  enum class ReceiptKind { Mixer, Orchestra };
  struct Receipt {
    uint64_t frame;
    uint32_t order;
    uint64_t identity;
    ReceiptKind kind = ReceiptKind::Mixer;
  };

  struct SendAmount {
    uint64_t incarnation = 0;
    double amount = 0;
  };

  struct SendAmountChange : SendAmount {
    uint64_t frame;
  };

  struct Snapshot {
    uint64_t frame = 0;
    size_t nextBlock = 0;
    size_t nextReceipt = 0;
    bool closed = false;
    bool overflow = false;
    std::vector<double> samples;
    std::vector<Receipt> receipts;
    std::vector<SendAmountChange> sendChanges;
  };

  SharedPlaybackCapture(uint32_t quantum, uint32_t channels, size_t maxBlocks,
                        std::optional<uint16_t> sendToken = std::nullopt)
      : quantum_(quantum), sampleCount_(size_t{quantum} * channels),
        samples_(sampleCount_ * maxBlocks), receipts_(maxBlocks * 4), sendToken_(sendToken),
        sendChanges_(sendToken ? maxBlocks : 0) {}

  std::optional<uint16_t> sendToken() const noexcept { return sendToken_; }

  void observeBlock(uint64_t frame, const double *spout, SendAmount send) noexcept {
    if (closed_.load(std::memory_order_relaxed) || overflow_.load(std::memory_order_relaxed)) return;
    const auto index = blockCount_.load(std::memory_order_relaxed);
    if (!spout || sampleCount_ == 0 || index >= samples_.size() / sampleCount_ || frame != index * quantum_ ||
        !std::all_of(spout, spout + sampleCount_, [](double sample) { return std::isfinite(sample); })) {
      overflow_.store(true, std::memory_order_release);
      return;
    }
    if (sendToken_) {
      if (!(send.amount >= 0 && send.amount <= 1) || (send.incarnation == 0 && send.amount != 0)) {
        overflow_.store(true, std::memory_order_release);
        return;
      }
      const auto count = sendChangeCount_;
      if (count == 0 || sendChanges_[count - 1].incarnation != send.incarnation ||
          sendChanges_[count - 1].amount != send.amount) {
        // At most one change per block. Block admission already bounds the
        // index by the storage reserved before the performance.
        sendChanges_[sendChangeCount_++] = {send, frame};
      }
    }
    std::copy_n(spout, sampleCount_, samples_.data() + index * sampleCount_);
    blockCount_.store(index + 1, std::memory_order_release);
  }

  void observeBlock(uint64_t frame, const double *spout) noexcept {
    observeBlock(frame, spout, {});
  }

  void observeReceipt(Receipt receipt) noexcept {
    if (closed_.load(std::memory_order_relaxed) || overflow_.load(std::memory_order_relaxed)) return;
    const auto index = receiptCount_.load(std::memory_order_relaxed);
    const auto blocks = blockCount_.load(std::memory_order_relaxed);
    if (index >= receipts_.size() || blocks == 0 || receipt.frame != (blocks - 1) * quantum_ ||
        (index != 0 && receipt.frame == receipts_[index - 1].frame &&
         receipt.order <= receipts_[index - 1].order)) {
      overflow_.store(true, std::memory_order_release);
      return;
    }
    receipts_[index] = receipt;
    receiptCount_.store(index + 1, std::memory_order_release);
  }

  Snapshot read(size_t afterBlock, size_t afterReceipt) const {
    Snapshot result;
    result.closed = closed_.load(std::memory_order_acquire);
    result.overflow = overflow_.load(std::memory_order_acquire);
    result.nextReceipt = receiptCount_.load(std::memory_order_acquire);
    result.nextBlock = blockCount_.load(std::memory_order_acquire);
    if (afterBlock > result.nextBlock || afterReceipt > result.nextReceipt) {
      result.overflow = true;
      return result;
    }
    result.frame = afterBlock * quantum_;
    result.samples.assign(samples_.begin() + afterBlock * sampleCount_,
                          samples_.begin() + result.nextBlock * sampleCount_);
    result.receipts.assign(receipts_.begin() + afterReceipt, receipts_.begin() + result.nextReceipt);
    // The send log has one writer. Only expose it after close, which also
    // synchronizes with the writer's last stored change.
    if (result.closed && !result.overflow)
      result.sendChanges.assign(sendChanges_.begin(), sendChanges_.begin() + sendChangeCount_);
    return result;
  }

  void close() noexcept { closed_.store(true, std::memory_order_release); }

private:
  const uint32_t quantum_;
  const size_t sampleCount_;
  std::vector<double> samples_;
  std::vector<Receipt> receipts_;
  const std::optional<uint16_t> sendToken_;
  std::vector<SendAmountChange> sendChanges_;
  size_t sendChangeCount_ = 0;
  std::atomic<size_t> blockCount_{0};
  std::atomic<size_t> receiptCount_{0};
  std::atomic<bool> overflow_{false};
  std::atomic<bool> closed_{false};
};

} // namespace blue
