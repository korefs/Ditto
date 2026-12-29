//! O ícone perto do relógio. Com ele, minimizar tira a janela da barra de tarefas; clicar nele traz de volta.
use crate::i18n as t;
use crate::hold::LISTENS;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLICKED: u32 = WM_APP + 1;
const SYNC: u32 = WM_APP + 2;
const OPEN: usize = 1;
const PAUSE: usize = 2;
const QUIT: usize = 3;

static WANTED: AtomicBool = AtomicBool::new(false);
static TOGGLE: AtomicBool = AtomicBool::new(false);

pub fn take_toggle() -> bool {
    TOGGLE.swap(false, SeqCst)
}
/// Verdadeiro depois de t::QUIT.get(): aí fechar é fechar mesmo.
static LEAVING: AtomicBool = AtomicBool::new(false);
static PLACED: AtomicBool = AtomicBool::new(false);
static MAIN: AtomicIsize = AtomicIsize::new(0);
static OWN: AtomicIsize = AtomicIsize::new(0);
/// A mensagem que o Explorer manda quando a barra de tarefas nasce de novo, sem os ícones que tinha.
static REBORN: OnceLock<u32> = OnceLock::new();
static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// `main`: a janela que o ícone mostra. `wake` é chamado quando algo muda por aqui.
pub fn watch(main: isize, on: bool, wake: impl Fn() + Send + Sync + 'static) {
    MAIN.store(main, SeqCst);
    WANTED.store(on, SeqCst);
    let _ = WAKE.set(Box::new(wake));
    std::thread::spawn(run);
}

/// Liga, desliga ou só atualiza o que o ícone diz.
pub fn set(on: bool) {
    WANTED.store(on, SeqCst);
    sync();
}

pub fn sync() {
    let w = OWN.load(SeqCst);
    if w != 0 {
        // SAFETY: mensagem sem ponteiros.
        unsafe { PostMessageW(w as HWND, SYNC, 0, 0) };
    }
}

/// O ícone está lá? Sem ele, esconder a janela a deixaria sem volta.
pub fn placed() -> bool {
    PLACED.load(SeqCst)
}

/// Fechar a janela `h` agora só a manda para a bandeja? Já escondida, quem pede para fechar é o Windows ou outro programa, e aí ela fecha.
pub fn keeps(h: isize) -> bool {
    placed() && !LEAVING.load(SeqCst) && !hidden(h)
}

/// Ao fechar o programa: sem isto, o ícone fica lá até o mouse passar por cima.
pub fn remove() {
    if PLACED.swap(false, SeqCst) {
        // SAFETY: a estrutura vive durante a chamada.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data(OWN.load(SeqCst) as HWND)) };
    }
}

pub fn iconic(h: isize) -> bool {
    // SAFETY: só consulta.
    unsafe { IsIconic(h as HWND) != 0 }
}

pub fn hidden(h: isize) -> bool {
    // SAFETY: só consulta.
    unsafe { IsWindowVisible(h as HWND) == 0 }
}

/// Com o manto, o Windows trata a janela como visível, mas ela não aparece.
pub fn cloak(h: isize, on: bool) {
    let on = on as i32;
    // SAFETY: o valor vive durante a chamada.
    unsafe { DwmSetWindowAttribute(h as HWND, DWMWA_CLOAK as u32, (&raw const on).cast(), 4) };
}

/// Tira a janela da tela e da barra de tarefas. Escondida ela não fica "minimizada": assim o tamanho e o lugar guardados são os de verdade.
pub fn hide(h: isize) {
    // SAFETY: janela deste programa.
    unsafe {
        if iconic(h) {
            cloak(h, true); // para não piscar enquanto volta ao tamanho
            ShowWindow(h as HWND, SW_SHOWNOACTIVATE);
        }
        ShowWindow(h as HWND, SW_HIDE);
    }
    cloak(h, false);
}

/// Mostra a janela, esteja ela escondida, minimizada ou atrás de outra.
pub fn front(h: isize) {
    let h = h as HWND;
    // SAFETY: vale também para a janela de outra cópia do programa.
    unsafe {
        let quiet = cfg!(feature = "teste"); // um teste não rouba o teclado de ninguém
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else if quiet { SW_SHOWNA } else { SW_SHOW });
        if !quiet {
            SetForegroundWindow(h);
        }
    }
}

fn run() {
    // SAFETY: a classe e a janela são desta thread, que cuida das mensagens dela até o fim.
    unsafe {
        let class = wide("DittoBandeja");
        let module = GetModuleHandleW(std::ptr::null());
        let _ = REBORN.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let c = WNDCLASSW { lpfnWndProc: Some(answer), hInstance: module, lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
        // uma janela comum, nunca mostrada: as que só recebem mensagens não ouvem o TaskbarCreated
        let w = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), module, std::ptr::null());
        if w.is_null() {
            return;
        }
        OWN.store(w as isize, SeqCst);
        place(w);
        let mut m = std::mem::zeroed();
        while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&m);
        }
    }
}

fn data(w: HWND) -> NOTIFYICONDATAW {
    // SAFETY: a estrutura vale zerada.
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = w;
    d.uID = 1;
    d
}

/// Deixa o ícone como deve estar agora.
fn place(w: HWND) {
    if !WANTED.load(SeqCst) {
        remove();
        return;
    }
    static ICON: AtomicIsize = AtomicIsize::new(0);
    // SAFETY: o ícone 1 é o do próprio .exe, e vale até o programa fechar.
    unsafe {
        if ICON.load(SeqCst) == 0 {
            let (x, y) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
            ICON.store(LoadImageW(GetModuleHandleW(std::ptr::null()), 1 as _, IMAGE_ICON, x, y, 0) as isize, SeqCst);
        }
        let mut d = data(w);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        d.uCallbackMessage = CLICKED;
        d.hIcon = ICON.load(SeqCst) as _;
        let tip = if LISTENS.load(SeqCst) { t::TRAY_LISTENING.get() } else { t::TRAY_PAUSED.get() };
        let tip = tip.replace("Ditto", crate::profile::CURRENT.name());
        for (to, from) in d.szTip.iter_mut().zip(wide(&tip)) {
            *to = from;
        }
        if cfg!(feature = "teste") {
            d.uFlags |= NIF_STATE;
            (d.dwState, d.dwStateMask) = (NIS_HIDDEN, NIS_HIDDEN);
        }
        let there = PLACED.load(SeqCst) && Shell_NotifyIconW(NIM_MODIFY, &d) != 0 || Shell_NotifyIconW(NIM_ADD, &d) != 0;
        if there != PLACED.swap(there, SeqCst) {
            wake();
        }
        // logo que o Windows liga, a barra pode ainda não existir
        if there {
            KillTimer(w, 1);
        } else {
            SetTimer(w, 1, 2000, None);
        }
    }
}

fn wake() {
    if let Some(f) = WAKE.get() {
        f();
    }
}

fn act(what: usize) {
    let main = MAIN.load(SeqCst);
    match what {
        OPEN => front(main),
        PAUSE => {
            TOGGLE.fetch_xor(true, SeqCst);
        }
        QUIT => {
            LEAVING.store(true, SeqCst);
            // SAFETY: mensagem sem ponteiros; a janela fecha pelo caminho de sempre, guardando tudo.
            unsafe { PostMessageW(main as HWND, WM_CLOSE, 0, 0) };
        }
        _ => return,
    }
    wake();
}

fn menu(w: HWND) {
    // SAFETY: o menu nasce e morre aqui.
    unsafe {
        let m = CreatePopupMenu();
        let pause = if LISTENS.load(SeqCst) { t::PAUSE.get() } else { t::RESUME.get() };
        let open = t::OPEN_DITTO.get().replace("Ditto", crate::profile::CURRENT.name());
        for (id, name) in [(OPEN, open.as_str()), (PAUSE, pause), (0, ""), (QUIT, t::QUIT.get())] {
            AppendMenuW(m, if id == 0 { MF_SEPARATOR } else { MF_STRING }, id, wide(name).as_ptr());
        }
        SetMenuDefaultItem(m, OPEN as u32, 0);
        let mut p = std::mem::zeroed();
        GetCursorPos(&mut p);
        SetForegroundWindow(w); // sem isto, clicar fora não fecha o menu
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, w, std::ptr::null());
        PostMessageW(w, WM_NULL, 0, 0);
        DestroyMenu(m);
        act(picked as usize);
    }
}

unsafe extern "system" fn answer(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    match m {
        CLICKED => match b as u32 {
            WM_LBUTTONUP => act(OPEN),
            WM_RBUTTONUP => menu(w),
            _ => {}
        },
        WM_COMMAND => act(a),
        SYNC | WM_TIMER => place(w),
        _ if REBORN.get() == Some(&m) => {
            PLACED.store(false, SeqCst);
            place(w);
        }
        // SAFETY: os mesmos argumentos que o Windows mandou.
        _ => return unsafe { DefWindowProcW(w, m, a, b) },
    }
    0
}
