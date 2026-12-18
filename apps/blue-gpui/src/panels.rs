use crate::{editor::Source, engine::Player};
use gpui_kit::{component::ActiveTheme, *};

pub struct Output(pub Entity<Player>);

impl Render for Output {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.0.read(cx);
        div()
            .id("output-log")
            .overflow_y_scroll()
            .size_full()
            .p_3()
            .child(
                div()
                    .debug_selector(|| "output-status".into())
                    .text_color(if player.failed {
                        rgb(0xf87171)
                    } else {
                        rgb(0x6b9ee8)
                    })
                    .child(format!("blue-engine  /  {}", player.status())),
            )
            .child(
                div()
                    .debug_selector(|| "output-messages".into())
                    .py_2()
                    .text_size(cx.theme().mono_font_size * (12. / 13.))
                    .child(player.messages()),
            )
            .bg(rgb(0x0d0d1a))
            .font_family(cx.theme().mono_font_family.clone())
    }
}

pub struct Syntax(pub Entity<Source>);

impl Render for Syntax {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let source = self.0.read(cx);
        let (label, color) = source.status();
        div()
            .id("syntax-details")
            .overflow_y_scroll()
            .size_full()
            .p_3()
            .bg(rgb(0x0d0d1a))
            .font_family(cx.theme().mono_font_family.clone())
            .child(div().truncate().child(source.name.clone()))
            .child(div().py_2().text_color(color).child(label))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Tree-sitter  /  Csound"),
            )
    }
}
