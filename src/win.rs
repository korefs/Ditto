//! O que precisa falar direto com o Windows: digitar no programa ativo e não roubar o foco dele.
use crate::i18n as t;
use crate::library::When;
use crate::profile::{CURRENT, Profile};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::{Relaxed, SeqCst}};
use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::Foundation::{RECT, CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HWND, LPARAM, LRESULT, SYSTEMTIME, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// O nome por dentro do Windows. Outro programa conhecido, de área de transferência, também se chama Ditto: este não se mistura com o dele.
pub const ID: &str = CURRENT.id();
/// Com este argumento a janela abre minimizada: é assim que o Windows abre o programa ao iniciar a sessão.
pub const MINIMIZED: &str = "--minimizado";
/// O nome que o programa tinha antes.
const OLD: &str = "TinyASR Ditado";

fn window(title: &str) -> HWND {
    // SAFETY: textos terminados em zero. A classe é a das janelas do winit.
    unsafe { FindWindowW(wide("Window Class").as_ptr(), wide(title).as_ptr()) }
}

/// Falso se já existe uma janela aberta: nesse caso ela é mostrada. Se a aberta é da versão com o nome antigo, ela fecha e esta fica no lugar.
pub fn only_instance(title: &str) -> bool {
    let instance = ShortcutLease::named(&format!("{ID}-instance"));
    let existing = window(title);
    if !existing.is_null() && (instance.is_none() || CURRENT == Profile::Stable) {
        crate::tray::front(existing as isize);
        return false;
    }
    let Some(instance) = instance else { return false };
    let old = window(OLD);
    if CURRENT == Profile::Stable && !old.is_null() {
        unsafe { PostMessageW(old, WM_CLOSE, 0, 0) };
        for _ in 0..50 {
            if window(OLD).is_null() { break; }
            std::thread::sleep(Duration::from_millis(100));
        }
        if !window(OLD).is_null() { return false; }
    }
    // Keep the instance handle until process exit, even when dictation is paused.
    std::mem::forget(instance);
    true
}

/// The pre-profile app held this handle for its whole lifetime. It must also
/// prevent new builds from reacting to the same physical keystroke.
pub struct ShortcutLease(windows_sys::Win32::Foundation::HANDLE);

impl ShortcutLease {
    pub fn acquire() -> Option<Self> {
        #[cfg(feature = "teste")]
        if let Ok(name) = std::env::var("DITADO_TEST_LEASE") {
            return Self::named(&format!("ditto-test-{name}"));
        }
        Self::named("tinyasr-ditado-instancia")
    }

    fn named(name: &str) -> Option<Self> {
        // Keep the allocation alive through GetLastError, even if the allocator calls Win32.
        let name = wide(name);
        // SAFETY: the name is NUL-terminated. Each non-null handle is owned once.
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if handle.is_null() { return None; }
            let lease = Self(handle);
            (GetLastError() != ERROR_ALREADY_EXISTS).then_some(lease)
        }
    }
}

impl Drop for ShortcutLease {
    fn drop(&mut self) {
        // SAFETY: the handle comes from CreateMutexW and is never shared.
        unsafe { CloseHandle(self.0); }
    }
}

#[test]
fn shortcut_ownership_transfers_only_after_release() {
    let key = format!("ditto-test-{}", std::process::id());
    let first = ShortcutLease::named(&key).unwrap();
    assert!(ShortcutLease::named(&key).is_none());
    drop(first);
    assert!(ShortcutLease::named(&key).is_some());
}

/// Tamanho da janela na primeira vez, e o menor em que ela ainda serve.
pub const SIZE: [f32; 2] = [1080.0, 700.0];
pub const LEAST: [f32; 2] = [720.0, 460.0];

/// O tamanho guardado pode ser o de quando ela estava minimizada, e a janela abriria do tamanho de um botão. Aí ela volta ao tamanho de fábrica, no meio da tela.
pub fn fit(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // SAFETY: janela deste programa; as estruturas vivem durante as chamadas.
    unsafe {
        let (mut r, mut m): (RECT, MONITORINFO) = std::mem::zeroed();
        m.cbSize = size_of::<MONITORINFO>() as u32;
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        if IsIconic(hwnd) != 0 || GetWindowRect(hwnd, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) == 0 {
            return;
        }
        // um ponto de folga, por causa do arredondamento
        if (r.right - r.left) as f32 >= (LEAST[0] - 1.0) * scale && (r.bottom - r.top) as f32 >= (LEAST[1] - 1.0) * scale {
            return;
        }
        let all = m.rcWork;
        let (w, h) = (((SIZE[0] * scale) as i32).min(all.right - all.left), ((SIZE[1] * scale) as i32).min(all.bottom - all.top));
        let away = if cfg!(feature = "teste") { 4000 + w } else { 0 }; // o teste fica fora da tela
        SetWindowPos(hwnd, std::ptr::null_mut(), (all.left + all.right - w) / 2 - away, (all.top + all.bottom - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Bytes livres no disco desta pasta.
pub fn free_space(dir: &Path) -> Option<u64> {
    let p: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: `p` termina em zero e `free` vive durante a chamada.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(p.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

/// Onde ficam as configurações.
pub fn data_dir() -> PathBuf {
    if cfg!(feature = "teste") && let Some(d) = std::env::var_os("DITADOS_DIR") {
        return d.into();
    }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(ID).join("data")
}

/// Na primeira vez com o nome novo, traz as escolhas que a pessoa já tinha feito.
pub fn bring_settings(new: &Path) {
    let old = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("tinyasr-ditado").join("data").join("app.ron");
    if CURRENT == Profile::Stable && !cfg!(feature = "teste") && !new.exists() && old.exists() {
        let _ = new.parent().map(std::fs::create_dir_all);
        let _ = std::fs::copy(old, new);
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Aqui o Gerenciador de Tarefas anota o que a pessoa desligou por lá.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const RUN_NAME: &str = if cfg!(feature = "teste") { "DittoTeste" } else {
    match CURRENT {
        Profile::Stable => "DittoDitado",
        Profile::Nightly => "DittoDitadoNightly",
        Profile::Dev => "DittoDitadoDev",
    }
};

pub fn opens_at_login() -> bool {
    let read = |key: &str| {
        let (mut data, mut size) = ([0u8; 2048], 2048u32);
        // SAFETY: `size` é o tamanho de `data`, e os dois vivem durante a chamada.
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(RUN_NAME).as_ptr(), RRF_RT_ANY, std::ptr::null_mut(), data.as_mut_ptr().cast(), &mut size) };
        (r == 0).then_some(data)
    };
    read(RUN).is_some() && read(APPROVED).is_none_or(|d| d[0] & 1 == 0)
}

pub fn open_at_login(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let line = wide(&format!("\"{}\" {MINIMIZED}", exe.display()));
    // SAFETY: textos terminados em zero, com o tamanho em bytes informado.
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(APPROVED).as_ptr(), wide(RUN_NAME).as_ptr());
        let r = if on {
            RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(RUN_NAME).as_ptr(), REG_SZ, line.as_ptr().cast(), line.len() as u32 * 2)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(RUN_NAME).as_ptr())
        };
        if r == 0 || !on && r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(t::LOGIN_ERROR.get().into()) }
    }
}

/// A faixa do ditado: clicar nela não tira o cursor do programa em que a pessoa está escrevendo.
pub fn keep_inactive(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // SAFETY: janela deste processo, chamada da thread dela.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new = (old | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize) & !(WS_EX_APPWINDOW as isize);
        if new != old {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
        }
    }
}

/// Cantos redondos do Windows 11; no 10 não faz nada.
pub fn round_corners(hwnd: isize) {
    let v = DWMWCP_ROUND;
    // SAFETY: `v` vive durante a chamada e tem o tamanho informado.
    unsafe { DwmSetWindowAttribute(hwnd as HWND, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const v).cast(), size_of_val(&v) as u32) };
}

pub fn is_foreground(hwnd: isize) -> bool {
    // SAFETY: só consulta.
    unsafe { GetForegroundWindow() == hwnd as HWND }
}

/// A janela da faixa, achada pelo título.
pub fn find(title: &str) -> Option<isize> {
    // SAFETY: texto terminado em zero.
    let (title, mut w) = (wide(title), std::ptr::null_mut());
    loop {
        // só vale janela deste programa: outros podem ter uma com o mesmo nome
        w = unsafe { FindWindowExW(std::ptr::null_mut(), w, std::ptr::null(), title.as_ptr()) };
        let mut pid = 0;
        if w.is_null() || unsafe { GetWindowThreadProcessId(w, &mut pid) } != 0 && pid == std::process::id() {
            break;
        }
    }
    (!w.is_null()).then_some(w as isize)
}

pub fn now() -> When {
    // SAFETY: a estrutura vale zerada e o Windows a preenche.
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    When([t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond])
}

/// Manda para a Lixeira do Windows, de onde dá para restaurar.
pub fn trash(files: &[PathBuf]) -> bool {
    // caminhos separados por zero, e mais um zero no fim
    let from: Vec<u16> = files.iter().flat_map(|f| f.as_os_str().encode_wide().chain([0])).chain([0]).collect();
    // SAFETY: a estrutura vale zerada; `from` vive durante a chamada.
    unsafe {
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE;
        op.pFrom = from.as_ptr();
        op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
        SHFileOperationW(&mut op) == 0 && op.fAnyOperationsAborted == 0
    }
}

/// Abre a pasta com o arquivo marcado.
pub fn show_in_folder(path: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
}

fn key(unit: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn down(k: u16) -> bool {
    // SAFETY: só consulta o teclado.
    unsafe { GetAsyncKeyState(k as i32) < 0 }
}

/// Uma tecla que transformaria as letras em comandos está apertada.
pub fn keys_held() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(down)
}

/// O Alt da esquerda, e se há outra tecla ou botão do mouse junto.
pub fn alt_keys() -> (bool, bool) {
    // até 0xE6: depois vêm a tecla dos textos digitados por programas e a de `mask_alt`
    (down(VK_LMENU), down(VK_LMENU) && (1..=0xE6).any(|k| k != VK_MENU && k != VK_LMENU && down(k)))
}

pub fn translation_chord() -> bool {
    down(VK_LWIN) && !(1..=0xE6).any(|k| !matches!(k, VK_MENU | VK_LMENU | VK_LWIN) && down(k))
}

/// Alguma tecla que mexe no texto, ou um botão do mouse, está apertada.
pub fn any_key() -> bool {
    #[cfg(feature = "teste")]
    if paper().is_some() {
        return false; // o teclado é de quem está usando o PC, não do teste
    }
    (1..=0xE6).any(|k| !matches!(k, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5) && down(k))
}

/// Esta thread passa na frente das outras: quem atende o gancho do teclado tarde perde a tecla.
pub fn hurry() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    // SAFETY: só muda a prioridade desta thread.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}

/// Marca o que nós mesmos mandamos, para o gancho do Alt deixar passar.
const OURS: usize = 0x7D17AD0;

fn press(vk: u16, scan: u16, up: bool) -> INPUT {
    let mut k = key(0, up);
    k.Anonymous.ki = KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: OURS };
    k
}

fn send(keys: &[INPUT]) -> bool {
    // SAFETY: vetor válido com o tamanho informado.
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) as usize == keys.len() }
}

/// Uma tecla sem função no meio do Alt: sem ela, soltar o Alt sozinho abriria o menu do programa e o cursor sairia do texto.
pub fn mask_alt() {
    send(&[press(0xE8, 0, false), press(0xE8, 0, true)]);
}

static ALT: AtomicBool = AtomicBool::new(false);
/// Quantas vezes o Alt se repetiu desde que é a última tecla apertada; 0 quando não dá para saber.
static REPEATS: AtomicU32 = AtomicU32::new(0);
/// O teclado repete a última tecla enquanto ela está apertada, no mínimo 2 vezes por segundo. Parou por este tempo: soltou.
const SILENT: Duration = Duration::from_millis(1500);

/// O gancho esconde este evento do Alt? O soltar só some se o apertar também sumiu: se o Windows vê o Alt
/// apertado e nunca fica sabendo que soltou, o Alt fica preso no PC inteiro.
fn hides(up: bool, windows_sees_it: bool) -> bool {
    !(up && windows_sees_it)
}

unsafe extern "system" fn alt_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: num gancho de teclado, `l` aponta para esta estrutura durante a chamada.
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if k.vkCode == VK_LMENU as u32 && k.dwExtraInfo != OURS {
            let up = k.flags & LLKHF_UP != 0;
            ALT.store(!up, Relaxed);
            if !up {
                REPEATS.fetch_add(1, Relaxed);
            }
            // aqui dentro `down` ainda diz como estava antes deste evento
            if hides(up, down(VK_LMENU)) {
                return 1;
            }
        } else if k.flags & (LLKHF_UP | LLKHF_INJECTED) == 0 {
            REPEATS.store(0, Relaxed); // agora quem se repete é a outra tecla
        }
    }
    // SAFETY: repassa a chamada como veio.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

/// Enquanto existe, os outros programas não veem o Alt que a pessoa segura, e as letras entram como letras.
/// Vale só na thread que criou, que precisa chamar `wait`.
pub struct HiddenAlt {
    hook: HHOOK,
    beat: (u32, Option<Instant>), // a última repetição do Alt e quando foi
}

impl HiddenAlt {
    pub fn new() -> Option<HiddenAlt> {
        ALT.store(true, Relaxed);
        REPEATS.store(0, Relaxed);
        // SAFETY: a função vive até o programa fechar.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(alt_hook), GetModuleHandleW(std::ptr::null()), 0) };
        if hook.is_null() {
            return None;
        }
        let h = HiddenAlt { hook, beat: (0, None) };
        if !down(VK_LMENU) {
            ALT.store(false, Relaxed); // soltou neste instante
            return Some(h);
        }
        send(&[press(0xE8, 0, false), press(0xE8, 0, true), press(VK_LMENU, 0x38, true)]);
        for _ in 0..10 {
            if !down(VK_LMENU) {
                return Some(h);
            }
            h.wait();
        }
        None
    }

    /// A pessoa ainda segura o Alt?
    pub fn held(&mut self) -> bool {
        let n = REPEATS.load(Relaxed);
        if n != self.beat.0 {
            self.beat = (n, (n > 0).then(Instant::now));
        }
        ALT.load(Relaxed) && self.beat.1.is_none_or(|t| t.elapsed() < SILENT)
    }

    /// O Windows voltou a ver o Alt: uma repetição passou por fora do gancho, ou ele foi tirado. É preciso criar outro.
    pub fn leaked(&self) -> bool {
        down(VK_LMENU)
    }

    /// Espera um pouco atendendo o gancho, para não atrasar o teclado de ninguém.
    pub fn wait(&self) {
        // SAFETY: laço de mensagens comum desta thread.
        unsafe {
            MsgWaitForMultipleObjectsEx(0, std::ptr::null(), 10, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut m: MSG = std::mem::zeroed();
            while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {}
        }
    }
}

impl Drop for HiddenAlt {
    fn drop(&mut self) {
        // SAFETY: o gancho é nosso.
        unsafe { UnhookWindowsHookEx(self.hook) };
    }
}

/// Um teste sem teclado: o que seria digitado vai para este arquivo.
#[cfg(feature = "teste")]
fn paper() -> Option<PathBuf> {
    std::env::var_os("DITADO_PAPEL").map(PathBuf::from)
}

/// A janela em que a pessoa está.
pub fn front() -> isize {
    #[cfg(feature = "teste")]
    if paper().is_some() {
        return 1;
    }
    // SAFETY: consulta simples.
    unsafe { GetForegroundWindow() as isize }
}

/// Dá para escrever nesta janela? Na nossa não: o texto já está nela.
pub fn can_type(target: isize) -> bool {
    // um teste só escreve no papel ou na caixa dele
    #[cfg(feature = "teste")]
    if paper().is_some() || target != unsafe { FindWindowW(std::ptr::null(), wide("Alvo do teste").as_ptr()) } as isize {
        return paper().is_some();
    }
    let mut pid = 0;
    // SAFETY: `pid` vive durante a chamada.
    unsafe { GetWindowThreadProcessId(target as HWND, &mut pid) };
    target != 0 && pid != unsafe { GetCurrentProcessId() }
}

/// Estamos digitando agora: as teclas que aparecem são nossas.
pub static SENDING: AtomicBool = AtomicBool::new(false);

/// Apaga `back` letras e escreve `add` na janela ativa.
pub fn type_keys(back: usize, add: &str) -> Result<(), &'static str> {
    #[cfg(feature = "teste")]
    if let Some(p) = paper() {
        use std::io::Write;
        let ms = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() % 1_000_000;
        writeln!(std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap(), "{ms}|{back}|{add}").unwrap();
        return Ok(());
    }
    let erase = (0..back).flat_map(|_| [press(VK_BACK, 0x0E, false), press(VK_BACK, 0x0E, true)]);
    let keys: Vec<INPUT> = erase.chain(add.encode_utf16().flat_map(|u| [key(u, false), key(u, true)])).collect();
    SENDING.store(true, SeqCst);
    let ok = send(&keys);
    std::thread::sleep(Duration::from_millis(4));
    SENDING.store(false, SeqCst);
    if ok { Ok(()) } else { Err(t::TYPE_BLOCKED.get()) }
}

/// Tira tudo que o Windows desenha em volta: moldura, sombra e botão de fechar. Só fica o que nós pintamos.
pub fn bare(hwnd: isize) {
    let hwnd = hwnd as HWND;
    // SAFETY: janela deste processo, chamada da thread dela; os valores vivem durante as chamadas.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let new = (old & !((WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX) as isize)) | WS_POPUP as isize;
        if new != old {
            SetWindowLongPtrW(hwnd, GWL_STYLE, new);
            let none = windows_sys::Win32::UI::Controls::MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 };
            DwmExtendFrameIntoClientArea(hwnd, &none);
            let off = DWMNCRP_DISABLED;
            DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY as u32, &off as *const _ as _, 4);
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// O winit só configura a transparência ao criar a janela. Se o DWM reiniciar,
/// a faixa continua viva, mas o Windows pode exibir o fundo transparente em preto.
fn restore_alpha(hwnd: HWND) {
    // SAFETY: janela da faixa na thread dela. Como no winit, a região vazia
    // preserva o alfa sem desfocar o fundo e pode ser liberada logo após a chamada.
    unsafe {
        let region = CreateRectRgn(0, 0, -1, -1);
        if region.is_null() {
            return;
        }
        let blur = DWM_BLURBEHIND {
            dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
            fEnable: 1,
            hRgnBlur: region,
            fTransitionOnMaximized: 0,
        };
        DwmEnableBlurBehindWindow(hwnd, &blur);
        DeleteObject(region);
    }
}

/// Põe a janela no meio do alto da tela principal, `up` acima da borda, ou a guarda fora da tela.
pub fn on_top_edge(hwnd: isize, show: bool, up: f32, raise: bool) {
    let hwnd = hwnd as HWND;
    // SAFETY: janela deste processo; `r` vive durante a chamada.
    unsafe {
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let scale = windows_sys::Win32::UI::HiDpi::GetDpiForSystem().max(96) as f32 / 96.0;
        let (x, y) = if show { ((GetSystemMetrics(SM_CXSCREEN) - (r.right - r.left)) / 2, -(up * scale) as i32) } else { (-4000, 0) };
        // outra janela "sempre no topo" pode ter surgido por cima
        if (r.left, r.top) != (x, y) || show && raise {
            // Antes de aparecer e, durante a fala, a cada 500 ms junto com a subida.
            if show {
                restore_alpha(hwnd);
            }
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

/// O pedaço da tela atrás da janela, sem o que passa acima da borda: esquerda, alto, largura e altura.
pub fn seen_area(hwnd: isize) -> [i32; 4] {
    // SAFETY: `r` vive durante a chamada.
    unsafe {
        let mut r: windows_sys::Win32::Foundation::RECT = std::mem::zeroed();
        GetWindowRect(hwnd as HWND, &mut r);
        let top = r.top.max(0);
        [r.left, top, r.right - r.left, r.bottom - top]
    }
}
