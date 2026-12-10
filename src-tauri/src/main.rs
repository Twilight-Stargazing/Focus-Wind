#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Focus Wind — Backend Tauri v2 (gom gọn trong 1 file giống phong cách main.py)
//! Chặng 1: Dữ liệu tương thích 1.5.0 (%APPDATA%\Focus Wind\), Ghi chú, Tâm trạng, Ảnh nền, Chrome Win11, Thông báo.
//! Chặng 2: Lõi âm thanh rodio (trình phát offline + trộn 6 sound effect) & Windows Media Session.
//! Chặng 3: Khay hệ thống, Hủy/Tạo lại WebView2, Pomodoro & 20-20-20 chạy ngầm, Phím tắt toàn cục, Autostart, Tự cập nhật.
//! Chặng 4: Cửa sổ thứ 2 Glint (Viên thuốc & Thanh bên Widget 6x7), Win32 region/animation, tự ẩn khi fullscreen.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::BufReader;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::menu::MenuBuilder;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    DragDropEvent, LogicalPosition, LogicalSize, Manager, RunEvent, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use walkdir::WalkDir;
use windows::core::PCWSTR;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Foundation::{BOOL, COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateEllipticRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject,
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, OffsetRgn, SetWindowRgn, HGDIOBJ, HRGN,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, RGN_AND, RGN_DIFF, RGN_OR,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ,
};
use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThreadId};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey,
    HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumChildWindows, EnumWindows, GetClassLongPtrW, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic, IsWindowVisible,
    PostThreadMessageW, SetClassLongPtrW, SetWindowLongW, SetWindowPos, ShowWindow,
    TranslateMessage, GET_CLASS_LONG_INDEX, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, MSG,
    SET_WINDOW_POS_FLAGS, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_SHOWNA,
    WM_HOTKEY,
};

const BG_MAX_BYTES: u64 = 40 * (1 << 20);
const BG_SAVE_B64_MAX: usize = 30 * (1 << 20);
const MP_MAX: usize = 500;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_NEW_GROUP: u32 = 0x0000_0208;
const AUDIO_EXTS: &[&str] = &["mp3", "wav", "flac", "ogg", "m4a", "aac", "opus", "wma"];
const AMB_KEYS: &[&str] = &["city", "typing", "fire", "wind", "rain", "lofi"];
const UPDATE_URL: &str =
    "https://raw.githubusercontent.com/Twilight-Stargazing/Focus-Wind/main/latest.json";
const RUN_KEY_SUB: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_APPROVED_SUB: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
const FOLDER_APPROVED_SUB: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\StartupFolder";
const RUN_VAL_NAME: &str = "FocusWind";
const STARTUP_LNK_NAME: &str = "Focus Wind.lnk";
const WM_APP_RELOAD: u32 = 0x8000 + 1;

// Kích thước logic Glint (giống hệt bản Python 1.5.0)
const ISL_W: f64 = 376.0;
const ISL_H: f64 = 76.0;
const ISL_R: f64 = 34.0;
const ISL_EAR: f64 = 18.0;
const PEEK_W: f64 = 144.0;
const PEEK_H: f64 = 12.0;
const PEEK_R: f64 = 12.0;
const SB_W: f64 = 450.0;
const SB_H: f64 = 584.0;
const SB_R: f64 = 18.0;
const SB_PEEK_W: f64 = 8.0;
const SB_PEEK_H: f64 = 120.0;
const SB_PEEK_R: f64 = 4.0;

const HK_ACTIONS: &[(&str, &str)] = &[
    ("glint", "ctrl+shift+i"),
    ("music_play", "ctrl+alt+space"),
    ("music_next", "ctrl+alt+right"),
    ("music_prev", "ctrl+alt+left"),
    ("pomo_toggle", "ctrl+alt+p"),
    ("pomo_skip", "ctrl+alt+s"),
    ("pomo_reset", "ctrl+alt+r"),
    ("note_add", "ctrl+alt+n"),
    ("amb_toggle", "ctrl+alt+m"),
    ("vol_up", ""),
    ("vol_down", ""),
    ("vol_mute", ""),
    ("glint_next", ""),
    ("glint_prev", ""),
    ("glint_dock", ""),
    ("main_toggle", ""),
    ("glint_style", "ctrl+alt+g"),
];

// ============================================================================
// 1. TRẠNG THÁI & ĐƯỜNG DẪN DỮ LIỆU (%APPDATA%\Focus Wind\)
// ============================================================================

struct AppState {
    data_dir: PathBuf,
    save_lock: Mutex<()>,
    mp_now: Mutex<Value>,
    wd_dirty: AtomicBool,
    quit_requested: AtomicBool,
    pending_action: Mutex<Option<String>>,
    pending_update: Mutex<Option<Value>>,
    audio_tx: Sender<AudioCmd>,
    audio_shared: Arc<Mutex<AudioShared>>,
    media_cache: Mutex<MediaCache>,
    hk_tid: AtomicU32,
    hk_gen: AtomicU64,
    hk_suspended: AtomicBool,
    hk_susp_at: Mutex<Option<Instant>>,
    hk_ok: Mutex<HashMap<String, Option<bool>>>,
    glint: Arc<Mutex<GlintCtrl>>,
    glint_op_lock: Mutex<()>,
    st_cache: Mutex<(String, Arc<Value>)>,
    pomo: Mutex<PomoEngine>,
}

impl AppState {
    fn new() -> Self {
        let data_dir = init_data_dir();
        let sounds_dir = find_sounds_dir();
        let (audio_tx, audio_shared) = start_audio_thread(sounds_dir);
        let isl_file = data_dir.join("island.json");
        let state_file = data_dir.join("state.json");
        let init_st: Value = serde_json::from_str(&read_text_or(&state_file, "{}")).unwrap_or_else(|_| json!({}));
        let pomo_eng = PomoEngine::from_state_json(&init_st);
        Self {
            data_dir,
            save_lock: Mutex::new(()),
            mp_now: Mutex::new(Value::Object(Default::default())),
            wd_dirty: AtomicBool::new(false),
            quit_requested: AtomicBool::new(false),
            pending_action: Mutex::new(None),
            pending_update: Mutex::new(None),
            audio_tx,
            audio_shared,
            media_cache: Mutex::new(MediaCache::default()),
            hk_tid: AtomicU32::new(0),
            hk_gen: AtomicU64::new(0),
            hk_suspended: AtomicBool::new(false),
            hk_susp_at: Mutex::new(None),
            hk_ok: Mutex::new(HashMap::new()),
            glint: Arc::new(Mutex::new(GlintCtrl::new(isl_file))),
            glint_op_lock: Mutex::new(()),
            st_cache: Mutex::new((String::new(), Arc::new(Value::Null))),
            pomo: Mutex::new(pomo_eng),
        }
    }

    fn state_path(&self) -> PathBuf {
        self.data_dir.join("state.json")
    }
    fn mp_path(&self) -> PathBuf {
        self.data_dir.join("music.json")
    }
    fn mp_now_path(&self) -> PathBuf {
        self.data_dir.join("music_now.json")
    }
    fn bg_path(&self) -> PathBuf {
        self.data_dir.join("background.jpg")
    }
    fn upd_pref_path(&self) -> PathBuf {
        self.data_dir.join("update.json")
    }
    fn win_pos_path(&self) -> PathBuf {
        self.data_dir.join("win.json")
    }
    fn read_state_json(&self) -> Value {
        let txt = read_text_or(&self.state_path(), "{}");
        serde_json::from_str(&txt).unwrap_or_else(|_| json!({}))
    }
    // Watcher 90ms chỉ parse lại khi file đổi; tránh đọc+parse 11 lần/giây.
    fn read_state_cached(&self) -> Arc<Value> {
        let stamp = state_stamp(&self.state_path());
        let mut c = self.st_cache.lock().unwrap();
        if c.0 != stamp {
            c.0 = stamp;
            c.1 = Arc::new(self.read_state_json());
        }
        c.1.clone()
    }
}

fn find_sounds_dir() -> PathBuf {
    let mut cands = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            cands.push(dir.join("sounds"));
            cands.push(dir.join("resources").join("sounds"));
            if let Some(p1) = dir.parent() {
                cands.push(p1.join("sounds"));
                if let Some(p2) = p1.parent() {
                    cands.push(p2.join("sounds"));
                    cands.push(p2.join("ui").join("sounds"));
                }
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        cands.push(cwd.join("sounds"));
        cands.push(cwd.join("ui").join("sounds"));
        if let Some(p) = cwd.parent() {
            cands.push(p.join("sounds"));
            cands.push(p.join("ui").join("sounds"));
        }
    }
    for c in cands {
        if c.is_dir() && c.join("rain.mp3").is_file() {
            return c;
        }
    }
    PathBuf::from("sounds")
}

fn init_data_dir() -> PathBuf {
    let appdata = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let data = appdata.join("Focus Wind");
    let old_data = appdata.join("RWindUI");
    if !data.exists() && old_data.is_dir() {
        let _ = copy_dir_recursive(&old_data, &data);
    }
    let _ = fs::create_dir_all(&data);
    data
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn write_atomic(lock: &Mutex<()>, path: &Path, data: &[u8]) -> Result<(), String> {
    let _guard = lock.lock().map_err(|_| "Lỗi khóa file".to_string())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn read_text_or(path: &Path, fallback: &str) -> String {
    fs::read_to_string(path).unwrap_or_else(|_| fallback.to_string())
}

fn state_stamp(path: &Path) -> String {
    let Ok(m) = fs::metadata(path) else { return String::new() };
    let t = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{t}-{}", m.len())
}

fn now_secs_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ============================================================================
// 2. LÕI ÂM THANH RODIO (NHẠC OFFLINE + TRỘN 6 SOUND EFFECT CHẠY NGẦM)
// ============================================================================

#[derive(Clone, Debug)]
struct AmbChanState {
    on: bool,
    vol: u8,
}

#[derive(Clone, Debug)]
struct AudioShared {
    amb: HashMap<String, AmbChanState>,
    amb_paused: bool,
    fade: f32,
    mp_path: String,
    mp_playing: bool,
    mp_vol: u8,
    mp_muted: bool,
    mp_loop_one: bool,
    mp_pos: f64,
    mp_dur: f64,
    mp_ended: bool,
    mp_error: String,
    mp_seq: u64,
    mp_pl: Option<i64>,
    mp_idx: i64,
}

impl Default for AudioShared {
    fn default() -> Self {
        let mut amb = HashMap::new();
        for &k in AMB_KEYS {
            amb.insert(k.to_string(), AmbChanState { on: false, vol: 60 });
        }
        Self {
            amb,
            amb_paused: false,
            fade: 1.0,
            mp_path: String::new(),
            mp_playing: false,
            mp_vol: 80,
            mp_muted: false,
            mp_loop_one: false,
            mp_pos: 0.0,
            mp_dur: 0.0,
            mp_ended: false,
            mp_error: String::new(),
            mp_seq: 0,
            mp_pl: None,
            mp_idx: -1,
        }
    }
}

enum AudioCmd {
    AmbSet { key: String, on: bool, vol: u8 },
    AmbPause(bool),
    Fade(f32),
    MpPlay { path: String, vol: u8, loop_one: bool, pl: Option<i64>, idx: i64 },
    MpPause,
    MpResume,
    MpStop,
    MpSeek(f64),
    MpVol(u8),
    MpMute(bool),
    MpLoop(bool),
    MpClearEnded,
}

struct AudioEngine {
    sounds_dir: PathBuf,
    _stream: Option<OutputStream>,
    handle: Option<OutputStreamHandle>,
    amb_sinks: HashMap<String, Sink>,
    mp_sink: Option<Sink>,
    shared: Arc<Mutex<AudioShared>>,
}

impl AudioEngine {
    fn new(sounds_dir: PathBuf, shared: Arc<Mutex<AudioShared>>) -> Self {
        let (stream, handle) = match OutputStream::try_default() {
            Ok((s, h)) => (Some(s), Some(h)),
            Err(_) => (None, None),
        };
        Self {
            sounds_dir,
            _stream: stream,
            handle,
            amb_sinks: HashMap::new(),
            mp_sink: None,
            shared,
        }
    }

    fn ensure_output(&mut self) -> Option<OutputStreamHandle> {
        if self.handle.is_none() {
            if let Ok((s, h)) = OutputStream::try_default() {
                self._stream = Some(s);
                self.handle = Some(h);
            }
        }
        self.handle.clone()
    }

    fn apply_volumes(&mut self) {
        let (amb_copy, fade, mp_vol, mp_muted) = {
            let s = self.shared.lock().unwrap();
            (s.amb.clone(), s.fade, s.mp_vol, s.mp_muted)
        };
        for (k, sink) in &self.amb_sinks {
            let v = amb_copy.get(k).map(|a| a.vol as f32 / 100.0).unwrap_or(0.6);
            sink.set_volume((v * fade).clamp(0.0, 1.0));
        }
        if let Some(sink) = &self.mp_sink {
            let v = if mp_muted { 0.0 } else { mp_vol as f32 / 100.0 };
            sink.set_volume((v * fade).clamp(0.0, 1.0));
        }
    }

    fn handle_cmd(&mut self, cmd: AudioCmd) {
        match cmd {
            AudioCmd::AmbSet { key, on, vol } => {
                if !AMB_KEYS.contains(&key.as_str()) { return; }
                let (paused, fade) = {
                    let mut s = self.shared.lock().unwrap();
                    s.amb.insert(key.clone(), AmbChanState { on, vol: vol.min(100) });
                    (s.amb_paused, s.fade)
                };
                if !on {
                    if let Some(sink) = self.amb_sinks.remove(&key) { sink.stop(); }
                    return;
                }
                let target_vol = ((vol.min(100) as f32 / 100.0) * fade).clamp(0.0, 1.0);
                if let Some(sink) = self.amb_sinks.get(&key) {
                    sink.set_volume(target_vol);
                    if paused { sink.pause(); } else { sink.play(); }
                    return;
                }
                let Some(handle) = self.ensure_output() else { return };
                let file_path = self.sounds_dir.join(format!("{key}.mp3"));
                let Ok(file) = File::open(&file_path) else { return };
                let Ok(decoder) = Decoder::new(BufReader::new(file)) else { return };
                if let Ok(sink) = Sink::try_new(&handle) {
                    sink.set_volume(target_vol);
                    sink.append(decoder.repeat_infinite());
                    if paused { sink.pause(); }
                    self.amb_sinks.insert(key, sink);
                }
            }
            AudioCmd::AmbPause(paused) => {
                {
                    let mut s = self.shared.lock().unwrap();
                    s.amb_paused = paused;
                }
                for sink in self.amb_sinks.values() {
                    if paused { sink.pause(); } else { sink.play(); }
                }
            }
            AudioCmd::Fade(f) => {
                {
                    let mut s = self.shared.lock().unwrap();
                    s.fade = f.clamp(0.0, 1.0);
                }
                self.apply_volumes();
            }
            AudioCmd::MpPlay { path, vol, loop_one, pl, idx } => {
                if let Some(old) = self.mp_sink.take() { old.stop(); }
                let Some(handle) = self.ensure_output() else {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_playing = false;
                    s.mp_error = "Không mở được thiết bị âm thanh".into();
                    return;
                };
                let ok_open = File::open(&path).ok().and_then(|f| Decoder::new(BufReader::new(f)).ok());
                let Some(decoder) = ok_open else {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_path = path;
                    s.mp_playing = false;
                    s.mp_pos = 0.0;
                    s.mp_dur = 0.0;
                    s.mp_ended = false;
                    s.mp_error = "Không mở được tệp nhạc".into();
                    s.mp_pl = pl;
                    s.mp_idx = idx;
                    s.mp_seq += 1;
                    return;
                };
                let dur = decoder.total_duration().map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let Ok(sink) = Sink::try_new(&handle) else {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_playing = false;
                    s.mp_error = "Không tạo được kênh phát".into();
                    return;
                };
                let (muted, fade) = {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_path = path;
                    s.mp_vol = vol.min(100);
                    s.mp_loop_one = loop_one;
                    s.mp_dur = dur;
                    s.mp_pos = 0.0;
                    s.mp_ended = false;
                    s.mp_error.clear();
                    s.mp_playing = true;
                    s.mp_pl = pl;
                    s.mp_idx = idx;
                    s.mp_seq += 1;
                    (s.mp_muted, s.fade)
                };
                let target_vol = if muted { 0.0 } else { (vol.min(100) as f32 / 100.0) * fade };
                sink.set_volume(target_vol.clamp(0.0, 1.0));
                sink.append(decoder);
                self.mp_sink = Some(sink);
            }
            AudioCmd::MpPause => {
                if let Some(sink) = &self.mp_sink { sink.pause(); }
                let mut s = self.shared.lock().unwrap();
                s.mp_playing = false;
            }
            AudioCmd::MpResume => {
                let mut replay: Option<(String, u8, bool, Option<i64>, i64)> = None;
                if let Some(sink) = &self.mp_sink {
                    if sink.empty() {
                        let s = self.shared.lock().unwrap();
                        if !s.mp_path.is_empty() {
                            replay = Some((s.mp_path.clone(), s.mp_vol, s.mp_loop_one, s.mp_pl, s.mp_idx));
                        }
                    } else {
                        sink.play();
                        let mut s = self.shared.lock().unwrap();
                        s.mp_playing = true;
                        s.mp_ended = false;
                    }
                } else {
                    let s = self.shared.lock().unwrap();
                    if !s.mp_path.is_empty() {
                        replay = Some((s.mp_path.clone(), s.mp_vol, s.mp_loop_one, s.mp_pl, s.mp_idx));
                    }
                }
                if let Some((path, vol, loop_one, pl, idx)) = replay {
                    self.handle_cmd(AudioCmd::MpPlay { path, vol, loop_one, pl, idx });
                }
            }
            AudioCmd::MpStop => {
                if let Some(old) = self.mp_sink.take() { old.stop(); }
                let mut s = self.shared.lock().unwrap();
                s.mp_playing = false;
                s.mp_pos = 0.0;
                s.mp_dur = 0.0;
                s.mp_path.clear();
                s.mp_pl = None;
                s.mp_idx = -1;
                s.mp_ended = false;
                s.mp_error.clear();
            }
            AudioCmd::MpSeek(secs) => {
                let target = Duration::from_secs_f64(secs.max(0.0));
                if let Some(sink) = &self.mp_sink { let _ = sink.try_seek(target); }
                let mut s = self.shared.lock().unwrap();
                s.mp_pos = secs.max(0.0);
            }
            AudioCmd::MpVol(vol) => {
                {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_vol = vol.min(100);
                }
                self.apply_volumes();
            }
            AudioCmd::MpMute(muted) => {
                {
                    let mut s = self.shared.lock().unwrap();
                    s.mp_muted = muted;
                }
                self.apply_volumes();
            }
            AudioCmd::MpLoop(loop_one) => {
                let mut s = self.shared.lock().unwrap();
                s.mp_loop_one = loop_one;
            }
            AudioCmd::MpClearEnded => {
                let mut s = self.shared.lock().unwrap();
                s.mp_ended = false;
                s.mp_error.clear();
            }
        }
    }

    fn tick(&mut self) {
        let mut loop_replay = None;
        if let Some(sink) = &self.mp_sink {
            let empty = sink.empty();
            let pos = sink.get_pos().as_secs_f64();
            let mut s = self.shared.lock().unwrap();
            if s.mp_playing && empty {
                if s.mp_loop_one && !s.mp_path.is_empty() {
                    loop_replay = Some((s.mp_path.clone(), s.mp_vol, s.mp_loop_one, s.mp_pl, s.mp_idx));
                } else {
                    s.mp_playing = false;
                    s.mp_ended = true;
                    s.mp_pos = s.mp_dur;
                }
            } else if !empty {
                s.mp_pos = if s.mp_dur > 0.0 { pos.min(s.mp_dur) } else { pos };
            }
        }
        if let Some((path, vol, loop_one, pl, idx)) = loop_replay {
            self.handle_cmd(AudioCmd::MpPlay { path, vol, loop_one, pl, idx });
        }
    }
}

fn start_audio_thread(sounds_dir: PathBuf) -> (Sender<AudioCmd>, Arc<Mutex<AudioShared>>) {
    let (tx, rx) = mpsc::channel::<AudioCmd>();
    let shared = Arc::new(Mutex::new(AudioShared::default()));
    let shared_bg = Arc::clone(&shared);
    std::thread::spawn(move || {
        let mut engine = AudioEngine::new(sounds_dir, shared_bg);
        loop {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(cmd) => {
                    engine.handle_cmd(cmd);
                    while let Ok(more) = rx.try_recv() {
                        engine.handle_cmd(more);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            engine.tick();
        }
    });
    (tx, shared)
}

fn is_audio_file(p: &Path) -> bool {
    p.is_file()
        && p.extension()
            .and_then(|e| e.to_str())
            .map(|e| AUDIO_EXTS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

fn mp_expand(paths: Vec<PathBuf>, room: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let limit = room.min(MP_MAX);
    for p in paths {
        if out.len() >= limit { break; }
        if p.is_dir() {
            let mut entries: Vec<PathBuf> = WalkDir::new(&p)
                .into_iter()
                .filter_map(|e| e.ok())
                .map(|e| e.into_path())
                .filter(|x| is_audio_file(x))
                .collect();
            entries.sort();
            for fp in entries {
                if out.len() >= limit { break; }
                let s = fp.to_string_lossy().to_string();
                if seen.insert(s.clone()) { out.push(s); }
            }
        } else if is_audio_file(&p) {
            let s = p.to_string_lossy().to_string();
            if seen.insert(s.clone()) { out.push(s); }
        }
    }
    out
}

fn mp_pick(window: &WebviewWindow, room: usize) -> Vec<String> {
    let win = window.clone();
    let picked = dialog_thread(move || {
        rfd::FileDialog::new()
            .set_title("Chọn file nhạc")
            .set_parent(&win)
            .add_filter("Tệp âm thanh", AUDIO_EXTS)
            .pick_files()
    })
    .flatten();
    let Some(paths) = picked else { return Vec::new() };
    mp_expand(paths, room)
}

// ============================================================================
// 3. WINDOWS MEDIA SESSION (SPOTIFY / YOUTUBE / CHROME...)
// ============================================================================

#[derive(Default)]
struct MediaCache {
    site_cache: HashMap<String, String>,
    site_miss: HashMap<String, Instant>,
}

const SITES: &[&str] = &[
    "YouTube Music", "YouTube", "SoundCloud", "Spotify", "Zing MP3",
    "NhacCuaTui", "Apple Music", "Deezer", "TikTok", "Facebook",
];
const APPS: &[(&str, &str)] = &[
    ("spotify", "Spotify"), ("brave", "Brave"), ("chrome", "Chrome"),
    ("msedge", "Edge"), ("edge", "Edge"), ("firefox", "Firefox"),
    ("opera", "Opera"), ("vivaldi", "Vivaldi"), ("coccoc", "Cốc Cốc"),
    ("applemusic", "Apple Music"), ("zune", "Media Player"), ("vlc", "VLC"),
];
const BROWSERS: &[&str] = &["Brave", "Chrome", "Edge", "Firefox", "Opera", "Vivaldi", "Cốc Cốc"];

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd).as_bool() {
        let len = GetWindowTextLengthW(hwnd);
        if len > 0 {
            let mut buf = vec![0u16; (len + 1) as usize];
            let read = GetWindowTextW(hwnd, &mut buf);
            if read > 0 {
                let s = String::from_utf16_lossy(&buf[..read as usize]);
                let out = &mut *(lparam.0 as *mut Vec<String>);
                out.push(s);
            }
        }
    }
    BOOL(1)
}

fn window_titles() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(enum_win_cb), LPARAM(&mut out as *mut Vec<String> as isize));
    }
    out
}

fn is_own_aumid(aumid: &str) -> bool {
    let a = aumid.to_lowercase();
    !a.is_empty()
        && (a.contains("webview2")
            || a.contains("rwindui")
            || a.contains("focuswind")
            || a.contains("focus wind")
            || a.contains("focus-wind"))
}

fn pick_media_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    if let Ok(cur) = mgr.GetCurrentSession() {
        if let Ok(id) = cur.SourceAppUserModelId() {
            if !is_own_aumid(&id.to_string_lossy()) {
                return Some(cur);
            }
        }
    }
    let list = mgr.GetSessions().ok()?;
    let mut first_other = None;
    let count = list.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(s) = list.GetAt(i) else { continue };
        let id = s.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default();
        if is_own_aumid(&id) { continue; }
        if let Ok(info) = s.GetPlaybackInfo() {
            if let Ok(status) = info.PlaybackStatus() {
                if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
                    return Some(s);
                }
            }
        }
        if first_other.is_none() { first_other = Some(s); }
    }
    first_other
}

fn guess_media_source(cache: &Mutex<MediaCache>, aumid: &str, title: &str) -> Option<String> {
    let low = aumid.to_lowercase();
    let app = APPS
        .iter()
        .find(|(k, _)| low.contains(*k))
        .map(|(_, n)| (*n).to_string())
        .or_else(|| {
            let tail = aumid.split('!').last().unwrap_or("").replace(".exe", "").trim().to_string();
            if tail.is_empty() { None } else { Some(tail) }
        });
    let app_name = app?;
    if !BROWSERS.contains(&app_name.as_str()) || title.is_empty() {
        return Some(app_name);
    }
    if let Ok(c) = cache.lock() {
        if let Some(hit) = c.site_cache.get(title) { return Some(hit.clone()); }
        if let Some(until) = c.site_miss.get(title) {
            if *until > Instant::now() { return Some(app_name); }
        }
    }
    let key: String = title.to_lowercase().chars().take(30).collect();
    for win_t in window_titles() {
        let wt_low = win_t.to_lowercase();
        if wt_low.contains(&key) {
            for &site in SITES {
                if wt_low.contains(&site.to_lowercase()) {
                    if let Ok(mut c) = cache.lock() {
                        if c.site_cache.len() > 50 { c.site_cache.clear(); }
                        c.site_cache.insert(title.to_string(), site.to_string());
                    }
                    return Some(site.to_string());
                }
            }
        }
    }
    if let Ok(mut c) = cache.lock() {
        if c.site_miss.len() > 50 { c.site_miss.clear(); }
        c.site_miss.insert(title.to_string(), Instant::now() + Duration::from_secs(10));
    }
    Some(app_name)
}

fn now_playing_external(cache: &Mutex<MediaCache>) -> Option<Value> {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().ok()?.get().ok()?;
    let session = pick_media_session(&mgr)?;
    let props = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let title = props.Title().map(|h| h.to_string_lossy()).unwrap_or_default();
    let artist = props.Artist().map(|h| h.to_string_lossy()).unwrap_or_default();
    let playing = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|i| i.PlaybackStatus().ok())
        .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
    let aumid = session.SourceAppUserModelId().map(|h| h.to_string_lossy()).unwrap_or_default();
    let src = guess_media_source(cache, &aumid, &title);
    Some(json!({
        "title": title,
        "artist": artist,
        "playing": playing,
        "src": src,
    }))
}

fn media_control_external(cmd: &str) -> bool {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else { return false };
    let Ok(mgr) = op.get() else { return false };
    let Some(session) = pick_media_session(&mgr) else { return false };
    let res = match cmd {
        "prev" => session.TrySkipPreviousAsync().ok().and_then(|o| o.get().ok()),
        "next" => session.TrySkipNextAsync().ok().and_then(|o| o.get().ok()),
        "play" => session.TryTogglePlayPauseAsync().ok().and_then(|o| o.get().ok()),
        _ => None,
    };
    res.unwrap_or(false)
}

fn send_vk(vk: u16) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: Default::default(), time: 0, dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: KEYEVENTF_KEYUP, time: 0, dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe { let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32); }
}

fn get_mp_now_state(state: &AppState) -> Value {
    if let Ok(g) = state.mp_now.lock() {
        if g.get("title").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false) {
            return g.clone();
        }
    }
    if let Ok(txt) = fs::read_to_string(state.mp_now_path()) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            let has_title = v.get("title").and_then(|x| x.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
            let ts = v.get("t").and_then(|x| x.as_f64()).unwrap_or(0.0);
            if has_title && now_secs_f64() - ts < 7200.0 { return v; }
        }
    }
    json!({})
}

fn mp_is_active(state: &AppState) -> bool {
    let own = get_mp_now_state(state);
    let own_has = own.get("title").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
    if !own_has { return false; }
    let own_playing = own.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
    if own_playing { return true; }
    let own_t = own.get("t").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if now_secs_f64() - own_t >= 600.0 { return false; }
    let ext_playing = now_playing_external(&state.media_cache)
        .and_then(|v| v.get("playing").and_then(|p| p.as_bool()))
        .unwrap_or(false);
    !ext_playing
}

fn combined_media(state: &AppState) -> Value {
    let ext = now_playing_external(&state.media_cache);
    let own = get_mp_now_state(state);
    let own_has = own.get("title").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
    let own_playing = own.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
    let ext_playing = ext.as_ref().and_then(|v| v.get("playing")).and_then(|v| v.as_bool()).unwrap_or(false);
    if own_has && (own_playing || !ext_playing) { own } else { ext.unwrap_or(Value::Null) }
}

fn press_media(app: &tauri::AppHandle, state: &AppState, name: &str) {
    if mp_is_active(state) {
        if let Some(w) = app.get_webview_window("main") {
            let arg = serde_json::to_string(name).unwrap_or_else(|_| "\"play\"".into());
            let _ = w.eval(&format!("window.mpKey&&window.mpKey({arg})"));
            return;
        }
        match name {
            "play" => {
                let playing = state.audio_shared.lock().map(|s| s.mp_playing).unwrap_or(false);
                let _ = state.audio_tx.send(if playing { AudioCmd::MpPause } else { AudioCmd::MpResume });
                update_mp_now_playing_flag(state, !playing);
                return;
            }
            "next" | "prev" => {
                if step_track_headless(state, name == "next") { return; }
            }
            _ => {}
        }
    }
    if media_control_external(name) { return; }
    let vk = match name { "prev" => 0xB1, "play" => 0xB3, "next" => 0xB0, _ => 0 };
    if vk != 0 { send_vk(vk); }
}

fn update_mp_now_playing_flag(state: &AppState, playing: bool) {
    let mut cur = get_mp_now_state(state);
    if let Some(obj) = cur.as_object_mut() {
        if obj.contains_key("title") {
            obj.insert("playing".into(), json!(playing));
            obj.insert("t".into(), json!(now_secs_f64()));
            if let Ok(mut g) = state.mp_now.lock() { *g = cur.clone(); }
            let _ = write_atomic(&state.save_lock, &state.mp_now_path(), cur.to_string().as_bytes());
        }
    }
}

fn press_volume(app: &tauri::AppHandle, state: &AppState, kind: &str) {
    if mp_is_active(state) {
        if let Some(w) = app.get_webview_window("main") {
            let arg = serde_json::to_string(kind).unwrap_or_else(|_| "\"up\"".into());
            let _ = w.eval(&format!("window.mpVol&&window.mpVol({arg})"));
            return;
        }
        let (vol, muted) = {
            let s = state.audio_shared.lock().unwrap();
            (s.mp_vol, s.mp_muted)
        };
        if kind == "mute" {
            let _ = state.audio_tx.send(AudioCmd::MpMute(!muted));
        } else {
            let next = if kind == "up" { vol.saturating_add(5).min(100) } else { vol.saturating_sub(5) };
            let _ = state.audio_tx.send(AudioCmd::MpMute(false));
            let _ = state.audio_tx.send(AudioCmd::MpVol(next));
        }
        return;
    }
    let vk = match kind { "up" => 0xAF, "down" => 0xAE, "mute" => 0xAD, _ => 0 };
    if vk != 0 { send_vk(vk); }
}

fn step_track_headless(state: &AppState, forward: bool) -> bool {
    let Ok(raw) = fs::read_to_string(state.mp_path()) else { return false };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else { return false };
    let (cur_pl, cur_idx, vol, loop_one) = {
        let s = state.audio_shared.lock().unwrap();
        (s.mp_pl, s.mp_idx, s.mp_vol, s.mp_loop_one)
    };
    let Some(pl_id) = cur_pl else { return false };
    let Some(ls) = v.get("ls").and_then(|x| x.as_array()) else { return false };
    let Some(pl) = ls.iter().find(|l| l.get("id").and_then(|i| i.as_i64()) == Some(pl_id)) else { return false };
    let Some(tracks) = pl.get("t").and_then(|x| x.as_array()) else { return false };
    if tracks.is_empty() { return false; }
    let n = tracks.len() as i64;
    let next_idx = if forward { (cur_idx + 1).rem_euclid(n) } else { (cur_idx - 1).rem_euclid(n) };
    let Some(path) = tracks.get(next_idx as usize).and_then(|x| x.as_str()) else { return false };
    let pl_name = pl.get("n").and_then(|x| x.as_str()).unwrap_or("Playlist");
    let title = Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or(path);
    let _ = state.audio_tx.send(AudioCmd::MpPlay {
        path: path.to_string(), vol, loop_one, pl: Some(pl_id), idx: next_idx,
    });
    let obj = json!({
        "title": title.chars().take(200).collect::<String>(),
        "artist": pl_name.chars().take(80).collect::<String>(),
        "src": "Focus Wind",
        "playing": true,
        "t": now_secs_f64()
    });
    if let Ok(mut g) = state.mp_now.lock() { *g = obj.clone(); }
    let _ = write_atomic(&state.save_lock, &state.mp_now_path(), obj.to_string().as_bytes());
    true
}

// ============================================================================
// 4. GLINT (VIÊN THUỐC + THANH BÊN WIDGET 6x7 + WIN32 REGION & ANIMATION)
// ============================================================================

#[derive(Clone, Copy)]
struct GlintPrefs {
    on: bool,
    hover_open: bool,
}

#[derive(Clone, Copy)]
struct GlintShape {
    bw: f64,
    top: f64,
    h: f64,
    rt: f64,
    rb: f64,
    ear: f64,
}

fn out_cubic(t: f64) -> f64 {
    1.0 - (1.0 - t).powi(3)
}
fn in_quad(t: f64) -> f64 {
    t * t
}
fn io_smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}
fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = if x <= a { 0.0 } else if x >= b { 1.0 } else { (x - a) / (b - a) };
    t * t * (3.0 - 2.0 * t)
}

fn lerp_shape(a: GlintShape, b: GlintShape, u: f64) -> GlintShape {
    GlintShape {
        bw: a.bw + (b.bw - a.bw) * u,
        top: a.top + (b.top - a.top) * u,
        h: a.h + (b.h - a.h) * u,
        rt: a.rt + (b.rt - a.rt) * u,
        rb: a.rb + (b.rb - a.rb) * u,
        ear: a.ear + (b.ear - a.ear) * u,
    }
}

fn exit_kf_at(ms: f64) -> GlintShape {
    let k0 = GlintShape { bw: 376.0, top: 0.0, h: 76.0, rt: 0.0, rb: 34.0, ear: 18.0 };
    let k1 = GlintShape { bw: 144.0, top: 0.0, h: 12.0, rt: 0.0, rb: 12.0, ear: 0.0 };
    let k2 = GlintShape { bw: 169.0, top: 63.0, h: 46.0, rt: 23.0, rb: 23.0, ear: 0.0 };
    let k3 = GlintShape { bw: 376.0, top: 48.0, h: 76.0, rt: 34.0, rb: 34.0, ear: 0.0 };
    if ms < 200.0 {
        lerp_shape(k0, k1, io_smooth(ms / 200.0))
    } else if ms < 340.0 {
        lerp_shape(k1, k2, io_smooth((ms - 200.0) / 140.0))
    } else if ms < 820.0 {
        lerp_shape(k2, k3, out_cubic((ms - 340.0) / 480.0))
    } else {
        k3
    }
}

fn read_glint_style(st: &Value) -> String {
    if st.get("gs").and_then(|v| v.as_str()) == Some("sidebar") {
        "sidebar".to_string()
    } else {
        "island".to_string()
    }
}

fn read_glint_prefs(st: &Value) -> GlintPrefs {
    let gh = st.get("gh").and_then(|v| v.as_object());
    let on = gh.and_then(|m| m.get("on")).and_then(|v| v.as_bool()).unwrap_or(true);
    let hover_open = gh.and_then(|m| m.get("open")).and_then(|v| v.as_str()) != Some("click");
    GlintPrefs { on, hover_open }
}

fn fx_on_state(st: &Value) -> bool {
    !st.get("ram").and_then(|v| v.as_bool()).unwrap_or(false)
}

fn trim_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(
            GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
        );
    }
}

fn monitor_rect_at(x: i32, y: i32) -> Option<RECT> {
    unsafe {
        let hm = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL);
        if hm.0.is_null() { return None; }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(hm, &mut mi).as_bool() { Some(mi.rcMonitor) } else { None }
    }
}

fn hwnd_rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(hwnd, &mut r); }
    r
}

fn harden_glint_hwnd(hwnd: HWND) {
    unsafe {
        let s = GetWindowLongW(hwnd, GWL_STYLE);
        let clear_s = (0x00C0_0000u32 | 0x0004_0000 | 0x0008_0000 | 0x0002_0000 | 0x0001_0000) as i32;
        let _ = SetWindowLongW(hwnd, GWL_STYLE, s & !clear_s);

        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let clear_ex = (0x1u32 | 0x100 | 0x200 | 0x20000 | 0x40000) as i32;
        let add_ex = (0x80u32 | 0x0800_0000) as i32;
        let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, (ex & !clear_ex) | add_ex);

        let cs = GetClassLongPtrW(hwnd, GET_CLASS_LONG_INDEX(-26));
        let _ = SetClassLongPtrW(hwnd, GET_CLASS_LONG_INDEX(-26), (cs & !0x20000usize) as isize);

        let one: i32 = 1;
        let no_color: u32 = 0xFFFF_FFFE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(2), &one as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(3), &one as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(33), &one as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(34), &no_color as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(35), &no_color as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(38), &one as *const _ as *const c_void, 4);

        let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 0, cyBottomHeight: 0 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        let _ = SetWindowPos(
            hwnd, None, 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

fn is_fullscreen_other(glint_hwnd: usize, main_hwnd: usize) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() { return false; }
        let fgi = fg.0 as usize;
        if fgi == glint_hwnd || (main_hwnd != 0 && fgi == main_hwnd) {
            return false;
        }
        if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, &mut cls);
        if n > 0 {
            let name = String::from_utf16_lossy(&cls[..n as usize]);
            if matches!(
                name.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
            ) {
                return false;
            }
        }
        let mut wr = RECT::default();
        if GetWindowRect(fg, &mut wr).is_err() { return false; }
        let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if hm.0.is_null() { return false; }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() { return false; }
        let mr = mi.rcMonitor;
        wr.left <= mr.left && wr.top <= mr.top && wr.right >= mr.right && wr.bottom >= mr.bottom
    }
}

#[derive(Clone, PartialEq)]
struct RegionKey {
    w: i32,
    ht: i32,
    dock: bool,
    collapsed: bool,
    style: String,
    sb_left: bool,
}

struct GlintCtrl {
    hwnd_raw: usize,
    w: i32,
    ht: i32,
    scale: f64,
    style: String,
    sb_left: bool,
    vis: bool,
    hidden_fs: bool,
    dock: bool,
    collapsed: bool,
    pinned: bool,
    dragging: bool,
    drag_at: Option<Instant>,
    busy: bool,
    busy_at: Option<Instant>,
    dock_fx: bool,
    job: u64,
    ended_seq: u64,
    morph: Option<f64>,
    mgrow: bool,
    shape: Option<GlintShape>,
    rd: Option<RegionKey>,
    was_down: bool,
    hover_since: Option<Instant>,
    grace_until: Instant,
    preview_until: Option<Instant>,
    pv_restore: Option<(i32, i32)>,
    file: PathBuf,
}

impl GlintCtrl {
    fn new(file: PathBuf) -> Self {
        let mut pinned = false;
        let mut sb_left = false;
        if let Ok(txt) = fs::read_to_string(&file) {
            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                pinned = v.get("pin").and_then(|b| b.as_bool()).unwrap_or(false);
                sb_left = v.get("sb_left").and_then(|b| b.as_bool()).unwrap_or(false);
            }
        }
        Self {
            hwnd_raw: 0,
            w: 0,
            ht: 0,
            scale: 1.0,
            style: "island".into(),
            sb_left,
            vis: false,
            hidden_fs: false,
            dock: false,
            collapsed: false,
            pinned,
            dragging: false,
            drag_at: None,
            busy: false,
            busy_at: None,
            dock_fx: false,
            job: 0,
            ended_seq: 0,
            morph: None,
            mgrow: false,
            shape: None,
            rd: None,
            was_down: false,
            hover_since: None,
            grace_until: Instant::now(),
            preview_until: None,
            pv_restore: None,
            file,
        }
    }

    fn hwnd(&self) -> Option<HWND> {
        if self.hwnd_raw == 0 { None } else { Some(HWND(self.hwnd_raw as *mut c_void)) }
    }

    fn px(&self, v: f64) -> i32 {
        let bh = if self.style == "sidebar" { SB_H } else { ISL_H };
        if self.ht > 0 {
            (v * self.ht as f64 / bh).round() as i32
        } else {
            (v * self.scale).round() as i32
        }
    }

    fn add_ears(rg: HRGN, w: i32, e: i32, left_x: Option<i32>, right_x: Option<i32>) {
        if e <= 1 { return; }
        let lx = left_x.unwrap_or(e);
        let rx = right_x.unwrap_or(w - e);
        unsafe {
            for (inner, side) in [(lx, -1), (rx, 1)] {
                let outer = inner + side * e;
                let (ear, hole) = if side < 0 {
                    (CreateRectRgn(outer, 0, inner, e), CreateEllipticRgn(outer - e, 0, outer + e, 2 * e))
                } else {
                    (CreateRectRgn(inner, 0, outer, e), CreateEllipticRgn(outer - e, 0, outer + e, 2 * e))
                };
                let _ = CombineRgn(ear, ear, hole, RGN_DIFF);
                let _ = CombineRgn(rg, rg, ear, RGN_OR);
                let _ = DeleteObject(HGDIOBJ(hole.0));
                let _ = DeleteObject(HGDIOBJ(ear.0));
            }
        }
    }

    fn build_region(&self, w: i32, ht: i32) -> HRGN {
        unsafe {
            if self.style == "sidebar" {
                if let Some(t) = self.morph {
                    let t = t.clamp(0.0, 1.0);
                    let pw = w.min(self.px(SB_PEEK_W));
                    let ph = ht.min(self.px(SB_PEEK_H));
                    let pr = self.px(SB_PEEK_R).max(1);
                    let br = self.px(SB_R);
                    let u = smoothstep(0.0, 1.0, t);
                    let y0 = (((ht - ph) / 2) as f64 * (1.0 - u)).round() as i32;
                    let y1 = (((ht + ph) / 2) as f64 + (ht - (ht + ph) / 2) as f64 * u).round() as i32;
                    let rr = (pr as f64 + (br - pr) as f64 * u).round() as i32;
                    if self.sb_left {
                        let x1 = (pw as f64 + (w - pw) as f64 * u).round() as i32;
                        return CreateRoundRectRgn(0, y0, x1 + 1, y1 + 1, 2 * rr, 2 * rr);
                    }
                    let x0 = ((w - pw) as f64 * (1.0 - u)).round() as i32;
                    return CreateRoundRectRgn(x0, y0, w, y1 + 1, 2 * rr, 2 * rr);
                }
                if self.collapsed {
                    let pw = w.min(self.px(SB_PEEK_W));
                    let ph = ht.min(self.px(SB_PEEK_H));
                    let pr = self.px(SB_PEEK_R).max(1);
                    let y0 = (ht - ph) / 2;
                    // viên thuốc thu gọn: nằm TRỌN trong cửa sổ (bo cả 4 góc) để khi kéo cửa sổ ra giữa màn hình
                    // vẫn hiện nguyên hình, không bị mép cửa sổ cắt mất nửa
                    if self.sb_left {
                        return CreateRoundRectRgn(0, y0, pw, y0 + ph, 2 * pr, 2 * pr);
                    }
                    return CreateRoundRectRgn(w - pw, y0, w, y0 + ph, 2 * pr, 2 * pr);
                }
                let r = self.px(SB_R);
                if self.sb_left {
                    return CreateRoundRectRgn(-r, 0, w + 1, ht + 1, 2 * r, 2 * r);
                }
                return CreateRoundRectRgn(0, 0, w + r + 1, ht + 1, 2 * r, 2 * r);
            }
            if let Some(s) = self.shape {
                let bw = (s.bw.round() as i32).max(2);
                let h = s.h.round() as i32;
                let top = s.top.round() as i32;
                if h < 2 { return CreateRectRgn(0, 0, 0, 0); }
                let rt = (s.rt.round() as i32).min(h / 2).min(bw / 2).max(1);
                let rb = (s.rb.round() as i32).min(h - rt).min(bw / 2).max(1);
                let x0 = ((w - bw) as f64 / 2.0).round() as i32;
                let x1 = x0 + bw;
                let rg = CreateRoundRectRgn(x0, top - rb, x1 + 1, top + h + 1, 2 * rb, 2 * rb);
                let up = CreateRoundRectRgn(x0, top, x1 + 1, top + h + rt + 1, 2 * rt, 2 * rt);
                let _ = CombineRgn(rg, rg, up, RGN_AND);
                let _ = DeleteObject(HGDIOBJ(up.0));
                let ee = s.ear.round() as i32;
                if ee > 1 && top <= 0 {
                    Self::add_ears(rg, w, ee, Some(x0), Some(x1));
                }
                return rg;
            }
            if let Some(t) = self.morph {
                let t = t.clamp(0.0, 1.0);
                if !self.dock {
                    let w2 = (w as f64 * (0.45 + 0.55 * t)).round() as i32;
                    let h2 = (ht as f64 * (0.6 + 0.4 * t)).round() as i32;
                    let x0 = (w - w2) / 2;
                    let y0 = (ht - h2) / 2;
                    let r = self.px(ISL_R).min(h2 / 2);
                    return CreateRoundRectRgn(x0, y0, x0 + w2 + 1, y0 + h2 + 1, 2 * r, 2 * r);
                }
                let emax = self.px(ISL_EAR);
                let pw = w.min(self.px(PEEK_W));
                let ph = ht.min(self.px(PEEK_H));
                let pr = self.px(PEEK_R).max(1);
                let br = self.px(ISL_R);
                let (u, v, e_f) = if self.mgrow {
                    (smoothstep(0.3, 1.0, t), smoothstep(0.0, 0.8, t), smoothstep(0.75, 1.0, t))
                } else {
                    let p = 1.0 - t;
                    (1.0 - smoothstep(0.0, 0.55, p), 1.0 - smoothstep(0.2, 1.0, p), 1.0 - smoothstep(0.0, 0.25, p))
                };
                let x0 = ((w - pw) as f64 / 2.0 + (emax as f64 - (w - pw) as f64 / 2.0) * u).round() as i32;
                let x1 = ((w + pw) as f64 / 2.0 + ((w - emax) as f64 - (w + pw) as f64 / 2.0) * u).round() as i32;
                let h = (ph as f64 + (ht - ph) as f64 * v).round() as i32;
                let rr = (pr as f64 + (br - pr) as f64 * v).round() as i32;
                let rg = CreateRoundRectRgn(x0, -rr, x1 + 1, h + 1, 2 * rr, 2 * rr);
                if e_f > 0.02 {
                    let e = (emax as f64 * e_f).round() as i32;
                    if e > 1 { Self::add_ears(rg, w, e, Some(x0), Some(x1)); }
                }
                return rg;
            }
            if !self.dock {
                let r = self.px(ISL_R);
                return CreateRoundRectRgn(0, 0, w + 1, ht + 1, 2 * r, 2 * r);
            }
            if self.collapsed {
                let tw = w.min(self.px(PEEK_W));
                let th = ht.min(self.px(PEEK_H));
                let rr = self.px(PEEK_R).max(1);
                let x0 = (w - tw) / 2;
                return CreateRoundRectRgn(x0, -rr, x0 + tw + 1, th + 1, 2 * rr, 2 * rr);
            }
            let r = self.px(ISL_R);
            let e = self.px(ISL_EAR);
            let rg = CreateRoundRectRgn(e, -r, w - e + 1, ht + 1, 2 * r, 2 * r);
            Self::add_ears(rg, w, e, None, None);
            rg
        }
    }

    fn clip_children(&self) {
        let Some(hwnd) = self.hwnd() else { return };
        let top = hwnd_rect(hwnd);
        let mut kids: Vec<HWND> = Vec::new();
        unsafe extern "system" fn cb(k: HWND, lp: LPARAM) -> BOOL {
            let v = &mut *(lp.0 as *mut Vec<HWND>);
            v.push(k);
            BOOL(1)
        }
        unsafe { let _ = EnumChildWindows(hwnd, Some(cb), LPARAM(&mut kids as *mut Vec<HWND> as isize)); }
        for k in kids {
            let mut r = RECT::default();
            if unsafe { GetWindowRect(k, &mut r).is_err() } { continue; }
            let rg = self.build_region(self.w, self.ht);
            unsafe {
                let _ = OffsetRgn(rg, top.left - r.left, top.top - r.top);
                if SetWindowRgn(k, rg, true) == 0 {
                    let _ = DeleteObject(HGDIOBJ(rg.0));
                }
            }
        }
    }

    fn fit(&mut self, force: bool) {
        let Some(hwnd) = self.hwnd() else { return };
        let r = hwnd_rect(hwnd);
        let w = r.right - r.left;
        let ht = r.bottom - r.top;
        if w <= 0 || ht <= 0 { return; }
        let key = RegionKey { w, ht, dock: self.dock, collapsed: self.collapsed, style: self.style.clone(), sb_left: self.sb_left };
        if force || self.rd.as_ref() != Some(&key) {
            self.w = w;
            self.ht = ht;
            self.rd = Some(key);
            let rg = self.build_region(w, ht);
            unsafe {
                if SetWindowRgn(hwnd, rg, true) == 0 {
                    let _ = DeleteObject(HGDIOBJ(rg.0));
                }
            }
            self.clip_children();
        }
    }

    fn apply_morph(&mut self, t: f64) {
        let Some(hwnd) = self.hwnd() else { return };
        let r = hwnd_rect(hwnd);
        let w = r.right - r.left;
        let ht = r.bottom - r.top;
        if w <= 0 || ht <= 0 { return; }
        self.w = w;
        self.ht = ht;
        self.morph = Some(t);
        let rg = self.build_region(w, ht);
        unsafe {
            if SetWindowRgn(hwnd, rg, true) == 0 {
                let _ = DeleteObject(HGDIOBJ(rg.0));
            }
        }
        self.clip_children();
    }

    fn apply_shape(&mut self, s: Option<GlintShape>) {
        let Some(hwnd) = self.hwnd() else { return };
        let r = hwnd_rect(hwnd);
        let w = r.right - r.left;
        let ht = r.bottom - r.top;
        if w <= 0 || ht <= 0 { return; }
        self.w = w;
        self.ht = ht;
        self.shape = s;
        let rg = self.build_region(w, ht);
        unsafe {
            if SetWindowRgn(hwnd, rg, true) == 0 {
                let _ = DeleteObject(HGDIOBJ(rg.0));
            }
        }
        self.clip_children();
    }

    fn place(&self, x: i32, y: i32, flags: SET_WINDOW_POS_FLAGS) {
        let Some(hwnd) = self.hwnd() else { return };
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | flags);
        }
    }

    fn clamp(&self, x: i32, y: i32, cx: i32, cy: i32) -> (i32, i32) {
        let (l, t, r, b) = if let Some(m) = monitor_rect_at(cx, cy) {
            (m.left, m.top, m.right, m.bottom)
        } else {
            unsafe {
                let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
                let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
                (vx, vy, vx + vw, vy + vh)
            }
        };
        (x.clamp(l, r - self.w), y.clamp(t, b - self.ht))
    }

    fn spot(&mut self) -> (i32, i32, bool) {
        if self.style == "sidebar" {
            if let Ok(txt) = fs::read_to_string(&self.file) {
                if let Ok(p) = serde_json::from_str::<Value>(&txt) {
                    self.pinned = p.get("pin").and_then(|v| v.as_bool()).unwrap_or(self.pinned);
                    self.sb_left = p.get("sb_left").and_then(|v| v.as_bool()).unwrap_or(self.sb_left);
                }
            }
            if let Some(m) = monitor_rect_at(0, 0) {
                let x = if self.sb_left { m.left } else { m.right - self.w };
                return (x, m.top + (m.bottom - m.top - self.ht) / 2, true);
            }
            let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            let x = if self.sb_left { 0 } else { sw - self.w };
            return (x, (sh - self.ht) / 2, true);
        }
        if let Ok(txt) = fs::read_to_string(&self.file) {
            if let Ok(p) = serde_json::from_str::<Value>(&txt) {
                self.pinned = p.get("pin").and_then(|v| v.as_bool()).unwrap_or(false);
                if p.get("v").and_then(|v| v.as_i64()) == Some(2) {
                    if let (Some(x), Some(y)) = (
                        p.get("x").and_then(|v| v.as_i64()).map(|i| i as i32),
                        p.get("y").and_then(|v| v.as_i64()).map(|i| i as i32),
                    ) {
                        if (x, y) != (0, 0) && monitor_rect_at(x + self.w / 2, y + self.ht / 2).is_some() {
                            let dk = p.get("dock").and_then(|v| v.as_bool()).unwrap_or(false);
                            return (x, y, dk);
                        }
                    }
                }
            }
        }
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        ((sw - self.w) / 2, ((self.ht as f64 * 0.3).round() as i32).max(12), false)
    }

    fn save_pos(&self) {
        if self.style == "sidebar" {
            let mut p = fs::read_to_string(&self.file)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .filter(|v| v.is_object())
                .unwrap_or_else(|| json!({ "v": 2 }));
            if let Some(obj) = p.as_object_mut() {
                obj.insert("pin".into(), json!(self.pinned));
                obj.insert("sb_left".into(), json!(self.sb_left));
            }
            let _ = fs::write(&self.file, p.to_string());
            return;
        }
        let Some(hwnd) = self.hwnd() else { return };
        let r = hwnd_rect(hwnd);
        let k = if self.dock { self.px(ISL_EAR) } else { 0 };
        let payload = json!({
            "x": r.left + k,
            "y": r.top,
            "dock": self.dock,
            "pin": self.pinned,
            "v": 2
        });
        let _ = fs::write(&self.file, payload.to_string());
    }

    fn cfg_json(&self, st: &Value, sw: bool) -> Value {
        let gh = read_glint_prefs(st);
        json!({
            "pin": self.pinned,
            "dock": self.dock,
            "collapsed": self.collapsed,
            "gs": self.style,
            "sb_left": self.sb_left,
            "sw": sw,
            "gh": { "on": gh.on, "open": if gh.hover_open { "hover" } else { "click" } }
        })
    }

    fn hit(&self, x: i32, y: i32) -> bool {
        let Some(hwnd) = self.hwnd() else { return false };
        let r = hwnd_rect(hwnd);
        if self.style == "sidebar" {
            if self.collapsed {
                let tw = self.px(SB_PEEK_W) + self.px(10.0);
                let th = self.px(SB_PEEK_H) + self.px(16.0);
                let y0 = (r.top + r.bottom - th) / 2;
                if self.sb_left {
                    return r.left - 4 <= x && x <= r.left + tw && y0 <= y && y < y0 + th;
                }
                return r.right - tw <= x && x <= r.right + 4 && y0 <= y && y < y0 + th;
            }
            return r.left <= x && x <= r.right + 4 && r.top <= y && y < r.bottom;
        }
        if self.collapsed {
            let tw = self.px(PEEK_W);
            let th = self.px(PEEK_H);
            let x0 = (r.left + r.right - tw) / 2;
            return x0 <= x && x < x0 + tw && r.top <= y && y < r.top + th;
        }
        if self.dock {
            let e = self.px(ISL_EAR);
            return r.left + e <= x && x < r.right - e && r.top <= y && y < r.bottom;
        }
        r.left <= x && x < r.right && r.top <= y && y < r.bottom
    }

    fn set_dock_raw(&mut self, on: bool, x: Option<i32>, y: Option<i32>, shape: Option<GlintShape>) {
        let Some(hwnd) = self.hwnd() else { return };
        let r = hwnd_rect(hwnd);
        let e = self.px(ISL_EAR);
        let k_old = if self.dock { e } else { 0 };
        let pw = r.right - r.left - 2 * k_old;
        let x0 = x.unwrap_or(r.left + k_old);
        let y0 = y.unwrap_or(r.top);
        self.dock = on;
        self.collapsed = false;
        self.morph = None;
        self.shape = shape;
        if self.busy { self.job += 1; }
        self.busy = false;
        let k_new = if self.dock { e } else { 0 };
        unsafe {
            let _ = SetWindowPos(
                hwnd, HWND_TOPMOST,
                x0 - k_new, y0, pw + 2 * k_new, r.bottom - r.top,
                SWP_NOACTIVATE,
            );
        }
        self.fit(true);
    }
}

fn glint_eval(app: &tauri::AppHandle, js: &str) {
    if let Some(w) = app.get_webview_window("glint") {
        let _ = w.eval(js);
    }
}

fn glint_push_state(app: &tauri::AppHandle, sw: bool) {
    let state = app.state::<AppState>();
    let st = state.read_state_json();
    let cfg = state.glint.lock().unwrap().cfg_json(&st, sw);
    glint_eval(app, &format!("window.glintCfg&&window.glintCfg({cfg})"));
}

fn ensure_glint_window(app: &tauri::AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window("glint") {
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, "glint", WebviewUrl::App("index.html#island".into()))
        .title("Glint")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .inner_size(ISL_W, ISL_H)
        .build()
        .ok()?;
    let state = app.state::<AppState>();
    let st = state.read_state_json();
    let style = read_glint_style(&st);
    let scale = w.scale_factor().unwrap_or(1.0);
    if let Ok(raw) = w.hwnd() {
        let hwnd = HWND(raw.0 as usize as *mut c_void);
        harden_glint_hwnd(hwnd);
        let (bw, bh) = if style == "sidebar" { (SB_W, SB_H) } else { (ISL_W, ISL_H) };
        let rw = (bw * scale).round() as i32;
        let rh = (bh * scale).round() as i32;
        unsafe {
            let _ = SetWindowPos(hwnd, None, 0, 0, rw, rh, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let mut g = state.glint.lock().unwrap();
        g.hwnd_raw = raw.0 as usize;
        g.scale = scale;
        g.style = style;
        g.w = 0;
        g.ht = 0;
        g.fit(true);
    }
    Some(w)
}

fn glint_tween(glint: &Arc<Mutex<GlintCtrl>>, job: u64, ms: f64, mut step: impl FnMut(&mut GlintCtrl, f64)) {
    let t0 = Instant::now();
    loop {
        let t = (t0.elapsed().as_secs_f64() * 1000.0) / ms;
        {
            let mut g = glint.lock().unwrap();
            if g.job != job { break; }
            if t >= 1.0 {
                step(&mut g, 1.0);
                break;
            }
            step(&mut g, t);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn glint_show(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let _op = state.glint_op_lock.lock().unwrap();
    let Some(w) = ensure_glint_window(app) else { return };
    let st = state.read_state_json();
    let style = read_glint_style(&st);
    let fx = fx_on_state(&st);
    let scale = w.scale_factor().unwrap_or(1.0);

    let (job, x, y, hwnd) = {
        let mut g = state.glint.lock().unwrap();
        if g.vis { return; }
        g.job += 1;
        let job = g.job;
        if style != g.style {
            g.style = style.clone();
            let (bw, bh) = if style == "sidebar" { (SB_W, SB_H) } else { (ISL_W, ISL_H) };
            if let Some(h) = g.hwnd() {
                unsafe {
                    let _ = SetWindowPos(
                        h, None, 0, 0, (bw * scale).round() as i32, (bh * scale).round() as i32,
                        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
        g.scale = scale;
        g.collapsed = false;
        g.morph = None;
        g.shape = None;
        g.busy = false;
        g.dragging = false;
        g.hover_since = None;
        g.preview_until = None;
        g.pv_restore = None;
        g.hidden_fs = false;
        if let Some(h) = g.hwnd() {
            harden_glint_hwnd(h);
            g.fit(true);
            let (sx, sy, dk) = g.spot();
            if g.style == "sidebar" {
                g.dock = true;
                g.place(sx, sy, SET_WINDOW_POS_FLAGS(0));
                g.fit(true);
            } else {
                g.set_dock_raw(dk, Some(sx), Some(sy), None);
            }
            let r = hwnd_rect(h);
            (job, r.left, r.top, h)
        } else {
            return;
        }
    };

    if fx {
        {
            let mut g = state.glint.lock().unwrap();
            g.mgrow = true;
            g.apply_morph(0.0);
        }
        glint_eval(app, "window.glintOut&&window.glintOut(true,1)");
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        {
            let mut g = state.glint.lock().unwrap();
            g.apply_morph(0.0);
        }
        std::thread::sleep(Duration::from_millis(40));
        let app_c = app.clone();
        let glint_c = Arc::clone(&state.glint);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(120));
            if glint_c.lock().map(|g| g.job == job).unwrap_or(false) {
                glint_eval(&app_c, "window.glintOut&&window.glintOut(false)");
            }
        });
        glint_tween(&state.glint, job, 420.0, |g, t| g.apply_morph(out_cubic(t)));
        let mut g = state.glint.lock().unwrap();
        if g.job == job { g.morph = None; }
    } else {
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    {
        let mut g = state.glint.lock().unwrap();
        g.fit(true);
        g.vis = true;
        g.grace_until = Instant::now() + Duration::from_millis(1200);
    }
    glint_push_state(app, false);
    let app_c = app.clone();
    let glint_c = Arc::clone(&state.glint);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(600));
        let mut g = glint_c.lock().unwrap();
        if g.vis { g.fit(true); }
        drop(g);
        let _ = app_c;
    });
}

fn glint_hide(app: &tauri::AppHandle, fast: bool) {
    let state = app.state::<AppState>();
    let _op = state.glint_op_lock.lock().unwrap();
    let st = state.read_state_json();
    let fx = fx_on_state(&st);
    let (vis, job, collapsed, dock, hwnd) = {
        let mut g = state.glint.lock().unwrap();
        if !g.vis {
            // Có thể đang ẩn vì fullscreen: vẫn hủy webview để không giữ RAM.
            drop(g);
            if let Some(w) = app.get_webview_window("glint") {
                let _ = w.destroy();
            }
            if let Ok(mut g) = state.glint.lock() {
                g.hwnd_raw = 0;
            }
            return;
        }
        g.job += 1;
        g.save_pos();
        let Some(h) = g.hwnd() else { return };
        (g.vis, g.job, g.collapsed, g.dock, h)
    };
    let _ = vis;
    if !fast && fx && !collapsed {
        {
            let mut g = state.glint.lock().unwrap();
            g.mgrow = false;
        }
        glint_eval(app, "window.glintOut&&window.glintOut()");
        glint_tween(&state.glint, job, 240.0, |g, t| g.apply_morph(1.0 - in_quad(t)));
    } else if !fast && fx && dock && collapsed {
        glint_eval(app, "window.glintOut&&window.glintOut(true);window.glintPeek&&window.glintPeek(false)");
        let sc = { state.glint.lock().unwrap().ht as f64 / ISL_H };
        glint_tween(&state.glint, job, 230.0, |g, t| {
            let ms = t * 230.0;
            let u = in_quad(ms / 230.0);
            let s = GlintShape {
                bw: 144.0 + (56.0 - 144.0) * u,
                top: -12.0 * u,
                h: 12.0,
                rt: 0.0,
                rb: 12.0,
                ear: 0.0,
            };
            g.apply_shape(Some(GlintShape {
                bw: s.bw * sc, top: s.top * sc, h: s.h * sc, rt: s.rt * sc, rb: s.rb * sc, ear: 0.0,
            }));
        });
    }
    unsafe { let _ = ShowWindow(hwnd, SW_HIDE); }
    {
        let mut g = state.glint.lock().unwrap();
        g.vis = false;
        g.collapsed = false;
        g.morph = None;
        g.shape = None;
        g.busy = false;
        g.dragging = false;
        g.hover_since = None;
        g.preview_until = None;
        g.pv_restore = None;
    }
    glint_push_state(app, false);
    // Tắt hẳn Glint: hủy webview để trả RAM; bật lại sẽ tạo mới như cửa sổ chính.
    if let Some(w) = app.get_webview_window("glint") {
        let _ = w.destroy();
    }
    if let Ok(mut g) = state.glint.lock() {
        g.hwnd_raw = 0;
    };
}

fn glint_collapse(app: &tauri::AppHandle, fast: bool) {
    let state = app.state::<AppState>();
    let st = state.read_state_json();
    let cfg = read_glint_prefs(&st);
    let fx = fx_on_state(&st);
    let job = {
        let mut g = state.glint.lock().unwrap();
        if !g.vis || !g.dock || g.collapsed || g.pinned || g.busy || g.hwnd().is_none() { return; }
        if !cfg.on { return; }
        g.job += 1;
        g.busy = true;
        g.busy_at = Some(Instant::now());
        g.hover_since = None;
        g.job
    };
    glint_eval(app, "window.glintPeek&&window.glintPeek(true)");
    if fast || !fx {
        let mut g = state.glint.lock().unwrap();
        g.collapsed = true;
        g.morph = None;
        g.fit(true);
        g.busy = false;
        return;
    }
    {
        let mut g = state.glint.lock().unwrap();
        g.mgrow = false;
    }
    glint_tween(&state.glint, job, 260.0, |g, t| g.apply_morph(1.0 - t * t));
    let mut g = state.glint.lock().unwrap();
    if g.job == job {
        g.collapsed = true;
        g.morph = None;
        g.fit(true);
        g.busy = false;
    }
}

fn glint_reveal(app: &tauri::AppHandle, fast: bool) {
    let state = app.state::<AppState>();
    let st = state.read_state_json();
    let fx = fx_on_state(&st);
    let job = {
        let mut g = state.glint.lock().unwrap();
        if !g.vis || !g.dock || !g.collapsed || g.busy || g.hwnd().is_none() { return; }
        g.job += 1;
        g.busy = true;
        g.busy_at = Some(Instant::now());
        g.collapsed = false;
        g.hover_since = None;
        g.job
    };
    glint_eval(app, "window.glintPeek&&window.glintPeek(false)");
    if fast || !fx {
        let mut g = state.glint.lock().unwrap();
        g.morph = None;
        g.fit(true);
        g.grace_until = Instant::now() + Duration::from_secs(1);
        g.busy = false;
        return;
    }
    {
        let mut g = state.glint.lock().unwrap();
        g.mgrow = true;
    }
    glint_tween(&state.glint, job, 280.0, |g, t| g.apply_morph(1.0 - (1.0 - t).powi(2)));
    let mut g = state.glint.lock().unwrap();
    if g.job == job {
        g.morph = None;
        g.fit(true);
        g.grace_until = Instant::now() + Duration::from_secs(1);
        g.busy = false;
    }
}

fn glint_toggle_dock(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let (can, is_dock) = {
        let g = state.glint.lock().unwrap();
        if g.style == "sidebar" || g.hwnd().is_none() || !g.vis || g.dragging || g.dock_fx {
            return;
        }
        if Instant::now() < g.grace_until { return; }
        (true, g.dock)
    };
    if !can { return; }
    let st = state.read_state_json();
    let fx = fx_on_state(&st);

    if is_dock {
        // Undock -> viên thuốc nổi
        let (x, y, top, sc, was_col, job) = {
            let mut g = state.glint.lock().unwrap();
            let Some(h) = g.hwnd() else { return };
            let r = hwnd_rect(h);
            let e = g.px(ISL_EAR);
            let x = r.left + e;
            let m = monitor_rect_at(r.left + g.w / 2, r.top + g.ht / 2);
            let top = m.map(|rc| rc.top).unwrap_or(0);
            let y = top + g.px(48.0);
            g.job += 1;
            g.busy = true;
            g.dock_fx = true;
            g.busy_at = Some(Instant::now());
            g.hover_since = None;
            let sc = g.ht as f64 / ISL_H;
            (x, y, top, sc, g.collapsed, g.job)
        };
        if fx {
            let wx = {
                let g = state.glint.lock().unwrap();
                g.hwnd().map(|h| hwnd_rect(h).left).unwrap_or(x)
            };
            let start = if was_col { 200.0f64 } else { 0.0f64 };
            glint_eval(app, "window.glintOut&&window.glintOut(true);window.glintPeek&&window.glintPeek(false)");
            let app_d = app.clone();
            let glint_d = Arc::clone(&state.glint);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs_f64(((200.0f64 - start) / 1000.0f64).max(0.0)));
                if glint_d.lock().map(|g| g.job == job).unwrap_or(false) {
                    glint_eval(&app_d, "window.glintDock&&window.glintDock(false)");
                }
            });
            let app_t = app.clone();
            let glint_t = Arc::clone(&state.glint);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs_f64(((520.0f64 - start) / 1000.0f64).max(0.0)));
                if glint_t.lock().map(|g| g.job == job).unwrap_or(false) {
                    glint_eval(&app_t, "window.glintOut&&window.glintOut(false)");
                }
            });
            let mut last_y = -99999;
            glint_tween(&state.glint, job, 820.0 - start, |g, t| {
                let ms = start + (820.0 - start) * t;
                let s = exit_kf_at(ms);
                let yo = if ms <= 200.0 { 0.0 } else if ms >= 340.0 { 48.0 } else { 48.0 * io_smooth((ms - 200.0) / 140.0) };
                let ypx = (yo * sc).round() as i32;
                if ypx != last_y {
                    last_y = ypx;
                    g.place(wx, top + ypx, SET_WINDOW_POS_FLAGS(0));
                }
                g.apply_shape(Some(GlintShape {
                    bw: s.bw * sc, top: s.top * sc - ypx as f64, h: s.h * sc, rt: s.rt * sc, rb: s.rb * sc, ear: s.ear * sc,
                }));
            });
        } else {
            let (wx, y0) = {
                let g = state.glint.lock().unwrap();
                let r = hwnd_rect(g.hwnd().unwrap());
                (r.left, r.top)
            };
            glint_glide(&state.glint, wx, y0, x - state.glint.lock().unwrap().px(ISL_EAR), y, false);
        }
        {
            let mut g = state.glint.lock().unwrap();
            g.dock_fx = false;
            g.shape = None;
            g.busy = false;
            g.set_dock_raw(false, Some(x), Some(y), None);
            g.grace_until = Instant::now() + Duration::from_millis(1200);
            g.save_pos();
        }
        glint_push_state(app, false);
        if !fx { glint_eval(app, "window.glintPop&&window.glintPop()"); }
    } else {
        // Dock lên giữa mép trên
        let (x_dest, top, x0, y0, sc, job) = {
            let mut g = state.glint.lock().unwrap();
            let Some(h) = g.hwnd() else { return };
            let r = hwnd_rect(h);
            let e = g.px(ISL_EAR);
            let k = if g.dock { e } else { 0 };
            let pw = g.w - 2 * k;
            let m = monitor_rect_at(r.left + g.w / 2, r.top + g.ht / 2);
            let (left, top, right) = m.map(|rc| (rc.left, rc.top, rc.right)).unwrap_or((0, 0, unsafe { GetSystemMetrics(SM_CXSCREEN) }));
            let x_dest = left + (right - left - pw) / 2;
            g.job += 1;
            g.busy = true;
            g.dock_fx = true;
            g.busy_at = Some(Instant::now());
            g.hover_since = None;
            let sc = g.ht as f64 / ISL_H;
            (x_dest, top, r.left, r.top, sc, g.job)
        };
        if fx {
            let dist = ((x_dest - x0) as f64).hypot((top - y0) as f64) / sc;
            let travel = (100.0 + 0.22 * (dist - 63.0).max(0.0)).clamp(100.0, 380.0);
            let p_pill = GlintShape { bw: 376.0, top: 0.0, h: 76.0, rt: 34.0, rb: 34.0, ear: 0.0 };
            let p_small = GlintShape { bw: 169.0, top: 15.0, h: 46.0, rt: 23.0, rb: 23.0, ear: 0.0 };
            let p_tab = GlintShape { bw: 144.0, top: 0.0, h: 12.0, rt: 0.0, rb: 12.0, ear: 0.0 };
            let p_dock = GlintShape { bw: 376.0, top: 0.0, h: 76.0, rt: 0.0, rb: 34.0, ear: 18.0 };
            let scale_s = |s: GlintShape| GlintShape {
                bw: s.bw * sc, top: s.top * sc, h: s.h * sc, rt: s.rt * sc, rb: s.rb * sc, ear: s.ear * sc,
            };
            glint_eval(app, "window.glintOut&&window.glintOut(true)");
            glint_tween(&state.glint, job, 260.0, |g, t| {
                g.apply_shape(Some(scale_s(lerp_shape(p_pill, p_small, io_smooth(t)))));
            });
            glint_tween(&state.glint, job, travel, |g, t| {
                let u = io_smooth(t);
                g.place((x0 as f64 + (x_dest - x0) as f64 * u).round() as i32, (y0 as f64 + (top - y0) as f64 * u).round() as i32, SET_WINDOW_POS_FLAGS(0));
                g.apply_shape(Some(scale_s(lerp_shape(p_small, p_tab, u))));
            });
            if state.glint.lock().unwrap().job == job {
                {
                    let mut g = state.glint.lock().unwrap();
                    g.set_dock_raw(true, Some(x_dest), Some(top), Some(scale_s(p_tab)));
                    g.job += 1;
                    g.busy = true;
                    g.busy_at = Some(Instant::now());
                }
                let job2 = state.glint.lock().unwrap().job;
                glint_push_state(app, false);
                glint_eval(app, "window.glintOut&&window.glintOut(true,1)");
                let app_t = app.clone();
                let glint_t = Arc::clone(&state.glint);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(20));
                    if glint_t.lock().map(|g| g.job == job2).unwrap_or(false) {
                        glint_eval(&app_t, "window.glintOut&&window.glintOut(false)");
                    }
                });
                glint_tween(&state.glint, job2, 150.0, |g, t| {
                    g.apply_shape(Some(scale_s(lerp_shape(p_tab, p_dock, out_cubic(t)))));
                });
            }
        } else {
            let e = state.glint.lock().unwrap().px(ISL_EAR);
            glint_glide(&state.glint, x0, y0, x_dest - e, top, false);
            state.glint.lock().unwrap().set_dock_raw(true, Some(x_dest), Some(top), None);
            glint_push_state(app, false);
        }
        {
            let mut g = state.glint.lock().unwrap();
            g.dock_fx = false;
            g.shape = None;
            g.busy = false;
            if g.dock { g.fit(true); }
            g.grace_until = Instant::now() + Duration::from_millis(1200);
            g.save_pos();
        }
        if !fx { glint_eval(app, "window.glintPop&&window.glintPop()"); }
    }
}

fn glint_glide(glint: &Arc<Mutex<GlintCtrl>>, x0: i32, y0: i32, x1: i32, y1: i32, fx: bool) {
    let job = {
        let mut g = glint.lock().unwrap();
        g.job += 1;
        g.job
    };
    if fx {
        glint_tween(glint, job, 450.0, |g, t| {
            let u = out_cubic(t);
            g.place((x0 as f64 + (x1 - x0) as f64 * u).round() as i32, (y0 as f64 + (y1 - y0) as f64 * u).round() as i32, SET_WINDOW_POS_FLAGS(0));
        });
    }
    glint.lock().unwrap().place(x1, y1, SET_WINDOW_POS_FLAGS(0));
}

fn glint_set_style(app: &tauri::AppHandle, new_style: &str) {
    let state = app.state::<AppState>();
    let (need_fade, cur_style) = {
        let g = state.glint.lock().unwrap();
        if new_style == g.style || g.hwnd().is_none() { return; }
        if g.vis && g.style == "island" { g.save_pos(); }
        (g.vis && fx_on_state(&state.read_state_json()), g.style.clone())
    };
    let _ = cur_style;
    if need_fade {
        glint_eval(app, "window.glintSwOut&&window.glintSwOut()");
        std::thread::sleep(Duration::from_millis(200));
    }
    {
        let mut g = state.glint.lock().unwrap();
        g.job += 1;
        g.style = new_style.to_string();
        g.collapsed = false;
        g.morph = None;
        g.shape = None;
        g.busy = false;
        g.dragging = false;
        g.hover_since = None;
        let (bw, bh) = if new_style == "sidebar" { (SB_W, SB_H) } else { (ISL_W, ISL_H) };
        let rw = (bw * g.scale).round() as i32;
        let rh = (bh * g.scale).round() as i32;
        g.w = rw;
        g.ht = rh;
        let Some(hwnd) = g.hwnd() else { return };
        if new_style == "sidebar" {
            g.dock = true;
            let (x, y, _) = g.spot();
            unsafe { let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, rw, rh, SWP_NOACTIVATE); }
        } else {
            let (x, y, dk) = g.spot();
            g.dock = dk;
            let e = if dk { g.px(ISL_EAR) } else { 0 };
            unsafe { let _ = SetWindowPos(hwnd, HWND_TOPMOST, x - e, y, rw + 2 * e, rh, SWP_NOACTIVATE); }
        }
        g.fit(true);
        g.grace_until = Instant::now() + Duration::from_millis(1200);
    }
    glint_push_state(app, true);
}

fn glint_drag_start(app: &tauri::AppHandle, seq: u64) {
    let state = app.state::<AppState>();
    let (job, sx, sy, ox, oy, need_reveal, is_sb) = {
        let mut g = state.glint.lock().unwrap();
        if g.hwnd().is_none() || !g.vis || seq <= g.ended_seq {
            return;
        }
        if g.style == "sidebar" {
            if !g.collapsed {
                return;
            }
            g.dragging = true;
            g.drag_at = Some(Instant::now());
            g.hover_since = None;
            g.preview_until = None;
            g.job += 1;
            let mut pt = POINT::default();
            unsafe { let _ = GetCursorPos(&mut pt); }
            let r = hwnd_rect(g.hwnd().unwrap());
            (g.job, pt.x, pt.y, r.left, r.top, false, true)
        } else if g.collapsed {
            (0, 0, 0, 0, 0, true, false)
        } else {
            g.dragging = true;
            g.drag_at = Some(Instant::now());
            g.hover_since = None;
            g.preview_until = None;
            g.job += 1;
            let mut pt = POINT::default();
            unsafe { let _ = GetCursorPos(&mut pt); }
            let r = hwnd_rect(g.hwnd().unwrap());
            (g.job, pt.x, pt.y, r.left, r.top, false, false)
        }
    };
    if need_reveal {
        let app_c = app.clone();
        std::thread::spawn(move || glint_reveal(&app_c, false));
        return;
    }
    let glint = Arc::clone(&state.glint);
    let app_c = app.clone();
    std::thread::spawn(move || {
        let mut cx = ox as f64;
        let mut cy = oy as f64;
        let t0 = Instant::now();
        let mut last = Instant::now();
        let seen_down = unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 };
        let mut up_since: Option<Instant> = None;
        let mut last_pt = POINT { x: sx, y: sy };
        loop {
            let (cur_job, dock, ended_seq) = {
                let g = glint.lock().unwrap();
                (g.job, g.dock, g.ended_seq)
            };
            if cur_job != job { return; }
            if seen_down {
                if unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 } {
                    up_since = None;
                } else if up_since.is_none() {
                    up_since = Some(Instant::now());
                }
            }
            let released = seen_down && up_since.map(|u| u.elapsed() > Duration::from_millis(150)).unwrap_or(false);
            let held = ended_seq < seq && !released && t0.elapsed() < Duration::from_secs(20);
            let mut pt = POINT::default();
            unsafe { let _ = GetCursorPos(&mut pt); }
            last_pt = pt;
            let mut sb_refit = false;
            let (tx, mut ty) = if is_sb {
                let (ml, mr, mt, mb) = if let Some(m) = monitor_rect_at(pt.x, pt.y) {
                    (m.left, m.right, m.top, m.bottom)
                } else {
                    (0, unsafe { GetSystemMetrics(SM_CXSCREEN) }, 0, unsafe { GetSystemMetrics(SM_CYSCREEN) })
                };
                let mut g = glint.lock().unwrap();
                // đang kéo: theo dõi sát bên nào để viên thuốc dính đúng mép và nằm ngay dưới con trỏ
                let new_left = pt.x < (ml + mr) / 2;
                let min_x = ml;
                let max_x = (mr - g.w).max(ml);
                let tx = if new_left { pt.x } else { pt.x - g.w }.clamp(min_x, max_x);
                if new_left != g.sb_left {
                    g.sb_left = new_left;
                    sb_refit = true;
                }
                (tx, (mt + (mb - mt - g.ht) / 2).max(mt))
            } else {
                glint.lock().unwrap().clamp(ox + pt.x - sx, oy + pt.y - sy, pt.x, pt.y)
            };
            if !is_sb && dock {
                if let Some(m) = monitor_rect_at(pt.x, pt.y) { ty = m.top; }
            }
            let dt = last.elapsed().as_secs_f64();
            last = Instant::now();
            let k = 1.0 - (-dt * 26.0).exp();
            cx += (tx as f64 - cx) * k;
            cy += (ty as f64 - cy) * k;
            glint.lock().unwrap().place(cx.round() as i32, cy.round() as i32, SET_WINDOW_POS_FLAGS(0));
            if sb_refit {
                let mut g = glint.lock().unwrap();
                if g.job == job { g.fit(true); }
            }
            if !held && (tx as f64 - cx).abs() < 0.6 && (ty as f64 - cy).abs() < 0.6 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut sb_eval: Option<bool> = None;
        {
            let mut g = glint.lock().unwrap();
            if g.job == job {
                g.dragging = false;
                g.drag_at = Some(Instant::now());
                if is_sb {
                    let (ml, mr, mt, mb) = if let Some(m) = monitor_rect_at(last_pt.x, last_pt.y) {
                        (m.left, m.right, m.top, m.bottom)
                    } else {
                        (0, unsafe { GetSystemMetrics(SM_CXSCREEN) }, 0, unsafe { GetSystemMetrics(SM_CYSCREEN) })
                    };
                    let new_left = last_pt.x < (ml + mr) / 2;
                    g.sb_left = new_left;
                    let snap_x = if new_left { ml } else { mr - g.w };
                    let snap_y = mt + (mb - mt - g.ht) / 2;
                    g.place(snap_x, snap_y, SET_WINDOW_POS_FLAGS(0));
                    g.fit(true);
                    g.save_pos();
                    sb_eval = Some(new_left);
                } else {
                    g.place(cx.round() as i32, cy.round() as i32, SET_WINDOW_POS_FLAGS(0));
                    g.fit(false);
                    g.save_pos();
                }
            }
        }
        if let Some(left) = sb_eval {
            glint_eval(&app_c, &format!("window.glintSbSide&&window.glintSbSide({left})"));
        }
    });
}

fn set_glint_state_in_json(app: &tauri::AppHandle, on: bool) {
    let state = app.state::<AppState>();
    let mut st = state.read_state_json();
    if let Some(obj) = st.as_object_mut() {
        obj.insert("isl".into(), json!(on));
    }
    let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(&format!("window.setGlint&&window.setGlint({on})"));
    }
}

fn set_glint_style_in_json(app: &tauri::AppHandle, new_style: &str, turn_on: bool) {
    let state = app.state::<AppState>();
    let mut st = state.read_state_json();
    if let Some(obj) = st.as_object_mut() {
        obj.insert("gs".into(), json!(new_style));
        if turn_on { obj.insert("isl".into(), json!(true)); }
    }
    let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
    if let Some(w) = app.get_webview_window("main") {
        let s_lit = serde_json::to_string(new_style).unwrap_or_else(|_| "\"island\"".into());
        let _ = w.eval(&format!("window.setGlintStyle&&window.setGlintStyle({s_lit},{turn_on})"));
    }
}

fn start_glint_watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(90));
        let state = app.state::<AppState>();
        let st = state.read_state_cached();
        let isl_wanted = st.get("isl").and_then(|v| v.as_bool()).unwrap_or(false);

        let (vis, hidden_fs, glint_hwnd, style, dock, collapsed, pinned, dragging, busy) = {
            let mut g = state.glint.lock().unwrap();
            if g.dragging && g.drag_at.map(|t| t.elapsed() > Duration::from_secs(30)).unwrap_or(false) {
                g.dragging = false;
            }
            if g.busy && g.busy_at.map(|t| t.elapsed() > Duration::from_secs(30)).unwrap_or(false) {
                g.busy = false;
            }
            (g.vis, g.hidden_fs, g.hwnd_raw, g.style.clone(), g.dock, g.collapsed, g.pinned, g.dragging, g.busy)
        };

        // Tự ẩn khi có game/video toàn màn hình
        if glint_hwnd != 0 && isl_wanted {
            let main_hwnd = app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as usize)
                .unwrap_or(0);
            let fs = is_fullscreen_other(glint_hwnd, main_hwnd);
            if fs && vis {
                unsafe { let _ = ShowWindow(HWND(glint_hwnd as *mut c_void), SW_HIDE); }
                let mut g = state.glint.lock().unwrap();
                g.vis = false;
                g.hidden_fs = true;
                continue;
            } else if !fs && hidden_fs && !vis {
                unsafe { let _ = ShowWindow(HWND(glint_hwnd as *mut c_void), SW_SHOWNA); }
                {
                    let mut g = state.glint.lock().unwrap();
                    g.hidden_fs = false;
                    g.vis = true;
                    g.fit(true);
                }
                glint_push_state(&app, false);
                continue;
            }
        }

        if !vis || glint_hwnd == 0 {
            let mut g = state.glint.lock().unwrap();
            g.hover_since = None;
            g.was_down = false;
            continue;
        }

        let want_style = read_glint_style(&st);
        if want_style != style {
            let app_c = app.clone();
            std::thread::spawn(move || glint_set_style(&app_c, &want_style));
            continue;
        }
        if dragging || busy { continue; }

        let cfg = read_glint_prefs(&st);
        if !dock {
            if collapsed {
                let app_c = app.clone();
                std::thread::spawn(move || glint_reveal(&app_c, true));
            }
            continue;
        }

        if collapsed {
            if !cfg.on || pinned {
                let app_c = app.clone();
                std::thread::spawn(move || glint_reveal(&app_c, false));
                continue;
            }
            let mut pt = POINT::default();
            unsafe { let _ = GetCursorPos(&mut pt); }
            let down = unsafe { (GetAsyncKeyState(0x01) as u16 & 0x8000) != 0 };
            let (inside, click, release_click) = {
                let mut g = state.glint.lock().unwrap();
                let prev = g.was_down;
                let click = down && !prev;
                let recently_dragged = g.drag_at.map(|t| t.elapsed() < Duration::from_millis(450)).unwrap_or(false);
                let release_click = !down && prev && !recently_dragged;
                g.was_down = down;
                (g.hit(pt.x, pt.y), click, release_click)
            };
            let do_click = if style == "sidebar" { release_click } else { click };
            if inside && (do_click || cfg.hover_open) {
                if do_click {
                    let app_c = app.clone();
                    std::thread::spawn(move || glint_reveal(&app_c, false));
                } else {
                    let should_open = {
                        let mut g = state.glint.lock().unwrap();
                        if g.hover_since.is_none() {
                            g.hover_since = Some(Instant::now());
                            false
                        } else {
                            g.hover_since.map(|t| t.elapsed() >= Duration::from_millis(120)).unwrap_or(false)
                        }
                    };
                    if should_open {
                        let app_c = app.clone();
                        std::thread::spawn(move || glint_reveal(&app_c, false));
                    }
                }
            } else {
                state.glint.lock().unwrap().hover_since = None;
            }
            continue;
        }

        if !cfg.on || pinned { continue; }
        let mut pt = POINT::default();
        unsafe { let _ = GetCursorPos(&mut pt); }
        let (inside, grace, pv_active) = {
            let g = state.glint.lock().unwrap();
            (
                g.hit(pt.x, pt.y),
                Instant::now() < g.grace_until,
                g.preview_until.map(|t| Instant::now() < t).unwrap_or(false),
            )
        };
        if inside || grace || pv_active {
            continue;
        }
        let app_c = app.clone();
        std::thread::spawn(move || glint_collapse(&app_c, false));
    });
}

// ============================================================================
// 5. PHÍM TẮT TOÀN CỤC (REGISTERHOTKEY + GETMESSAGEW)
// ============================================================================

fn vk_from_name(name: &str) -> Option<(u32, &'static str)> {
    let low = name.to_ascii_lowercase();
    if low.len() == 1 {
        let ch = low.chars().next()?;
        if ch.is_ascii_alphabetic() { return Some((ch.to_ascii_uppercase() as u32, "")); }
        if ch.is_ascii_digit() { return Some((0x30 + (ch as u32 - '0' as u32), "")); }
    }
    if let Some(num) = low.strip_prefix('f').and_then(|s| s.parse::<u32>().ok()) {
        if (1..=24).contains(&num) { return Some((0x70 + num - 1, "")); }
    }
    let extra = match low.as_str() {
        "space" => (0x20, "Space"), "left" => (0x25, "Left"), "up" => (0x26, "Up"),
        "right" => (0x27, "Right"), "down" => (0x28, "Down"), "home" => (0x24, "Home"),
        "end" => (0x23, "End"), "pageup" => (0x21, "PageUp"), "pagedown" => (0x22, "PageDown"),
        "insert" => (0x2D, "Insert"), "delete" => (0x2E, "Delete"), "enter" => (0x0D, "Enter"),
        "tab" => (0x09, "Tab"), "backspace" => (0x08, "Backspace"),
        _ => return None,
    };
    Some(extra)
}

fn vk_to_label(vk: u32) -> Option<String> {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return Some((vk as u8 as char).to_string());
    }
    if (0x70..=0x87).contains(&vk) {
        return Some(format!("F{}", vk - 0x70 + 1));
    }
    let s = match vk {
        0x20 => "Space", 0x25 => "Left", 0x26 => "Up", 0x27 => "Right", 0x28 => "Down",
        0x24 => "Home", 0x23 => "End", 0x21 => "PageUp", 0x22 => "PageDown",
        0x2D => "Insert", 0x2E => "Delete", 0x0D => "Enter", 0x09 => "Tab", 0x08 => "Backspace",
        _ => return None,
    };
    Some(s.to_string())
}

fn parse_hotkey_val(v: &Value) -> Option<(u32, u32)> {
    if let Some(obj) = v.as_object() {
        let vk = obj.get("vk").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let mod_v = obj.get("mod").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        return if vk != 0 { Some((mod_v, vk)) } else { None };
    }
    let s = v.as_str()?.trim().to_ascii_lowercase().replace(' ', "");
    if s.is_empty() { return None; }
    let mut mod_v = 0u32;
    let mut vk = 0u32;
    for part in s.split('+') {
        match part {
            "alt" => mod_v |= 0x0001,
            "ctrl" | "control" => mod_v |= 0x0002,
            "shift" => mod_v |= 0x0004,
            "win" | "windows" => mod_v |= 0x0008,
            other => { if let Some((code, _)) = vk_from_name(other) { vk = code; } }
        }
    }
    if vk != 0 { Some((mod_v, vk)) } else { None }
}

fn hotkey_to_string(mod_v: u32, vk: u32) -> String {
    let mut parts = Vec::new();
    if mod_v & 0x0002 != 0 { parts.push("Ctrl".to_string()); }
    if mod_v & 0x0004 != 0 { parts.push("Shift".to_string()); }
    if mod_v & 0x0001 != 0 { parts.push("Alt".to_string()); }
    if mod_v & 0x0008 != 0 { parts.push("Win".to_string()); }
    if let Some(lbl) = vk_to_label(vk) { parts.push(lbl); parts.join("+") } else { String::new() }
}

fn hk_string(action: &str, st: &Value) -> String {
    let hks = st.get("hks").and_then(|x| x.as_object());
    let val = if let Some(v) = hks.and_then(|m| m.get(action)) {
        v.clone()
    } else if action == "glint" {
        if let Some(v) = st.get("hk") { v.clone() } else { Value::String(HK_ACTIONS[0].1.to_string()) }
    } else {
        let def = HK_ACTIONS.iter().find(|(k, _)| *k == action).map(|(_, d)| *d).unwrap_or("");
        Value::String(def.to_string())
    };
    parse_hotkey_val(&val).map(|(m, vk)| hotkey_to_string(m, vk)).unwrap_or_default()
}

fn hotkey_apply(state: &AppState) {
    let tid = state.hk_tid.load(Ordering::Relaxed);
    if tid != 0 {
        unsafe { let _ = PostThreadMessageW(tid, WM_APP_RELOAD, WPARAM(0), LPARAM(0)); }
    }
}

fn hk_register_all(state: &AppState) {
    let st = state.read_state_json();
    let suspended = state.hk_suspended.load(Ordering::Relaxed);
    let mut results = HashMap::new();
    for (idx, &(action, _)) in HK_ACTIONS.iter().enumerate() {
        let hid = 0xBEEF + idx as i32;
        unsafe { let _ = UnregisterHotKey(None, hid); }
        if suspended { results.insert(action.to_string(), None); continue; }
        let s = hk_string(action, &st);
        let Some((mod_v, vk)) = parse_hotkey_val(&Value::String(s)) else {
            results.insert(action.to_string(), None);
            continue;
        };
        let mut flags = HOT_KEY_MODIFIERS(MOD_NOREPEAT.0);
        if mod_v & 0x0001 != 0 { flags |= MOD_ALT; }
        if mod_v & 0x0002 != 0 { flags |= MOD_CONTROL; }
        if mod_v & 0x0004 != 0 { flags |= MOD_SHIFT; }
        if mod_v & 0x0008 != 0 { flags |= MOD_WIN; }
        let ok = unsafe { RegisterHotKey(None, hid, flags, vk).is_ok() };
        results.insert(action.to_string(), Some(ok));
    }
    if let Ok(mut g) = state.hk_ok.lock() { *g = results; }
    state.hk_gen.fetch_add(1, Ordering::SeqCst);
}

fn dispatch_hotkey(app: &tauri::AppHandle, action: &str) {
    let state = app.state::<AppState>();
    match action {
        "music_play" => press_media(app, &state, "play"),
        "music_next" => press_media(app, &state, "next"),
        "music_prev" => press_media(app, &state, "prev"),
        "vol_up" => press_volume(app, &state, "up"),
        "vol_down" => press_volume(app, &state, "down"),
        "vol_mute" => press_volume(app, &state, "mute"),
        "amb_toggle" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval("window.ambToggle&&window.ambToggle()");
            } else {
                let paused = state.audio_shared.lock().map(|s| !s.amb_paused).unwrap_or(false);
                let _ = state.audio_tx.send(AudioCmd::AmbPause(paused));
            }
        }
        "main_toggle" => {
            if let Some(w) = app.get_webview_window("main") {
                let fg = unsafe { GetForegroundWindow() };
                let my_hwnd = w.hwnd().map(|h| h.0 as usize).unwrap_or(0);
                let visible = w.is_visible().unwrap_or(false);
                let iconic = my_hwnd != 0 && unsafe { IsIconic(HWND(my_hwnd as *mut c_void)).as_bool() };
                if visible && !iconic && my_hwnd != 0 && fg.0 as usize == my_hwnd {
                    if my_hwnd != 0 { unsafe { let _ = ShowWindow(HWND(my_hwnd as *mut c_void), SW_MINIMIZE); } }
                    return;
                }
            }
            show_or_recreate_main(app);
        }
        "pomo_toggle" => { pomo_exec(app, &state, "toggle", Value::Null); }
        "pomo_skip" => { pomo_exec(app, &state, "skip", Value::Null); }
        "pomo_reset" => { pomo_exec(app, &state, "reset", Value::Null); }
        "note_add" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval("window.noteAdd&&window.noteAdd()");
            } else {
                if let Ok(mut p) = state.pending_action.lock() { *p = Some(action.to_string()); }
                show_or_recreate_main(app);
            }
        }
        "glint" => {
            let vis = state.glint.lock().unwrap().vis;
            let on = !vis;
            set_glint_state_in_json(app, on);
            if on { glint_show(app); } else { glint_hide(app, false); }
        }
        "glint_next" | "glint_prev" => {
            if state.glint.lock().unwrap().vis {
                let d = if action == "glint_next" { 1 } else { -1 };
                glint_eval(app, &format!("window.glintGo&&window.glintGo({d})"));
            }
        }
        "glint_dock" => {
            glint_toggle_dock(app);
        }
        "glint_style" => {
            let st = state.read_state_json();
            let cur = read_glint_style(&st);
            let new_style = if cur == "sidebar" { "island" } else { "sidebar" };
            let turn_on = !st.get("isl").and_then(|v| v.as_bool()).unwrap_or(false);
            set_glint_style_in_json(app, new_style, turn_on);
            let vis = state.glint.lock().unwrap().vis;
            if vis {
                glint_set_style(app, new_style);
            } else if turn_on {
                glint_show(app);
            }
        }
        _ => {}
    }
}

fn start_hotkey_thread(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let tid = unsafe { GetCurrentThreadId() };
        {
            let state = app.state::<AppState>();
            state.hk_tid.store(tid, Ordering::SeqCst);
            hk_register_all(&state);
        }
        let mut msg = MSG::default();
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            if msg.message == WM_HOTKEY {
                let hid = msg.wParam.0 as isize;
                let idx = hid - 0xBEEF;
                if idx >= 0 && (idx as usize) < HK_ACTIONS.len() {
                    let action = HK_ACTIONS[idx as usize].0;
                    let app_clone = app.clone();
                    std::thread::spawn(move || dispatch_hotkey(&app_clone, action));
                }
            } else if msg.message == WM_APP_RELOAD {
                let state = app.state::<AppState>();
                hk_register_all(&state);
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
    });
}

// ============================================================================
// 6. KHAY HỆ THỐNG, NHỚ VỊ TRÍ CỬA SỔ & HỦY/TẠO LẠI WEBVIEW2
// ============================================================================

fn save_win_pos(state: &AppState, window: &WebviewWindow) {
    let Ok(scale) = window.scale_factor() else { return };
    let max = window.is_maximized().unwrap_or(false);
    let (x, y, w, h) = if max {
        if let Ok(old) = fs::read_to_string(state.win_pos_path()) {
            if let Ok(v) = serde_json::from_str::<Value>(&old) {
                (
                    v.get("x").and_then(|n| n.as_f64()).unwrap_or(100.0),
                    v.get("y").and_then(|n| n.as_f64()).unwrap_or(80.0),
                    v.get("w").and_then(|n| n.as_f64()).unwrap_or(1120.0),
                    v.get("h").and_then(|n| n.as_f64()).unwrap_or(720.0),
                )
            } else { (100.0, 80.0, 1120.0, 720.0) }
        } else { (100.0, 80.0, 1120.0, 720.0) }
    } else {
        let pos = window.outer_position().map(|p| p.to_logical::<f64>(scale)).unwrap_or(LogicalPosition::new(100.0, 80.0));
        let sz = window.inner_size().map(|s| s.to_logical::<f64>(scale)).unwrap_or(LogicalSize::new(1120.0, 720.0));
        (pos.x, pos.y, sz.width.max(860.0), sz.height.max(560.0))
    };
    let payload = json!({ "x": x, "y": y, "w": w, "h": h, "max": max });
    let _ = write_atomic(&state.save_lock, &state.win_pos_path(), payload.to_string().as_bytes());
}

fn load_win_pos(state: &AppState) -> Option<(f64, f64, f64, f64, bool)> {
    let raw = fs::read_to_string(state.win_pos_path()).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let x = v.get("x")?.as_f64()?;
    let y = v.get("y")?.as_f64()?;
    let w = v.get("w")?.as_f64()?.max(860.0);
    let h = v.get("h")?.as_f64()?.max(560.0);
    let max = v.get("max").and_then(|b| b.as_bool()).unwrap_or(false);
    if !(-2000.0..=8000.0).contains(&x) || !(-2000.0..=8000.0).contains(&y) { return None; }
    Some((x, y, w, h, max))
}

fn show_or_recreate_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let state = app.state::<AppState>();
    let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Focus Wind")
        .visible(false)
        .background_color(tauri::window::Color(0x20, 0x20, 0x20, 0xFF))
        .min_inner_size(860.0, 560.0);
    if let Some((x, y, w, h, max)) = load_win_pos(&state) {
        b = b.inner_size(w, h).position(x, y);
        if max { b = b.maximized(true); }
    } else {
        b = b.inner_size(1120.0, 720.0).center();
    }
    if b.build().is_ok() {
        let app_c = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            if let Some(w) = app_c.get_webview_window("main") {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });
    }
}

fn quit_all(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    state.quit_requested.store(true, Ordering::SeqCst);
    {
        let g = state.glint.lock().unwrap();
        if g.vis { g.save_pos(); }
    }
    if let Some(w) = app.get_webview_window("glint") {
        let _ = w.destroy();
    }
    if let Some(w) = app.get_webview_window("main") {
        save_win_pos(&state, &w);
        let _ = w.destroy();
    }
    app.exit(0);
}

// ============================================================================
// 7. HỆ THỐNG: AUTOSTART, SHORTCUT .LNK, CẬP NHẬT LATEST.JSON, GỠ CÀI ĐẶT
// ============================================================================

fn startup_lnk_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|ad| {
        PathBuf::from(ad)
            .join("Microsoft\\Windows\\Start Menu\\Programs\\Startup")
            .join(STARTUP_LNK_NAME)
    })
}

fn is_startup_approved(subkey: &str, name: &str) -> bool {
    let sub = to_wide_null(subkey);
    let val = to_wide_null(name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return true;
        }
        let mut size = 0u32;
        let ok = RegQueryValueExW(hkey, PCWSTR(val.as_ptr()), None, None, None, Some(&mut size)).is_ok();
        if !ok || size == 0 {
            let _ = RegCloseKey(hkey);
            return true;
        }
        let mut buf = vec![0u8; size as usize];
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res.is_err() || buf.is_empty() {
            return true;
        }
        (buf[0] & 1) == 0
    }
}

fn reg_delete_val(subkey: &str, name: &str) {
    let sub = to_wide_null(subkey);
    let val = to_wide_null(name);
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), &mut hkey).is_ok() {
            let _ = RegDeleteValueW(hkey, PCWSTR(val.as_ptr()));
            let _ = RegCloseKey(hkey);
        }
    }
}

fn autostart_cmd() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\" --tray", exe.to_string_lossy()))
}

fn autostart_get() -> bool {
    let run_on = (|| {
        let Some(want) = autostart_cmd() else { return false };
        let sub = to_wide_null(RUN_KEY_SUB);
        let val_name = to_wide_null(RUN_VAL_NAME);
        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
                return false;
            }
            let mut size = 0u32;
            let ok = RegQueryValueExW(hkey, PCWSTR(val_name.as_ptr()), None, None, None, Some(&mut size)).is_ok();
            if !ok || size == 0 { let _ = RegCloseKey(hkey); return false; }
            let mut buf = vec![0u16; (size as usize / 2) + 1];
            let res = RegQueryValueExW(hkey, PCWSTR(val_name.as_ptr()), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut size));
            let _ = RegCloseKey(hkey);
            if res.is_err() { return false; }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case(&want)
                && is_startup_approved(RUN_APPROVED_SUB, RUN_VAL_NAME)
        }
    })();
    if run_on {
        return true;
    }
    startup_lnk_path().is_some_and(|p| p.exists())
        && is_startup_approved(FOLDER_APPROVED_SUB, STARTUP_LNK_NAME)
}

fn autostart_set(on: bool) -> bool {
    // Dọn shortcut ở Startup folder (bản cài cũ có thể tạo) để tránh trùng 2 mục trong Task Manager
    if let Some(lnk) = startup_lnk_path() {
        let _ = fs::remove_file(lnk);
    }
    reg_delete_val(FOLDER_APPROVED_SUB, STARTUP_LNK_NAME);
    reg_delete_val(RUN_APPROVED_SUB, RUN_VAL_NAME);

    let sub = to_wide_null(RUN_KEY_SUB);
    let val_name = to_wide_null(RUN_VAL_NAME);
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(sub.as_ptr()), &mut hkey).is_err() { return false; }
        let ok = if on {
            if let Some(cmd) = autostart_cmd() {
                let wide = to_wide_null(&cmd);
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok()
            } else { false }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            true
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

fn create_lnk(path: &Path, extra_args: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let ps = "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:FW_LNK);\
              $s.TargetPath=$env:FW_EXE;$s.Arguments=$env:FW_ARGS;$s.WorkingDirectory=$env:FW_DIR;\
              $s.IconLocation=$env:FW_EXE+',0';$s.Description='Focus Wind';$s.Save()";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", ps])
        .env("FW_LNK", path)
        .env("FW_EXE", &exe)
        .env("FW_ARGS", extra_args)
        .env("FW_DIR", &dir)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || !path.exists() {
        return Err("Không tạo được shortcut".into());
    }
    Ok(())
}

fn make_shortcut(window: &WebviewWindow) -> Value {
    let win = window.clone();
    let picked = dialog_thread(move || {
        let mut dlg = rfd::FileDialog::new()
            .set_title("Tạo shortcut Focus Wind")
            .set_parent(&win)
            .set_file_name("Focus Wind.lnk")
            .add_filter("Shortcut (*.lnk)", &["lnk"]);
        if let Some(up) = std::env::var_os("USERPROFILE") {
            let desk = PathBuf::from(up).join("Desktop");
            if desk.is_dir() { dlg = dlg.set_directory(desk); }
        }
        dlg.save_file()
    })
    .flatten();
    let Some(mut path) = picked else { return json!({ "ok": false, "msg": "Đã hủy" }) };
    if path.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("lnk")).unwrap_or(true) {
        path.set_extension("lnk");
    }
    match create_lnk(&path, "") {
        Ok(_) => json!({ "ok": true, "path": path.to_string_lossy() }),
        Err(e) => json!({ "ok": false, "msg": e }),
    }
}

fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let clean = s.trim().trim_start_matches(|c| c == 'v' || c == 'V');
    let parts: Vec<u32> = clean.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>()?;
    if parts.is_empty() || parts.len() > 3 { return None; }
    Some((*parts.first().unwrap_or(&0), *parts.get(1).unwrap_or(&0), *parts.get(2).unwrap_or(&0)))
}

fn update_auto_get(state: &AppState) -> bool {
    fs::read_to_string(state.upd_pref_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("auto").and_then(|a| a.as_bool()))
        .unwrap_or(true)
}

fn update_fetch() -> Option<Value> {
    if UPDATE_URL.is_empty() { return None; }
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("FocusWind/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let d: Value = client.get(UPDATE_URL).send().ok()?.json().ok()?;
    let new_ver_str = d.get("version")?.as_str()?;
    let new_v = parse_semver(new_ver_str)?;
    let cur_v = parse_semver(env!("CARGO_PKG_VERSION"))?;
    if new_v <= cur_v { return None; }
    Some(json!({
        "version": new_ver_str,
        "url": d.get("url").and_then(|v| v.as_str()).unwrap_or(""),
        "notes": d.get("notes").and_then(|v| v.as_str()).unwrap_or(""),
        "sha256": d.get("sha256").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase(),
        "major": new_v.0 > cur_v.0
    }))
}

const UPD_JS: &str = r#"(function(i){
var o=document.getElementById('fw-upd');if(o)o.remove();
if(!document.getElementById('fw-upd-css')){
var s=document.createElement('style');s.id='fw-upd-css';
s.textContent='#fw-upd{position:fixed;z-index:2147483647;font:14px/1.55 "Segoe UI",sans-serif;color:#fff;animation:fwIn .2s ease both}'+
'#fw-upd.major{inset:0;display:flex;align-items:center;justify-content:center;background:rgba(5,7,11,.58);backdrop-filter:blur(6px)}'+
'#fw-upd.minor{right:18px;bottom:18px}'+
'#fw-upd .c{width:min(400px,90vw);border:1px solid rgba(255,255,255,.1);border-radius:16px;padding:20px 22px;box-sizing:border-box;background:linear-gradient(165deg,#2c3342,#1a1e26 72%);box-shadow:0 26px 70px rgba(0,0,0,.6),inset 0 1px 0 rgba(255,255,255,.07);animation:fwPop .34s cubic-bezier(.2,.9,.3,1.2) both}'+
'#fw-upd .tag{display:inline-flex;align-items:center;gap:6px;font-size:11px;font-weight:600;letter-spacing:.1em;text-transform:uppercase;color:#4cc2ff}'+
'#fw-upd .tag:before{content:"";width:7px;height:7px;border-radius:50%;background:#4cc2ff;box-shadow:0 0 10px #4cc2ff}'+
'#fw-upd .t{margin:6px 0 0;font-size:20px;font-weight:600;letter-spacing:-.01em}'+
'#fw-upd .n{margin:14px 0 0;padding:10px 12px;max-height:38vh;overflow:auto;white-space:pre-wrap;font-size:13px;color:rgba(255,255,255,.72);background:rgba(255,255,255,.04);border-radius:10px}'+
'#fw-upd .m{margin-top:10px;font-size:13px;color:#ff8a8a;display:none}'+
'#fw-upd .r{display:flex;gap:8px;justify-content:flex-end;margin-top:16px}'+
'#fw-upd button{border:0;border-radius:10px;padding:9px 16px;font:600 13px "Segoe UI",sans-serif;cursor:pointer}'+
'#fw-upd .later{background:rgba(255,255,255,.08);color:#fff}'+
'#fw-upd .go{background:#4cc2ff;color:#08131b}'+
'#fw-upd .go:disabled{opacity:.6;cursor:default}'+
'@keyframes fwIn{from{opacity:0}to{opacity:1}}'+
'@keyframes fwPop{from{opacity:0;transform:translateY(14px) scale(.96)}to{opacity:1;transform:none}}'+
'@media (prefers-reduced-motion:reduce){#fw-upd,#fw-upd .c{animation:none}}';
document.head.appendChild(s)}
var d=document.createElement('div');d.id='fw-upd';d.className=i.major?'major':'minor';
var c=document.createElement('div');c.className='c';
function el(t,cls,txt){var e=document.createElement(t);if(cls)e.className=cls;if(txt!=null)e.textContent=txt;return e}
c.appendChild(el('div','tag','Bản cập nhật mới'));
c.appendChild(el('div','t','Focus Wind '+i.version));
if(i.notes)c.appendChild(el('div','n',i.notes));
var msg=el('div','m');c.appendChild(msg);
var row=el('div','r');
var later=el('button','later','Để sau'),go=el('button','go','Cập nhật ngay');
later.onclick=function(){d.remove()};
go.onclick=function(){go.disabled=true;go.textContent='Đang tải...';
window.__TAURI__.core.invoke('api_call',{name:'update_install',args:[]}).then(function(r){if(r&&r.ok)return;go.disabled=false;go.textContent='Thử lại';msg.textContent=(r&&r.msg)||'Không cập nhật được';msg.style.display='block'})};
row.append(later,go);c.appendChild(row);d.appendChild(c);document.body.appendChild(d);go.focus()
})(__INFO__)"#;

fn start_update_thread(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        let mut seen = String::new();
        loop {
            if let Some(info) = update_fetch() {
                let state = app.state::<AppState>();
                let ver = info.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let major = info.get("major").and_then(|v| v.as_bool()).unwrap_or(false);
                if !ver.is_empty() && ver != seen && (major || update_auto_get(&state)) {
                    seen = ver.clone();
                    if let Ok(mut g) = state.pending_update.lock() { *g = Some(info.clone()); }
                    let _ = app
                        .notification()
                        .builder()
                        .title(format!("Focus Wind có bản mới {ver}"))
                        .body("Mở Focus Wind để cập nhật")
                        .show();
                    if let Some(w) = app.get_webview_window("main") {
                        let js = UPD_JS.replace("__INFO__", &info.to_string());
                        let _ = w.eval(&js);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}

fn update_install(app: &tauri::AppHandle, state: &AppState) -> Value {
    let info = state.pending_update.lock().ok().and_then(|g| g.clone());
    let Some(info) = info else { return json!({ "ok": false, "msg": "Chưa có bản mới" }) };
    let url = info.get("url").and_then(|v| v.as_str()).unwrap_or("");
    let ver = info.get("version").and_then(|v| v.as_str()).unwrap_or("new");
    let want_sha = info.get("sha256").and_then(|v| v.as_str()).unwrap_or("");
    if !url.to_ascii_lowercase().starts_with("https://") {
        return json!({ "ok": false, "msg": "Link tải phải bắt đầu bằng https://" });
    }
    let client = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("FocusWind/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(c) => c,
        Err(e) => return json!({ "ok": false, "msg": e.to_string() }),
    };
    let bytes = match client.get(url).send().and_then(|r| r.bytes()) {
        Ok(b) => b,
        Err(e) => return json!({ "ok": false, "msg": e.to_string() }),
    };
    if !want_sha.is_empty() {
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let got = format!("{:x}", hasher.finalize());
        if got != want_sha.to_ascii_lowercase() {
            return json!({ "ok": false, "msg": "File tải về bị sai mã kiểm tra (sha256)" });
        }
    }
    let dest = std::env::temp_dir().join(format!("FocusWind-Setup-{ver}.exe"));
    if let Err(e) = fs::write(&dest, &bytes) {
        return json!({ "ok": false, "msg": e.to_string() });
    }
    if let Err(e) = Command::new(&dest).args(["/SILENT", "/NOCANCEL"]).creation_flags(DETACHED_NEW_GROUP).spawn() {
        return json!({ "ok": false, "msg": e.to_string() });
    }
    let app_clone = app.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(150)); quit_all(&app_clone); });
    json!({ "ok": true })
}

fn uninstall_app(app: &tauri::AppHandle, state: &AppState) -> Value {
    let Ok(exe) = std::env::current_exe() else {
        return json!({ "ok": false, "msg": "Không xác định được đường dẫn app" });
    };
    let Some(unins) = exe.parent().map(|p| p.join("unins000.exe")) else {
        return json!({ "ok": false, "msg": "Chỉ gỡ được bản đã cài bằng bộ cài" });
    };
    if !unins.is_file() {
        return json!({ "ok": false, "msg": "Chỉ gỡ được bản đã cài bằng bộ cài" });
    }
    autostart_set(false);
    let st = state.read_state_json();
    if let Some(lnk) = st.get("lnk").and_then(|v| v.as_str()) {
        if lnk.to_ascii_lowercase().ends_with(".lnk") { let _ = fs::remove_file(lnk); }
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        let sm = PathBuf::from(ad).join("Microsoft\\Windows\\Start Menu\\Programs\\Focus Wind.lnk");
        let _ = fs::remove_file(sm);
    }
    let cmd_str = format!("ping -n 3 127.0.0.1 >nul & \"{}\" /SILENT", unins.to_string_lossy());
    let _ = Command::new("cmd")
        .args(["/c", &cmd_str])
        .creation_flags(DETACHED_NEW_GROUP | CREATE_NO_WINDOW)
        .spawn();
    let app_clone = app.clone();
    std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(150)); quit_all(&app_clone); });
    json!({ "ok": true })
}

// ============================================================================
// 8. LÕI POMODORO DUY NHẤT (RUST) & LUỒNG NỀN (20-20-20 + TICK MỖI 250ms)
// ============================================================================

fn local_now_parts() -> (i32, u32, u32, u32, u32, u32) {
    let st = unsafe { GetLocalTime() };
    (
        st.wYear as i32,
        st.wMonth as u32,
        st.wDay as u32,
        st.wHour as u32,
        st.wMinute as u32,
        st.wSecond as u32,
    )
}

fn local_date_key() -> String {
    let (y, m, d, _, _, _) = local_now_parts();
    format!("{y:04}-{m:02}-{d:02}")
}

fn parse_hhmm_target_ms(hhmm: &str, now: i64) -> Option<(i64, bool)> {
    let mut parts = hhmm.trim().split(':');
    let hh: i64 = parts.next()?.parse().ok()?;
    let mm: i64 = parts.next()?.parse().ok()?;
    if hh > 23 || mm > 59 || parts.next().is_some() {
        return None;
    }
    let (_, _, _, ch, cm, cs) = local_now_parts();
    let cur_sec = (ch as i64) * 3600 + (cm as i64) * 60 + (cs as i64);
    let tgt_sec = hh * 3600 + mm * 60;
    let tomorrow = tgt_sec <= cur_sec;
    let delta = if tomorrow { tgt_sec + 86400 - cur_sec } else { tgt_sec - cur_sec };
    Some((now + delta * 1000, tomorrow))
}

fn format_hhmm_from_ms(target_ms: i64, now: i64) -> String {
    let (_, _, _, ch, cm, cs) = local_now_parts();
    let cur_sec = (ch as i64) * 3600 + (cm as i64) * 60 + (cs as i64);
    let delta_sec = ((target_ms - now) as f64 / 1000.0).round() as i64;
    let tot = (cur_sec + delta_sec).rem_euclid(86400);
    format!("{:02}:{:02}", tot / 3600, (tot % 3600) / 60)
}

struct PomoEngine {
    mode: String,       // "down" | "up"
    phase: String,      // "focus" | "short" | "long"
    preset: String,     // "25/5" | "50/10" | "90/20" | "custom"
    pt_focus: i64,
    pt_short: i64,
    pt_long: i64,
    max_rounds: i64,
    round: i64,
    fix_end: bool,
    auto_next: bool,
    auto_tick: bool,
    run: bool,
    started_at: i64,
    paused_at: i64,
    paused_ms: i64,
    end_ms: i64,
    left: i64,
    total: i64,
    worked_sec: i64,
    credited_sec: i64,
    done: i64,
    fin: i64,
    was: String,
    pq: Vec<Value>,
    stats: Value,
    history: Vec<Value>,
    pending_confirm: Option<Value>,
    nt: bool,
    bg_pomo: bool,
    last_disk_save: Instant,
    dirty_save: bool,
}

impl PomoEngine {
    fn from_state_json(st: &Value) -> Self {
        let p = st.get("pomo").cloned().unwrap_or_else(|| json!({}));
        let pt = st.get("pt").cloned().unwrap_or_else(|| json!({}));
        let pt_focus = pt.get("focus").and_then(|v| v.as_i64()).unwrap_or(1500).clamp(1, 10800);
        let pt_short = pt.get("short").and_then(|v| v.as_i64()).unwrap_or(300).clamp(1, 10800);
        let pt_long = pt.get("long").and_then(|v| v.as_i64()).unwrap_or(900).clamp(1, 10800);

        let raw_mode = p.get("mode").and_then(|v| v.as_str()).unwrap_or("down");
        let mode = if raw_mode == "up" { "up" } else { "down" }.to_string();
        let raw_phase = p.get("m").and_then(|v| v.as_str()).unwrap_or("focus");
        let phase = match raw_phase {
            "short" => "short",
            "long" => "long",
            _ => "focus",
        }.to_string();

        let preset = p.get("preset").and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_else(|| {
            match (pt_focus, pt_short, pt_long) {
                (1500, 300, 900) => "25/5".to_string(),
                (3000, 600, 1200) => "50/10".to_string(),
                (5400, 1200, 1800) => "90/20".to_string(),
                _ => "custom".to_string(),
            }
        });

        let max_rounds = p.get("maxRounds").and_then(|v| v.as_i64()).unwrap_or(4).clamp(1, 12);
        let round = p.get("round").and_then(|v| v.as_i64()).unwrap_or(1).clamp(1, max_rounds);
        let fix_end = p.get("fixEnd").and_then(|v| v.as_bool()).unwrap_or(false);
        let auto_next = st.get("pa").and_then(|v| v.as_bool()).unwrap_or(false);
        let auto_tick = p.get("autoTick").and_then(|v| v.as_bool()).unwrap_or(false);

        let pq_raw = st.get("pq").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let pq = if pq_raw.is_empty() {
            vec![json!({ "k": [Value::Null], "s": 0, "n": "" })]
        } else {
            pq_raw
        };

        let mut eng = Self {
            mode,
            phase,
            preset,
            pt_focus,
            pt_short,
            pt_long,
            max_rounds,
            round,
            fix_end,
            auto_next,
            auto_tick,
            run: p.get("run").and_then(|v| v.as_bool()).unwrap_or(false),
            started_at: p.get("startedAt").and_then(|v| v.as_i64()).unwrap_or(0),
            paused_at: p.get("pausedAt").and_then(|v| v.as_i64()).unwrap_or(0),
            paused_ms: p.get("pausedMs").and_then(|v| v.as_i64()).unwrap_or(0),
            end_ms: p.get("end").and_then(|v| v.as_i64()).unwrap_or(0),
            left: p.get("left").and_then(|v| v.as_i64()).unwrap_or(pt_focus),
            total: p.get("total").and_then(|v| v.as_i64()).unwrap_or(pt_focus),
            worked_sec: p.get("workedSec").and_then(|v| v.as_i64()).unwrap_or(0),
            credited_sec: p.get("creditedSec").and_then(|v| v.as_i64()).unwrap_or(0),
            done: p.get("done").and_then(|v| v.as_i64()).unwrap_or(0),
            fin: p.get("fin").and_then(|v| v.as_i64()).unwrap_or(0),
            was: p.get("was").and_then(|v| v.as_str()).unwrap_or("").to_string(),
            pq,
            stats: st.get("stats").cloned().filter(|v| v.is_object()).unwrap_or_else(|| json!({})),
            history: st.get("pomoHistory").and_then(|v| v.as_array()).cloned().unwrap_or_default(),
            pending_confirm: p.get("pendingConfirm").cloned().filter(|v| !v.is_null()),
            nt: st.get("nt").and_then(|v| v.as_bool()).unwrap_or(true),
            bg_pomo: st.get("bgPomo").and_then(|v| v.as_bool()).unwrap_or(true),
            last_disk_save: Instant::now(),
            dirty_save: false,
        };

        let now = now_ms();
        if eng.run {
            if eng.is_countdown() {
                if eng.end_ms > now {
                    eng.left = ((eng.end_ms - now) as f64 / 1000.0).ceil().max(1.0) as i64;
                } else {
                    eng.run = false;
                    eng.left = eng.phase_dur(&eng.phase);
                    eng.total = eng.left;
                }
            } else if eng.end_ms > 0 {
                eng.left = ((now - eng.end_ms).max(0)) / 1000;
            }
        } else if eng.mode == "up" && eng.phase == "focus" {
            eng.total = 0;
        } else if eng.total <= 0 {
            eng.total = eng.phase_dur(&eng.phase);
            eng.left = eng.total;
        }
        eng
    }

    fn is_countdown(&self) -> bool {
        self.mode == "down" || self.phase != "focus"
    }

    fn phase_dur(&self, ph: &str) -> i64 {
        match ph {
            "short" => self.pt_short,
            "long" => self.pt_long,
            _ => {
                let q0_s = self.pq.first().and_then(|v| v.get("s")).and_then(|v| v.as_i64()).unwrap_or(0);
                if q0_s > 0 { q0_s } else { self.pt_focus }
            }
        }
    }

    fn current_session_name(&self) -> String {
        let Some(q0) = self.pq.first() else { return String::new(); };
        let n = q0.get("n").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !n.is_empty() {
            return n.to_string();
        }
        let ks = q0.get("k").and_then(|v| v.as_array()).cloned().unwrap_or_default();
        let names: Vec<String> = ks
            .iter()
            .filter_map(|t| t.get("t").and_then(|v| v.as_str()).map(|s| s.to_string()))
            .collect();
        names.join(" · ")
    }

    fn credit_focus_seconds(&mut self, now: i64) {
        if self.phase != "focus" {
            return;
        }
        let worked = if self.started_at > 0 {
            ((now - self.started_at - self.paused_ms).max(0)) / 1000
        } else if self.mode == "up" {
            self.left
        } else {
            (self.total - self.left).max(0)
        };
        self.worked_sec = worked;
        let delta = self.worked_sec - self.credited_sec;
        if delta > 0 {
            self.credited_sec += delta;
            let k = local_date_key();
            if let Some(obj) = self.stats.as_object_mut() {
                let entry = obj.entry(k).or_insert_with(|| json!({ "n": 0, "m": 0, "t": 0 }));
                if let Some(eobj) = entry.as_object_mut() {
                    let cur = eobj.get("t").and_then(|v| v.as_i64()).unwrap_or(0);
                    eobj.insert("t".into(), json!(cur + delta));
                }
            }
            self.dirty_save = true;
        }
    }

    fn increment_completed_stat(&mut self) {
        let k = local_date_key();
        if let Some(obj) = self.stats.as_object_mut() {
            let entry = obj.entry(k).or_insert_with(|| json!({ "n": 0, "m": 0, "t": 0 }));
            if let Some(eobj) = entry.as_object_mut() {
                let cur = eobj.get("n").and_then(|v| v.as_i64()).unwrap_or(0);
                eobj.insert("n".into(), json!(cur + 1));
            }
            if obj.len() > 400 {
                if let Some(oldest) = obj.keys().min().cloned() {
                    obj.remove(&oldest);
                }
            }
        }
    }

    fn push_history(&mut self, now: i64, ptype: &str, completed: bool, name: &str, dur_sec: i64) {
        self.history.insert(0, json!({
            "time": now,
            "type": ptype,
            "completed": completed,
            "n": name,
            "d": dur_sec
        }));
        if self.history.len() > 2000 {
            self.history.truncate(2000);
        }
    }

    fn tick_tasks_in_state(st: &mut Value, tasks: &[Value]) -> Vec<String> {
        let mut done_titles = Vec::new();
        let Some(notes) = st.get_mut("notes").and_then(|v| v.as_array_mut()) else {
            return done_titles;
        };
        let now = now_ms();
        for t in tasks {
            let Some(nid) = t.get("id").and_then(|v| v.as_i64()) else { continue; };
            let Some(tt) = t.get("t").and_then(|v| v.as_str()) else { continue; };
            for n in notes.iter_mut() {
                if n.get("id").and_then(|v| v.as_i64()) != Some(nid) {
                    continue;
                }
                let b = n.get("b").and_then(|v| v.as_str()).unwrap_or("");
                let mut lines: Vec<String> = b.split('\n').map(|s| s.to_string()).collect();
                let mut changed = false;
                for line in lines.iter_mut() {
                    let trimmed = line.trim_start();
                    if (trimmed.starts_with("- [ ] ") || trimmed.starts_with("* [ ] "))
                        && trimmed[6..].trim() == tt
                    {
                        if let Some(pos) = line.find("[ ]") {
                            line.replace_range(pos..pos + 3, "[x]");
                            changed = true;
                            done_titles.push(tt.to_string());
                            break;
                        }
                    }
                }
                if changed {
                    if let Some(nobj) = n.as_object_mut() {
                        nobj.insert("b".into(), json!(lines.join("\n")));
                        nobj.insert("u".into(), json!(now));
                    }
                }
                break;
            }
        }
        done_titles
    }

    fn advance_pq_after_focus(&mut self) {
        if self.pq.len() > 1 {
            self.pq.remove(0);
        } else if let Some(first) = self.pq.first_mut().and_then(|v| v.as_object_mut()) {
            first.insert("k".into(), json!([Value::Null]));
            first.insert("n".into(), json!(""));
        }
    }

    fn to_pomo_json(&self) -> Value {
        let now = now_ms();
        let until_str = if self.is_countdown() {
            let target = if self.run && self.end_ms > now {
                self.end_ms
            } else {
                now + self.left.max(0) * 1000
            };
            format_hhmm_from_ms(target, now)
        } else {
            String::new()
        };
        json!({
            "m": self.phase,
            "mode": self.mode,
            "preset": self.preset,
            "run": self.run,
            "end": self.end_ms,
            "left": self.left,
            "total": self.total,
            "done": self.done,
            "fin": self.fin,
            "was": self.was,
            "nm": self.current_session_name(),
            "round": self.round,
            "maxRounds": self.max_rounds,
            "fixEnd": self.fix_end,
            "autoTick": self.auto_tick,
            "startedAt": self.started_at,
            "pausedMs": self.paused_ms,
            "workedSec": self.worked_sec,
            "until": until_str,
            "pendingConfirm": self.pending_confirm,
        })
    }

    fn snapshot_json(&self) -> Value {
        let today = local_date_key();
        let today_st = self.stats.get(&today).cloned().unwrap_or_else(|| json!({ "n": 0, "m": 0, "t": 0 }));
        json!({
            "pomo": self.to_pomo_json(),
            "pt": { "focus": self.pt_focus, "short": self.pt_short, "long": self.pt_long },
            "pq": self.pq,
            "pa": self.auto_next,
            "statsToday": today_st,
            "stats": self.stats,
            "pomoHistory": self.history,
        })
    }

    fn persist_to_state(&mut self, state: &AppState, ticked_tasks: Option<&[Value]>) {
        let mut st = state.read_state_json();
        if let Some(tasks) = ticked_tasks {
            Self::tick_tasks_in_state(&mut st, tasks);
        }
        if let Some(obj) = st.as_object_mut() {
            obj.insert("pomo".into(), self.to_pomo_json());
            obj.insert("pt".into(), json!({ "focus": self.pt_focus, "short": self.pt_short, "long": self.pt_long }));
            obj.insert("pq".into(), Value::Array(self.pq.clone()));
            obj.insert("pa".into(), json!(self.auto_next));
            obj.insert("stats".into(), self.stats.clone());
            obj.insert("pomoHistory".into(), Value::Array(self.history.clone()));
        }
        let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
        self.last_disk_save = Instant::now();
        self.dirty_save = false;
    }

    fn reset_runtime(&mut self, new_total: i64) {
        self.run = false;
        self.started_at = 0;
        self.paused_at = 0;
        self.paused_ms = 0;
        self.end_ms = 0;
        self.worked_sec = 0;
        self.credited_sec = 0;
        self.total = new_total;
        self.left = new_total;
    }

    fn start_running(&mut self, now: i64) {
        if self.started_at == 0 {
            self.started_at = now;
            self.paused_ms = 0;
            self.worked_sec = 0;
            self.credited_sec = 0;
        } else if self.paused_at > 0 {
            self.paused_ms += (now - self.paused_at).max(0);
            self.paused_at = 0;
        }
        if self.is_countdown() {
            if !self.fix_end || self.end_ms <= now {
                self.end_ms = now + self.left.max(1) * 1000;
            }
        } else {
            self.end_ms = now - self.left.max(0) * 1000;
        }
        self.run = true;
        self.fin = 0;
    }

    fn pause_running(&mut self, now: i64) {
        self.credit_focus_seconds(now);
        if self.is_countdown() {
            self.left = ((self.end_ms - now) as f64 / 1000.0).ceil().max(0.0) as i64;
        } else {
            self.left = ((now - self.end_ms).max(0)) / 1000;
        }
        self.run = false;
        self.paused_at = now;
    }

    fn finish_countdown(&mut self, app: &tauri::AppHandle, state: &AppState) {
        let now = now_ms();
        self.credit_focus_seconds(now);
        let was_phase = self.phase.clone();
        let completed = if was_phase == "focus" {
            self.total > 0 && self.worked_sec * 100 >= self.total * 80
        } else {
            true
        };
        let nm = if was_phase == "focus" { self.current_session_name() } else { String::new() };
        let logged_dur = if was_phase == "focus" { self.worked_sec.max(1) } else { self.total };

        let mut ticked_tasks: Option<Vec<Value>> = None;
        let mut had_more_queue = false;

        if was_phase == "focus" {
            if completed {
                self.done += 1;
                self.increment_completed_stat();
            }
            self.push_history(now, "focus", completed, &nm, logged_dur);
            had_more_queue = self.pq.len() > 1;
            let attached: Vec<Value> = self.pq.first()
                .and_then(|q| q.get("k"))
                .and_then(|k| k.as_array())
                .map(|arr| arr.iter().filter(|x| x.is_object()).cloned().collect())
                .unwrap_or_default();

            if completed && !attached.is_empty() {
                if self.auto_tick {
                    ticked_tasks = Some(attached);
                    self.advance_pq_after_focus();
                } else {
                    self.pending_confirm = Some(json!({
                        "tasks": attached,
                        "sessionName": nm,
                        "time": now
                    }));
                }
            } else if self.pq.len() > 1 {
                self.advance_pq_after_focus();
            }

            if self.mode == "down" {
                if self.round >= self.max_rounds {
                    self.round = 1;
                    self.phase = "long".to_string();
                } else {
                    self.round += 1;
                    self.phase = "short".to_string();
                }
            } else {
                // Flowmodoro break ended -> back to up Focus
                self.phase = "focus".to_string();
            }
        } else {
            self.push_history(now, &was_phase, true, "", logged_dur);
            self.phase = "focus".to_string();
        }

        let next_dur = if self.mode == "up" && self.phase == "focus" { 0 } else { self.phase_dur(&self.phase) };
        self.reset_runtime(next_dur);
        self.fin = now;
        self.was = was_phase.clone();

        let should_auto = self.mode == "down" && (self.auto_next || (was_phase == "focus" && had_more_queue));
        if should_auto && next_dur > 0 {
            self.start_running(now);
            self.fin = 0;
        }

        self.persist_to_state(state, ticked_tasks.as_deref());

        if self.nt {
            let (title, body) = match was_phase.as_str() {
                "focus" => ("Hết giờ tập trung", if should_auto { "Chuyển sang pha tiếp theo." } else { "Nghỉ một chút nhé." }),
                _ => ("Hết giờ nghỉ", if should_auto { "Bắt đầu phiên Focus mới." } else { "Sẵn sàng cho phiên tiếp theo." }),
            };
            let _ = app.notification().builder().title(title).body(body).show();
        }

        let payload = self.snapshot_json();
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.eval(&format!("window.pomoOnFinish&&window.pomoOnFinish({payload})"));
        }
        glint_eval(app, "window.glintPomoFin&&window.glintPomoFin()");
    }
}

fn push_pomo_sync(app: &tauri::AppHandle, snap: &Value) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(&format!("window.pomoSync&&window.pomoSync({snap})"));
    }
    glint_eval(app, &format!("window.glintPomoSync&&window.glintPomoSync({snap})"));
}

fn pomo_exec(app: &tauri::AppHandle, state: &AppState, cmd: &str, arg: Value) -> Value {
    let mut eng = state.pomo.lock().unwrap();
    let now = now_ms();
    let mut ticked_tasks: Option<Vec<Value>> = None;

    match cmd {
        "toggle" => {
            if eng.run {
                eng.pause_running(now);
            } else {
                eng.start_running(now);
            }
        }
        "reset" => {
            eng.credit_focus_seconds(now);
            if eng.phase == "focus" && eng.worked_sec >= 60 {
                let completed = eng.mode == "up" || (eng.total > 0 && eng.worked_sec * 100 >= eng.total * 80);
                if completed {
                    eng.done += 1;
                    eng.increment_completed_stat();
                }
                let nm = eng.current_session_name();
                let d = eng.worked_sec;
                eng.push_history(now, "focus", completed, &nm, d);
            }
            let dur = if eng.mode == "up" && eng.phase == "focus" { 0 } else { eng.phase_dur(&eng.phase) };
            eng.reset_runtime(dur);
            eng.fin = 0;
        }
        "skip" => {
            eng.credit_focus_seconds(now);
            if eng.phase == "focus" && eng.worked_sec >= 60 {
                let completed = eng.total > 0 && eng.worked_sec * 100 >= eng.total * 80;
                if completed {
                    eng.done += 1;
                    eng.increment_completed_stat();
                }
                let nm = eng.current_session_name();
                let d = eng.worked_sec;
                eng.push_history(now, "focus", completed, &nm, d);
                if eng.pq.len() > 1 {
                    eng.advance_pq_after_focus();
                }
            }
            if eng.mode == "up" {
                eng.phase = "focus".to_string();
                eng.reset_runtime(0);
            } else {
                eng.phase = if eng.phase == "focus" { "short" } else { "focus" }.to_string();
                let dur = eng.phase_dur(&eng.phase);
                eng.reset_runtime(dur);
            }
            eng.fin = 0;
        }
        "set_mode" => {
            let m = arg.as_str().unwrap_or("down");
            let new_mode = if m == "up" { "up" } else { "down" };
            if eng.mode != new_mode {
                eng.credit_focus_seconds(now);
                eng.mode = new_mode.to_string();
                eng.phase = "focus".to_string();
                let dur = if new_mode == "up" { 0 } else { eng.phase_dur("focus") };
                eng.reset_runtime(dur);
                eng.fin = 0;
            }
        }
        "set_phase" => {
            let ph = arg.as_str().unwrap_or("focus");
            let new_ph = match ph {
                "short" => "short",
                "long" => "long",
                _ => "focus",
            };
            if eng.mode == "down" {
                eng.credit_focus_seconds(now);
                eng.phase = new_ph.to_string();
                let dur = eng.phase_dur(new_ph);
                eng.reset_runtime(dur);
                eng.fin = 0;
            }
        }
        "set_preset" => {
            let pr = arg.as_str().unwrap_or("25/5");
            eng.preset = pr.to_string();
            match pr {
                "25/5" => { eng.pt_focus = 1500; eng.pt_short = 300; eng.pt_long = 900; }
                "50/10" => { eng.pt_focus = 3000; eng.pt_short = 600; eng.pt_long = 1200; }
                "90/20" => { eng.pt_focus = 5400; eng.pt_short = 1200; eng.pt_long = 1800; }
                _ => {}
            }
            if eng.mode == "down" && !eng.run && eng.left == eng.total {
                let dur = eng.phase_dur(&eng.phase);
                eng.total = dur;
                eng.left = dur;
            }
        }
        "set_times" => {
            if let Some(f) = arg.get("focus").and_then(|v| v.as_i64()) {
                eng.pt_focus = f.clamp(1, 10800);
            }
            if let Some(s) = arg.get("short").and_then(|v| v.as_i64()) {
                eng.pt_short = s.clamp(1, 10800);
            }
            if let Some(l) = arg.get("long").and_then(|v| v.as_i64()) {
                eng.pt_long = l.clamp(1, 10800);
            }
            if let Some(r) = arg.get("maxRounds").and_then(|v| v.as_i64()) {
                eng.max_rounds = r.clamp(1, 12);
                if eng.round > eng.max_rounds { eng.round = eng.max_rounds; }
            }
            eng.preset = "custom".to_string();
            if eng.mode == "down" && !eng.run && eng.left == eng.total {
                let dur = eng.phase_dur(&eng.phase);
                eng.total = dur;
                eng.left = dur;
            }
        }
        "set_until" => {
            let hhmm = arg.as_str().unwrap_or("");
            if eng.mode == "down" {
                if let Some((target_ms, _)) = parse_hhmm_target_ms(hhmm, now) {
                    let secs = ((target_ms - now) as f64 / 1000.0).ceil().max(1.0) as i64;
                    if eng.run {
                        eng.end_ms = target_ms;
                        eng.left = secs;
                        eng.total = eng.worked_sec + secs;
                    } else {
                        eng.total = secs;
                        eng.left = secs;
                        eng.end_ms = target_ms;
                    }
                }
            }
        }
        "set_opts" => {
            if let Some(v) = arg.get("fixEnd").and_then(|v| v.as_bool()) {
                eng.fix_end = v;
            }
            if let Some(v) = arg.get("autoNext").and_then(|v| v.as_bool()) {
                eng.auto_next = v;
            }
            if let Some(v) = arg.get("autoTick").and_then(|v| v.as_bool()) {
                eng.auto_tick = v;
            }
        }
        "set_pq" => {
            if let Some(arr) = arg.as_array() {
                if !arr.is_empty() {
                    eng.pq = arr.clone();
                    if eng.mode == "down" && eng.phase == "focus" && !eng.run && eng.left == eng.total {
                        let dur = eng.phase_dur("focus");
                        eng.total = dur;
                        eng.left = dur;
                    }
                }
            }
        }
        "extend_5m" => {
            if eng.fin > 0 {
                let target_ph = if eng.was.is_empty() { "focus" } else { &eng.was };
                eng.phase = target_ph.to_string();
                eng.reset_runtime(300);
                eng.start_running(now);
            } else if eng.is_countdown() {
                eng.total += 300;
                eng.left += 300;
                if eng.run {
                    eng.end_ms += 300_000;
                }
            }
        }
        "start_break" => {
            let brk = if eng.phase == "long" { "long" } else { "short" };
            eng.phase = brk.to_string();
            let dur = eng.phase_dur(brk);
            eng.reset_runtime(dur);
            eng.start_running(now);
        }
        "start_focus" => {
            eng.phase = "focus".to_string();
            let dur = if eng.mode == "up" { 0 } else { eng.phase_dur("focus") };
            eng.reset_runtime(dur);
            eng.start_running(now);
        }
        "finish_task" => {
            if eng.mode == "up" && eng.phase == "focus" {
                eng.credit_focus_seconds(now);
                let completed = eng.worked_sec >= 60;
                if completed {
                    eng.done += 1;
                    eng.increment_completed_stat();
                }
                let nm = eng.current_session_name();
                let d = eng.worked_sec;
                if d > 0 {
                    eng.push_history(now, "focus", completed, &nm, d);
                }
                let attached: Vec<Value> = eng.pq.first()
                    .and_then(|q| q.get("k"))
                    .and_then(|k| k.as_array())
                    .map(|arr| arr.iter().filter(|x| x.is_object()).cloned().collect())
                    .unwrap_or_default();
                if !attached.is_empty() {
                    ticked_tasks = Some(attached);
                }
                eng.advance_pq_after_focus();
                let was_running = eng.run;
                eng.reset_runtime(0);
                if was_running {
                    eng.start_running(now);
                }
            }
        }
        "flow_break" => {
            if eng.mode == "up" && eng.phase == "focus" {
                eng.credit_focus_seconds(now);
                if eng.worked_sec >= 60 {
                    eng.done += 1;
                    eng.increment_completed_stat();
                    let nm = eng.current_session_name();
                    let d = eng.worked_sec;
                    eng.push_history(now, "focus", true, &nm, d);
                }
                let suggested = (eng.worked_sec / 5).max(60);
                eng.phase = "short".to_string();
                eng.reset_runtime(suggested);
                eng.start_running(now);
            }
        }
        "confirm_tasks" => {
            let dismiss = arg.get("dismiss").and_then(|v| v.as_bool()).unwrap_or(false);
            if !dismiss {
                if let Some(pc) = eng.pending_confirm.clone() {
                    let tasks = pc.get("tasks").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let checks = arg.get("checked").and_then(|v| v.as_array()).cloned().unwrap_or_default();
                    let selected: Vec<Value> = tasks
                        .into_iter()
                        .enumerate()
                        .filter(|(i, _)| checks.get(*i).and_then(|b| b.as_bool()).unwrap_or(true))
                        .map(|(_, t)| t)
                        .collect();
                    if !selected.is_empty() {
                        ticked_tasks = Some(selected);
                    }
                    eng.advance_pq_after_focus();
                }
            }
            eng.pending_confirm = None;
        }
        _ => {}
    }

    eng.persist_to_state(state, ticked_tasks.as_deref());
    let snap = eng.snapshot_json();
    drop(eng);
    if ticked_tasks.is_some() {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.eval("window.pomoReloadNotes&&window.pomoReloadNotes()");
        }
    }
    push_pomo_sync(app, &snap);
    snap
}

fn start_bg_worker(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut eye_next: Option<Instant> = None;
        let mut ram_ticks: u32 = 0;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let state = app.state::<AppState>();
            ram_ticks = ram_ticks.wrapping_add(1);
            if ram_ticks >= 240 {
                ram_ticks = 0;
                let st_ram = state.read_state_json().get("ram").and_then(|v| v.as_bool()).unwrap_or(false);
                if st_ram {
                    let main_idle = match app.get_webview_window("main") {
                        None => true,
                        Some(w) => w.is_minimized().unwrap_or(false),
                    };
                    if main_idle {
                        trim_working_set();
                    }
                }
            }

            if state.hk_suspended.load(Ordering::Relaxed) {
                let expired = state
                    .hk_susp_at
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .map(|t| t.elapsed() > Duration::from_secs(30))
                    .unwrap_or(false);
                if expired {
                    state.hk_suspended.store(false, Ordering::Relaxed);
                    hotkey_apply(&state);
                }
            }

            let main_open = app.get_webview_window("main").is_some();

            // Tick lõi Pomodoro duy nhất ở Rust
            {
                let mut eng = state.pomo.lock().unwrap();
                if eng.run {
                    if !main_open && !eng.bg_pomo {
                        eng.pause_running(now_ms());
                        eng.persist_to_state(&state, None);
                    } else {
                        let now = now_ms();
                        if eng.is_countdown() {
                            let new_left = ((eng.end_ms - now) as f64 / 1000.0).ceil().max(0.0) as i64;
                            eng.left = new_left;
                            if eng.phase == "focus" {
                                eng.credit_focus_seconds(now);
                            }
                            if new_left <= 0 {
                                eng.finish_countdown(&app, &state);
                            } else if eng.dirty_save && eng.last_disk_save.elapsed() >= Duration::from_secs(15) {
                                eng.persist_to_state(&state, None);
                            }
                        } else {
                            eng.left = ((now - eng.end_ms).max(0)) / 1000;
                            if eng.phase == "focus" {
                                eng.credit_focus_seconds(now);
                            }
                            if eng.dirty_save && eng.last_disk_save.elapsed() >= Duration::from_secs(15) {
                                eng.persist_to_state(&state, None);
                            }
                        }
                    }
                }
            }

            if main_open {
                eye_next = None;
                continue;
            }

            let st = state.read_state_json();
            let bg_pomo = st.get("bgPomo").and_then(|v| v.as_bool()).unwrap_or(true);
            if !bg_pomo {
                eye_next = None;
                continue;
            }

            let eye_on = st.get("eye").and_then(|e| e.get("on")).and_then(|v| v.as_bool()).unwrap_or(true);
            if eye_on {
                let interval_min = st
                    .get("eye")
                    .and_then(|e| e.get("interval"))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20)
                    .clamp(1, 120);
                let dur = Duration::from_secs(interval_min * 60);
                match eye_next {
                    None => eye_next = Some(Instant::now() + dur),
                    Some(t) if Instant::now() >= t => {
                        eye_next = Some(Instant::now() + dur);
                        let _ = app
                            .notification()
                            .builder()
                            .title("👀 Nghỉ mắt 20-20-20")
                            .body("Hãy nhìn xa 20 giây để mắt được nghỉ nhé!")
                            .show();
                    }
                    _ => {}
                }
            } else {
                eye_next = None;
            }
        }
    });
}

// ============================================================================
// 9. WIN32 HELPER (THANH TIÊU ĐỀ TỐI/SÁNG & MÀU WINDOWS 11)
// ============================================================================

fn parse_colorref(hex: &str) -> Option<COLORREF> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 { return None; }
    let r = u32::from_str_radix(&s[0..2], 16).ok()?;
    let g = u32::from_str_radix(&s[2..4], 16).ok()?;
    let b = u32::from_str_radix(&s[4..6], 16).ok()?;
    Some(COLORREF((b << 16) | (g << 8) | r))
}

fn paint_titlebar(window: &WebviewWindow, dark: bool, bg: &str, fg: &str) {
    let Ok(raw) = window.hwnd() else { return };
    let hwnd = HWND(raw.0 as usize as *mut c_void);
    let dark_val = BOOL::from(dark);
    let bg_ref = parse_colorref(bg).unwrap_or(COLORREF(0xFFFF_FFFF));
    let fg_ref = parse_colorref(fg).unwrap_or(COLORREF(0xFFFF_FFFF));
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(20), &dark_val as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(35), &bg_ref as *const _ as *const c_void, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWINDOWATTRIBUTE(36), &fg_ref as *const _ as *const c_void, 4);
    }
}

// ============================================================================
// 10. CÁC HÀM XỬ LÝ NGHIỆP VỤ (ẢNH NỀN, XUẤT GHI CHÚ)
// ============================================================================

/* Mở hộp thoại rfd trên thread mới: thread worker của Tauri đã bị luồng media
   đặt COM ở chế độ MTA (CoInitializeEx MULTITHREADED), khiến rfd xin STA thất bại
   (RPC_E_CHANGED_MODE) và nuốt lỗi thành None -> dialog không hiện. Thread mới có
   COM trắng nên STA khởi tạo được. */
fn dialog_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    std::thread::spawn(f).join().ok()
}

fn bg_pick(window: &WebviewWindow) -> Value {
    let win = window.clone();
    let picked = dialog_thread(move || {
        rfd::FileDialog::new()
            .set_title("Chọn ảnh nền")
            .set_parent(&win)
            .add_filter("Ảnh", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
            .pick_file()
    })
    .flatten();

    let Some(path) = picked else { return Value::Null };
    let Ok(meta) = fs::metadata(&path) else {
        return json!({ "ok": false, "msg": "Không đọc được thông tin tệp" });
    };
    if meta.len() > BG_MAX_BYTES {
        return json!({ "ok": false, "msg": "Ảnh quá lớn (tối đa 40 MB)" });
    }
    let Ok(bytes) = fs::read(&path) else {
        return json!({ "ok": false, "msg": "Không đọc được tệp ảnh" });
    };
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png", "webp" => "image/webp", "bmp" => "image/bmp", "gif" => "image/gif", _ => "image/jpeg",
    };
    json!({ "ok": true, "data": format!("data:{mime};base64,{}", B64.encode(&bytes)) })
}

fn bg_save(state: &AppState, data: &str) -> bool {
    let Some((head, b64)) = data.split_once(',') else { return false };
    if !head.starts_with("data:image/") || b64.len() > BG_SAVE_B64_MAX { return false; }
    let Ok(raw) = B64.decode(b64) else { return false };
    write_atomic(&state.save_lock, &state.bg_path(), &raw).is_ok()
}

fn export_notes(state: &AppState, window: &WebviewWindow, ids_arg: Option<&Value>) -> Value {
    let parsed = state.read_state_json();
    let all_notes = parsed.get("notes").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let mut notes: Vec<Value> = match ids_arg.and_then(|v| v.as_array()) {
        Some(want_arr) => {
            let want: Vec<i64> = want_arr.iter().filter_map(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).collect();
            all_notes
                .into_iter()
                .filter(|n| n.get("id").and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).map(|id| want.contains(&id)).unwrap_or(false))
                .collect()
        }
        None => all_notes,
    };

    if notes.is_empty() { return json!({ "ok": false, "msg": "Không có ghi chú" }); }
    notes.sort_by_key(|n| if n.get("s").and_then(|v| v.as_bool()).unwrap_or(false) { 0 } else { 1 });

    let mut lines = vec!["# Ghi chú Focus Wind\n".to_string()];
    for n in &notes {
        let star = if n.get("s").and_then(|v| v.as_bool()).unwrap_or(false) { "⭐ " } else { "" };
        let title = n.get("t").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("Không tiêu đề");
        let body = n.get("b").and_then(|v| v.as_str()).unwrap_or("");
        lines.push(format!("## {star}{title}\n"));
        if !body.is_empty() { lines.push(format!("{body}\n")); }
        lines.push("---\n".to_string());
    }
    let md = lines.join("\n");

    let win = window.clone();
    let Some(mut path) = dialog_thread(move || {
        rfd::FileDialog::new()
            .set_title("Xuất ghi chú ra Markdown")
            .set_parent(&win)
            .set_file_name("FocusWind_Notes.md")
            .add_filter("Markdown (*.md)", &["md"])
            .save_file()
    })
    .flatten()
    else {
        return json!({ "ok": false, "msg": "Đã hủy" });
    };

    if path.extension().and_then(|e| e.to_str()).map(|e| !e.eq_ignore_ascii_case("md")).unwrap_or(true) {
        path.set_extension("md");
    }

    match fs::write(&path, md.as_bytes()) {
        Ok(_) => json!({ "ok": true, "path": path.to_string_lossy() }),
        Err(e) => json!({ "ok": false, "msg": e.to_string() }),
    }
}

// ============================================================================
// 11. CẦU NỐI DUY NHẤT JS <-> RUST (THAY THẾ pywebview.api.*)
// ============================================================================

fn arg_str(args: &[Value], idx: usize) -> String {
    args.get(idx).and_then(|v| v.as_str()).map(|s| s.to_string()).unwrap_or_default()
}
fn arg_bool(args: &[Value], idx: usize, default: bool) -> bool {
    args.get(idx).and_then(|v| v.as_bool()).unwrap_or(default)
}
fn arg_f64(args: &[Value], idx: usize, default: f64) -> f64 {
    args.get(idx).and_then(|v| v.as_f64()).unwrap_or(default)
}
fn arg_i64(args: &[Value], idx: usize, default: i64) -> i64 {
    args.get(idx).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(default)
}

fn to_main_action(app: &tauri::AppHandle, name: &str) {
    let js = match name {
        "pomo_toggle" => "window.pomoToggle&&window.pomoToggle()",
        "pomo_skip" => "window.pomoSkip&&window.pomoSkip()",
        "pomo_reset" => "window.pomoReset&&window.pomoReset()",
        "note_add" => "window.noteAdd&&window.noteAdd()",
        "amb_toggle" => "window.ambToggle&&window.ambToggle()",
        _ => "",
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.eval(js);
    } else {
        let state = app.state::<AppState>();
        if let Ok(mut p) = state.pending_action.lock() {
            *p = Some(name.to_string());
        }
        show_or_recreate_main(app);
    }
}

#[tauri::command]
async fn api_call(
    app: tauri::AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    name: String,
    args: Vec<Value>,
) -> Result<Value, String> {
    let res = match name.as_str() {
        // --- Cơ bản & Phiên bản ---
        "mode" => Value::String((if window.label() == "glint" { "island" } else { "main" }).into()),
        "app_ver" => Value::String(env!("CARGO_PKG_VERSION").into()),
        "pending_action" => json!(state.pending_action.lock().ok().and_then(|mut g| g.take())),
        "open_url" => {
            let url = arg_str(&args, 0);
            if url == "https://github.com/Twilight-Stargazing/Focus-Wind"
                || url == "https://discord.gg/7pWeXW7cns"
            {
                let _ = Command::new("cmd").args(["/c", "start", "", &url]).creation_flags(CREATE_NO_WINDOW).spawn();
            }
            json!(true)
        }

        // --- Đọc / Ghi JSON tương thích bản 1.5.0 ---
        "load" => Value::String(read_text_or(&state.state_path(), "{}")),
        "save" => {
            let data = arg_str(&args, 0);
            if !data.is_empty() {
                if let Ok(mut parsed) = serde_json::from_str::<Value>(&data) {
                    let mut eng = state.pomo.lock().unwrap();
                    if let Some(nt) = parsed.get("nt").and_then(|v| v.as_bool()) { eng.nt = nt; }
                    if let Some(bg) = parsed.get("bgPomo").and_then(|v| v.as_bool()) { eng.bg_pomo = bg; }
                    if let Some(obj) = parsed.as_object_mut() {
                        obj.insert("pomo".into(), eng.to_pomo_json());
                        obj.insert("pt".into(), json!({ "focus": eng.pt_focus, "short": eng.pt_short, "long": eng.pt_long }));
                        obj.insert("pq".into(), Value::Array(eng.pq.clone()));
                        obj.insert("pa".into(), json!(eng.auto_next));
                        obj.insert("stats".into(), eng.stats.clone());
                        obj.insert("pomoHistory".into(), Value::Array(eng.history.clone()));
                    }
                    write_atomic(&state.save_lock, &state.state_path(), parsed.to_string().as_bytes())?;
                } else {
                    write_atomic(&state.save_lock, &state.state_path(), data.as_bytes())?;
                }
            }
            Value::Null
        }
        "ram_trim" => {
            trim_working_set();
            Value::Null
        }
        "win_ready" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
            Value::Null
        }
        "pomo_state" => state.pomo.lock().unwrap().snapshot_json(),
        "pomo_cmd" => {
            let cmd = arg_str(&args, 0);
            let arg = args.get(1).cloned().unwrap_or(Value::Null);
            pomo_exec(&app, &state, &cmd, arg)
        }
        "state_ver" => {
            let ver = fs::metadata(state.state_path())
                .ok()
                .and_then(|m| Some(format!("{}-{}", m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos(), m.len())))
                .unwrap_or_default();
            Value::String(ver)
        }
        "mp_load" => Value::String(read_text_or(&state.mp_path(), "{}")),
        "mp_save" => {
            let data = arg_str(&args, 0);
            if !data.is_empty() {
                write_atomic(&state.save_lock, &state.mp_path(), data.as_bytes())?;
            }
            Value::Null
        }
        "mp_now" => {
            let d = args.first().cloned().unwrap_or(Value::Null);
            let title = d.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let obj = if !title.is_empty() {
                let artist = d.get("artist").and_then(|v| v.as_str()).unwrap_or("");
                let playing = d.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
                json!({
                    "title": title.chars().take(200).collect::<String>(),
                    "artist": artist.chars().take(80).collect::<String>(),
                    "src": "Focus Wind",
                    "playing": playing,
                    "t": now_secs_f64()
                })
            } else {
                json!({})
            };
            if let Ok(mut guard) = state.mp_now.lock() { *guard = obj.clone(); }
            let _ = write_atomic(&state.save_lock, &state.mp_now_path(), obj.to_string().as_bytes());
            Value::Null
        }

        // --- Âm thanh Rodio ---
        "amb_set" => {
            let key = arg_str(&args, 0);
            let on = arg_bool(&args, 1, false);
            let vol = arg_i64(&args, 2, 60).clamp(0, 100) as u8;
            let _ = state.audio_tx.send(AudioCmd::AmbSet { key: key.clone(), on, vol });
            /* Thanh bên Widget là cửa sổ Glint riêng: báo sang để nút bật/tắt đổi màu ngay khi bấm ở cửa sổ chính */
            if let Some(w) = app.get_webview_window("glint") {
                let payload = json!({ "key": key, "on": on, "val": vol });
                let _ = w.eval(&format!("window.sbAmbWidget&&window.sbAmbWidget({payload})"));
            }
            json!(true)
        }
        "amb_pause" => {
            let _ = state.audio_tx.send(AudioCmd::AmbPause(arg_bool(&args, 0, false)));
            json!(true)
        }
        "amb_fade" => {
            let _ = state.audio_tx.send(AudioCmd::Fade(arg_f64(&args, 0, 1.0) as f32));
            json!(true)
        }
        "mp_pick" => json!(mp_pick(&window, arg_i64(&args, 0, MP_MAX as i64).clamp(0, MP_MAX as i64) as usize)),
        "mp_cmd" => {
            match arg_str(&args, 0).as_str() {
                "play" => {
                    let _ = state.audio_tx.send(AudioCmd::MpPlay {
                        path: arg_str(&args, 1),
                        vol: arg_i64(&args, 2, 80).clamp(0, 100) as u8,
                        loop_one: arg_bool(&args, 3, false),
                        pl: args.get(4).and_then(|v| v.as_i64()),
                        idx: arg_i64(&args, 5, -1),
                    });
                }
                "pause" => { let _ = state.audio_tx.send(AudioCmd::MpPause); }
                "resume" => { let _ = state.audio_tx.send(AudioCmd::MpResume); }
                "stop" => { let _ = state.audio_tx.send(AudioCmd::MpStop); }
                "seek" => { let _ = state.audio_tx.send(AudioCmd::MpSeek(arg_f64(&args, 1, 0.0))); }
                "vol" => { let _ = state.audio_tx.send(AudioCmd::MpVol(arg_i64(&args, 1, 80).clamp(0, 100) as u8)); }
                "mute" => { let _ = state.audio_tx.send(AudioCmd::MpMute(arg_bool(&args, 1, false))); }
                "loop" => { let _ = state.audio_tx.send(AudioCmd::MpLoop(arg_bool(&args, 1, false))); }
                "clear_ended" => { let _ = state.audio_tx.send(AudioCmd::MpClearEnded); }
                _ => {}
            }
            json!(true)
        }
        "audio_state" => {
            let s = state.audio_shared.lock().unwrap().clone();
            let amb_obj: serde_json::Map<String, Value> = s
                .amb.iter().map(|(k, v)| (k.clone(), json!({ "on": v.on, "v": v.vol }))).collect();
            json!({
                "amb": amb_obj,
                "amb_paused": s.amb_paused,
                "mp": {
                    "path": s.mp_path, "playing": s.mp_playing, "vol": s.mp_vol, "muted": s.mp_muted,
                    "loop_one": s.mp_loop_one, "pos": s.mp_pos, "dur": s.mp_dur,
                    "ended": s.mp_ended, "error": s.mp_error, "seq": s.mp_seq, "pl": s.mp_pl, "idx": s.mp_idx
                }
            })
        }

        // --- Media Session ngoài + Điều khiển nhạc ---
        "media" => combined_media(&state),
        "key" => { press_media(&app, &state, &arg_str(&args, 0)); json!(true) }

        // --- Glint & Thanh bên Widget ---
        "island" => {
            let on = arg_bool(&args, 0, false);
            set_glint_state_in_json(&app, on);
            let app_c = app.clone();
            std::thread::spawn(move || { if on { glint_show(&app_c); } else { glint_hide(&app_c, false); } });
            Value::Null
        }
        "glint_quit" => {
            set_glint_state_in_json(&app, false);
            let app_c = app.clone();
            std::thread::spawn(move || {
                glint_hide(&app_c, false);
                if let Some(w) = app_c.get_webview_window("glint") {
                    let _ = w.destroy();
                }
                app_c.state::<AppState>().glint.lock().unwrap().hwnd_raw = 0;
            });
            json!({ "ok": true })
        }
        "glint_cfg" => {
            let st = state.read_state_json();
            state.glint.lock().unwrap().cfg_json(&st, false)
        }
        "glint_pin" => {
            let on = arg_bool(&args, 0, false);
            {
                let mut g = state.glint.lock().unwrap();
                g.pinned = on;
                if g.vis { g.save_pos(); }
                if !on { g.grace_until = Instant::now() + Duration::from_secs(1); }
            }
            glint_push_state(&app, false);
            if on {
                let app_c = app.clone();
                std::thread::spawn(move || glint_reveal(&app_c, false));
            }
            json!(on)
        }
        "glint_collapse" => {
            let st = state.read_state_json();
            if !read_glint_prefs(&st).hover_open {
                let app_c = app.clone();
                std::thread::spawn(move || glint_collapse(&app_c, false));
            }
            json!(true)
        }
        "glint_reveal" => {
            let app_c = app.clone();
            std::thread::spawn(move || glint_reveal(&app_c, false));
            json!(true)
        }
        "glint_preview" => {
            let app_c = app.clone();
            std::thread::spawn(move || {
                let st_app = app_c.state::<AppState>();
                if !st_app.glint.lock().unwrap().vis { glint_show(&app_c); }
                let (dock, collapsed, rect_pos) = {
                    let g = st_app.glint.lock().unwrap();
                    (g.dock, g.collapsed, g.hwnd().map(|h| { let r = hwnd_rect(h); (r.left, r.top) }))
                };
                if !dock {
                    st_app.glint.lock().unwrap().pv_restore = rect_pos;
                    glint_toggle_dock(&app_c);
                } else if collapsed {
                    glint_reveal(&app_c, false);
                }
                st_app.glint.lock().unwrap().preview_until = Some(Instant::now() + Duration::from_secs(3));
                std::thread::sleep(Duration::from_millis(3200));
                let (pinned, pv) = {
                    let mut g = st_app.glint.lock().unwrap();
                    g.preview_until = None;
                    let pv = g.pv_restore.take();
                    (g.pinned, pv)
                };
                if !pinned {
                    glint_collapse(&app_c, false);
                    if let Some((px, py)) = pv {
                        let mut g = st_app.glint.lock().unwrap();
                        if g.vis {
                            g.set_dock_raw(false, Some(px), Some(py), None);
                            g.grace_until = Instant::now() + Duration::from_millis(1200);
                            g.save_pos();
                        }
                    }
                }
            });
            json!(true)
        }
        "go_home" => {
            let app_c = app.clone();
            std::thread::spawn(move || glint_toggle_dock(&app_c));
            Value::Null
        }
        "drag_start" => {
            let seq = arg_i64(&args, 0, 0).max(0) as u64;
            glint_drag_start(&app, seq);
            Value::Null
        }
        "drag_to" => Value::Null,
        "drag_end" => {
            let seq = arg_i64(&args, 0, 0).max(0) as u64;
            let mut g = state.glint.lock().unwrap();
            g.ended_seq = g.ended_seq.max(seq);
            g.dragging = false;
            Value::Null
        }
        "pomo_toggle" => pomo_exec(&app, &state, "toggle", Value::Null),
        "pomo_skip" => pomo_exec(&app, &state, "skip", Value::Null),
        "pomo_reset" => pomo_exec(&app, &state, "reset", Value::Null),
        "note_add" => { to_main_action(&app, "note_add"); Value::Null }

        // --- Đồng bộ 2 chiều Thanh bên Widget <-> Cửa sổ chính / state.json ---
        "todo_toggle" => {
            let note_id = arg_i64(&args, 0, 0);
            let line_idx = arg_i64(&args, 1, 0) as usize;
            let checked = arg_bool(&args, 2, false);
            let payload = json!({ "id": note_id, "line": line_idx, "done": checked });
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval(&format!("window.sbTodoSync&&window.sbTodoSync({payload})"));
            } else {
                let mut st = state.read_state_json();
                if let Some(notes) = st.get_mut("notes").and_then(|v| v.as_array_mut()) {
                    for n in notes {
                        if n.get("id").and_then(|v| v.as_i64()) == Some(note_id) {
                            let b = n.get("b").and_then(|v| v.as_str()).unwrap_or("");
                            let mut lines: Vec<String> = b.split('\n').map(|s| s.to_string()).collect();
                            if let Some(line) = lines.get_mut(line_idx) {
                                let mark = if checked { "[x]" } else { "[ ]" };
                                if let Some(pos) = line.find("[ ]").or_else(|| line.find("[x]")).or_else(|| line.find("[X]")) {
                                    line.replace_range(pos..pos + 3, mark);
                                }
                            }
                            if let Some(obj) = n.as_object_mut() {
                                obj.insert("b".into(), json!(lines.join("\n")));
                            }
                            let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
                            break;
                        }
                    }
                }
            }
            json!(true)
        }
        "amb_cmd" => {
            let cmd = arg_str(&args, 0);
            let key = arg_str(&args, 1);
            let val = arg_i64(&args, 2, 0).clamp(0, 100) as u8;
            let payload = json!({ "cmd": cmd, "key": key, "val": val });
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval(&format!("window.sbAmbSync&&window.sbAmbSync({payload})"));
            } else if AMB_KEYS.contains(&key.as_str()) {
                let cur = state.audio_shared.lock().unwrap().amb.get(&key).cloned().unwrap_or(AmbChanState { on: false, vol: 60 });
                let (on, new_vol) = if cmd == "toggle" { (!cur.on, cur.vol) } else { (true, val) };
                let _ = state.audio_tx.send(AudioCmd::AmbPause(false));
                let _ = state.audio_tx.send(AudioCmd::AmbSet { key: key.clone(), on, vol: new_vol });
                let mut st = state.read_state_json();
                let mut amb = st.get("amb").and_then(|v| v.as_object()).cloned().unwrap_or_default();
                amb.insert(key, json!({ "on": on, "v": new_vol }));
                if let Some(obj) = st.as_object_mut() { obj.insert("amb".into(), Value::Object(amb)); }
                let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
            }
            json!(true)
        }
        "mood_set" => {
            let e = arg_str(&args, 0);
            let n = arg_str(&args, 1);
            let t = arg_str(&args, 2);
            let payload = json!({ "e": e, "n": n, "t": t });
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.eval(&format!("window.sbMoodSync&&window.sbMoodSync({payload})"));
            } else {
                let mut st = state.read_state_json();
                let mut m = st.get("mood").and_then(|v| v.as_object()).cloned().unwrap_or_default();
                if !e.is_empty() { m.insert("e".into(), json!(e)); }
                if !n.is_empty() { m.insert("n".into(), json!(n)); }
                m.insert("t".into(), json!(t));
                if let Some(obj) = st.as_object_mut() { obj.insert("mood".into(), Value::Object(m)); }
                let _ = write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes());
            }
            json!(true)
        }
        "pick_shortcut_file" => {
            let win = window.clone();
            let picked = dialog_thread(move || {
                rfd::FileDialog::new()
                    .set_title("Chọn tệp hoặc ứng dụng")
                    .set_parent(&win)
                    .add_filter("Ứng dụng & Shortcut", &["exe", "lnk", "bat", "cmd"])
                    .add_filter("Tất cả tệp", &["*"])
                    .pick_file()
            })
            .flatten();
            match picked {
                Some(p) => json!({ "ok": true, "path": p.to_string_lossy() }),
                None => json!({ "ok": false, "msg": "" }),
            }
        }
        "run_shortcut" => {
            let act = arg_str(&args, 0);
            let tgt = arg_str(&args, 1).trim().to_string();
            match act.as_str() {
                "app" => {
                    if tgt.is_empty() { return Ok(json!({ "ok": false, "msg": "Chưa chọn tệp" })); }
                    let _ = Command::new("cmd").args(["/c", "start", "", &tgt]).creation_flags(CREATE_NO_WINDOW).spawn();
                    json!({ "ok": true })
                }
                "web" => {
                    if tgt.is_empty() { return Ok(json!({ "ok": false, "msg": "Chưa nhập địa chỉ web" })); }
                    let url = if tgt.contains("://") { tgt } else { format!("https://{tgt}") };
                    let _ = Command::new("cmd").args(["/c", "start", "", &url]).creation_flags(CREATE_NO_WINDOW).spawn();
                    json!({ "ok": true })
                }
                "cmd" => {
                    match tgt.as_str() {
                        "pomo_open" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.nav&&nav('pomo')");
                                show_or_recreate_main(&app);
                            } else {
                                if let Ok(mut p) = state.pending_action.lock() { *p = Some("nav_pomo".into()); }
                                show_or_recreate_main(&app);
                            }
                        }
                        "pomo_toggle" => { pomo_exec(&app, &state, "toggle", Value::Null); }
                        "pomo_skip" => { pomo_exec(&app, &state, "skip", Value::Null); }
                        "pomo_reset" => { pomo_exec(&app, &state, "reset", Value::Null); }
                        "note_add" | "amb_toggle" => {
                            to_main_action(&app, &tgt);
                        }
                        "music_play" => press_media(&app, &state, "play"),
                        "music_next" => press_media(&app, &state, "next"),
                        "music_prev" => press_media(&app, &state, "prev"),
                        "main_toggle" => show_or_recreate_main(&app),
                        "glint_edit" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.eval("window.nav&&nav('widget')");
                                show_or_recreate_main(&app);
                            } else {
                                if let Ok(mut p) = state.pending_action.lock() { *p = Some("nav_widget".into()); }
                                show_or_recreate_main(&app);
                            }
                        }
                        _ => {}
                    }
                    json!({ "ok": true })
                }
                _ => json!({ "ok": false, "msg": "Loại shortcut không hợp lệ" }),
            }
        }

        // --- Phím tắt toàn cục ---
        "hotkeys_get" => {
            let st = state.read_state_json();
            let mut m = serde_json::Map::new();
            for &(act, _) in HK_ACTIONS { m.insert(act.to_string(), Value::String(hk_string(act, &st))); }
            Value::Object(m)
        }
        "hotkeys_suspend" => {
            let on = arg_bool(&args, 0, false);
            state.hk_suspended.store(on, Ordering::SeqCst);
            if let Ok(mut g) = state.hk_susp_at.lock() { *g = if on { Some(Instant::now()) } else { None }; }
            hotkey_apply(&state);
            json!(true)
        }
        "hotkeys_reset" => {
            state.hk_suspended.store(false, Ordering::SeqCst);
            let mut st = state.read_state_json();
            let hks = json!({ "glint": HK_ACTIONS[0].1 });
            if let Some(obj) = st.as_object_mut() { obj.insert("hks".into(), hks.clone()); }
            write_atomic(&state.save_lock, &state.state_path(), st.to_string().as_bytes())?;
            let gen = state.hk_gen.load(Ordering::SeqCst);
            hotkey_apply(&state);
            for _ in 0..60 {
                if state.hk_gen.load(Ordering::SeqCst) != gen { break; }
                std::thread::sleep(Duration::from_millis(25));
            }
            let mut keys = serde_json::Map::new();
            for &(act, _) in HK_ACTIONS { keys.insert(act.to_string(), Value::String(hk_string(act, &st))); }
            json!({ "ok": true, "hks": hks, "keys": Value::Object(keys) })
        }
        "hotkey_set" => {
            let action = arg_str(&args, 0);
            if !HK_ACTIONS.iter().any(|(a, _)| *a == action) {
                return Ok(json!({ "ok": false, "msg": "Chức năng không tồn tại" }));
            }
            let key_str = arg_str(&args, 1).trim().to_string();
            let mut txt = String::new();
            if !key_str.is_empty() {
                let Some((mod_v, vk)) = parse_hotkey_val(&Value::String(key_str)) else {
                    return Ok(json!({ "ok": false, "msg": "Cần kèm Ctrl, Alt, Shift hoặc Win (hoặc dùng phím F1-F24)" }));
                };
                if mod_v == 0 && !(0x70..=0x87).contains(&vk) {
                    return Ok(json!({ "ok": false, "msg": "Cần kèm Ctrl, Alt, Shift hoặc Win (hoặc dùng phím F1-F24)" }));
                }
                txt = hotkey_to_string(mod_v, vk);
                let st = state.read_state_json();
                for &(other, _) in HK_ACTIONS {
                    if other != action && hk_string(other, &st).eq_ignore_ascii_case(&txt) {
                        return Ok(json!({ "ok": false, "msg": "Phím này đã dùng cho chức năng khác" }));
                    }
                }
            }
            let mut st = state.read_state_json();
            let old = st.get("hks").and_then(|h| h.get(&action)).cloned();
            let write_hk = |st_val: &mut Value, new_v: Option<Value>| -> Value {
                let mut hks = st_val.get("hks").and_then(|v| v.as_object()).cloned().unwrap_or_default();
                match new_v {
                    Some(val) => { hks.insert(action.clone(), val); }
                    None => { hks.remove(&action); }
                }
                let hks_val = Value::Object(hks);
                if let Some(obj) = st_val.as_object_mut() { obj.insert("hks".into(), hks_val.clone()); }
                let _ = write_atomic(&state.save_lock, &state.state_path(), st_val.to_string().as_bytes());
                hks_val
            };
            state.hk_suspended.store(false, Ordering::SeqCst);
            let mut hks = write_hk(&mut st, Some(Value::String(txt.clone())));
            let gen = state.hk_gen.load(Ordering::SeqCst);
            hotkey_apply(&state);
            for _ in 0..60 {
                if state.hk_gen.load(Ordering::SeqCst) != gen { break; }
                std::thread::sleep(Duration::from_millis(25));
            }
            let reg_ok = state.hk_ok.lock().ok().and_then(|m| m.get(&action).copied()).flatten().unwrap_or(true);
            if !txt.is_empty() && !reg_ok {
                hks = write_hk(&mut st, old);
                hotkey_apply(&state);
                return Ok(json!({
                    "ok": false,
                    "msg": "Phím này đang bị ứng dụng khác dùng, hãy chọn tổ hợp khác",
                    "hks": hks
                }));
            }
            json!({ "ok": true, "text": txt, "hks": hks })
        }

        // --- Ảnh nền & Xuất ghi chú ---
        "bg_pick" => bg_pick(&window),
        "bg_save" => json!(bg_save(&state, &arg_str(&args, 0))),
        "bg_load" => Value::String(fs::read(state.bg_path()).map(|b| format!("data:image/jpeg;base64,{}", B64.encode(b))).unwrap_or_default()),
        "bg_clear" => { let _ = fs::remove_file(state.bg_path()); json!(true) }
        "export_notes" => export_notes(&state, &window, args.first()),

        // --- Cửa sổ & Thông báo ---
        "title" => { let _ = window.set_title(&arg_str(&args, 0)); Value::Null }
        "chrome" => {
            paint_titlebar(&window, arg_bool(&args, 0, true), &arg_str(&args, 1), &arg_str(&args, 2));
            Value::Null
        }
        "front" => { show_or_recreate_main(&app); Value::Null }
        "wd_dirty" => { state.wd_dirty.store(arg_bool(&args, 0, false), Ordering::Relaxed); Value::Null }
        "wd_close_ok" => {
            state.wd_dirty.store(false, Ordering::Relaxed);
            let st = state.read_state_json();
            let gk = st.get("gk").and_then(|v| v.as_bool()).unwrap_or(true);
            save_win_pos(&state, &window);
            if gk { let _ = window.destroy(); } else { quit_all(&app); }
            Value::Null
        }
        "notify" => {
            let _ = app.notification().builder().title(arg_str(&args, 0)).body(arg_str(&args, 1)).show();
            Value::Null
        }

        // --- Hệ thống: Khởi động cùng Windows, Shortcut, Cập nhật, Gỡ cài đặt ---
        "autostart_get" => json!(autostart_get()),
        "autostart_set" => json!(autostart_set(arg_bool(&args, 0, false))),
        "make_shortcut" => make_shortcut(&window),
        "update_auto_get" => json!(update_auto_get(&state)),
        "update_auto_set" => {
            let on = arg_bool(&args, 0, true);
            let _ = write_atomic(&state.save_lock, &state.upd_pref_path(), json!({ "auto": on }).to_string().as_bytes());
            json!(true)
        }
        "update_install" => update_install(&app, &state),
        "uninstall" => uninstall_app(&app, &state),
        _ => Value::Null,
    };

    Ok(res)
}

// ============================================================================
// 12. KHỞI CHẠY ỨNG DỤNG, KHAY HỆ THỐNG & SỰ KIỆN CỬA SỔ
// ============================================================================

fn main() {
    let app_state = AppState::new();
    if app_state
        .read_state_json()
        .get("ram")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        && std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none()
    {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "--renderer-process-limit=1 --disable-gpu-shader-disk-cache",
        );
    }

    let app = tauri::Builder::default()
        .manage(app_state)
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let mut open_act = None;
            for (i, a) in argv.iter().enumerate() {
                if a == "--open" {
                    open_act = argv.get(i + 1).cloned();
                } else if let Some(rest) = a.strip_prefix("--open=") {
                    open_act = Some(rest.to_string());
                }
            }
            if let Some(act) = open_act {
                let state = app.state::<AppState>();
                if let Ok(mut p) = state.pending_action.lock() { *p = Some(act); };
            }
            show_or_recreate_main(app);
        }))
        .setup(|app| {
            let handle = app.handle().clone();
            let menu = MenuBuilder::new(app)
                .text("show", "Mở Focus Wind")
                .separator()
                .text("quit", "Thoát hẳn")
                .build()?;
            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .tooltip("Focus Wind")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_or_recreate_main(app),
                    "quit" => quit_all(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                            | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. }
                    ) {
                        show_or_recreate_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            tray_builder.build(app)?;

            let args: Vec<String> = std::env::args().collect();
            let tray_only = args.iter().any(|a| a == "--tray" || a == "--keeper");
            let state = app.state::<AppState>();
            if let Some(w) = app.get_webview_window("main") {
                if tray_only {
                    let _ = w.destroy();
                } else {
                    if let Some((x, y, width, height, max)) = load_win_pos(&state) {
                        let _ = w.set_size(LogicalSize::new(width, height));
                        let _ = w.set_position(LogicalPosition::new(x, y));
                        if max { let _ = w.maximize(); }
                    }
                    let app_c = handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(1500));
                        if let Some(win) = app_c.get_webview_window("main") {
                            if !win.is_visible().unwrap_or(true) {
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                    });
                }
            }

            let isl_on = state.read_state_json().get("isl").and_then(|v| v.as_bool()).unwrap_or(false);
            if isl_on {
                let h_isl = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    glint_show(&h_isl);
                });
            }

            start_hotkey_thread(handle.clone());
            start_update_thread(handle.clone());
            start_bg_worker(handle.clone());
            start_glint_watcher(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" { return; }
            let app = window.app_handle();
            let state = app.state::<AppState>();
            match event {
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    let expanded = mp_expand(paths.clone(), MP_MAX);
                    if !expanded.is_empty() {
                        if let (Ok(js_arr), Some(wv)) = (serde_json::to_string(&expanded), app.get_webview_window("main")) {
                            let _ = wv.eval(&format!("window.mpAdd&&window.mpAdd({js_arr})"));
                        }
                    }
                }
                WindowEvent::CloseRequested { api, .. } => {
                    if state.quit_requested.load(Ordering::Relaxed) { return; }
                    if state.wd_dirty.load(Ordering::Relaxed) {
                        api.prevent_close();
                        if let Some(wv) = app.get_webview_window("main") {
                            let _ = wv.eval("window.wdCloseAsk&&window.wdCloseAsk()");
                        }
                        return;
                    }
                    if let Some(wv) = app.get_webview_window("main") {
                        save_win_pos(&state, &wv);
                    }
                    let st = state.read_state_json();
                    let gk = st.get("gk").and_then(|v| v.as_bool()).unwrap_or(true);
                    if !gk {
                        api.prevent_close();
                        quit_all(app);
                    } else if st.get("ram").and_then(|v| v.as_bool()).unwrap_or(false) {
                        std::thread::spawn(|| {
                            std::thread::sleep(Duration::from_millis(350));
                            trim_working_set();
                        });
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![api_call])
        .build(tauri::generate_context!())
        .expect("Lỗi khởi tạo Focus Wind");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app.state::<AppState>();
            if !state.quit_requested.load(Ordering::Relaxed) {
                api.prevent_exit();
            }
        }
    });
}
