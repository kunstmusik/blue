use super::ProjectEditor;
use crate::style::palette;
use gpui_kit::{component::ActiveTheme, *};

pub struct Unavailable(pub Entity<ProjectEditor>);

impl Render for Unavailable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview = self.0.read(cx);
        let waiting =
            preview.host_enabled() && preview.diagnostics().len() == preview.session.warnings;
        div()
            .id("project-error")
            .size_full()
            .overflow_y_scroll()
            .p_4()
            .bg(rgb(palette::CANVAS))
            .child(
                div()
                    .text_size(rems(1.))
                    .text_color(if waiting { cx.theme().foreground } else { rgb(palette::DANGER).into() })
                    .child(if waiting && !preview.java_enabled() {
                        "Press Play to generate the CSD using the selected audio folder."
                    } else if waiting {
                        "Java enabled for this project. Play runs scripts with your permissions and generates the CSD."
                    } else { "Project playback unavailable" }),
            )
            .children(
                self.0
                    .read(cx)
                    .diagnostics()
                    .iter()
                    .map(|message| div().pt_3().child(message.clone())),
            )
    }
}
