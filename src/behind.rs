//! O que está na tela atrás do anel, para o vidro entortar. Só enquanto o Ditto ouve, só aquele pedaço, e só na memória:
//! cada imagem apaga a anterior, e a última some quando o ditado termina.
use crate::i18n as t;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::sync::Condvar;
#[cfg(windows)]
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows_sys::Win32::Foundation::HWND;
#[cfg(windows)]
use windows_sys::Win32::Graphics::Gdi::*;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};

/// O que fica atrás das letras, para elas se lerem em cima de qualquer coisa.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Back {
    Black,
    Glass,
    Shadow,
}

/// Cada fundo, com o nome dele no arquivo das configurações e na tela.
#[cfg(windows)]
pub const BACKS: [(Back, &str, t::Label); 3] = [(Back::Black, "preto", t::BLACK), (Back::Glass, "vidro", t::GLASS), (Back::Shadow, "sombra", t::SHADOW)];

#[cfg(unix)]
pub const BACKS: [(Back, &str, t::Label); 2] = [(Back::Black, "preto", t::BLACK), (Back::Shadow, "sombra", t::SHADOW)];

/// O que a pessoa escolhe do fundo do texto; as medidas do vidro vão de 0 a 1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Glass {
    pub back: Back,
    pub around: bool, // o vidro também atrás da animação, e não só do texto
    pub over: bool, // o texto sobe para a frente do que desce do alto da tela, em vez de ficar embaixo
    pub blur: f32,
    pub bend: f32,
    pub tint: f32,
}

impl Default for Glass {
    fn default() -> Self {
        Glass { back: if cfg!(windows) { Back::Glass } else { Back::Black }, around: false, over: false, blur: 0.15, bend: 0.5, tint: 0.8 }
    }
}

pub struct Shot {
    pub size: [usize; 2],
    pub pixels: Vec<u8>, // azul, verde, vermelho e um byte sem uso, de cima para baixo
    pub serial: u64,
}

impl Shot {
    pub fn new(size: [usize; 2], pixels: Vec<u8>) -> Shot {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        Shot { size, pixels, serial: SERIAL.fetch_add(1, Relaxed) }
    }

    /// Quão claro é este pedaço, de 0 a 1.
    pub fn light(&self, [x, y, w, h]: [f32; 4]) -> f32 {
        let (mut sum, mut n) = (0.0, 0.0);
        for j in 0..10 {
            for i in 0..30 {
                let (px, py) = (x + w * (i as f32 + 0.5) / 30.0, y + h * (j as f32 + 0.5) / 10.0);
                if px < 0.0 || py < 0.0 || px as usize >= self.size[0] || py as usize >= self.size[1] {
                    continue;
                }
                let at = (py as usize * self.size[0] + px as usize) * 4;
                let [b, g, r] = [0, 1, 2].map(|k| self.pixels[at + k] as f32 / 255.0);
                sum += 0.114 * b + 0.587 * g + 0.299 * r;
                n += 1.0;
            }
        }
        if n > 0.0 { sum / n } else { 0.0 }
    }
}

pub type Seen = Arc<Mutex<Option<Shot>>>;

/// Tira a janela das fotos da tela: sem isto o vidro mostraria a si mesmo. Falso se este Windows não sabe fazer.
#[cfg(windows)]
pub fn leave_out(hwnd: isize, on: bool) -> bool {
    // SAFETY: janela deste processo.
    unsafe { SetWindowDisplayAffinity(hwnd as HWND, if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0 }
}

#[cfg(windows)]
type Wish = Arc<(Mutex<Option<([i32; 4], Instant)>>, Condvar)>;

/// Uns 30 retratos por segundo, numa thread que dorme quando ninguém pede.
#[cfg_attr(unix, derive(Default))]
pub struct Behind {
    #[cfg(windows)]
    wish: Wish,
    pub seen: Seen,
}

#[cfg(windows)]
impl Default for Behind {
    fn default() -> Self {
        let b = Behind { wish: Default::default(), seen: Default::default() };
        let (wish, seen) = (b.wish.clone(), b.seen.clone());
        std::thread::spawn(move || watch(&wish, &seen));
        b
    }
}

#[cfg(windows)]
impl Behind {
    /// Chamado a cada quadro com o pedaço da tela: esquerda, alto, largura e altura.
    pub fn ask(&self, area: [i32; 4]) {
        *self.wish.0.lock().unwrap() = Some((area, Instant::now()));
        self.wish.1.notify_one();
    }
    pub fn rest(&self) {
        *self.wish.0.lock().unwrap() = None;
        *self.seen.lock().unwrap() = None;
    }
}

#[cfg(windows)]
fn watch(wish: &Wish, seen: &Seen) {
    let mut lens = None;
    loop {
        let area = {
            let mut w = wish.0.lock().unwrap();
            while w.is_none() {
                lens = None;
                w = wish.1.wait(w).unwrap();
            }
            let (area, when) = w.unwrap();
            if when.elapsed() > Duration::from_millis(500) {
                *w = None; // ninguém desenha mais
                *seen.lock().unwrap() = None;
                continue;
            }
            area
        };
        let began = Instant::now();
        if lens.as_ref().is_none_or(|l: &Lens| l.size != [area[2], area[3]]) {
            lens = Lens::new([area[2], area[3]]);
        }
        let shot = lens.as_ref().and_then(|l| l.shoot(area[0], area[1]));
        {
            // terminou enquanto tirava? então este também não fica
            let w = wish.0.lock().unwrap();
            if w.is_some() && shot.is_some() {
                *seen.lock().unwrap() = shot;
            }
        }
        std::thread::sleep(Duration::from_millis(33).saturating_sub(began.elapsed()).max(Duration::from_millis(5)));
    }
}

#[cfg(windows)]
struct Lens {
    size: [i32; 2],
    dc: HDC,
    map: HBITMAP,
    old: HGDIOBJ,
    bits: *const u8,
}

#[cfg(windows)]
impl Lens {
    fn new(size: [i32; 2]) -> Option<Lens> {
        if size[0] <= 0 || size[1] <= 0 {
            return None;
        }
        // SAFETY: `info` e `bits` vivem durante as chamadas; o que foi criado é solto no `drop`.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size[0], biHeight: -size[1], biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let map = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if map.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            Some(Lens { size, dc, map, old: SelectObject(dc, map), bits: bits.cast() })
        }
    }

    fn shoot(&self, x: i32, y: i32) -> Option<Shot> {
        let [w, h] = self.size;
        // SAFETY: `bits` tem w × h × 4 bytes enquanto o `Lens` existe, e o GDI já terminou de escrever depois do `GdiFlush`.
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let ok = BitBlt(self.dc, 0, 0, w, h, screen, x, y, SRCCOPY);
            ReleaseDC(std::ptr::null_mut(), screen);
            GdiFlush();
            (ok != 0).then(|| Shot::new([w as usize, h as usize], std::slice::from_raw_parts(self.bits, (w * h * 4) as usize).to_vec()))
        }
    }
}

#[cfg(windows)]
impl Drop for Lens {
    fn drop(&mut self) {
        // SAFETY: são os objetos criados em `new`, soltos uma vez só.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.map);
            DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claridade() {
        // metade de cima preta, a de baixo branca
        let px: Vec<u8> = (0..40 * 40).flat_map(|i| [if i < 800 { 0 } else { 255 }; 4]).collect();
        let s = Shot::new([40, 40], px);
        assert!(s.light([0.0, 0.0, 40.0, 20.0]) < 0.01 && s.light([0.0, 20.0, 40.0, 20.0]) > 0.99);
        assert!((s.light([0.0, 0.0, 40.0, 40.0]) - 0.5).abs() < 0.06);
        assert_eq!(s.light([-90.0, -90.0, 10.0, 10.0]), 0.0);
    }
}
