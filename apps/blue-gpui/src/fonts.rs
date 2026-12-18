use gpui_kit::{App, component::Theme};
use std::borrow::Cow;

// Match Blue's Java font set. Keep the bytes in the app so a direct Cargo
// launch and a Finder launch use the same font data.
const FACES: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Roboto-Regular.ttf"),
    include_bytes!("../assets/fonts/Roboto-Italic.ttf"),
    include_bytes!("../assets/fonts/Roboto-Bold.ttf"),
    include_bytes!("../assets/fonts/Roboto-BoldItalic.ttf"),
    include_bytes!("../assets/fonts/Roboto-Medium.ttf"),
    include_bytes!("../assets/fonts/Roboto-MediumItalic.ttf"),
    include_bytes!("../assets/fonts/Roboto-Light.ttf"),
    include_bytes!("../assets/fonts/Roboto-LightItalic.ttf"),
    include_bytes!("../assets/fonts/Roboto-Thin.ttf"),
    include_bytes!("../assets/fonts/Roboto-ThinItalic.ttf"),
    include_bytes!("../assets/fonts/Roboto-Black.ttf"),
    include_bytes!("../assets/fonts/Roboto-BlackItalic.ttf"),
];

fn roboto() -> Vec<Cow<'static, [u8]>> {
    FACES.iter().copied().map(Cow::Borrowed).collect()
}

pub fn install(cx: &mut App) {
    match cx.text_system().add_fonts(roboto()) {
        Ok(()) => Theme::update(cx, |theme| theme.font_family = "Roboto".into()),
        Err(error) => eprintln!("Blue could not load Roboto. Using the system font. {error}"),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{self as gpui, TestAppContext, component::ActiveTheme};

    #[gpui::test]
    fn ui_font_keeps_monospace_and_layout_baselines(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui::init(cx);
            let baseline = cx.theme().font_size;
            let monospace = cx.theme().mono_font_family.clone();
            let mono_size = cx.theme().mono_font_size;
            super::install(cx);
            assert_eq!(cx.theme().font_family.as_ref(), "Roboto");
            assert_eq!(cx.theme().font_size, baseline);
            assert_eq!(cx.theme().mono_font_family, monospace);
            assert_eq!(cx.theme().mono_font_size, mono_size);
        });
    }

    // The standard GPUI test context has a no-op text system. Check the
    // actual font loader and glyph advances without opening a native window.
    #[cfg(target_os = "macos")]
    #[test]
    fn apple_resolves_the_four_bsb_styles_and_scales_text() {
        use gpui::{PlatformTextSystem, TextSystem, font, px};
        use std::{collections::HashSet, sync::Arc};

        let backend = Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let text = TextSystem::new(backend.clone());
        text.add_fonts(super::roboto()).unwrap();
        let mut ids = HashSet::new();
        let regular = font("Roboto");
        for style in [
            regular.clone(),
            regular.clone().bold(),
            regular.clone().italic(),
            regular.bold().italic(),
        ] {
            let id = backend.font_id(&style).unwrap();
            assert!(ids.insert(id), "two BSB styles selected the same face");
            let width = |size| text.advance(id, px(size), 'M').unwrap().width;
            assert!(width(12.) > px(0.));
            assert_eq!(width(24.), width(12.) * 2.);
        }
    }
}
