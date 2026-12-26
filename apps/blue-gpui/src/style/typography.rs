//! Application typography from docs/typography.md. Project-authored fonts stay independent.
use super::unit;
use gpui_kit::{FontWeight, Styled};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextRole {
    LargeTitle,
    Title2,
    Title3,
    Headline,
    Body,
    Callout,
    Subheadline,
}

impl TextRole {
    /// Logical size and line height at Actual Size, before app zoom.
    const fn metrics(self) -> (f32, f32) {
        match self {
            Self::LargeTitle => (26., 32.),
            Self::Title2 => (17., 22.),
            Self::Title3 => (15., 20.),
            Self::Headline | Self::Body => (13., 16.),
            Self::Callout => (12., 15.),
            Self::Subheadline => (11., 14.),
        }
    }

    pub(crate) const fn size(self) -> f32 {
        self.metrics().0
    }

    pub(crate) const fn line_height(self) -> f32 {
        self.metrics().1
    }
}

pub(crate) trait BlueTypography: Styled {
    fn blue_text(self, role: TextRole) -> Self {
        let styled = self
            .text_size(unit(role.size()))
            .line_height(unit(role.line_height()));
        // Only Headline requires a weight override. Preserve emphasis elsewhere.
        if role == TextRole::Headline {
            styled.font_weight(FontWeight::BOLD)
        } else {
            styled
        }
    }
}

impl<T: Styled> BlueTypography for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::BASE_REM;
    use gpui_kit::{div, px};

    #[test]
    fn role_size_and_line_height_scale_together() {
        for (role, size, height) in [
            (TextRole::LargeTitle, 26., 32.),
            (TextRole::Title2, 17., 22.),
            (TextRole::Title3, 15., 20.),
            (TextRole::Headline, 13., 16.),
            (TextRole::Body, 13., 16.),
            (TextRole::Callout, 12., 15.),
            (TextRole::Subheadline, 11., 14.),
        ] {
            let mut label = div().blue_text(role);
            let text = label.text_style();
            let font = text.font_size.unwrap();
            let line = text.line_height.unwrap();
            for zoom in [0.5, 1., 2., 3.] {
                let rem = px(BASE_REM * zoom);
                assert_eq!(font.to_pixels(rem), px(size * zoom), "{role:?}");
                assert_eq!(line.to_pixels(font, rem), px(height * zoom), "{role:?}");
            }
        }
    }

    #[test]
    fn headline_requires_bold_while_body_preserves_emphasis() {
        let mut label = div().blue_text(TextRole::Body);
        assert_eq!(label.text_style().font_weight, None);
        let mut label = label
            .font_weight(FontWeight::SEMIBOLD)
            .blue_text(TextRole::Body);
        assert_eq!(label.text_style().font_weight, Some(FontWeight::SEMIBOLD));
        let mut label = label.blue_text(TextRole::Headline);
        assert_eq!(label.text_style().font_weight, Some(FontWeight::BOLD));
    }
}
