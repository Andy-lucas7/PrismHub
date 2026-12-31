//! Janela Win32 do hub: classe, laço de mensagens e ligação com o `App` (render DX12).
//!
//! O laço é sob demanda: dorme em `GetMessageW` e só desenha em `WM_PAINT`, então o hub parado
//! não gasta GPU. Animações futuras pedem quadros com `InvalidateRect` (ou o governor do motor).

use std::cell::RefCell;
use std::fmt;
use std::num::NonZeroIsize;

use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{GetStockObject, GetUpdateRect, UpdateWindow, InvalidateRect, ValidateRect, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, LoadCursorW, PeekMessageW, PM_QS_INPUT, PM_QS_POSTMESSAGE, PM_QS_SENDMESSAGE, PM_REMOVE, WM_QUIT, WaitMessage,
    PostQuitMessage, RegisterClassExW, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW,
    CS_VREDRAW, CW_USEDEFAULT, HMENU, IDC_ARROW, MSG, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    WINDOW_EX_STYLE, ChangeWindowMessageFilterEx, MSGFLT_ALLOW, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS, WM_PAINT, WM_SIZE, WM_WINDOWPOSCHANGING, WM_TIMER, SetTimer,
    WM_MOUSEWHEEL, WM_MOUSEHWHEEL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_SETFOCUS, DestroyWindow,
    WNDCLASSEXW, WS_OVERLAPPEDWINDOW, WM_CHAR, WM_HOTKEY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateWaitableTimerExW, GetCurrentThread, SetThreadPriority, SetWaitableTimer, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, INFINITE, THREAD_PRIORITY_ABOVE_NORMAL};
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT};

use crate::app::App;
use nivra::gpu::NativeHandles;

thread_local! {
    /// Última posição e botões do mouse na janela do hub.
    static MOUSE_AT: std::cell::Cell<Option<(isize, usize)>> = const { std::cell::Cell::new(None) };
}

const CLASS_NAME: PCWSTR = w!("PrismHubWindow");
/// Tamanho inicial em px lógicos (96 DPI).
const INITIAL_SIZE: (i32, i32) = (1280, 720);

#[derive(Debug)]
pub enum WindowError {
    Os(String),
    Gpu(String),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Os(msg) => write!(f, "janela: {msg}"),
            Self::Gpu(msg) => write!(f, "gpu: {msg}"),
        }
    }
}

impl std::error::Error for WindowError {}

thread_local! {
    /// O `App` vive na thread da janela; o `wndproc` o acessa por aqui (sem ponteiro em
    /// GWLP_USERDATA). `None` antes da criação da GPU e depois do `WM_DESTROY`.
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub(crate) fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|cell| {
        // `try_borrow_mut`: mensagens reentrantes (ex.: `SetWindowPos` dentro do handler) não
        // podem dar pânico; elas só são ignoradas e o quadro seguinte corrige.
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(app) = slot.as_mut() {
                f(app);
            }
        }
    });
}

/// Pedido de outra abertura do PrismHub para esta janela aparecer (WM_APP + 40).
const WM_SHOW_HUB: u32 = 0x8000 + 40;
/// Sair de verdade, pedido de outra thread (atualização e restauração).
const WM_EXIT_HUB: u32 = 0x8000 + 41;
static HUB: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn exit_hub() {
    use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
    let h = HUB.load(std::sync::atomic::Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as _), WM_EXIT_HUB, WPARAM(0), LPARAM(0));
        }
    }
}

/// Abre o PrismHub de novo assim que este sair (a restauração do backup é aplicada ao abrir).
pub fn restart() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let ok = std::process::Command::new(exe).arg("--after").arg(std::process::id().to_string()).spawn().is_ok();
    if ok {
        exit_hub();
    }
    ok
}

/// `--after <pid>`: espera a cópia anterior terminar, para não ceder a vez a ela.
fn wait_previous() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let mut args = std::env::args().skip_while(|a| a != "--after").skip(1);
    let Some(pid) = args.next().and_then(|a| a.parse::<u32>().ok()) else { return };
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
}
const INPUT_TIMER: usize = 1;

/// Ritmo da consulta aos controles. Dormindo na bandeja só o Guide e os atalhos importam: metade
/// das vezes, e a sobreposição continua abrindo na hora.
pub fn input_pace(hwnd: isize, resting: bool) {
    unsafe {
        let _ = SetTimer(HWND(hwnd as _), INPUT_TIMER, if resting { 32 } else { 16 }, None);
    }
}

/// Ctrl+Shift+H abre e fecha a sobreposição de qualquer lugar.
const OVERLAY_HOTKEY: i32 = 1;

/// Pede quadro ao hub e, se aberta, à sobreposição.
fn invalidate_all(hub: HWND) {
    unsafe {
        let _ = InvalidateRect(hub, None, false);
        let ov = crate::overlay::win::HWND_OVERLAY.load(std::sync::atomic::Ordering::Relaxed);
        if ov != 0 {
            let _ = InvalidateRect(HWND(ov as _), None, false);
        }
    }
}

/// Marca o processo aberto por `restart_after_gpu_loss`: ele não cede a vez para o que está saindo.
const RESTART_VAR: &str = "PRISMHUB_RESTART";

/// A GPU foi perdida (driver reiniciado): abre o PrismHub de novo no lugar deste. Só uma vez por
/// minuto de uso, para um driver que falha sempre não virar um laço. Se voltar, não reabriu.
pub fn restart_after_gpu_loss(hwnd: isize) {
    if START.get().is_none_or(|t| t.elapsed().as_secs() < 60) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let mut again = std::process::Command::new(exe);
    again.env(RESTART_VAR, "1");
    // Quem estava na bandeja volta para a bandeja.
    let h = HWND(hwnd as _);
    // SAFETY: só consulta a própria janela.
    let hidden = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};
        !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool()
    };
    if hidden {
        again.arg(crate::system::controls::MINIMIZED_ARG);
    }
    // A cópia nova lê as preferências ao abrir.
    crate::saves::flush();
    if again.spawn().is_ok() {
        crate::tray::remove(HWND(hwnd as _));
        std::process::exit(0);
    }
}

static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// O hub fica na bandeja ao fechar: se já há um rodando, mostra a janela dele. `true` = havia.
fn show_running(minimized: bool) -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW};
    unsafe {
        // Um por sessão do Windows e por pasta de dados; o mutex vive até o processo acabar.
        let name = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            prism_library::Library::default_dir().hash(&mut h);
            windows::core::HSTRING::from(format!("PrismHub.UmaInstancia.{:016x}", h.finish()))
        };
        let first = CreateMutexW(None, false, &name);
        // Criado por uma cópia como administrador, o mutex nega o acesso a uma comum: ela existe.
        let taken = match &first {
            Ok(_) => GetLastError() == ERROR_ALREADY_EXISTS,
            Err(e) => e.code() == ERROR_ACCESS_DENIED.to_hresult(),
        };
        if !taken || std::env::var_os(RESTART_VAR).is_some() {
            return false;
        }
        // Aberto pelo Windows em modo minimizado: a outra fica como está.
        if minimized {
            crate::startlog::write(format_args!("já havia um aberto: saiu sem mexer nele"));
            return true;
        }
        // A outra pode estar abrindo ainda: espera a janela dela por até 2 s.
        for _ in 0..20 {
            if let Ok(h) = FindWindowW(CLASS_NAME, PCWSTR::null()) {
                let mut pid = 0u32;
                GetWindowThreadProcessId(h, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                crate::startlog::write(format_args!("já havia um aberto: pediu para a janela dele aparecer"));
                let _ = PostMessageW(h, WM_SHOW_HUB, WPARAM(0), LPARAM(0));
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        // Processo sem janela (encerrando): abre normalmente.
        false
    }
}

/// Cria a janela, sobe a GPU e roda o laço até a janela fechar.
pub fn run() -> Result<(), WindowError> {
    unsafe {
        // Falha só se o manifesto já definiu a consciência de DPI: seguir assim mesmo.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let _ = START.set(std::time::Instant::now());
        crate::startlog::opened();
        wait_previous();
        let minimized = std::env::args().any(|a| a == crate::system::controls::MINIMIZED_ARG);
        if show_running(minimized) {
            return Ok(());
        }
        // Antes de tudo que lê a pasta de dados.
        match prism_library::backup::apply_pending(&prism_library::Library::default_dir()) {
            Some(Ok(m)) => crate::update::notify(format!("Backup restaurado: {} jogos", m.games)),
            Some(Err(e)) => crate::update::notify(format!("Não deu para restaurar: {e}")),
            None => {}
        }
        if prism_library::Library::unreadable(&prism_library::Library::default_dir()) {
            crate::update::notify("A biblioteca salva estava corrompida e foi refeita. Cópia em library.bin.ilegivel.bak".to_string());
        }
        // O quadro passa na frente das threads que carregam capas e listas quando a CPU está cheia.
        // Subir esta, e não baixar aquelas: elas dividem travas do driver com o desenho, e baixa ela
        // seguraria a trava parada.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        // O que a primeira tela leria do disco no meio do quadro.
        let _ = std::thread::Builder::new().name("prismhub-warm".into()).spawn(|| {
            prism_library::info::warm();
            crate::ui::consoles::warm();
        });
        let module = GetModuleHandleW(None).map_err(|e| WindowError::Os(e.to_string()))?;
        let hinstance = HINSTANCE(module.0);

        let class = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: crate::tray::load_icon(hinstance, crate::tray::APP_ICON, 256),
            hIconSm: crate::tray::load_icon(hinstance, crate::tray::APP_ICON, 32),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(WindowError::Os("RegisterClassExW falhou".into()));
        }

        let away = crate::system::test_offscreen();
        let (ex, style, x, y, w, h) = if away {
            (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, WS_POPUP, -20_000, 0, 1920, 1080)
        } else {
            (WINDOW_EX_STYLE::default(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, INITIAL_SIZE.0, INITIAL_SIZE.1)
        };
        let hwnd = CreateWindowExW(
            ex,
            CLASS_NAME,
            w!("PrismHub"),
            style,
            x,
            y,
            w,
            h,
            HWND::default(),
            HMENU::default(),
            hinstance,
            None,
        )
        .map_err(|e| WindowError::Os(e.to_string()))?;
        HUB.store(hwnd.0 as isize, std::sync::atomic::Ordering::Relaxed);

        // Barra de título escura, como o resto do hub. Falha em Windows antigos: ignorar.
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );

        // Ajusta ao DPI do monitor onde a janela nasceu.
        let scale = dpi_scale(hwnd);
        if (scale - 1.0).abs() > f32::EPSILON && !away {
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                (INITIAL_SIZE.0 as f32 * scale) as i32,
                (INITIAL_SIZE.1 as f32 * scale) as i32,
                SWP_NOZORDER | SWP_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
            );
        }

        let (width, height) = client_size(hwnd);
        let handles = native_handles(hwnd, hinstance)?;
        // HWND não é Send: guarda o valor cru; InvalidateRect pode vir de qualquer thread.
        let raw = hwnd.0 as isize;
        let waker: crate::app::Waker = std::sync::Arc::new(move || invalidate_all(HWND(raw as _)));
        // Sobreposição pré-aquecida: janela e superfície criadas agora, escondidas.
        let overlay = crate::overlay::win::create(hinstance)
            .and_then(|h| native_handles(h, hinstance).ok().map(|nh| (h.0 as isize, nh)));
        let app = App::new(handles, raw, overlay, width, height, scale, waker, minimized).map_err(WindowError::Gpu)?;
        if !away {
            let _ = RegisterHotKey(hwnd, OVERLAY_HOTKEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 0x48);
        }
        // Controles (SDL3) não acordam o laço Win32: consulta a cada ~16 ms, barato sem eventos.
        input_pace(hwnd.0 as isize, false);
        let full = app.wants_fullscreen();
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        // Antes de mostrar: nem um quadro com borda. Escondida (minimizado), continua escondida.
        if full && !away {
            toggle_fullscreen(hwnd);
        }
        // Elevado, o Windows barraria o pedido de "apareça" de uma segunda abertura comum.
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_SHOW_HUB, MSGFLT_ALLOW, None);
        if !away {
            crate::tray::add(hwnd, hinstance);
        }

        // Minimizado: a janela fica escondida, como ao fechar; o ícone da bandeja a abre.
        if !minimized {
            let _ = ShowWindow(hwnd, if away { SW_SHOWNOACTIVATE } else { SW_SHOW });
        }

        let mut msg = MSG::default();
        // 0 = WM_QUIT, -1 = erro: os dois encerram.
        // O WM_PAINT tem a menor prioridade da fila: com o mouse mandando mensagens sem parar
        // (1000 Hz), `GetMessageW` só o entregava quando a fila esvaziava, e o fade ficava parado
        // até o mouse parar. Aqui a fila é esvaziada (com teto) e o quadro é desenhado na hora
        // com `UpdateWindow`, seguindo o ritmo do vsync; sem nada pedindo quadro, dorme.
        let mouse_clock = Clock::new();
        'pump: loop {
            let mut n = 0;
            // Sem o WM_PAINT aqui: durante uma animação ele nunca acaba, e o relógio que lê o controle, de
            // prioridade ainda menor, não chegava (o botão solto continuava valendo).
            let kinds = PM_REMOVE | PM_QS_INPUT | PM_QS_POSTMESSAGE | PM_QS_SENDMESSAGE;
            while n < 256 && PeekMessageW(&mut msg, HWND::default(), 0, 0, kinds).as_bool() {
                if msg.message == WM_QUIT {
                    break 'pump;
                }
                let _ = TranslateMessage(&msg);
                crate::prof::span(format_args!("mensagem 0x{:04X}", msg.message), || DispatchMessageW(&msg));
                n += 1;
            }
            let ov = HWND(crate::overlay::win::HWND_OVERLAY.load(std::sync::atomic::Ordering::Relaxed) as _);
            // Escondida, ela não pode segurar o laço: a área inválida que sobra pedia quadro sem parar.
            let ov = if !ov.0.is_null() && windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(ov).as_bool() { ov } else { HWND::default() };
            let _ = UpdateWindow(hwnd);
            if !ov.0.is_null() {
                let _ = UpdateWindow(ov);
            }
            // Janelas de terceiros nesta thread.
            if PeekMessageW(&mut msg, HWND::default(), WM_PAINT, WM_PAINT, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
                n += 1;
            }
            if n == 0 && !GetUpdateRect(hwnd, None, false).as_bool() && (ov.0.is_null() || !GetUpdateRect(ov, None, false).as_bool()) {
                let mut mouse = false;
                with_app(|a| mouse = a.mouse_active());
                match mouse_clock.as_ref().filter(|_| mouse) {
                    // Modo mouse: o `WM_TIMER` vem atrasado e irregular (é a última mensagem da fila, e o
                    // Windows alonga o de quem está escondido); o cursor anda por um relógio de 8 ms.
                    Some(clock) => {
                        if clock.wait() {
                            let mut again = false;
                            with_app(|a| again = a.poll_gamepads());
                            if again {
                                invalidate_all(hwnd);
                            }
                        }
                    }
                    None => {
                        let _ = crate::prof::span("espera", || WaitMessage());
                    }
                }
            }
        }
        // A superfície precisa cair antes da janela sumir de vez (já destruída aqui, mas o
        // `WM_DESTROY` também solta o `App`; isto cobre a saída por erro do `GetMessageW`).
        APP.with(|cell| cell.borrow_mut().take());
    }
    Ok(())
}

/// Relógio de alta resolução do modo mouse.
struct Clock(HANDLE);

impl Clock {
    const STEP_MS: i64 = 8;

    fn new() -> Option<Self> {
        // CREATE_WAITABLE_TIMER_HIGH_RESOLUTION e TIMER_ALL_ACCESS.
        unsafe { CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, 0x001F_0003).ok().map(Self) }
    }

    /// Dorme até o próximo passo ou até chegar mensagem. `true` = foi o passo.
    fn wait(&self) -> bool {
        unsafe {
            let due = -Self::STEP_MS * 10_000;
            if SetWaitableTimer(self.0, &due, 0, None, None, false).is_err() {
                let _ = WaitMessage();
                return false;
            }
            MsgWaitForMultipleObjectsEx(Some(&[self.0]), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0
        }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn native_handles(hwnd: HWND, hinstance: HINSTANCE) -> Result<NativeHandles, WindowError> {
    let raw = NonZeroIsize::new(hwnd.0 as isize).ok_or_else(|| WindowError::Os("HWND nulo".into()))?;
    let mut window = Win32WindowHandle::new(raw);
    window.hinstance = NonZeroIsize::new(hinstance.0 as isize);
    Ok(NativeHandles {
        window: RawWindowHandle::Win32(window),
        display: RawDisplayHandle::Windows(WindowsDisplayHandle::new()),
    })
}

fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32)
}

fn dpi_scale(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Abriram o PrismHub de novo: esta janela aparece no lugar de um segundo processo.
        WM_SHOW_HUB => {
            crate::startlog::write(format_args!("janela mostrada: outra abertura do PrismHub"));
            with_app(|app| app.show_hub());
            LRESULT(0)
        }
        WM_WINDOWPOSCHANGING => {
            crate::system::keep_offscreen(lparam);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SIZE => {
            let width = (lparam.0 & 0xFFFF) as u32;
            let height = ((lparam.0 >> 16) & 0xFFFF) as u32;
            with_app(|app| app.resize(width, height));
            LRESULT(0)
        }
        WM_DPICHANGED => {
            // HIWORD/LOWORD de wparam = DPI novo (iguais); lparam = retângulo sugerido.
            let dpi = (wparam.0 & 0xFFFF) as f32;
            let rect = &*(lparam.0 as *const RECT);
            with_app(|app| app.set_scale(dpi / 96.0));
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            LRESULT(0)
        }
        // O fundo é todo desenhado pela GPU: apagar com GDI só causaria piscada.
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut again = false;
            let mut quit = false;
            let mut full = None;
            // Antes do desenho: um pedido de quadro que chegue durante ele (arte pronta, scan) fica
            // valendo para o próximo, em vez de ser apagado junto.
            let _ = ValidateRect(hwnd, None);
            with_app(|app| {
                again = app.render();
                quit = app.wants_quit();
                full = Some(app.wants_fullscreen());
            });
            // A escolha das configurações vale na hora (e F11 a atualiza).
            if let Some(f) = full {
                if f != WINDOWED.get().is_some() {
                    toggle_fullscreen(hwnd);
                }
            }
            if quit {
                // "Área de trabalho": o hub vai para a bandeja (o gato continua lá).
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
                return LRESULT(0);
            }
            if again {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            // Bit 30 de lparam = tecla já estava pressionada (auto-repetição do SO).
            let repeat = (lparam.0 >> 30) & 1 == 1;
            if wparam.0 == 0x7A && !repeat {
                toggle_fullscreen(hwnd); // F11: tela cheia sem borda
                let on = WINDOWED.get().is_some();
                with_app(|app| app.set_fullscreen(on));
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            // Na medição sem aparecer não há controle para ir à Home PC e voltar: F8 faz isso.
            if wparam.0 == 0x77 && !repeat && crate::system::test_offscreen() {
                with_app(|app| app.switch_home());
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            with_app(|app| {
                app.touch();
                app.key_down(wparam.0 as u32, repeat);
            });
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        // Mouse e toque (o Windows entrega o toque como mouse: toque = clique, arrasto = arrasto).
        WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
            // O Windows repete a posição quando uma janela muda ou aparece embaixo do cursor. Mouse que
            // não andou não pede quadro nem toma o foco do controle.
            let last = MOUSE_AT.replace(Some((lparam.0, wparam.0)));
            if msg == WM_MOUSEMOVE && last == Some((lparam.0, wparam.0)) {
                return LRESULT(0);
            }
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            let mut redraw = false;
            with_app(|app| app.touch());
            match msg {
                WM_LBUTTONDOWN => {
                    let _ = SetCapture(hwnd);
                    // Toque de dedo vem com a assinatura 0xFF5157xx: só ele arrasta a fileira/Grade.
                    let extra = windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo().0 as usize;
                    let touch = extra & 0xFFFF_FF00 == 0xFF51_5700;
                    with_app(|app| redraw = app.pointer_down_from(x, y, touch));
                }
                WM_MOUSEMOVE => {
                    // MK_LBUTTON: sem botão apertado, mover o mouse nunca arrasta a fileira.
                    let held = wparam.0 & 0x0001 != 0;
                    with_app(|app| redraw = app.pointer_move(x, y, held));
                }
                _ => {
                    let _ = ReleaseCapture();
                    with_app(|app| redraw = app.pointer_up(x, y));
                }
            }
            if redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        // Toque longo (o Windows o entrega como botão direito) e botão direito do mouse.
        windows::Win32::UI::WindowsAndMessaging::WM_RBUTTONUP => {
            let (x, y) = (f32::from(lparam.0 as u16 as i16), f32::from((lparam.0 >> 16) as u16 as i16));
            let mut redraw = false;
            with_app(|app| redraw = app.pointer_secondary(x, y));
            if redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        // Pinça (gesto de zoom do Windows): muda o tamanho da interface.
        0x0119 => {
            use windows::Win32::UI::Input::Touch::{CloseGestureInfoHandle, GetGestureInfo, GESTUREINFO, HGESTUREINFO};
            let h = HGESTUREINFO(lparam.0 as _);
            let mut gi = GESTUREINFO { cbSize: std::mem::size_of::<GESTUREINFO>() as u32, ..Default::default() };
            if GetGestureInfo(h, &mut gi).is_ok() && gi.dwID == 3 {
                // GID_ZOOM: ullArguments = distância entre os dedos; GF_BEGIN (1) zera a base.
                let dist = gi.ullArguments as f32;
                let mut redraw = false;
                PINCH.with(|c| {
                    if gi.dwFlags & 1 != 0 || c.get() <= 0.0 {
                        c.set(dist);
                    } else if dist > 0.0 {
                        let f = dist / c.get();
                        // Só muda depois de um movimento claro (±12%); a base anda junto.
                        if !(0.88..=1.12).contains(&f) {
                            with_app(|app| redraw = app.pinch(f));
                            c.set(dist);
                        }
                    }
                });
                let _ = CloseGestureInfoHandle(h);
                if redraw {
                    let _ = InvalidateRect(hwnd, None, false);
                }
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            // HIWORD de wparam = delta com sinal (120 por dente).
            let delta = f32::from((wparam.0 >> 16) as u16 as i16) / 120.0;
            let mut redraw = false;
            with_app(|app| {
                app.touch();
                redraw = app.wheel(delta, msg == WM_MOUSEHWHEEL);
            });
            if redraw {
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_SETFOCUS => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_KEYUP => {
            with_app(|app| app.key_up(wparam.0 as u32));
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wparam.0 as u32) {
                with_app(|app| app.char_in(c));
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_HOTKEY if wparam.0 as i32 == OVERLAY_HOTKEY => {
            with_app(|app| app.toggle_overlay());
            invalidate_all(hwnd);
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            with_app(|app| app.focus_lost());
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == INPUT_TIMER => {
            let mut again = false;
            with_app(|app| again = app.poll_gamepads());
            if again {
                invalidate_all(hwnd);
            }
            LRESULT(0)
        }
        WM_EXIT_HUB => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CLOSE => {
            // Fechar esconde: o PrismHub fica na bandeja (Sair pelo menu do ícone).
            let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE);
            LRESULT(0)
        }
        crate::tray::WM_TRAY => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            match ev {
                0x0202 | 0x0203 => {
                    // WM_LBUTTONUP / DBLCLK
                    crate::startlog::write(format_args!("janela mostrada: clique no ícone da bandeja"));
                    with_app(|app| app.show_hub());
                }
                0x0205 => match crate::tray::menu(hwnd) {          // WM_RBUTTONUP
                    crate::tray::CMD_OPEN => {
                        crate::startlog::write(format_args!("janela mostrada: menu da bandeja"));
                        with_app(|app| app.show_hub());
                    }
                    crate::tray::CMD_QUIT => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                },
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            crate::tray::remove(hwnd);
            APP.with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut() {
                    slot.take();
                }
            });
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}


thread_local! {
    /// Distância entre os dedos na última etapa da pinça.
    static PINCH: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

thread_local! {
    /// Estilo e posição antes da tela cheia (None = janela normal).
    static WINDOWED: std::cell::Cell<Option<(isize, RECT)>> = const { std::cell::Cell::new(None) };
}

/// F11: alterna entre a janela e a tela cheia sem borda no monitor atual.
fn toggle_fullscreen(hwnd: HWND) {
    if crate::system::test_offscreen() {
        return;
    }
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, WS_VISIBLE};
    unsafe {
        // A troca de estilo não mostra nem esconde a janela.
        let visible = GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_VISIBLE.0 as isize;
        // Escondida (subiu minimizado), não pode roubar o foco.
        let flags = SWP_NOZORDER | SWP_FRAMECHANGED | if visible == 0 { SWP_NOACTIVATE } else { Default::default() };
        match WINDOWED.get() {
            Some((style, r)) => {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (style & !(WS_VISIBLE.0 as isize)) | visible);
                let _ = SetWindowPos(hwnd, HWND::default(), r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
                WINDOWED.set(None);
            }
            None => {
                let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() {
                    SetWindowLongPtrW(hwnd, GWL_STYLE, visible);
                    let m = mi.rcMonitor;
                    let _ = SetWindowPos(hwnd, HWND::default(), m.left, m.top, m.right - m.left, m.bottom - m.top, flags);
                    WINDOWED.set(Some((style, r)));
                }
            }
        }
    }
}
