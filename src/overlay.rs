//! Calque d'affichage a nous, redessine au rythme de l'ecran (et non a celui du jeu).
//! Le script depose des commandes de dessin ; un thread a part les affiche et les anime.
use crate::keys;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Positions en fractions de la fenetre du jeu, couleurs 0xRRGGBBAA.
#[derive(Clone, PartialEq)]
pub enum Draw {
    Rect { x: f32, y: f32, w: f32, h: f32, color: u32 },
    /// Barre de selection : glisse vers sa nouvelle place. `id` la reconnait d'une image a l'autre.
    Bar { id: usize, x: f32, y: f32, w: f32, h: f32, color: u32 },
    Text { text: String, x: f32, y: f32, size: f32, color: u32, align: i32 },
    /// Fleche ; (x, y) est son centre. `left` : pointe vers la gauche.
    Arrow { x: f32, y: f32, size: f32, color: u32, left: bool },
    /// Valeur reglable entre deux fleches, calee a droite sur `x`.
    Choice { text: String, x: f32, y: f32, size: f32, color: u32 },
}

static PENDING: Mutex<Vec<Draw>> = Mutex::new(Vec::new());
static SHOWN: Mutex<Option<(Vec<Draw>, Instant)>> = Mutex::new(None);
static THREAD: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
/// Couleur du curseur.
pub static CURSOR_COLOR: AtomicU32 = AtomicU32::new(0x4FD1C5FF);

pub fn push(command: Draw) {
    PENDING.lock().unwrap().push(command);
}

/// Fin d'une image du script : ce qui a ete depose devient visible.
pub fn publish() {
    let frame = std::mem::take(&mut *PENDING.lock().unwrap());
    *SHOWN.lock().unwrap() = Some((frame, Instant::now()));
}

pub fn start() {
    STOP.store(false, SeqCst);
    *THREAD.lock().unwrap() = Some(std::thread::spawn(|| unsafe { run() }));
}

/// A appeler avant de decharger la DLL.
pub fn stop() {
    STOP.store(true, SeqCst);
    if let Some(thread) = THREAD.lock().unwrap().take() {
        let _ = thread.join();
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Image en memoire (BGRA premultiplie) envoyee a une fenetre transparente.
struct Canvas {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    w: i32,
    h: i32,
    visible: bool,
}

unsafe fn dib(w: i32, h: i32) -> (HBITMAP, *mut u32) {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h; // de haut en bas
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    (bitmap, bits.cast())
}

impl Canvas {
    unsafe fn new(class: &[u16]) -> Self {
        let window = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        Self { window, dc: CreateCompatibleDC(null_mut()), bitmap: null_mut(), bits: null_mut(), w: 0, h: 0,
            visible: false }
    }

    unsafe fn resize(&mut self, w: i32, h: i32) -> bool {
        if w > self.w || h > self.h {
            let (w, h) = (w.max(self.w), h.max(self.h));
            let (bitmap, bits) = dib(w, h);
            if bitmap.is_null() {
                return false;
            }
            SelectObject(self.dc, bitmap);
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            (self.bitmap, self.bits, self.w, self.h) = (bitmap, bits, w, h);
        }
        std::ptr::write_bytes(self.bits, 0, (self.w * self.h) as usize);
        true
    }

    /// Melange une couleur sur un pixel ; `cover` de 0 a 1.
    unsafe fn blend(&mut self, x: i32, y: i32, color: u32, cover: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || cover <= 0.0 {
            return;
        }
        let a = ((color & 0xFF) as f32 * cover.min(1.0)) as u32;
        let pixel = self.bits.add((y * self.w + x) as usize);
        let under = *pixel;
        let mix = |over: u32, shift: u32| (over * a + ((under >> shift) & 0xFF) * (255 - a)) / 255;
        *pixel = (a + ((under >> 24) * (255 - a)) / 255) << 24
            | mix(color >> 24, 16) << 16
            | mix((color >> 16) & 0xFF, 8) << 8
            | mix((color >> 8) & 0xFF, 0);
    }

    /// Rectangle ; les petits (interrupteurs) sont arrondis.
    unsafe fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let radius = if h <= 28 && w <= 64 && w >= 8 { h.min(w) as f32 / 2.0 } else { 0.0 };
        for row in y.max(0)..(y + h).min(self.h) {
            for column in x.max(0)..(x + w).min(self.w) {
                let mut cover = 1.0;
                if radius > 0.0 {
                    let (px, py) = (column as f32 + 0.5 - x as f32, row as f32 + 0.5 - y as f32);
                    let dx = px - px.clamp(radius, w as f32 - radius);
                    let dy = py - py.clamp(radius, h as f32 - radius);
                    cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                }
                self.blend(column, row, color, cover);
            }
        }
    }

    /// Chevron lisse centre en (x, y).
    unsafe fn arrow(&mut self, x: f32, y: f32, size: f32, color: u32, left: bool) {
        let side = if left { -1.0 } else { 1.0 };
        let tip = (x + side * size * 0.28, y);
        let ends = [(x - side * size * 0.28, y - size * 0.5), (x - side * size * 0.28, y + size * 0.5)];
        let thick = (size * 0.11).max(0.9);
        for row in (y - size) as i32..=(y + size) as i32 {
            for column in (x - size) as i32..=(x + size) as i32 {
                let p = (column as f32 + 0.5, row as f32 + 0.5);
                let distance = ends.iter().map(|&end| {
                    let (vx, vy) = (tip.0 - end.0, tip.1 - end.1);
                    let t = (((p.0 - end.0) * vx + (p.1 - end.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                    (p.0 - end.0 - vx * t).hypot(p.1 - end.1 - vy * t)
                }).fold(f32::MAX, f32::min);
                self.blend(column, row, color, thick + 0.5 - distance);
            }
        }
    }

    unsafe fn present(&mut self, left: i32, top: i32, w: i32, h: i32) {
        let position = POINT { x: left, y: top };
        let size = SIZE { cx: w, cy: h };
        let origin = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        UpdateLayeredWindow(self.window, null_mut(), &position, &size, self.dc, &origin, 0, &blend, ULW_ALPHA);
        if !self.visible {
            ShowWindow(self.window, SW_SHOWNOACTIVATE);
            self.visible = true;
        }
    }

    unsafe fn hide(&mut self) {
        if self.visible {
            ShowWindow(self.window, SW_HIDE);
            self.visible = false;
        }
    }

    unsafe fn destroy(&mut self) {
        DestroyWindow(self.window);
        DeleteDC(self.dc);
        if !self.bitmap.is_null() {
            DeleteObject(self.bitmap);
        }
    }
}

/// Texte : GDI ecrit en blanc sur noir, on s'en sert comme pochoir.
struct Writer {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    fonts: Vec<(i32, HFONT)>,
}

const SCRATCH_W: i32 = 1600;
const SCRATCH_H: i32 = 96;

impl Writer {
    unsafe fn new() -> Self {
        let dc = CreateCompatibleDC(null_mut());
        let (bitmap, bits) = dib(SCRATCH_W, SCRATCH_H);
        SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0x00FF_FFFF);
        Self { dc, bitmap, bits, fonts: Vec::new() }
    }

    unsafe fn select(&mut self, height: i32) {
        let height = height.clamp(6, SCRATCH_H - 4);
        let font = match self.fonts.iter().find(|f| f.0 == height) {
            Some(f) => f.1,
            None => {
                let font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as _, 0, 0,
                    ANTIALIASED_QUALITY as _, 0, wide("Segoe UI").as_ptr());
                self.fonts.push((height, font));
                font
            }
        };
        SelectObject(self.dc, font);
    }

    unsafe fn width(&mut self, text: &str, height: i32) -> i32 {
        self.select(height);
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut size);
        size.cx
    }

    unsafe fn write(&mut self, canvas: &mut Canvas, text: &str, x: i32, y: i32, height: i32, color: u32) {
        let w = (self.width(text, height) + 4).min(SCRATCH_W);
        let h = (height + 4).min(SCRATCH_H);
        std::ptr::write_bytes(self.bits, 0, (SCRATCH_W * h) as usize);
        let text: Vec<u16> = text.encode_utf16().collect();
        TextOutW(self.dc, 0, 0, text.as_ptr(), text.len() as i32);
        GdiFlush();
        for row in 0..h {
            for column in 0..w {
                let ink = (*self.bits.add((row * SCRATCH_W + column) as usize) >> 8) & 0xFF;
                if ink > 0 {
                    canvas.blend(x + column, y + row, color, ink as f32 / 255.0);
                }
            }
        }
    }

    unsafe fn destroy(&mut self) {
        DeleteDC(self.dc);
        DeleteObject(self.bitmap);
        for font in &self.fonts {
            DeleteObject(font.1);
        }
    }
}

/// Dessine les commandes dans la fenetre `area` du jeu.
unsafe fn render(canvas: &mut Canvas, writer: &mut Writer, frame: &[Draw], bars: &[(usize, f32)], area: RECT)
    -> Option<(i32, i32, i32, i32)> {
    let (width, height) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
    let px = |v: f32| (v * width).round() as i32;
    let py = |v: f32| (v * height).round() as i32;
    let bar_y = |id: usize, y: f32| bars.iter().find(|b| b.0 == id).map_or(y, |b| b.1);

    // Zone utile : la fenetre n'est pas plus grande que le menu.
    let mut bounds = [i32::MAX, i32::MAX, 0, 0];
    let mut include = |x: i32, y: i32, w: i32, h: i32| {
        bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x + w), bounds[3].max(y + h)];
    };
    for command in frame {
        match command {
            Draw::Rect { x, y, w, h, .. } | Draw::Bar { x, y, w, h, .. } => include(px(*x), py(*y), px(*w), py(*h)),
            Draw::Text { text, x, y, size, align, .. } => {
                let w = writer.width(text, py(*size)) + 4;
                include(px(*x) - w * align / 2, py(*y), w, py(*size) + 4);
            }
            Draw::Arrow { x, y, size, .. } => {
                let s = py(*size);
                include(px(*x) - s, py(*y) - s, 2 * s, 2 * s);
            }
            Draw::Choice { text, x, y, size, .. } => {
                let w = writer.width(text, py(*size)) + 4 * py(*size);
                include(px(*x) - w, py(*y), w, py(*size) + 4);
            }
        }
    }
    let [left, top, right, bottom] = bounds;
    let (left, top) = (left.max(0), top.max(0));
    let (right, bottom) = (right.min(width as i32), bottom.min(height as i32));
    if right <= left || bottom <= top || !canvas.resize(right - left, bottom - top) {
        canvas.hide();
        return None;
    }

    for command in frame {
        match command {
            Draw::Rect { x, y, w, h, color } => {
                canvas.rect(px(*x) - left, py(*y) - top, px(*w).max(1), py(*h).max(1), *color)
            }
            Draw::Bar { id, x, y, w, h, color } => {
                canvas.rect(px(*x) - left, py(bar_y(*id, *y)) - top, px(*w).max(1), py(*h).max(1), *color)
            }
            Draw::Text { text, x, y, size, color, align } => {
                let start = px(*x) - writer.width(text, py(*size)) * align / 2;
                writer.write(canvas, text, start - left, py(*y) - top, py(*size), *color);
            }
            Draw::Arrow { x, y, size, color, left: pointing } => {
                canvas.arrow(x * width - left as f32, y * height - top as f32, size * height, *color, *pointing)
            }
            Draw::Choice { text, x, y, size, color } => {
                let tall = py(*size);
                let (end, middle) = (px(*x) - left, (py(*y) - top) as f32 + tall as f32 * 0.55);
                let arrow = tall as f32 * 0.6;
                canvas.arrow(end as f32 - arrow * 0.4, middle, arrow, *color, false);
                let start = end - tall - writer.width(text, tall);
                writer.write(canvas, text, start, py(*y) - top, tall, *color);
                canvas.arrow(start as f32 - tall as f32 * 0.6, middle, arrow, *color, true);
            }
        }
    }
    canvas.present(area.left + left, area.top + top, right - left, bottom - top);
    Some((left, top, right - left, bottom - top))
}

/// La zone de la fenetre du jeu, s'il est au premier plan.
unsafe fn game_area() -> Option<RECT> {
    let window = GetForegroundWindow();
    let mut pid = 0;
    GetWindowThreadProcessId(window, &mut pid);
    if pid != GetCurrentProcessId() {
        return None;
    }
    let mut rect: RECT = std::mem::zeroed();
    let mut origin = POINT { x: 0, y: 0 };
    GetClientRect(window, &mut rect);
    ClientToScreen(window, &mut origin);
    (rect.right > 0).then(|| RECT { left: origin.x, top: origin.y, right: origin.x + rect.right,
        bottom: origin.y + rect.bottom })
}

/// Fleche : bord noir puis remplissage.
unsafe fn paint_cursor(canvas: &mut Canvas, size: i32, scale: f32) {
    let color = CURSOR_COLOR.load(SeqCst);
    for (inset, paint) in [(0.0, 0x000000DD), (1.6, color)] {
        for row in 0..size {
            for column in 0..size {
                let (x, y) = ((column as f32 + 0.5) / scale, (row as f32 + 0.5) / scale);
                let margin = (x - 1.0).min((y * 0.72 + 1.0) - x).min(17.0 - y - x * 0.35);
                canvas.blend(column, row, paint, (margin - inset / scale) * scale + 0.5);
            }
        }
    }
}

unsafe fn cursor(canvas: &mut Canvas, area: RECT) {
    let height = (area.bottom - area.top) as f32;
    let scale = (height / 1080.0).max(0.7) * 1.3;
    let size = (22.0 * scale) as i32;
    if !canvas.resize(size, size) {
        return;
    }
    paint_cursor(canvas, size, scale);
    let (x, y) = keys::cursor();
    let width = (area.right - area.left) as f32;
    canvas.present(area.left + (x * width) as i32 - 1, area.top + (y * height) as i32 - 1, size, size);
}

unsafe extern "system" fn wndproc(window: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    DefWindowProcW(window, message, wp, lp)
}

unsafe fn run() {
    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let class = wide(&format!("ModMenuVICalque{}", wndproc as *const () as usize));
    let wc = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: GetModuleHandleW(null()),
        lpszClassName: class.as_ptr(),
        ..std::mem::zeroed()
    };
    RegisterClassW(&wc);
    let (mut menu, mut pointer) = (Canvas::new(&class), Canvas::new(&class));
    let mut writer = Writer::new();
    let mut bars: Vec<(usize, f32)> = Vec::new();
    let mut drawn: (Vec<Draw>, [i32; 4]) = (Vec::new(), [0; 4]);
    let mut last = Instant::now();
    let mut msg: MSG = std::mem::zeroed();

    while !STOP.load(SeqCst) {
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&msg);
        }
        let elapsed = last.elapsed().as_secs_f32();
        last = Instant::now();
        // Une image trop ancienne (jeu fige) n'est plus affichee.
        let frame = SHOWN.lock().unwrap().as_ref()
            .filter(|f| f.1.elapsed() < Duration::from_millis(500))
            .map(|f| f.0.clone())
            .unwrap_or_default();
        match game_area().filter(|_| !frame.is_empty() || keys::context_active()) {
            Some(area) => {
                // Les barres de selection glissent vers leur cible.
                let ease = 1.0 - (-elapsed * 22.0).exp();
                let mut moving = false;
                let mut next = Vec::new();
                for command in &frame {
                    if let Draw::Bar { id, y, .. } = command {
                        let from = bars.iter().find(|b| b.0 == *id).map_or(*y, |b| b.1);
                        let to = if (y - from).abs() < 0.0006 { *y } else { from + (y - from) * ease };
                        moving |= to != from;
                        next.push((*id, to));
                    }
                }
                bars = next;
                let place = [area.left, area.top, area.right, area.bottom];
                // On ne redessine que si quelque chose a change.
                if moving || !menu.visible || drawn.1 != place || drawn.0 != frame {
                    render(&mut menu, &mut writer, &frame, &bars, area);
                    drawn = (frame, place);
                }
                if keys::context_active() {
                    cursor(&mut pointer, area);
                } else {
                    pointer.hide();
                }
                // Attend l'image suivante de l'ecran.
                if DwmFlush() != 0 {
                    std::thread::sleep(Duration::from_millis(7));
                }
            }
            None => {
                menu.hide();
                pointer.hide();
                bars.clear();
                std::thread::sleep(Duration::from_millis(16));
            }
        }
    }
    menu.destroy();
    pointer.destroy();
    writer.destroy();
    UnregisterClassW(class.as_ptr(), GetModuleHandleW(null()));
}


/// Renders the menu outside the game, for the pictures of the README.
#[cfg(test)]
pub mod film {
    use super::*;

    const W: usize = 1920;
    const H: usize = 1080;

    pub fn take() -> Vec<Draw> {
        std::mem::take(&mut *PENDING.lock().unwrap())
    }

    pub struct Film {
        bars: Vec<(usize, f32)>,
        /// (x, y, width, height) of the part of the screen that is kept.
        crop: (usize, usize, usize, usize),
        pub frames: Vec<Vec<u8>>,
        canvas: Canvas,
        writer: Writer,
    }

    impl Film {
        pub fn new(crop: (usize, usize, usize, usize)) -> Self {
            unsafe {
                let canvas = Canvas { window: null_mut(), dc: CreateCompatibleDC(null_mut()), bitmap: null_mut(),
                    bits: null_mut(), w: 0, h: 0, visible: true };
                Self { bars: Vec::new(), crop, frames: Vec::new(), canvas, writer: Writer::new() }
            }
        }

        /// Adds one picture (RGB), selection bars easing as they do in game.
        pub fn shoot(&mut self, frame: &[Draw], cursor: Option<(f32, f32)>) {
            let mut next = Vec::new();
            for command in frame {
                if let Draw::Bar { id, y, .. } = command {
                    let from = self.bars.iter().find(|b| b.0 == *id).map_or(*y, |b| b.1);
                    next.push((*id, from + (y - from) * 0.55));
                }
            }
            self.bars = next;
            let (cx, cy, cw, ch) = self.crop;
            let mut picture = vec![0u8; cw * ch * 3];
            for y in 0..ch {
                for x in 0..cw {
                    // Plain dusk gradient: this is not game footage.
                    let v = (cy + y) as f32 / H as f32;
                    let u = (cx + x) as f32 / W as f32;
                    let p = &mut picture[(y * cw + x) * 3..][..3];
                    p.copy_from_slice(&[(46.0 + 90.0 * v) as u8, (62.0 + 30.0 * u) as u8, (104.0 - 20.0 * v) as u8]);
                }
            }
            let area = RECT { left: 0, top: 0, right: W as i32, bottom: H as i32 };
            unsafe {
                if let Some(at) = render(&mut self.canvas, &mut self.writer, frame, &self.bars, area) {
                    over(&mut picture, self.crop, &self.canvas, at);
                }
                if let Some((x, y)) = cursor {
                    let size = 29;
                    self.canvas.resize(size, size);
                    paint_cursor(&mut self.canvas, size, 1.3);
                    over(&mut picture, self.crop, &self.canvas,
                        ((x * W as f32) as i32, (y * H as f32) as i32, size, size));
                }
            }
            self.frames.push(picture);
        }

        pub fn png(&self, path: &std::path::Path) {
            let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
            let mut encoder = png::Encoder::new(file, self.crop.2 as u32, self.crop.3 as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.write_header().unwrap().write_image_data(self.frames.last().unwrap()).unwrap();
        }

        /// Animated GIF of every picture taken, `delay` in hundredths of a second.
        pub fn gif(&self, path: &std::path::Path, delay: u16) {
            let (w, h) = (self.crop.2 as u16, self.crop.3 as u16);
            let mut encoder = gif::Encoder::new(std::fs::File::create(path).unwrap(), w, h, &[]).unwrap();
            encoder.set_repeat(gif::Repeat::Infinite).unwrap();
            let mut last: Option<gif::Frame> = None;
            for picture in &self.frames {
                let mut frame = gif::Frame::from_rgb_speed(w, h, picture, 10);
                frame.delay = delay;
                // Identical pictures are merged into a longer pause.
                match last.as_mut() {
                    Some(l) if l.buffer == frame.buffer && l.palette == frame.palette => l.delay += delay,
                    _ => {
                        if let Some(l) = last.replace(frame) {
                            encoder.write_frame(&l).unwrap();
                        }
                    }
                }
            }
            if let Some(l) = last {
                encoder.write_frame(&l).unwrap();
            }
        }
    }

    unsafe fn over(picture: &mut [u8], crop: (usize, usize, usize, usize), canvas: &Canvas, at: (i32, i32, i32, i32)) {
        let (cx, cy, cw, ch) = crop;
        for row in 0..at.3 {
            for column in 0..at.2 {
                let (x, y) = ((at.0 + column) as isize - cx as isize, (at.1 + row) as isize - cy as isize);
                if x < 0 || y < 0 || x >= cw as isize || y >= ch as isize {
                    continue;
                }
                let p = *canvas.bits.add((row * canvas.w + column) as usize);
                let keep = 255 - (p >> 24);
                let target = &mut picture[(y as usize * cw + x as usize) * 3..][..3];
                for (channel, shift) in [16, 8, 0].into_iter().enumerate() {
                    target[channel] = (((p >> shift) & 0xFF) + target[channel] as u32 * keep / 255).min(255) as u8;
                }
            }
        }
    }
}
