//! Application information, independent of any project or editor window.
mod manual;

pub(crate) use manual::manual;

use crate::style::{palette, scale, unit};
use gpui_kit::{
    self as gpui,
    component::{ActiveTheme, Icon, IconName},
    *,
};
use std::sync::Arc;

// The same Blue artwork used by Electron's About window. Original copy:
// packages/blue-app/assets/blueIcon.png at ddae24e43ac9837b89b7556858d2fc8b3c8d362e.
// GPL-3.0-or-later, as for the other Blue-authored application assets.
const ICON: &[u8] = include_bytes!("about/blue.png");

struct AboutWindow(Option<AnyWindowHandle>);
impl Global for AboutWindow {}

pub(crate) fn show(cx: &mut App) {
    if let Some(current) = cx.try_global::<AboutWindow>() {
        let Some(handle) = current.0 else {
            // A window request is already in flight.
            return;
        };
        if cx.windows().contains(&handle) {
            cx.defer(move |cx| {
                _ = handle.update(cx, |_, window, _| window.activate_window());
            });
            return;
        }
    }

    let factor = scale(cx.theme().font_size);
    let mut extent = size(px(520.) * factor, px(460.) * factor);
    let display = cx.active_display().or_else(|| cx.primary_display());
    if let Some(display) = &display {
        let work_area = display.visible_bounds().size;
        extent.width = extent.width.min((work_area.width - px(32.)).max(px(1.)));
        extent.height = extent.height.min((work_area.height - px(56.)).max(px(1.)));
    }
    let display_id = display.map(|display| display.id());
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("About Blue".into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            display_id, extent, cx,
        ))),
        display_id,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    cx.set_global(AboutWindow(None));
    let open = gpui::open_window(options, cx, |window, cx| {
        crate::window_frame::set_title(window, cx, "About Blue");
        cx.new(|cx| {
            let close = cx.focus_handle().tab_stop(true);
            close.focus(window, cx);
            About {
                close,
                icon: Arc::new(Image::from_bytes(ImageFormat::Png, ICON.to_vec())),
            }
        })
    });
    cx.spawn(async move |cx| {
        let result = open.await;
        cx.update(|cx| match result {
            Ok((handle, _)) => cx.set_global(AboutWindow(Some(handle))),
            Err(error) => {
                cx.remove_global::<AboutWindow>();
                eprintln!("Could not open About Blue. {error}");
            }
        });
    })
    .detach();
}

pub(crate) fn request_close(root: AnyView, window: &mut Window, _: &mut App) {
    if root.downcast::<About>().is_ok() {
        window.remove_window();
    }
}

struct About {
    close: FocusHandle,
    icon: Arc<Image>,
}

impl Render for About {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let build = if cfg!(debug_assertions) {
            "Debug"
        } else {
            "Release"
        };
        let body = div()
            .id("about-blue")
            .size_full()
            .flex()
            .flex_col()
            .bg(linear_gradient(
                145.,
                linear_color_stop(rgb(palette::SIDEBAR), 0.),
                linear_color_stop(rgb(palette::CANVAS), 0.72),
            ))
            .text_color(rgb(palette::FOREGROUND))
            .text_size(unit(13.))
            .line_height(unit(16.))
            .on_action(|_: &crate::CloseWindow, window, _| window.remove_window())
            .on_key_down(|event, window, cx| {
                if event.keystroke.key.as_str() == "escape" {
                    window.remove_window();
                    cx.stop_propagation();
                }
            })
            .child(div().h(unit(4.)).flex_shrink_0().bg(rgb(palette::PRIMARY)))
            .child(
                div()
                    .id("about-blue-content")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(unit(28.))
                    .pt(unit(20.))
                    .child(self.header())
                    .child(div().my(unit(14.)).h(px(1.)).bg(rgb(palette::BORDER)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(8.))
                            .mb(unit(8.))
                            .child(
                                Icon::new(IconName::Check)
                                    .size(unit(13.))
                                    .text_color(rgb(palette::PRIMARY)),
                            )
                            .child(heading("Build details")),
                    )
                    .child(
                        metadata_row("Version", env!("CARGO_PKG_VERSION"))
                            .border_b_1()
                            .border_color(rgb(palette::BORDER)),
                    )
                    .child(metadata_row("Build", build))
                    .child(
                        div().mt(unit(12.)).child(heading("Licenses")).child(
                            div().mt(unit(4.)).child(
                                "Blue is licensed under GPL-3.0-or-later. Third-party notices and license texts ship in Resources/licenses. Examples and the Blue Manual include their own notices.",
                            ),
                        ),
                    )
                    .child(div().mt(unit(12.)).child(heading("Runtime")).child(
                        div()
                            .mt(unit(4.))
                            .flex()
                            .gap(unit(12.))
                            .child(runtime_column("Interface", "GPUI"))
                            .child(runtime_column("Platform", platform()))
                            .child(runtime_column("Architecture", std::env::consts::ARCH)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_end()
                    .px(unit(28.))
                    .py(unit(12.))
                    .child(self.close_button()),
            );
        crate::window_frame::frame(body, |window, _| window.remove_window(), window, cx)
    }
}

impl About {
    fn header(&self) -> Div {
        div()
            .flex()
            .items_start()
            .gap(unit(20.))
            .child(
                div()
                    .size(unit(76.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(unit(12.))
                    .border_1()
                    .border_color(rgb(palette::BORDER))
                    .bg(rgb(palette::SURFACE))
                    .child(img(self.icon.clone()).size(unit(50.))),
            )
            .child(
                div()
                    .min_w_0()
                    .pt(unit(4.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::PRIMARY))
                            .child("BLUE"),
                    )
                    .child(
                        div()
                            .mt(unit(4.))
                            .text_size(unit(26.))
                            .line_height(unit(32.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(palette::EMPHASIS))
                            .child("About Blue"),
                    )
                    .child(
                        div()
                            .mt(unit(8.))
                            .text_color(rgb(palette::MUTED))
                            .child("An object composition environment for Csound."),
                    ),
            )
    }

    fn close_button(&self) -> Stateful<Div> {
        div()
            .id("close-about-blue")
            .debug_selector(|| "close-about-blue".to_owned())
            .role(accesskit::Role::Button)
            .track_focus(&self.close)
            .flex()
            .items_center()
            .gap(unit(8.))
            .px(unit(16.))
            .py(unit(6.))
            .rounded(unit(4.))
            .bg(rgb(palette::PRIMARY))
            .text_color(rgb(palette::ON_PRIMARY))
            .font_weight(FontWeight::MEDIUM)
            .hover(|style| style.bg(rgb(palette::PRIMARY_HOVER)))
            .focus_visible(|style| {
                style.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into())
                        .spread_radius(px(4.)),
                    BoxShadow::new(px(0.), px(0.), rgb(palette::CANVAS).into())
                        .spread_radius(px(2.)),
                ])
            })
            .on_click(|_, window, _| window.remove_window())
            .child(Icon::new(IconName::Close).size(unit(14.)))
            .child("Close")
    }
}

fn heading(text: &'static str) -> Div {
    div()
        .text_size(unit(15.))
        .line_height(unit(20.))
        .text_color(rgb(palette::MUTED))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.to_uppercase())
}

fn metadata_row(label: &'static str, value: &'static str) -> Div {
    div()
        .flex()
        .justify_between()
        .py(unit(6.))
        .child(div().text_color(rgb(palette::MUTED)).child(label))
        .child(value)
}

fn runtime_column(label: &'static str, value: &'static str) -> Div {
    div()
        .flex_1()
        .child(
            div()
                .text_size(unit(12.))
                .text_color(rgb(palette::MUTED))
                .child(label),
        )
        .child(value)
}

fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "linux" => "Linux",
        "windows" => "Windows",
        os => os,
    }
}

#[cfg(test)]
mod tests {
    use super::{AboutWindow, show};
    use gpui_kit::{self as gpui, TestAppContext};
    #[gpui::test]
    fn about_reuses_the_open_window_and_can_reopen_after_escape(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        cx.update(|cx| {
            show(cx);
            show(cx);
        });
        cx.run_until_parked();
        let handle = cx.read(|cx| {
            let handle = cx.global::<AboutWindow>().0.unwrap();
            assert_eq!(cx.windows(), [handle]);
            handle
        });
        cx.update(show);
        cx.run_until_parked();
        cx.read(|cx| assert_eq!(cx.windows(), [handle]));

        cx.simulate_keystrokes(handle, "escape");
        cx.read(|cx| assert!(cx.windows().is_empty()));
        cx.update(show);
        cx.run_until_parked();
        cx.read(|cx| {
            let reopened = cx.global::<AboutWindow>().0.unwrap();
            assert_ne!(reopened, handle);
            assert_eq!(cx.windows(), [reopened]);
        });
    }
}
