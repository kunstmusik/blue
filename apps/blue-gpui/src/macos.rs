//! AppKit integration for native menu state and the Dock Quit guard.
use crate::{
    Workbench,
    menus::{FOLLOW_PLAYBACK, LOOP_RENDERING, PLAYBACK_MENU, PlaybackChecks},
};
use gpui_kit::AsyncApp;
use objc2::{
    MainThreadMarker,
    ffi::class_addMethod,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::{NSApplication, NSControlStateValueOff, NSControlStateValueOn};
use objc2_foundation::NSString;
use std::{cell::RefCell, io, panic};

pub(crate) fn sync_playback_checks(checks: PlaybackChecks) {
    let main_thread = MainThreadMarker::new().expect("AppKit menu updates run on the main thread");
    let application = NSApplication::sharedApplication(main_thread);
    let Some(playback) = application
        .mainMenu()
        .and_then(|menu| menu.itemWithTitle(&NSString::from_str(PLAYBACK_MENU)))
        .and_then(|item| item.submenu())
    else {
        return;
    };

    // Rebuilding the menu appends to GPUI's action table. Keep the installed items.
    for (title, checked) in [
        (FOLLOW_PLAYBACK, checks.follow),
        (LOOP_RENDERING, checks.looping),
    ] {
        if let Some(item) = playback.itemWithTitle(&NSString::from_str(title)) {
            item.setState(if checked {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
    }
}

thread_local! {
    static APP: RefCell<Option<AsyncApp>> = const { RefCell::new(None) };
}

pub fn guard(app: Option<AsyncApp>) {
    APP.set(app);
}

fn request_quit() -> usize {
    APP.with_borrow(|app| {
        let Some(cx) = app else { return 1 }; // NSTerminateNow
        // Leave the AppKit callback before borrowing GPUI or presenting a sheet.
        // The final window close disarms the veto and requests ordinary Quit.
        cx.spawn(async move |cx| cx.update(Workbench::quit))
            .detach();
        0 // NSTerminateCancel
    })
}

extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    guarded_termination(request_quit)
}

fn guarded_termination(request: impl FnOnce() -> usize + panic::UnwindSafe) -> usize {
    match panic::catch_unwind(request) {
        Ok(reply) => reply,
        Err(payload) => {
            // A panic payload can itself panic on drop. Do not unwind into AppKit
            // or allow termination to discard unsaved changes on this path.
            std::mem::forget(payload);
            0 // NSTerminateCancel
        }
    }
}

// AppKit sends Dock Quit to the delegate without asking each NSWindow to close.
// Install the optional veto before AppKit caches the delegate's selectors.
pub fn install() -> io::Result<()> {
    let delegate = AnyClass::get(c"GPUIApplicationDelegate")
        .ok_or_else(|| io::Error::other("Missing GPUI application delegate"))?;
    type Callback = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize;
    // SAFETY: GPUI registers this class in its static constructor. This runs
    // once on the main thread before the delegate is created. class_addMethod
    // never replaces an existing implementation. The AppKit delegate method
    // returns an NSUInteger (Q on 64-bit macOS) and takes self, _cmd and NSApp.
    let installed = unsafe {
        class_addMethod(
            std::ptr::from_ref(delegate).cast_mut(),
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<Callback, Imp>(should_terminate),
            c"Q@:@".as_ptr(),
        )
    };
    if !installed.as_bool() {
        return Err(io::Error::other("Could not register the Blue quit guard"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    #[test]
    fn panicking_quit_request_cancels_native_termination() {
        struct PanicOnDrop;
        impl Drop for PanicOnDrop {
            fn drop(&mut self) {
                panic!("panic payload dropped");
            }
        }
        assert_eq!(guarded_termination(|| panic::panic_any(PanicOnDrop)), 0);
        assert_eq!(guarded_termination(|| 1), 1);
    }

    #[gpui::test]
    fn native_quit_is_deferred_until_the_last_window_closes(cx: &mut TestAppContext) {
        assert_eq!(request_quit(), 1);
        cx.update(|cx| guard(Some(cx.to_async())));
        assert_eq!(request_quit(), 0);
        cx.run_until_parked();
        guard(None);
        assert_eq!(request_quit(), 1);
    }
}
