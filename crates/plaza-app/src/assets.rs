use std::{
    collections::HashMap,
    io::Cursor,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, ColorImage, FontData, FontDefinitions, FontFamily, TextureHandle, TextureId,
    TextureOptions,
};
use image::{AnimationDecoder, codecs::gif::GifDecoder};

const REGULAR: &[u8] = include_bytes!("../assets/fonts/subset-Tahoma.ttf");
const BOLD: &[u8] = include_bytes!("../assets/fonts/subset-Tahoma-Bold.ttf");

pub fn fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    defs.font_data
        .insert("Tahoma".into(), FontData::from_static(REGULAR).into());
    defs.font_data
        .insert("Tahoma Bold".into(), FontData::from_static(BOLD).into());
    let mut fallback = defs.families[&FontFamily::Proportional].clone();
    // Japanese track names are common. Use a system fallback if installed.
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("WINDIR")
        && let Ok(font) = std::fs::read(std::path::Path::new(&root).join("Fonts/msgothic.ttc"))
    {
        defs.font_data
            .insert("MS Gothic".into(), FontData::from_owned(font).into());
        fallback.push("MS Gothic".into());
    }
    let mut bold = fallback.clone();
    bold.insert(0, "Tahoma Bold".into());
    fallback.insert(0, "Tahoma".into());
    defs.families.insert(FontFamily::Proportional, fallback);
    defs.families.insert(FontFamily::Name("Bold".into()), bold);
    ctx.set_fonts(defs);
}

pub fn icon() -> image::ImageResult<egui::IconData> {
    let pixels = image::load_from_memory_with_format(
        include_bytes!("../assets/icons/icon.ico"),
        image::ImageFormat::Ico,
    )?
    .into_rgba8();
    Ok(egui::IconData {
        width: pixels.width(),
        height: pixels.height(),
        rgba: pixels.into_raw(),
    })
}

fn upload(ctx: &egui::Context, name: &str, pixels: &image::RgbaImage) -> TextureHandle {
    let size = [pixels.width() as usize, pixels.height() as usize];
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(size, pixels),
        TextureOptions::NEAREST,
    )
}

pub struct Animation {
    frames: Vec<(Duration, TextureHandle)>,
    start: Instant,
}

impl Animation {
    fn load(ctx: &egui::Context, name: &str, bytes: &[u8]) -> image::ImageResult<Self> {
        let frames = GifDecoder::new(Cursor::new(bytes))?
            .into_frames()
            .collect_frames()?;
        let mut end = Duration::ZERO;
        let frames = frames
            .into_iter()
            .map(|frame| {
                let (n, d) = frame.delay().numer_denom_ms();
                end += Duration::from_millis(u64::from((n / d).max(40)));
                (end, upload(ctx, name, frame.buffer()))
            })
            .collect();
        Ok(Self {
            frames,
            start: Instant::now(),
        })
    }

    pub fn frame(&self, ctx: &egui::Context) -> TextureId {
        let total = self.frames.last().unwrap().0;
        let at =
            Duration::from_millis((self.start.elapsed().as_millis() % total.as_millis()) as u64);
        let (end, texture) = self.frames.iter().find(|(t, _)| *t > at).unwrap();
        ctx.request_repaint_after(*end - at);
        texture.id()
    }
}

pub struct Assets {
    images: HashMap<&'static str, TextureHandle>,
    pub hourglass: Animation,
    pub mobile: Animation,
}

impl Assets {
    pub fn load(ctx: &egui::Context) -> image::ImageResult<Self> {
        let mut images = HashMap::new();
        macro_rules! images {
            ($dir:literal, $($name:literal),+) => {
                $(
                    let bytes=include_bytes!(concat!("../assets/",$dir,"/",$name,".png"));
                    let pixels=image::load_from_memory(bytes)?.into_rgba8();
                    images.insert($name,upload(ctx,$name,&pixels));
                )+
            };
        }
        images!(
            "icons",
            "32x32",
            "calendar",
            "chart",
            "person",
            "gears",
            "help_question_mark",
            "heart",
            "heart_gray",
            "star",
            "cd_audio",
            "world",
            "modem",
            "clock",
            "user_computer",
            "msg_warning"
        );
        images!("img", "key", "register", "plaza", "volume");
        Ok(Self {
            images,
            hourglass: Animation::load(
                ctx,
                "hourglass",
                include_bytes!("../assets/img/hourglass.gif"),
            )?,
            mobile: Animation::load(ctx, "mobile", include_bytes!("../assets/img/mobilen.gif"))?,
        })
    }

    pub fn id(&self, name: &str) -> TextureId {
        self.images[name].id()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_assets_and_cyrillic_are_usable() {
        let ctx = egui::Context::default();
        fonts(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            ctx.fonts_mut(|f| {
                for family in [FontFamily::Proportional, FontFamily::Name("Bold".into())] {
                    assert!(f.has_glyphs(&egui::FontId::new(13., family), "Слушатели ЯяЁё"));
                }
            });
        });
        let assets = Assets::load(&ctx).unwrap();
        assert!(assets.hourglass.frames.len() > 1 && assets.mobile.frames.len() > 1);
        assert!(icon().unwrap().width >= 16);
    }
}
