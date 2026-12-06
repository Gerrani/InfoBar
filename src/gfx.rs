//! Direct2D + DirectWrite drawing into a per-pixel-alpha layered window.
//! We render into a small DIB with a software D2D target, then hand it to
//! UpdateLayeredWindow. For surfaces this small, software rendering is faster
//! and lighter than a GPU round trip, and it keeps the GPU idle.

use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector2;

pub type Color = D2D1_COLOR_F;

pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dw: IDWriteFactory,
    formats: RefCell<HashMap<(String, u32, u32), IDWriteTextFormat>>,
    layouts: RefCell<HashMap<(String, String, u32, u32), (IDWriteTextLayout, f32, f32)>>,
    logos: RefCell<HashMap<String, Option<ID2D1PathGeometry>>>,
    /// 3D icon shapes (icons.rs), keyed by the address of their path data.
    shapes: RefCell<HashMap<usize, Option<ID2D1PathGeometry>>>,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                formats: RefCell::new(HashMap::new()),
                layouts: RefCell::new(HashMap::new()),
                logos: RefCell::new(HashMap::new()),
                shapes: RefCell::new(HashMap::new()),
            })
        }
    }

    /// Is this font family installed?
    fn has_font(&self, name: &str) -> bool {
        unsafe {
            let mut coll: Option<IDWriteFontCollection> = None;
            if self.dw.GetSystemFontCollection(&mut coll, false).is_err() {
                return true;
            }
            let Some(coll) = coll else { return true };
            let (mut i, mut found) = (0u32, BOOL(0));
            coll.FindFamilyName(&HSTRING::from(name), &mut i, &mut found).is_ok() && found.as_bool()
        }
    }

    pub fn format(&self, family: &str, size: f32, weight: u32) -> Option<IDWriteTextFormat> {
        let key = (family.to_string(), (size * 10.0) as u32, weight);
        if let Some(f) = self.formats.borrow().get(&key) {
            return Some(f.clone());
        }
        // Windows 10 has no "Segoe Fluent Icons"; its older "Segoe MDL2 Assets" has the
        // same icons at the same code points
        let family = if family == "Segoe Fluent Icons" && !self.has_font(family) { "Segoe MDL2 Assets" } else { family };
        let fam = HSTRING::from(family);
        let f = unsafe {
            self.dw
                .CreateTextFormat(
                    &fam,
                    None,
                    DWRITE_FONT_WEIGHT(weight as i32),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )
                .ok()?
        };
        unsafe {
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        self.formats.borrow_mut().insert(key, f.clone());
        Some(f)
    }

    pub fn clear_cache(&self) {
        self.formats.borrow_mut().clear();
        self.layouts.borrow_mut().clear();
    }
}

/// An off-screen 32-bit DIB that backs a layered window.
pub struct Surface {
    hdc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    cap_w: i32,
    cap_h: i32,
    rt: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
}

impl Surface {
    pub fn new(g: &Gfx) -> Result<Self> {
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = g.d2d.CreateDCRenderTarget(&props)?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = rt.CreateSolidColorBrush(&Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            let hdc = CreateCompatibleDC(None);
            Ok(Self { hdc, bmp: HBITMAP::default(), old: HGDIOBJ::default(), cap_w: 0, cap_h: 0, rt, brush })
        }
    }

    fn ensure(&mut self, w: i32, h: i32) {
        if w <= self.cap_w && h <= self.cap_h {
            return;
        }
        // grow with headroom so small width changes don't reallocate
        let (nw, nh) = ((w + 64).max(self.cap_w), (h + 8).max(self.cap_h));
        unsafe {
            if !self.bmp.is_invalid() {
                SelectObject(self.hdc, self.old);
                let _ = DeleteObject(self.bmp.into());
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: nw,
                    biHeight: -nh,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            self.bmp = CreateDIBSection(Some(self.hdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
            self.old = SelectObject(self.hdc, self.bmp.into());
        }
        self.cap_w = nw;
        self.cap_h = nh;
    }

    /// Draw `w`x`h` physical pixels with `draw`, then push to the layered window at `pos`.
    /// `scale` converts DIPs to pixels (DPI / 96): drawing code works in DIPs.
    pub fn present(
        &mut self,
        g: &Gfx,
        hwnd: HWND,
        pos: POINT,
        w: i32,
        h: i32,
        scale: f32,
        alpha: u8,
        draw: impl FnOnce(&mut Painter),
    ) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.ensure(w, h);
        unsafe {
            let rc = RECT { left: 0, top: 0, right: w, bottom: h };
            if self.rt.BindDC(self.hdc, &rc).is_err() {
                return;
            }
            self.rt.SetDpi(96.0 * scale, 96.0 * scale);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            {
                let mut p = Painter { g, rt: &self.rt, brush: &self.brush };
                draw(&mut p);
            }
            if self.rt.EndDraw(None, None).is_err() {
                return;
            }
            let size = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, None, Some(&pos), Some(&size), Some(self.hdc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    /// Draw a small part of the window `dst` showed last (the rectangle `clip`, px) on this
    /// surface, copy it into `dst`'s picture, and show just that part. The drawing's origin is
    /// the clip's top left corner. Returns false when `dst` has no picture (draw it all instead).
    #[allow(clippy::too_many_arguments)]
    pub fn present_part(&mut self, g: &Gfx, dst: &Surface, hwnd: HWND, pos: POINT, w: i32, h: i32, scale: f32, clip: RECT, draw: impl FnOnce(&mut Painter)) -> bool {
        let (cw, ch) = (clip.right - clip.left, clip.bottom - clip.top);
        if dst.bmp.is_invalid() || w <= 0 || h <= 0 || w > dst.cap_w || h > dst.cap_h || cw <= 0 || ch <= 0 {
            return false;
        }
        self.ensure(cw, ch);
        unsafe {
            let rc = RECT { left: 0, top: 0, right: cw, bottom: ch };
            if self.rt.BindDC(self.hdc, &rc).is_err() {
                return false;
            }
            self.rt.SetDpi(96.0 * scale, 96.0 * scale);
            self.rt.BeginDraw();
            self.rt.Clear(Some(&Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
            {
                let mut p = Painter { g, rt: &self.rt, brush: &self.brush };
                draw(&mut p);
            }
            if self.rt.EndDraw(None, None).is_err() {
                return false;
            }
            if BitBlt(dst.hdc, clip.left, clip.top, cw, ch, Some(self.hdc), 0, 0, SRCCOPY).is_err() {
                return false;
            }
            let size = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: HDC::default(),
                pptDst: &pos,
                psize: &size,
                hdcSrc: dst.hdc,
                pptSrc: &src,
                crKey: COLORREF(0),
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &clip,
            };
            UpdateLayeredWindowIndirect(hwnd, &info).as_bool()
        }
    }

    /// A painter for measuring text only (never draws).
    pub fn measurer<'a>(&'a self, g: &'a Gfx) -> Painter<'a> {
        Painter { g, rt: &self.rt, brush: &self.brush }
    }

    /// Free the pixel buffer while the window is hidden; the next `present` makes a new one.
    pub fn release(&mut self) {
        unsafe {
            if !self.bmp.is_invalid() {
                SelectObject(self.hdc, self.old);
                let _ = DeleteObject(self.bmp.into());
                self.bmp = HBITMAP::default();
            }
        }
        self.cap_w = 0;
        self.cap_h = 0;
    }

    /// Change only the window's opacity (used for fade animations; no redraw).
    pub fn set_alpha(&self, hwnd: HWND, alpha: u8) {
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(hwnd, None, None, None, None, None, COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.bmp.is_invalid() {
                SelectObject(self.hdc, self.old);
                let _ = DeleteObject(self.bmp.into());
            }
            let _ = DeleteDC(self.hdc);
        }
    }
}

pub fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

pub struct Painter<'a> {
    pub g: &'a Gfx,
    rt: &'a ID2D1DCRenderTarget,
    brush: &'a ID2D1SolidColorBrush,
}

pub struct Font<'a> {
    pub family: &'a str,
    pub size: f32,
    pub weight: u32,
}

impl Painter<'_> {
    fn b(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&c) };
        self.brush
    }

    pub fn fill(&mut self, r: D2D_RECT_F, radius: f32, c: Color) {
        unsafe {
            if radius > 0.0 {
                let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
                self.rt.FillRoundedRectangle(&rr, self.b(c));
            } else {
                self.rt.FillRectangle(&r, self.b(c));
            }
        }
    }

    pub fn stroke(&mut self, r: D2D_RECT_F, radius: f32, c: Color, width: f32) {
        unsafe {
            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
            self.rt.DrawRoundedRectangle(&rr, self.b(c), width, None);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color, width: f32) {
        unsafe {
            self.rt.DrawLine(Vector2 { x: x0, y: y0 }, Vector2 { x: x1, y: y1 }, self.b(c), width, None);
        }
    }

    /// Text layouts are cached: labels, icons and most values repeat frame to frame,
    /// so shaping them again every second would be wasted work.
    fn layout(&self, text: &str, f: &Font) -> Option<(IDWriteTextLayout, f32, f32)> {
        let key = (text.to_string(), f.family.to_string(), (f.size * 10.0) as u32, f.weight);
        if let Some(v) = self.g.layouts.borrow().get(&key) {
            return Some(v.clone());
        }
        let fmt = self.g.format(f.family, f.size, f.weight)?;
        let w: Vec<u16> = text.encode_utf16().collect();
        let v = unsafe {
            let l = self.g.dw.CreateTextLayout(&w, &fmt, 4096.0, 512.0).ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).ok()?;
            (l, m.widthIncludingTrailingWhitespace, m.height)
        };
        let mut cache = self.g.layouts.borrow_mut();
        if cache.len() > 400 {
            cache.clear(); // simple bound: changing values keep adding new strings
        }
        cache.insert(key, v.clone());
        Some(v)
    }

    pub fn measure(&self, text: &str, f: &Font) -> (f32, f32) {
        self.layout(text, f).map_or((0.0, 0.0), |(_, w, h)| (w, h))
    }

    /// Draws text with its left edge at x, vertically centred on cy. Returns the width.
    pub fn text(&mut self, text: &str, f: &Font, x: f32, cy: f32, c: Color) -> f32 {
        let Some((l, w, h)) = self.layout(text, f) else { return 0.0 };
        unsafe {
            self.rt.DrawTextLayout(Vector2 { x: x, y: (cy - h / 2.0).round() }, &l, self.b(c), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        w
    }

    /// Right-aligned text ending at x.
    pub fn text_r(&mut self, text: &str, f: &Font, x: f32, cy: f32, c: Color) -> f32 {
        let (w, _) = self.measure(text, f);
        self.text(text, f, x - w, cy, c)
    }

    /// Draw a vector logo (see logo.rs) in a size x size box at (x, y). Returns false if unknown.
    pub fn logo(&mut self, name: &str, x: f32, y: f32, size: f32, c: Color) -> bool {
        let geo = {
            let mut cache = self.g.logos.borrow_mut();
            cache
                .entry(name.to_string())
                .or_insert_with(|| crate::logo::path_for(name).and_then(|d| crate::logo::build(&self.g.d2d, d)))
                .clone()
        };
        let Some(geo) = geo else { return false };
        unsafe {
            let mut old = windows_numerics::Matrix3x2::default();
            self.rt.GetTransform(&mut old);
            let k = size / 24.0;
            let t = windows_numerics::Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y };
            self.rt.SetTransform(&t);
            self.rt.FillGeometry(&geo, self.b(c), None);
            self.rt.SetTransform(&old);
        }
        true
    }

    /// The open-lines geometry of path `d` (cached).
    fn line_geo(&self, d: &'static str) -> Option<ID2D1PathGeometry> {
        let mut cache = self.g.shapes.borrow_mut();
        // own key: the same text can also be cached as a filled shape
        cache.entry(d.as_ptr() as usize | (1 << 63)).or_insert_with(|| crate::logo::build_lines(&self.g.d2d, d)).clone()
    }

    /// The point at fraction `t` (0..1) along the lines of path `d`, in icon units.
    pub fn point_on(&self, d: &'static str, t: f32) -> Option<(f32, f32)> {
        let geo = self.line_geo(d)?;
        unsafe {
            let len = geo.ComputeLength(None, 0.1).ok()?;
            let mut pt = Vector2::default();
            geo.ComputePointAtLength(len * t.clamp(0.0, 1.0), None, 0.1, Some(&mut pt), None).ok()?;
            Some((pt.x, pt.y))
        }
    }

    /// Stroke the lines of path `d` (a 24-unit icon drawn `size` px tall at x, y),
    /// with round ends; `width` is in icon units.
    pub fn lines(&mut self, d: &'static str, x: f32, y: f32, size: f32, c: Color, width: f32) {
        let Some(geo) = self.line_geo(d) else { return };
        let k = size / 24.0;
        unsafe {
            let mut old = windows_numerics::Matrix3x2::default();
            self.rt.GetTransform(&mut old);
            let m = windows_numerics::Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y };
            self.rt.SetTransform(&m);
            let style = self
                .g
                .d2d
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        lineJoin: D2D1_LINE_JOIN_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok();
            self.rt.DrawGeometry(&geo, self.b(c), width, style.as_ref());
            self.rt.SetTransform(&old);
        }
    }

    /// Fill one 24x24 icon shape (path data from icons.rs) in a size x size box at (x, y),
    /// shifted down by `dy` icon units, with a vertical gradient from `top` (at icon y g0)
    /// to `bot` (at g1), and an optional rim line (colour, width in icon units).
    #[allow(clippy::too_many_arguments)]
    pub fn shape(&mut self, d: &'static str, x: f32, y: f32, size: f32, dy: f32, top: Color, bot: Color, g: (f32, f32), rim: Option<(Color, f32)>) {
        let geo = {
            let mut cache = self.g.shapes.borrow_mut();
            cache.entry(d.as_ptr() as usize).or_insert_with(|| crate::logo::build(&self.g.d2d, d)).clone()
        };
        let Some(geo) = geo else { return };
        unsafe {
            let mut old = windows_numerics::Matrix3x2::default();
            self.rt.GetTransform(&mut old);
            let k = size / 24.0;
            let t = windows_numerics::Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y + dy * k };
            self.rt.SetTransform(&t);
            if top == bot {
                self.rt.FillGeometry(&geo, self.b(top), None);
            } else if let Some(gb) = self.grad(top, bot, g.0, g.1) {
                self.rt.FillGeometry(&geo, &gb, None);
            }
            if let Some((c, w)) = rim {
                self.rt.DrawGeometry(&geo, self.b(c), w, None);
            }
            self.rt.SetTransform(&old);
        }
    }

    /// Clip drawing to a rectangle until `pop_clip`.
    pub fn push_clip(&mut self, r: D2D_RECT_F) {
        unsafe { self.rt.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED) }
    }

    pub fn pop_clip(&mut self) {
        unsafe { self.rt.PopAxisAlignedClip() }
    }

    /// Rounded rectangle with a vertical gradient (top colour to bottom colour).
    pub fn fill_grad(&mut self, r: D2D_RECT_F, radius: f32, top: Color, bot: Color) {
        let Some(gb) = self.grad(top, bot, r.top, r.bottom) else { return };
        unsafe {
            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius };
            self.rt.FillRoundedRectangle(&rr, &gb);
        }
    }

    fn grad(&self, top: Color, bot: Color, y0: f32, y1: f32) -> Option<ID2D1LinearGradientBrush> {
        let stops = [D2D1_GRADIENT_STOP { position: 0.0, color: top }, D2D1_GRADIENT_STOP { position: 1.0, color: bot }];
        unsafe {
            let coll = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: 0.0, y: y0 }, endPoint: Vector2 { x: 0.0, y: y1 } };
            self.rt.CreateLinearGradientBrush(&props, None, &coll).ok()
        }
    }

    /// Area chart: line on top, soft gradient fill below.
    pub fn graph(&mut self, r: D2D_RECT_F, data: &[f32], max: f32, c: Color, line_w: f32) {
        if data.len() < 2 || max <= 0.0 {
            return;
        }
        let n = data.len();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let pt = |i: usize| {
            let v = (data[i] / max).clamp(0.0, 1.0);
            Vector2 { x: r.left + w * i as f32 / (n - 1) as f32, y: r.bottom - v * h }
        };
        unsafe {
            let Ok(geo) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(sink) = geo.Open() else { return };
            sink.BeginFigure(Vector2 { x: r.left, y: r.bottom }, D2D1_FIGURE_BEGIN_FILLED);
            for i in 0..n {
                sink.AddLine(pt(i));
            }
            sink.AddLine(Vector2 { x: r.right, y: r.bottom });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            let _ = sink.Close();

            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: Color { a: c.a * 0.38, ..c } },
                D2D1_GRADIENT_STOP { position: 1.0, color: Color { a: c.a * 0.03, ..c } },
            ];
            if let Ok(coll) = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { x: 0.0, y: r.top },
                    endPoint: Vector2 { x: 0.0, y: r.bottom },
                };
                if let Ok(gb) = self.rt.CreateLinearGradientBrush(&props, None, &coll) {
                    self.rt.FillGeometry(&geo, &gb, None);
                }
            }
            // top line
            let Ok(lg) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(ls) = lg.Open() else { return };
            ls.BeginFigure(pt(0), D2D1_FIGURE_BEGIN_HOLLOW);
            for i in 1..n {
                ls.AddLine(pt(i));
            }
            ls.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = ls.Close();
            self.rt.DrawGeometry(&lg, self.b(c), line_w, None);
        }
    }

    /// Horizontal progress bar.
    pub fn progress(&mut self, r: D2D_RECT_F, frac: f32, c: Color, track: Color) {
        let rad = (r.bottom - r.top) / 2.0;
        self.fill(r, rad, track);
        let f = frac.clamp(0.0, 1.0);
        if f > 0.0 {
            let w = ((r.right - r.left) * f).max(r.bottom - r.top);
            self.fill(rect(r.left, r.top, r.left + w, r.bottom), rad, c);
        }
    }

    /// Circular progress ring centred at (cx, cy).
    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, thick: f32, frac: f32, c: Color, track: Color) {
        unsafe {
            let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: radius, radiusY: radius };
            self.rt.DrawEllipse(&e, self.b(track), thick, None);
            let f = frac.clamp(0.0, 0.9999);
            if f <= 0.0 {
                return;
            }
            let a = f * std::f32::consts::TAU;
            let end = Vector2 { x: cx + radius * a.sin(), y: cy - radius * a.cos() };
            let Ok(geo) = self.g.d2d.CreatePathGeometry() else { return };
            let Ok(s) = geo.Open() else { return };
            s.BeginFigure(Vector2 { x: cx, y: cy - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
            s.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F { width: radius, height: radius },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if f > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            });
            s.EndFigure(D2D1_FIGURE_END_OPEN);
            let _ = s.Close();
            let style = self
                .g
                .d2d
                .CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )
                .ok();
            self.rt.DrawGeometry(&geo, self.b(c), thick, style.as_ref());
        }
    }
}
