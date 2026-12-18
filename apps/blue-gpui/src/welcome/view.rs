use super::Welcome;
use crate::style::{palette, unit};
use gpui_kit::{
    assets::IconName,
    base::A11yDisabledExt,
    component::{ActiveTheme, Icon, Theme, scroll::ScrollableElement, tooltip::Tooltip},
    prelude::FluentBuilder,
    *,
};
use std::{ffi::OsStr, path::Path};

// Keep one-line labels distinct even for names containing newlines or
// non-Unicode bytes. File operations always retain the original native path.
fn path_label(name: &OsStr) -> SharedString {
    match name.to_str() {
        Some(s) if !s.chars().any(char::is_control) => s.to_owned().into(),
        _ => format!("{name:?}").into(),
    }
}

const RADIUS: f32 = 6.;

impl Welcome {
    pub(super) fn content(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let accent = cx.theme().primary;
        let muted = cx.theme().muted_foreground;
        let font = cx.theme().font_family.clone();
        let enabled = !self.picking;
        let narrow = window.viewport_size().width < unit(280.).to_pixels(window.rem_size());
        let paths = crate::recents::paths(cx).to_vec();
        let list =
            (!paths.is_empty()).then(|| {
                let list =
                    div()
                        .id("welcome-list")
                        .debug_selector(|| "welcome-list".to_owned())
                        .role(accesskit::Role::Group)
                        .aria_label("Recent Files")
                        .flex()
                        .flex_col()
                        .gap(unit(4.))
                        .children(paths.iter().enumerate().map(|(index, path)| {
                            recent_row(index, path, enabled, muted, window, cx)
                        }));
                div()
                    .w_full()
                    .max_w(unit(448.))
                    .child(
                        div()
                            .id("welcome-recent-heading")
                            .role(accesskit::Role::Heading)
                            .aria_level(2)
                            .aria_label("Recent Files")
                            .mb(unit(12.))
                            .flex()
                            .gap(unit(0.75))
                            .text_size(unit(15.))
                            .line_height(unit(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(muted)
                            .children("RECENT FILES".chars().map(|letter| letter.to_string())),
                    )
                    .child(list)
            });

        div().flex_1().min_h_0().min_w_0().child(
            div()
                .size_full()
                .min_h_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .tab_group()
                .font_family(font)
                .gap(unit(32.))
                .py(unit(32.))
                .px(unit(if narrow { 12. } else { 32. }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(unit(8.))
                        .text_center()
                        .child(
                            div()
                                .id("welcome-title")
                                .debug_selector(|| "welcome-title".to_owned())
                                .role(accesskit::Role::Heading)
                                .aria_level(1)
                                .aria_label("Blue")
                                .text_size(unit(26.))
                                .line_height(unit(32.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child("Blue"),
                        )
                        .child(
                            div()
                                .text_size(unit(15.))
                                .line_height(unit(20.))
                                .text_color(muted)
                                .child("An object composition environment for Csound"),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .justify_center()
                        .items_center()
                        .gap(unit(16.))
                        .child(project_button(
                            "welcome-new",
                            "New Project",
                            IconName::FilePlus,
                            164.5,
                            cx.theme(),
                            enabled,
                            cx.listener(|this, _, window, cx| this.new_project(window, cx)),
                        ))
                        .child(project_button(
                            "welcome-open",
                            "Open a .blue Project",
                            IconName::FolderOpen,
                            211.5,
                            cx.theme(),
                            enabled,
                            cx.listener(|this, _, window, cx| this.open_project(window, cx)),
                        )),
                )
                .children(list)
                .overflow_y_scrollbar()
                .id("welcome-content"),
        )
    }
}

fn project_button(
    id: &'static str,
    label: &'static str,
    icon: IconName,
    width: f32,
    theme: &Theme,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let ring_width = unit(2.).to_pixels(theme.font_size);
    let gap_color = theme.background;
    div()
        .id(id)
        .debug_selector(|| id.to_owned())
        .role(accesskit::Role::Button)
        .aria_label(label)
        .w(unit(width))
        .max_w_full()
        .min_h(unit(46.))
        .px(unit(8.))
        .py(unit(6.))
        .rounded(unit(RADIUS))
        .border(unit(2.))
        .border_color(transparent_black())
        .bg(theme.primary)
        .text_color(rgb(palette::ON_PRIMARY))
        .text_size(unit(13.))
        .line_height(unit(16.))
        .font_weight(FontWeight::MEDIUM)
        .flex()
        .items_center()
        .justify_center()
        .gap(unit(8.))
        .child(Icon::new(icon).size(unit(20.)))
        .child(div().min_w_0().child(label))
        .when(enabled, |button| {
            button
                .tab_index(0)
                .hover(|style| style.bg(rgb(palette::PRIMARY_HOVER)))
                .focus_visible(move |style| {
                    style.shadow(vec![
                        BoxShadow::new(px(0.), px(0.), rgb(palette::FOCUS).into())
                            .spread_radius(ring_width * 2.),
                        BoxShadow::new(px(0.), px(0.), gap_color).spread_radius(ring_width),
                    ])
                })
                .on_click(on_click)
        })
        .when(!enabled, |button| button.opacity(0.55))
        .a11y_disabled(!enabled)
        .into_any_element()
}

fn recent_row(
    index: usize,
    path: &Path,
    enabled: bool,
    muted: Hsla,
    window: &mut Window,
    cx: &mut Context<Welcome>,
) -> Stateful<Div> {
    // ElementId::Path normalizes components such as "./". Distinct native
    // spellings in Recent Files must not share a keyboard focus handle.
    let id = ElementId::Name(format!("recent-{:?}", path.as_os_str()).into());
    let group = SharedString::from(format!("welcome-row-{index}"));
    let focus = window.use_keyed_state(id.clone(), cx, |_, cx| {
        (
            cx.focus_handle().tab_stop(true),
            cx.focus_handle().tab_stop(true),
        )
    });
    let (open_focus, forget_focus) = focus.read(cx);
    let show_forget = open_focus.is_focused(window) && window.last_input_was_keyboard();
    let full_path = path_label(path.as_os_str());
    let filename = path
        .file_name()
        .map(path_label)
        .unwrap_or_else(|| full_path.clone());
    let tip = full_path.clone();
    let open_path = path.to_owned();
    let forget_path = path.to_owned();
    let removal_label = SharedString::from(format!("Remove {filename} from recent files"));
    let open = div()
        .id("open-recent")
        .debug_selector(move || format!("welcome-recent-{index}"))
        .role(accesskit::Role::Button)
        .aria_label(filename.clone())
        .aria_description(full_path.clone())
        .min_w_0()
        .flex_1()
        .flex()
        .flex_col()
        .justify_center()
        .px(unit(10.))
        .h(unit(47.))
        .rounded(unit(RADIUS))
        .border(unit(2.))
        .border_color(transparent_black())
        .tooltip(move |window, cx| {
            let width = window.viewport_size().width - unit(32.).to_pixels(window.rem_size());
            Tooltip::new(tip.clone()).max_w(width).build(window, cx)
        })
        .child(
            div()
                .h(unit(16.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(unit(13.))
                .line_height(unit(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette::BRIGHT))
                .child(filename),
        )
        .child(
            div()
                .h(unit(15.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(unit(12.))
                .line_height(unit(15.))
                .text_color(muted)
                .child(full_path.clone()),
        )
        .when(enabled, |button| {
            button
                .track_focus(open_focus)
                .cursor_pointer()
                .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_recent(open_path.clone(), window, cx);
                }))
        })
        .when(!enabled, |button| button.opacity(0.55))
        .a11y_disabled(!enabled);

    let forget = div()
        .id("forget-recent")
        .debug_selector(move || format!("welcome-forget-{index}"))
        .role(accesskit::Role::Button)
        .aria_label(removal_label)
        .aria_description(full_path)
        .track_focus(forget_focus)
        .mr(unit(12.))
        .size(unit(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(unit(RADIUS))
        .border(unit(2.))
        .border_color(transparent_black())
        .text_color(if show_forget {
            muted
        } else {
            transparent_black()
        })
        .text_size(unit(13.))
        .line_height(unit(16.))
        .group_hover(group.clone(), |style| style.text_color(muted))
        .hover(|style| style.text_color(rgb(palette::DANGER)).cursor_pointer())
        .focus_visible(|style| style.text_color(muted).border_color(rgb(palette::FOCUS)))
        .tooltip(|window, cx| Tooltip::new("Remove from recent files").build(window, cx))
        .on_click(cx.listener({
            let forget_focus = forget_focus.clone();
            move |welcome, _, window, cx| {
                cx.stop_propagation();
                let window_handle = window.window_handle();
                let owner = cx.weak_entity();
                crate::recents::forget(&forget_path, cx, move |cx| {
                    _ = window_handle.update(cx, |_, window, cx| {
                        _ = owner.update(cx, |_, cx| {
                            if Welcome::owns_window(window, cx) {
                                super::files::alert(
                                    "Could not remove this recent project. Try again.",
                                    window,
                                    cx,
                                );
                            }
                        });
                    });
                });
                if forget_focus.is_focused(window) {
                    // No implicit action on a repeated Enter after the row vanishes.
                    window.focus(&welcome.focus, cx);
                }
            }
        }))
        .child("×")
        .a11y_disabled(false);

    div()
        .id(id)
        .group(group)
        .flex()
        .items_center()
        .rounded(unit(RADIUS))
        .hover(|style| style.bg(rgb(palette::SURFACE)))
        .child(open)
        .child(forget)
}

#[cfg(test)]
mod tests {
    use super::{OsStr, path_label};

    #[test]
    fn recent_labels_are_single_line_and_preserve_distinct_names() {
        let name = OsStr::new("夕方 étude.blue");
        assert_eq!(&*path_label(name), name.to_str().unwrap());
        let multiline = path_label(OsStr::new("\nSong.blue"));
        assert!(!multiline.chars().any(char::is_control));
        assert!(multiline.contains("Song.blue"));
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let name = |bytes: &[u8]| path_label(OsStr::from_bytes(bytes));
            assert_ne!(name(b"song\xff.blue"), name(b"song\xfe.blue"));
        }
    }
}
