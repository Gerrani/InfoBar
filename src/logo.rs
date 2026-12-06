//! Vector logos (Claude, OpenAI), drawn from their SVG path data, so they stay sharp
//! at any size and DPI. Paths are taken from the logos the official VS Code extensions ship.

use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows_numerics::Vector2;

/// Claude logo, 24x24 view box. Brand colour #D97757.
pub const CLAUDE: &str = "M4.709 15.955l4.72-2.647.08-.23-.08-.128H9.2l-.79-.048-2.698-.073-2.339-.097-2.266-.122-.571-.121L0 11.784l.055-.352.48-.321.686.06 1.52.103 2.278.158 1.652.097 2.449.255h.389l.055-.157-.134-.098-.103-.097-2.358-1.596-2.552-1.688-1.336-.972-.724-.491-.364-.462-.158-1.008.656-.722.881.06.225.061.893.686 1.908 1.476 2.491 1.833.365.304.145-.103.019-.073-.164-.274-1.355-2.446-1.446-2.49-.644-1.032-.17-.619a2.97 2.97 0 01-.104-.729L6.283.134 6.696 0l.996.134.42.364.62 1.414 1.002 2.229 1.555 3.03.456.898.243.832.091.255h.158V9.01l.128-1.706.237-2.095.23-2.695.08-.76.376-.91.747-.492.584.28.48.685-.067.444-.286 1.851-.559 2.903-.364 1.942h.212l.243-.242.985-1.306 1.652-2.064.73-.82.85-.904.547-.431h1.033l.76 1.129-.34 1.166-1.064 1.347-.881 1.142-1.264 1.7-.79 1.36.073.11.188-.02 2.856-.606 1.543-.28 1.841-.315.833.388.091.395-.328.807-1.969.486-2.309.462-3.439.813-.042.03.049.061 1.549.146.662.036h1.622l3.02.225.79.522.474.638-.079.485-1.215.62-1.64-.389-3.829-.91-1.312-.329h-.182v.11l1.093 1.068 2.006 1.81 2.509 2.33.127.578-.322.455-.34-.049-2.205-1.657-.851-.747-1.926-1.62h-.128v.17l.444.649 2.345 3.521.122 1.08-.17.353-.608.213-.668-.122-1.374-1.925-1.415-2.167-1.143-1.943-.14.08-.674 7.254-.316.37-.729.28-.607-.461-.322-.747.322-1.476.389-1.924.315-1.53.286-1.9.17-.632-.012-.042-.14.018-1.434 1.967-2.18 2.945-1.726 1.845-.414.164-.717-.37.067-.662.401-.589 2.388-3.036 1.44-1.882.93-1.086-.006-.158h-.055L4.132 18.56l-1.13.146-.487-.456.061-.746.231-.243 1.908-1.312-.006.006z";

/// OpenAI logo, 24x24 view box.
pub const OPENAI: &str = "M9.20509 8.76514V6.50548C9.20509 6.31517 9.27649 6.17237 9.44293 6.07733L13.9861 3.46091C14.6046 3.10416 15.342 2.93772 16.103 2.93772C18.9573 2.93772 20.7651 5.14986 20.7651 7.50457C20.7651 7.67101 20.7651 7.86132 20.7412 8.05164L16.0316 5.29243C15.7462 5.12599 15.4607 5.12599 15.1753 5.29243L9.20509 8.76514ZM19.8136 17.566V12.1665C19.8136 11.8334 19.6708 11.5955 19.3854 11.4291L13.4152 7.95637L15.3656 6.83836C15.5321 6.74332 15.6749 6.74332 15.8413 6.83836L20.3845 9.45477C21.6928 10.216 22.5728 11.8334 22.5728 13.4032C22.5728 15.2108 21.5025 16.8759 19.8136 17.5657V17.566ZM7.80173 12.8088L5.8513 11.6671C5.68486 11.5721 5.61346 11.4293 5.61346 11.239V6.00616C5.61346 3.46114 7.56389 1.53436 10.2042 1.53436C11.2033 1.53436 12.1307 1.86746 12.9159 2.46205L8.2301 5.17374C7.94475 5.34018 7.80196 5.57801 7.80196 5.91112V12.809L7.80173 12.8088ZM12 15.2349L9.20509 13.6651V10.3352L12 8.76537L14.7947 10.3352V13.6651L12 15.2349ZM13.7958 22.4659C12.7967 22.4659 11.8693 22.1328 11.0841 21.5382L15.7699 18.8265C16.0553 18.6601 16.198 18.4223 16.198 18.0892V11.1912L18.1723 12.3329C18.3388 12.4279 18.4102 12.5707 18.4102 12.7611V17.9939C18.4102 20.5389 16.4359 22.4657 13.7958 22.4657V22.4659ZM8.15848 17.1617L3.61528 14.5453C2.30696 13.784 1.42701 12.1667 1.42701 10.5969C1.42701 8.76537 2.52115 7.12417 4.20987 6.43431V11.8575C4.20987 12.1906 4.35266 12.4284 4.63802 12.5948L10.5846 16.0437L8.63415 17.1617C8.46771 17.2567 8.32492 17.2567 8.15848 17.1617ZM7.897 21.0626C5.20919 21.0626 3.23488 19.0407 3.23488 16.5432C3.23488 16.3529 3.25875 16.1626 3.2824 15.9723L7.96817 18.684C8.25352 18.8504 8.53911 18.8504 8.82447 18.684L14.7947 15.2351V17.4948C14.7947 17.6851 14.7233 17.8279 14.5568 17.9229L10.0136 20.5394C9.39518 20.8961 8.6578 21.0626 7.89677 21.0626H7.897ZM13.7958 23.8929C16.6739 23.8929 19.0762 21.8475 19.6235 19.1358C22.2874 18.4459 24 15.9484 24 13.4034C24 11.7383 23.2865 10.121 22.002 8.95546C22.121 8.45591 22.1924 7.95637 22.1924 7.45705C22.1924 4.05573 19.4331 1.51048 16.2458 1.51048C15.6037 1.51048 14.9852 1.60553 14.3668 1.81971C13.2963 0.773101 11.8215 0.107117 10.2042 0.107117C7.32606 0.107117 4.92383 2.15259 4.37653 4.86428C1.7126 5.55414 0 8.05164 0 10.5967C0 12.2617 0.713506 13.8791 1.99795 15.0446C1.87904 15.5441 1.80764 16.0437 1.80764 16.543C1.80764 19.9443 4.56685 22.4896 7.75421 22.4896C8.39632 22.4896 9.01478 22.3945 9.63324 22.1803C10.7035 23.2269 12.1783 23.8929 13.7958 23.8929Z";

/// Memory (RAM) module: a board with three chips, a notch and contact pins. 24x24.
pub const RAM: &str = "M2 6H22V16H2Z M3.5 7.5V14.5H20.5V7.5Z M5 9.25H8.75V12.75H5Z M10.25 9.25H13.75V12.75H10.25Z M15.25 9.25H19V12.75H15.25Z M3.5 16V19H4.6V16Z M5.5 16V19H6.6V16Z M7.5 16V19H8.6V16Z M9.5 16V19H10.6V16Z M13.4 16V19H14.5V16Z M15.4 16V19H16.5V16Z M17.4 16V19H18.5V16Z M19.4 16V19H20.5V16Z";

pub fn path_for(name: &str) -> Option<&'static str> {
    match name {
        "claude" | "anthropic" => Some(CLAUDE),
        "openai" | "codex" | "chatgpt" => Some(OPENAI),
        "ram" | "memory" => Some(RAM),
        _ => None,
    }
}

/// Default colour for a logo when the item sets none (None = use the text colour).
pub fn brand_color(name: &str) -> Option<D2D1_COLOR_F> {
    match name {
        "claude" | "anthropic" => Some(crate::util::rgba(0xD9, 0x77, 0x57, 1.0)),
        _ => None,
    }
}

/// Tiny SVG path-data reader: M L H V C S Q T A Z, absolute and relative.
struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() && c != b'e' && c != b'E' {
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }
    fn has_number(&mut self) -> bool {
        self.skip();
        self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }
    fn num(&mut self) -> Option<f32> {
        self.skip();
        let st = self.i;
        if matches!(self.s.get(self.i), Some(b'-' | b'+')) {
            self.i += 1;
        }
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !dot {
                dot = true;
                self.i += 1;
            } else if (c == b'e' || c == b'E') && self.i > st {
                self.i += 1;
                if matches!(self.s.get(self.i), Some(b'-' | b'+')) {
                    self.i += 1;
                }
            } else {
                break;
            }
        }
        std::str::from_utf8(&self.s[st..self.i]).ok()?.parse().ok()
    }
    /// Arc flags are single digits and may be packed ("01").
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        Some(c == b'1')
    }
}

pub fn build(factory: &ID2D1Factory, d: &str) -> Option<ID2D1PathGeometry> {
    build_with(factory, d, false)
}

/// Lines to stroke, not shapes to fill: figures stay open unless the path closes them with Z.
pub fn build_lines(factory: &ID2D1Factory, d: &str) -> Option<ID2D1PathGeometry> {
    build_with(factory, d, true)
}

fn build_with(factory: &ID2D1Factory, d: &str, lines: bool) -> Option<ID2D1PathGeometry> {
    let (begin, end) = if lines { (D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN) } else { (D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED) };
    unsafe {
        let geo = factory.CreatePathGeometry().ok()?;
        let sink = geo.Open().ok()?;
        sink.SetFillMode(D2D1_FILL_MODE_WINDING); // SVG default fill-rule: nonzero
        let mut lx = Lexer { s: d.as_bytes(), i: 0 };
        let (mut cx, mut cy) = (0f32, 0f32);
        let (mut sx, mut sy) = (0f32, 0f32);
        let mut last_ctrl: Option<(f32, f32)> = None;
        let mut open = false;
        let mut cmd = b'M';
        let v = |x: f32, y: f32| Vector2 { x, y };
        loop {
            if let Some(c) = lx.command() {
                cmd = c;
            } else if !lx.has_number() {
                break;
            }
            let rel = cmd.is_ascii_lowercase();
            let (ox, oy) = if rel { (cx, cy) } else { (0.0, 0.0) };
            match cmd.to_ascii_uppercase() {
                b'M' => {
                    let (x, y) = (lx.num()? + ox, lx.num()? + oy);
                    if open {
                        sink.EndFigure(end);
                    }
                    sink.BeginFigure(v(x, y), begin);
                    open = true;
                    (cx, cy, sx, sy) = (x, y, x, y);
                    cmd = if rel { b'l' } else { b'L' }; // extra pairs are line-tos
                    last_ctrl = None;
                }
                b'L' => {
                    let (x, y) = (lx.num()? + ox, lx.num()? + oy);
                    sink.AddLine(v(x, y));
                    (cx, cy) = (x, y);
                    last_ctrl = None;
                }
                b'H' => {
                    cx = lx.num()? + ox;
                    sink.AddLine(v(cx, cy));
                    last_ctrl = None;
                }
                b'V' => {
                    cy = lx.num()? + oy;
                    sink.AddLine(v(cx, cy));
                    last_ctrl = None;
                }
                b'C' | b'S' => {
                    let (x1, y1) = if cmd.to_ascii_uppercase() == b'C' {
                        (lx.num()? + ox, lx.num()? + oy)
                    } else {
                        last_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    };
                    let (x2, y2) = (lx.num()? + ox, lx.num()? + oy);
                    let (x, y) = (lx.num()? + ox, lx.num()? + oy);
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(x1, y1), point2: v(x2, y2), point3: v(x, y) });
                    last_ctrl = Some((x2, y2));
                    (cx, cy) = (x, y);
                }
                b'Q' | b'T' => {
                    let (x1, y1) = if cmd.to_ascii_uppercase() == b'Q' {
                        (lx.num()? + ox, lx.num()? + oy)
                    } else {
                        last_ctrl.map_or((cx, cy), |(px, py)| (2.0 * cx - px, 2.0 * cy - py))
                    };
                    let (x, y) = (lx.num()? + ox, lx.num()? + oy);
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(x1, y1), point2: v(x, y) });
                    last_ctrl = Some((x1, y1));
                    (cx, cy) = (x, y);
                }
                b'A' => {
                    let (rx, ry, rot) = (lx.num()?, lx.num()?, lx.num()?);
                    let (large, sweep) = (lx.flag()?, lx.flag()?);
                    let (x, y) = (lx.num()? + ox, lx.num()? + oy);
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: v(x, y),
                        size: D2D_SIZE_F { width: rx.abs(), height: ry.abs() },
                        rotationAngle: rot,
                        sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    });
                    (cx, cy) = (x, y);
                    last_ctrl = None;
                }
                b'Z' => {
                    if open {
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        open = false;
                    }
                    (cx, cy) = (sx, sy);
                    last_ctrl = None;
                    // a number right after Z starts an implicit line-to; rare, ignore
                    if lx.has_number() && lx.command().is_none() {
                        break;
                    }
                }
                _ => break,
            }
        }
        if open {
            sink.EndFigure(end);
        }
        sink.Close().ok()?;
        Some(geo)
    }
}
