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
        use crate::zoom::preferences::Level;
        use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
        use gpui::{FontRun, PlatformTextSystem, RenderGlyphParams, TextSystem, font, px};
        use std::{collections::HashSet, sync::Arc};

        let backend = Arc::new(gpui_platform_apple::AppleTextSystem::new());
        let text = TextSystem::new(backend.clone());
        text.add_fonts(super::roboto()).unwrap();
        let mut ids = HashSet::new();
        let source = ResourceSource {
            kind: ResourceKind::Effect,
            origin: ResourceOrigin::Disk,
            label: "font probe".into(),
            id_prefix: "probe".into(),
        };
        for family in ["Roboto", "Blue Missing Font 65"] {
            for bits in 0..=3 {
                let xml = format!(
                    r#"<effect><graphicInterface>
                    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" version="2">
                    <label>MMM</label><font><name>{family}</name><size>6</size><style>{bits}</style></font>
                    </bsbObject></graphicInterface></effect>"#
                );
                let effect = read_resource_xml(&xml, &source).value.unwrap();
                let saved = effect.save_xml();
                assert!(saved.contains(&format!("<name>{family}</name>")));
                assert!(saved.contains("<size>6.0</size>"));
                assert!(saved.contains(&format!("<style>{bits}</style>")));

                // No production BSB editor yet. Exercise the native layout and
                // hit test APIs with the same authored attributes as the model.
                let mut style = font(family);
                if bits & 1 != 0 {
                    style = style.bold();
                }
                if bits & 2 != 0 {
                    style = style.italic();
                }
                let id = text.resolve_font(&style);
                if family == "Roboto" {
                    assert_eq!(backend.font_id(&style).unwrap(), id);
                    assert!(ids.insert(id), "two BSB styles selected the same face");
                } else {
                    assert!(backend.font_id(&style).is_err());
                }
                let baseline = text.advance(id, px(6.), 'M').unwrap().width;
                assert!(baseline > px(0.));
                for percent in (50..=300).step_by(10) {
                    let factor = Level::new(percent).unwrap().factor();
                    let size = px(6.) * factor;
                    let width = text.advance(id, size, 'M').unwrap().width;
                    assert!((width - baseline * factor).abs() < px(0.001));
                    let glyph = RenderGlyphParams {
                        font_id: id,
                        glyph_id: backend.glyph_for_char(id, 'M').unwrap(),
                        font_size: size,
                        subpixel_variant: Default::default(),
                        scale_factor: 2.,
                        is_emoji: false,
                        subpixel_rendering: false,
                        dilation: 0,
                    };
                    let bounds = backend.glyph_raster_bounds(&glyph).unwrap();
                    let (paint, bitmap) = backend.rasterize_glyph(&glyph, bounds).unwrap();
                    assert_eq!(paint, bounds.size);
                    assert!(bitmap.iter().any(|&alpha| alpha != 0));
                    let line = backend.layout_line(
                        "MMM",
                        size,
                        &[FontRun {
                            len: 3,
                            font_id: id,
                        }],
                    );
                    for index in 0..3 {
                        let center = (line.x_for_index(index) + line.x_for_index(index + 1)) * 0.5;
                        assert_eq!(line.index_for_x(center), Some(index));
                    }
                    assert_eq!(line.index_for_x(line.width), None);
                }
                assert_eq!(effect.save_xml(), saved);
            }
        }
    }
}
