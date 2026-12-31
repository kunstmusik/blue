## Context

[Windows run](https://github.com/kunstmusik/blue/actions/runs/52654963847/job/162949104683) failed in Destination::new. The regular Windows adapter requests FileIdInfo. The default same-file abstraction alone cannot distinguish a filesystem with a narrower identity from one requiring all 128 bits.

## Decisions

Keep the existing Windows identity path. Scope an alternative to positively identified local exFAT export directories with unsupported extended ID information. Keep the handle open during the check and compare volume and entry identity, rejecting links, missing identity and changes. Do not relax recording deletion or instrument replacement. Verify both the staging and final path against retained handles even if the move changes a cached file index. Preserve exclusive final publication and cancellation. For exFAT rollback and cleanup recheck retained handles against a new handle denying delete sharing, then mark that handle for deletion. Avoid a second lookup of a name after checking it. A sharing violation must preserve the file. The no-clobber move remains a separate operation after the final source check.

The native host owns Windows API calls and reports errors to the existing desktop workflow. Rust stable metadata on the pinned compiler and same-file do not provide the verified filesystem type. Use the existing Windows adapter and system libraries. The standard Rust and same-file APIs lack an equivalent query for the [local volume GUID by handle](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew). A path-based volume lookup could race a mount change. Keep the directly bound Win32 operations synchronous with borrowed handles and fixed ABI buffers. On exFAT compare the GUID-qualified name, volume serial and nonzero file index and retain a directory handle without delete sharing. See Microsoft documentation for [volume information](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumeinformationbyhandlew) and [handle information](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information). macOS and Linux retain device and inode checks. Network storage and physical USB qualification remain separate.

## Validation

Exercise the named opt-in test on the isolated hosted exFAT image. Check a different directory, a complete stereo WAV, competing bytes and cleanup. Rerun the ordinary Windows identity tests. A failed identity check must never authorize overwriting or deleting someone else's file.

## UI scope

No visible change. This corrects filesystem handling behind existing offline export commands.

## Constitution and license review

Original GPL-3.0-or-later Rust code in the existing Blue host and desktop scopes. No third-party source, dependency, build, packaging, Node helper, runtime service or license inventory changes. Host I/O remains outside the model. Project history and authority are unchanged.
