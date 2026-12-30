//! Mode auxiliaire (`--count360`) : compte les mouvements bruts de la souris entre deux
//! appuis sur F7, même quand un jeu est au premier plan. Sert à mesurer combien de counts
//! fait un tour complet dans un jeu, sans règle.
//!
//! Lecture seule : rien n'est envoyé au jeu ni au système. Tourne dans un processus séparé
//! pour ne pas prendre la place de la fenêtre principale comme destinataire des entrées brutes.
//!
//! Sortie standard : `START` au premier F7, `RESULT <counts>` au second, `TIMEOUT` après 3 minutes.

use std::ffi::c_void;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

type Hwnd = *mut c_void;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

#[repr(C)]
struct WndClassW {
    style: u32,
    wnd_proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: *mut c_void,
    icon: *mut c_void,
    cursor: *mut c_void,
    background: *mut c_void,
    menu_name: *const u16,
    class_name: *const u16,
}

#[repr(C)]
struct RawInputDevice {
    usage_page: u16,
    usage: u16,
    flags: u32,
    target: Hwnd,
}

#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: [i32; 2],
    private: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn RegisterRawInputDevices(devices: *const RawInputDevice, count: u32, size: u32) -> i32;
    fn GetRawInputData(input: *mut c_void, command: u32, data: *mut c_void, size: *mut u32, header_size: u32) -> u32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, callback: *const c_void) -> usize;
    fn MessageBeep(kind: u32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

const WM_INPUT: u32 = 0x00FF;
const WM_TIMER: u32 = 0x0113;
const RID_INPUT: u32 = 0x1000_0003;
const RIDEV_INPUTSINK: u32 = 0x0000_0100;
const HEADER_SIZE: usize = 24; // RAWINPUTHEADER en 64 bits
const VK_F7: u16 = 0x76;

static COUNTING: AtomicBool = AtomicBool::new(false);
static SUM_X: AtomicI64 = AtomicI64::new(0);
static LAST_TOGGLE: Mutex<Option<Instant>> = Mutex::new(None);

fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn on_f7() {
    // la répétition automatique d'une touche maintenue ne doit pas compter pour deux appuis
    let mut last = LAST_TOGGLE.lock().unwrap();
    if last.is_some_and(|t| t.elapsed().as_millis() < 400) {
        return;
    }
    *last = Some(Instant::now());
    if COUNTING.swap(true, Ordering::SeqCst) {
        say(&format!("RESULT {}", SUM_X.load(Ordering::SeqCst).abs()));
        // SAFETY: appels Win32 sans pointeur ; PostQuitMessage termine la boucle de messages.
        unsafe {
            MessageBeep(0);
            PostQuitMessage(0);
        }
    } else {
        SUM_X.store(0, Ordering::SeqCst);
        say("START");
        // SAFETY: appel Win32 sans pointeur.
        unsafe { MessageBeep(0) };
    }
}

unsafe extern "system" fn wnd_proc(hwnd: Hwnd, msg: u32, wparam: usize, lparam: isize) -> isize {
    match msg {
        WM_INPUT => {
            let mut buf = [0u8; 64];
            let mut size = buf.len() as u32;
            // SAFETY: `buf` fait 64 octets, taille annoncée dans `size` ; une entrée souris
            // (48 octets) ou clavier (40 octets) y tient.
            let n =
                GetRawInputData(lparam as *mut c_void, RID_INPUT, buf.as_mut_ptr() as *mut c_void, &mut size, HEADER_SIZE as u32);
            if n != u32::MAX && n as usize >= HEADER_SIZE + 16 {
                let u16_at = |o: usize| u16::from_ne_bytes([buf[o], buf[o + 1]]);
                match u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) {
                    // souris : usFlags à +0 (bit 0 = position absolue), lLastX à +12
                    0 if n as usize >= HEADER_SIZE + 16 && u16_at(HEADER_SIZE) & 1 == 0 => {
                        let o = HEADER_SIZE + 12;
                        let dx = i32::from_ne_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
                        if COUNTING.load(Ordering::SeqCst) {
                            SUM_X.fetch_add(dx as i64, Ordering::SeqCst);
                        }
                    }
                    // clavier : Flags à +2 (bit 0 = touche relâchée), VKey à +6
                    1 if u16_at(HEADER_SIZE + 6) == VK_F7 && u16_at(HEADER_SIZE + 2) & 1 == 0 => on_f7(),
                    _ => {}
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            say("TIMEOUT");
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() {
    let class: Vec<u16> = "SensFinderCount360\0".encode_utf16().collect();
    // SAFETY: séquence Win32 classique (classe, fenêtre de messages, enregistrement des entrées
    // brutes, boucle de messages). Les pointeurs passés vivent pendant tout l'appel concerné.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WndClassW {
            style: 0,
            wnd_proc: Some(wnd_proc),
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: std::ptr::null_mut(),
            cursor: std::ptr::null_mut(),
            background: std::ptr::null_mut(),
            menu_name: std::ptr::null(),
            class_name: class.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 {
            say("ERROR class");
            return;
        }
        let hwnd_message = -3isize as Hwnd; // HWND_MESSAGE : fenêtre invisible, messages seulement
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            hwnd_message,
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            say("ERROR window");
            return;
        }
        let devices = [
            RawInputDevice { usage_page: 1, usage: 2, flags: RIDEV_INPUTSINK, target: hwnd }, // souris
            RawInputDevice { usage_page: 1, usage: 6, flags: RIDEV_INPUTSINK, target: hwnd }, // clavier
        ];
        if RegisterRawInputDevices(devices.as_ptr(), 2, std::mem::size_of::<RawInputDevice>() as u32) == 0 {
            say("ERROR rawinput");
            return;
        }
        SetTimer(hwnd, 1, 180_000, std::ptr::null());
        say("READY");
        let mut msg = std::mem::zeroed::<Msg>();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
}
