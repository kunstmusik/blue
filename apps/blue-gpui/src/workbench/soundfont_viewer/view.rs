use super::SoundFontViewer;
use crate::style::{palette, unit};
use blue_host::soundfont::SoundFontInfo;
use gpui_kit::{
    assets::IconName,
    base::{Disableable, ElementExt, ResizablePanelGroup, resizable_panel},
    component::{Icon, button::Button, tooltip::Tooltip},
    prelude::FluentBuilder,
    *,
};

const WIDE_BREAKPOINT: f32 = 640.;
const INITIAL_SPLIT: f32 = 200.;
const MIN_TABLE_EXTENT: f32 = 140.;

impl Render for SoundFontViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let wide = self.wide;
        let breakpoint = unit(WIDE_BREAKPOINT).to_pixels(window.rem_size());
        div()
            .id("soundfont-viewer")
            .debug_selector(|| "soundfont-viewer".into())
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .text_size(unit(13.))
            .line_height(unit(16.))
            .on_prepaint(move |bounds, _, cx| {
                let next = bounds.size.width >= breakpoint;
                if next != wide {
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |viewer, cx| {
                            if viewer.wide != next {
                                viewer.wide = next;
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .child(self.file_header(cx))
            .when_some(self.error.as_ref(), |panel, error| {
                panel.child(
                    div()
                        .debug_selector(|| "soundfont-error".into())
                        .mx(unit(12.))
                        .mt(unit(12.))
                        .px(unit(10.))
                        .py(unit(8.))
                        .flex_none()
                        .rounded(unit(4.))
                        .border_1()
                        .border_color(rgb(palette::DANGER).opacity(0.3))
                        .bg(rgb(palette::DANGER).opacity(0.1))
                        .text_color(rgb(palette::DANGER))
                        .text_size(unit(12.))
                        .child(error.clone()),
                )
            })
            .when(self.reading, |panel| {
                panel.child(
                    div()
                        .flex_none()
                        .mx(unit(12.))
                        .mt(unit(12.))
                        .text_size(unit(12.))
                        .text_color(rgb(palette::PRIMARY))
                        .child("Reading SoundFont metadata…"),
                )
            })
            .child(self.tables(window))
    }
}

impl SoundFontViewer {
    fn file_header(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let display_path: SharedString = self.path.as_ref().map_or_else(
            || "Choose or drop an .sf2 file to inspect".into(),
            |p| p.to_string_lossy().into_owned().into(),
        );
        let file_name: SharedString = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(
            || "No SoundFont selected".into(),
            |name| name.to_string_lossy().into_owned().into(),
        );
        div()
            .id("soundfont-drop-target")
            .debug_selector(|| "soundfont-drop-target".into())
            .flex()
            .items_center()
            .flex_none()
            .gap(unit(10.))
            .p(unit(12.))
            .border_b_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .bg(rgb(palette::SURFACE).opacity(0.30))
            .drag_over::<crate::workbench::file_manager::FileDrag>(|style, _, _, _| {
                style
                    .bg(rgb(palette::PRIMARY).opacity(0.1))
                    .border_color(rgba(palette::SELECTION_EDGE))
            })
            .on_drop(cx.listener(
                |viewer, drag: &crate::workbench::file_manager::FileDrag, window, cx| {
                    let path = std::slice::from_ref(&drag.0.path);
                    if !crate::workbench::file_drop::open_if_project(path, window, cx) {
                        viewer.drop_listed(drag.0.clone(), cx);
                    }
                    cx.stop_propagation();
                },
            ))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .bg(rgb(palette::PRIMARY).opacity(0.1))
                    .border_color(rgba(palette::SELECTION_EDGE))
            })
            .on_drop(cx.listener(|viewer, paths: &ExternalPaths, window, cx| {
                if !crate::workbench::file_drop::open_if_project(paths.paths(), window, cx) {
                    viewer.drop_paths(paths, cx);
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .id("soundfont-file-path")
                    .flex_1()
                    .min_w_0()
                    .when(self.path.is_some(), |el| {
                        let path = display_path.clone();
                        el.tooltip(move |window, cx| Tooltip::new(path.clone()).build(window, cx))
                    })
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(palette::MUTED))
                            .child("SOUNDFONT FILE"),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(palette::EMPHASIS))
                            .child(file_name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_color(rgb(palette::MUTED))
                            .child(display_path),
                    ),
            )
            .when(self.path.is_some(), |header| {
                header.child(
                    file_button("soundfont-copy-path")
                        .w(unit(28.))
                        .px_0()
                        .tooltip("Copy full path")
                        .accessibility_label("Copy full path")
                        .child(Icon::new(IconName::Copy).size(unit(12.)))
                        .on_click(cx.listener(|viewer, _, _, cx| viewer.copy_path(cx))),
                )
            })
            .child(
                file_button("soundfont-choose")
                    .tooltip("Choose SoundFont file")
                    .accessibility_label("Choose SoundFont file")
                    .disabled(self.choosing || self.reading)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(6.))
                            .child(Icon::new(IconName::FolderOpen).size(unit(13.)))
                            .child("Choose file"),
                    )
                    .on_click(cx.listener(|viewer, _, window, cx| viewer.choose(window, cx))),
            )
    }

    fn tables(&self, window: &Window) -> impl IntoElement + use<> {
        let (id, axis) = if self.wide {
            ("soundfont-tables-horizontal", Axis::Horizontal)
        } else {
            ("soundfont-tables-vertical", Axis::Vertical)
        };
        let minimum = unit(MIN_TABLE_EXTENT).to_pixels(window.rem_size());
        let first = unit(INITIAL_SPLIT).to_pixels(window.rem_size());
        let gutter = unit(6.);
        div()
            .id("soundfont-tables")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .p(unit(8.))
            .child(
                div()
                    .size_full()
                    .min_h(unit(if self.wide {
                        MIN_TABLE_EXTENT
                    } else {
                        2. * MIN_TABLE_EXTENT
                    }))
                    .child(
                        ResizablePanelGroup::new(id)
                            .axis(axis)
                            .child(
                                resizable_panel()
                                    .size(first)
                                    .fixed()
                                    .size_range(minimum..Pixels::MAX)
                                    .when(self.wide, |panel| panel.pr(gutter))
                                    .when(!self.wide, |panel| panel.pb(gutter))
                                    .child(self.table(Table::Instruments)),
                            )
                            .child(
                                resizable_panel()
                                    .size_range(minimum..Pixels::MAX)
                                    .when(self.wide, |panel| panel.pl(gutter))
                                    .when(!self.wide, |panel| panel.pt(gutter))
                                    .child(self.table(Table::Presets)),
                            ),
                    ),
            )
    }

    fn table(&self, table: Table) -> impl IntoElement + use<> {
        let (title, icon, id, scroll, count, empty) = match table {
            Table::Instruments => (
                "Instruments",
                IconName::Music2,
                "soundfont-instruments",
                &self.instrument_scroll,
                self.info.as_ref().map_or(0, |info| info.instruments.len()),
                "No instruments reported.",
            ),
            Table::Presets => (
                "Presets",
                IconName::ListMusic,
                "soundfont-presets",
                &self.preset_scroll,
                self.info.as_ref().map_or(0, |info| info.presets.len()),
                "No presets reported.",
            ),
        };
        let info = self.info.clone();
        let empty = if info.is_some() {
            empty
        } else {
            "Choose a SoundFont to inspect."
        };
        let header = match table {
            Table::Instruments => row_cells(["#".into(), "INSTRUMENT".into()], None),
            Table::Presets => row_cells(
                ["#".into(), "PRESET".into()],
                Some(["BANK".into(), "PRESET #".into()]),
            ),
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Table)
            .aria_label(title)
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::FAINT_DIVIDER))
            .bg(rgb(palette::FIELD_BACKGROUND).opacity(0.3))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .px(unit(10.))
                    .py(unit(8.))
                    .border_b_1()
                    .border_color(rgba(palette::FAINT_DIVIDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(6.))
                            .text_color(rgb(palette::EMPHASIS))
                            .font_weight(FontWeight::BOLD)
                            .child(
                                div()
                                    .text_color(rgb(palette::PRIMARY))
                                    .child(Icon::new(icon).size(unit(13.))),
                            )
                            .child(title),
                    )
                    .child(
                        div()
                            .rounded_full()
                            .px(unit(6.))
                            .py(unit(2.))
                            .text_size(unit(12.))
                            .bg(rgb(palette::PRIMARY).opacity(0.1))
                            .text_color(rgb(palette::PRIMARY))
                            .child(count.to_string()),
                    ),
            )
            .child(
                header
                    .flex_none()
                    .py(unit(8.))
                    .bg(rgb(palette::POPOVER))
                    .text_color(rgb(palette::MUTED))
                    .font_weight(FontWeight::BOLD),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .bg(rgb(palette::LIST_BACKGROUND))
                    .when(count == 0, |body| {
                        body.child(
                            div()
                                .px(unit(12.))
                                .py(unit(32.))
                                .text_center()
                                .text_size(unit(12.))
                                .text_color(rgb(palette::MUTED))
                                .child(empty),
                        )
                    })
                    .when_some(info.filter(|_| count > 0), |body, info| {
                        body.child(
                            uniform_list("soundfont-metadata-rows", count, move |range, _, _| {
                                range.map(|index| row(table, &info, index)).collect()
                            })
                            .size_full()
                            .track_scroll(scroll),
                        )
                    }),
            )
    }
}

fn file_button(id: &'static str) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .outline()
        .flex_none()
        .h(unit(29.))
        .px(unit(10.))
        .py_0()
        .text_size(unit(13.))
}

#[derive(Clone, Copy)]
enum Table {
    Instruments,
    Presets,
}

fn row(table: Table, info: &SoundFontInfo, index: usize) -> impl IntoElement + use<> {
    let (cells, extra) = match table {
        Table::Instruments => {
            let row = &info.instruments[index];
            (
                [row.number.to_string().into(), row.name.clone().into()],
                None,
            )
        }
        Table::Presets => {
            let row = &info.presets[index];
            (
                [row.number.to_string().into(), row.name.clone().into()],
                Some([row.bank.to_string().into(), row.program.to_string().into()]),
            )
        }
    };
    row_cells(cells, extra)
        .id(index)
        .role(Role::Row)
        .h(unit(28.))
        .hover(|s| s.bg(rgb(palette::BUTTON_HOVER).opacity(0.5)))
}

fn row_cells([number, name]: [SharedString; 2], extra: Option<[SharedString; 2]>) -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .border_b_1()
        .border_color(rgba(palette::FAINT_DIVIDER))
        .child(
            cell(number)
                .w(unit(48.))
                .flex_none()
                .text_color(rgb(palette::MUTED)),
        )
        .child(cell(name).flex_1().min_w_0())
        .when_some(extra, |row, [bank, program]| {
            row.child(cell(bank).w(unit(52.)).flex_none())
                .child(cell(program).w(unit(74.)).flex_none())
        })
}

fn cell(value: SharedString) -> Div {
    div().px(unit(5.)).child(div().truncate().child(value))
}
