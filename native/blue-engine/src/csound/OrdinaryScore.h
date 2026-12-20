#pragma once

#include "CsoundLoader.h"

#include <cstdio>

namespace blue {

inline bool canObserveOrdinaryScoreSubmission() {
  return CsoundLoader::csoundGetMessageLevel && CsoundLoader::csoundSetMessageLevel &&
         CsoundLoader::csoundSetMessageStringCallback && CsoundLoader::csoundSetMessageCallback;
}

// csoundEventString's synchronous branch returns void even when the score
// reader refuses the submission. Observe typed Csound errors during this call
// only, before an owned ordinary performance has a performer or a live host.
class OrdinaryScoreDiagnosticScope {
public:
  explicit OrdinaryScoreDiagnosticScope(csound::CSOUND *instance)
      : instance_(instance), initialLevel_(CsoundLoader::csoundGetMessageLevel(instance)),
        previous_(active_) {
    active_ = this;
    CsoundLoader::csoundSetMessageStringCallback(instance_, onMessage);
    CsoundLoader::csoundSetMessageLevel(instance_, initialLevel_ & ~kNoMessages);
  }

  ~OrdinaryScoreDiagnosticScope() {
    CsoundLoader::csoundSetMessageLevel(instance_, initialLevel_);
    CsoundLoader::csoundSetMessageCallback(instance_, nullptr);
    active_ = previous_;
  }

  OrdinaryScoreDiagnosticScope(const OrdinaryScoreDiagnosticScope &) = delete;
  OrdinaryScoreDiagnosticScope &operator=(const OrdinaryScoreDiagnosticScope &) = delete;

  bool rejected() const { return rejected_; }

private:
  static void onMessage(csound::CSOUND *instance, int32_t attributes, const char *message) {
    if (!active_ || active_->instance_ != instance) return;
    const bool error = (attributes & kMessageType) == kErrorMessage;
    active_->rejected_ |= error;
    if (message && (error || !(active_->initialLevel_ & kNoMessages)))
      std::fputs(message, stderr);
  }

  // Csound 7's CS_NOMSG in include/coreDefs.h and message types in msg_attr.h.
  static constexpr int32_t kNoMessages = 0x10;
  static constexpr int32_t kMessageType = 0x7000;
  static constexpr int32_t kErrorMessage = 0x1000;
  static inline thread_local OrdinaryScoreDiagnosticScope *active_ = nullptr;

  csound::CSOUND *instance_;
  int32_t initialLevel_;
  OrdinaryScoreDiagnosticScope *previous_;
  bool rejected_ = false;
};

} // namespace blue
