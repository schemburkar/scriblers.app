//! DirectWrite shapes complex scripts and resolves installed fallback fonts.
//! Only visible runs that need shaping go through this path.
use eframe::egui::{self, Color32};
use windows::{
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::*,
    },
    core::{Result, w},
};
use windows_numerics::Vector2;

struct Renderer {
    write: IDWriteFactory,
    draw: ID2D1Factory,
    images: IWICImagingFactory,
    _apartment: Apartment,
}
struct Apartment(bool);
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

thread_local! {
    static RENDERER: Option<Renderer> = Renderer::new().ok();
}

pub struct Run {
    pub positions: Vec<f32>,
    pub baseline: f32,
    texture: egui::TextureHandle,
    padding: f32,
    size: egui::Vec2,
}

impl Run {
    pub fn paint(&self, painter: &egui::Painter, x: f32, baseline: f32) {
        let pos = egui::pos2(x - self.padding, baseline - self.baseline);
        painter.image(
            self.texture.id(),
            egui::Rect::from_min_size(pos, self.size),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
}

pub fn shape(ctx: &egui::Context, text: &str, size: f32, color: Color32) -> Option<Run> {
    if text.is_ascii()
        || !text.chars().any(|c| {
            matches!(c as u32,
        0x300..=0x36f | 0x590..=0x1cff | 0x200c..=0x200d | 0x2300..=0x27ff |
        0x2e80..=0xd7ff | 0xf900..=0xfeff | 0x1f000..=0x1ffff)
        })
    {
        return None;
    }
    let scale = ctx.pixels_per_point();
    let (image, positions, baseline, padding) =
        RENDERER.with(|r| r.as_ref()?.raster(text, size, scale, color).ok())?;
    if image.width() > ctx.input(|i| i.max_texture_side) {
        return None;
    }
    let size = egui::vec2(image.width() as f32, image.height() as f32) / scale;
    let texture = ctx.load_texture("shaped editor run", image, egui::TextureOptions::LINEAR);
    Some(Run {
        positions,
        baseline,
        texture,
        padding,
        size,
    })
}

type Raster = (egui::ColorImage, Vec<f32>, f32, f32);

impl Renderer {
    fn new() -> Result<Self> {
        // Each renderer and its COM interfaces stay on their creating thread.
        unsafe {
            let apartment = Apartment(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
            Ok(Self {
                write: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                draw: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                images: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                _apartment: apartment,
            })
        }
    }

    fn raster(&self, text: &str, size: f32, scale: f32, color: Color32) -> Result<Raster> {
        let input: Vec<u16> = text.encode_utf16().collect();
        // All pointers passed below refer to live local storage. D2D and WIC
        // retain their own references until EndDraw and CopyPixels finish.
        unsafe {
            let format = self.write.CreateTextFormat(
                w!("Consolas"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size * scale,
                w!(""),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self
                .write
                .CreateTextLayout(&input, &format, 65535., 2048.)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let mut lines = [DWRITE_LINE_METRICS::default()];
            let mut count = 0;
            layout.GetLineMetrics(Some(&mut lines), &mut count)?;
            let pad = (size * scale * 0.25).ceil();
            let width = (metrics.widthIncludingTrailingWhitespace + 2. * pad).ceil() as u32;
            let height = (metrics.height + 2. * pad).ceil() as u32;
            if width > 16384 || height > 1024 || width == 0 || height == 0 {
                return Err(windows::core::Error::from_hresult(
                    windows::Win32::Foundation::E_INVALIDARG,
                ));
            }
            let bitmap = self.images.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
                ..Default::default()
            };
            let target = self.draw.CreateWicBitmapRenderTarget(&bitmap, &props)?;
            let brush = target.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: color.r() as f32 / 255.,
                    g: color.g() as f32 / 255.,
                    b: color.b() as f32 / 255.,
                    a: 1.,
                },
                None,
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.BeginDraw();
            target.Clear(None);
            target.DrawTextLayout(
                Vector2 { X: pad, Y: pad },
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            );
            target.EndDraw(None, None)?;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            bitmap.CopyPixels(std::ptr::null(), width * 4, &mut pixels)?;
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let mut positions = Vec::with_capacity(input.len() + 1);
            let mut utf16 = 0;
            for ch in text.chars() {
                let (mut x, mut y, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                layout.HitTestTextPosition(utf16, false, &mut x, &mut y, &mut hit)?;
                positions.push(x / scale);
                utf16 += ch.len_utf16() as u32;
            }
            positions.push(metrics.widthIncludingTrailingWhitespace / scale);
            Ok((
                egui::ColorImage::from_rgba_premultiplied(
                    [width as usize, height as usize],
                    &pixels,
                ),
                positions,
                (lines[0].baseline + pad) / scale,
                pad / scale,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn devanagari_and_color_emoji() {
        let renderer = Renderer::new().unwrap();
        let text = "Some text in हिंदी मराठी काय बोलतोय तू?";
        let (image, positions, _, _) = renderer.raster(text, 16., 1., Color32::BLACK).unwrap();
        assert_eq!(positions.len(), text.chars().count() + 1);
        assert!(image.pixels.iter().any(|p| p.a() > 0));
        let (emoji, positions, _, _) = renderer
            .raster("😊😊😊😊", 16., 1., Color32::BLACK)
            .unwrap();
        assert_eq!(positions.len(), 5);
        assert!(
            emoji.pixels.iter().any(|p| p.r().abs_diff(p.b()) > 40),
            "expected a color emoji"
        );
    }
}
