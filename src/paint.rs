// All coordinates are device independent. WIC produces premultiplied BGRA,
// the native format of UpdateLayeredWindow, including fractional coverage.
use std::ptr::null;
use windows::{
    core::{w, Result},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::*,
    },
};
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}
pub struct Engine {
    factory: ID2D1Factory,
    text: IDWriteFactory,
    imaging: IWICImagingFactory,
}
pub struct Canvas<'a> {
    engine: &'a Engine,
    rt: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
}
pub const LEFT: i32 = 0;
pub const RIGHT: i32 = 1;
pub const CENTER: i32 = 2;
pub const fn color(hex: u32) -> u32 {
    0xff000000 | hex
}
fn rgba(v: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((v >> 16) & 255) as f32 / 255.,
        g: ((v >> 8) & 255) as f32 / 255.,
        b: (v & 255) as f32 / 255.,
        a: (v >> 24) as f32 / 255.,
    }
}
fn point(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}
impl Engine {
    pub fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            Ok(Self {
                factory: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                text: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                imaging: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
            })
        }
    }
    pub fn draw(&self, size: (i32, i32), dpi: i32, f: impl FnOnce(&Canvas)) -> Result<Frame> {
        let (w, h) = ((size.0 * dpi + 48) / 96, (size.1 * dpi + 48) / 96);
        unsafe {
            let bmp = self.imaging.CreateBitmap(
                w as u32,
                h as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            };
            let rt = self.factory.CreateWicBitmapRenderTarget(&bmp, &props)?;
            let brush = rt.CreateSolidColorBrush(&rgba(0), None)?;
            let canvas = Canvas {
                engine: self,
                rt,
                brush,
            };
            canvas.rt.BeginDraw();
            canvas.rt.Clear(Some(&rgba(0)));
            canvas
                .rt
                .SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            f(&canvas);
            canvas.rt.EndDraw(None, None)?;
            let mut data = vec![0; (4 * w * h) as usize];
            bmp.CopyPixels(null(), 4 * w as u32, &mut data)?;
            Ok(Frame { w, h, data })
        }
    }
}
impl Canvas<'_> {
    fn tint(&self, v: u32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&rgba(v)) }
        &self.brush
    }
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        s: &str,
        x: i32,
        y: i32,
        width: i32,
        size: f32,
        weight: i32,
        ink: u32,
        align: i32,
    ) {
        unsafe {
            let Ok(fmt) = self.engine.text.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("ru-RU"),
            ) else {
                return;
            };
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT(align));
            let half = (size * 0.8).ceil();
            let rect = D2D_RECT_F {
                left: x as f32,
                top: y as f32 - half,
                right: (x + width) as f32,
                bottom: y as f32 + half,
            };
            self.rt.DrawText(
                &s.encode_utf16().collect::<Vec<_>>(),
                &fmt,
                &rect,
                self.tint(ink),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, ink: u32) {
        let rect = D2D_RECT_F {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect,
                    radiusX: r,
                    radiusY: r,
                },
                self.tint(ink),
            )
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, ink: u32) {
        unsafe {
            self.rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: point(x, y),
                    radiusX: r,
                    radiusY: r,
                },
                self.tint(ink),
            )
        }
    }
    pub fn line(&self, pts: &[(f32, f32)], w: f32, ink: u32) {
        unsafe {
            for a in pts.windows(2) {
                self.rt.DrawLine(
                    point(a[0].0, a[0].1),
                    point(a[1].0, a[1].1),
                    self.tint(ink),
                    w,
                    None,
                );
            }
            for &(x, y) in pts {
                self.dot(x, y, w * 0.5, ink)
            }
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, thick: f32, pct: u8, ink: u32) {
        if pct == 0 {
            return;
        }
        unsafe {
            if pct == 100 {
                self.rt.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: point(x, y),
                        radiusX: r,
                        radiusY: r,
                    },
                    self.tint(ink),
                    thick,
                    None,
                );
                return;
            }
            let angle = std::f32::consts::TAU * (pct as f32 / 100.);
            let end = point(x + r * angle.sin(), y - r * angle.cos());
            let Ok(path) = self.engine.factory.CreatePathGeometry() else {
                return;
            };
            let Ok(sink) = path.Open() else { return };
            sink.BeginFigure(point(x, y - r), D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: r,
                    height: r,
                },
                rotationAngle: 0.,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if pct > 50 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                self.rt.DrawGeometry(&path, self.tint(ink), thick, None);
                self.dot(x, y - r, thick / 2., ink);
                self.dot(end.x, end.y, thick / 2., ink);
            }
        }
    }
    pub fn device(&self, i: usize, x: f32, y: f32, s: f32, ink: u32, accent: u32) {
        let path = |pts: &[(f32, f32)]| {
            self.line(
                &pts.iter()
                    .map(|&(a, b)| (x + a * s, y + b * s))
                    .collect::<Vec<_>>(),
                1.65 * s,
                ink,
            )
        };
        if i == 0 {
            path(&[
                (-11., 3.),
                (-11., -1.),
                (-10., -5.),
                (-8., -8.),
                (-4., -10.),
                (0., -10.7),
                (4., -10.),
                (8., -8.),
                (10., -5.),
                (11., -1.),
                (11., 3.),
            ]);
            for k in [-1., 1.] {
                path(&[
                    (11. * k, 3.),
                    (10. * k, 1.),
                    (7. * k, 0.),
                    (5.5 * k, 1.),
                    (3. * k, 8.),
                    (4. * k, 10.),
                    (7. * k, 11.),
                    (9. * k, 10.),
                    (11. * k, 4.),
                    (11. * k, 3.),
                ])
            }
            self.line(
                &[(x + 7. * s, y + 7. * s), (x + 8. * s, y + 4. * s)],
                1.7 * s,
                accent,
            );
        } else {
            path(&[
                (0., -11.),
                (-3.5, -10.5),
                (-6., -8.5),
                (-7., -5.),
                (-7., 5.),
                (-6., 8.),
                (-3., 10.5),
                (0., 11.),
                (3., 10.5),
                (6., 8.),
                (7., 5.),
                (7., -5.),
                (6., -8.5),
                (3.5, -10.5),
                (0., -11.),
            ]);
            path(&[(-7., -2.), (0., -1.), (7., -2.)]);
            path(&[(0., -11.), (0., -1.)]);
            self.rect(x - 1.45 * s, y - 8. * s, 2.9 * s, 5. * s, 1.3 * s, accent);
        }
    }
}
impl Frame {
    // A soft halo follows the actual glyphs. Leave the rest of the surface
    // untouched so that neither a rectangle nor a card obscures the desktop.
    pub fn halo(&mut self, dark_text: bool, dpi: i32) {
        let (w, h) = (self.w as usize, self.h as usize);
        let r = ((dpi + 72) / 96).clamp(1, 5) as usize;
        let mut a: Vec<u32> = self.data.chunks_exact(4).map(|v| u32::from(v[3])).collect();
        let mut b = vec![0; w * h];
        for _ in 0..2 {
            for y in 0..h {
                for x in 0..w {
                    b[y * w + x] = a[y * w + x.saturating_sub(r)..=y * w + (x + r).min(w - 1)]
                        .iter()
                        .sum::<u32>()
                        / (2 * r + 1) as u32;
                }
            }
            for y in 0..h {
                for x in 0..w {
                    a[y * w + x] = (y.saturating_sub(r)..=(y + r).min(h - 1))
                        .map(|k| b[k * w + x])
                        .sum::<u32>()
                        / (2 * r + 1) as u32;
                }
            }
        }
        for (p, alpha) in self.data.chunks_exact_mut(4).zip(a) {
            let extra = ((alpha * 2).min(205) * (255 - p[3] as u32) / 255) as u8;
            if dark_text {
                for v in &mut p[..3] {
                    *v = v.saturating_add(extra)
                }
            }
            p[3] += extra;
        }
    }
}
