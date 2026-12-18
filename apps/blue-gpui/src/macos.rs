//! AppKit sends Dock Quit to the application delegate without asking each
//! NSWindow to close. GPUI 0.3.0 only observes applicationWillTerminate:.
//! Add the optional veto before AppKit caches the delegate's selectors.
use crate::Workbench;
use gpui_kit::AsyncApp;
use objc2::{
    ffi::class_addMethod,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use std::{cell::RefCell, io};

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
    request_quit()
}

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
