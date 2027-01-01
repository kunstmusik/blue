use super::ProjectEditor;

impl ProjectEditor {
    /// Keep launch grants visible before a read-only project first plays.
    pub(crate) fn preparation_notice(&self) -> Option<String> {
        (self.history().is_none()
            && self.host_enabled()
            && self.session.csd.is_none()
            && self.diagnostics().len() == self.session.warnings)
            .then(|| {
                preparation_message(
                    self.java_enabled(),
                    self.javascript_enabled(),
                    self.session.audio_root.is_some(),
                )
            })
    }
}

fn preparation_message(java: bool, javascript: bool, audio: bool) -> String {
    let mut text =
        "Use the Project menu to generate CSD to screen or press Play to start playback."
            .to_owned();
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
