use super::ProjectEditor;
use crate::style::palette;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::{component::ActiveTheme, *};

pub struct Unavailable(pub Entity<ProjectEditor>);

fn preparation_message(java: bool, javascript: bool, audio: bool) -> String {
    let mut text = "Press Play to generate the CSD.".to_owned();
    if java {
        text.push_str(" Java scripts run with your account’s permissions.");
    }
    if javascript {
        text.push_str(" JavaScript runs in the isolated interpreter.");
    }
    if audio {
        text.push_str(" Audio files use the selected folder.");
    }
    text
}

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
                    .blue_text(TextRole::Body)
                    .text_color(if waiting {
                        cx.theme().foreground
                    } else {
                        rgb(palette::DANGER).into()
                    })
                    .child(if waiting {
                        preparation_message(
                            preview.java_enabled(),
                            preview.javascript_enabled(),
                            preview.session.audio_root.is_some(),
                        )
                    } else {
                        "Project playback unavailable".to_owned()
                    }),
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

#[cfg(test)]
mod tests {
    #[test]
    fn preparation_lists_only_granted_services() {
        for java in [false, true] {
            for javascript in [false, true] {
                for audio in [false, true] {
                    let text = super::preparation_message(java, javascript, audio);
                    assert_eq!(text.contains("Java scripts"), java);
                    assert_eq!(text.contains("JavaScript"), javascript);
                    assert_eq!(text.contains("folder"), audio);
                }
            }
        }
    }
}
