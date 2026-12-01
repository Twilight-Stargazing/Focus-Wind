"""Focus Wind - ứng dụng desktop độc lập (Python 3 + WebView2, chạy offline)."""
import asyncio
import base64
import contextlib
import ctypes
import json
import math
import os
import shutil
import socket
import subprocess
import sys
import threading
import time
_T0 = time.perf_counter()
import traceback
import unicodedata
import webbrowser
from ctypes import wintypes as wt
from pathlib import Path

try:  # DPI chuẩn để cửa sổ không bị mờ
    ctypes.windll.shcore.SetProcessDpiAwareness(2)
except Exception:
    pass

# Cờ chung cho mọi máy: app chạy offline nên tắt mạng nền / báo lỗi / đo từ xa của Chromium -> nhẹ CPU và RAM hơn.
_WV_ARGS = ("--disable-features=HardwareMediaKeyHandling,MediaSessionService"
            " --disable-background-networking --disable-breakpad --disable-domain-reliability --no-pings")


def _low_ram():  # máy có RAM thấp (<= 4,5 GB tổng; máy "4 GB" thường báo 3,4-4 GB)
    class MS(ctypes.Structure):
        _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong), ("ullTotalPhys", ctypes.c_ulonglong),
                    ("ullAvailPhys", ctypes.c_ulonglong), ("ullTotalPageFile", ctypes.c_ulonglong),
                    ("ullAvailPageFile", ctypes.c_ulonglong), ("ullTotalVirtual", ctypes.c_ulonglong),
                    ("ullAvailVirtual", ctypes.c_ulonglong), ("ullAvailExtendedVirtual", ctypes.c_ulonglong)]
    try:
        s = MS()
        s.dwLength = ctypes.sizeof(MS)
        return bool(ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(s))) and 0 < s.ullTotalPhys <= 4.5 * 2**30
    except Exception:
        return False


# "Tối ưu RAM" (do người dùng bật, hoặc tự bật 1 lần trên máy RAM thấp) -> bớt tiến trình/bộ nhớ của WebView2.
# Phải đặt trước khi cửa sổ được tạo, nên đọc cờ ngay từ file lưu. Cờ "ra" = đã tự quyết 1 lần, để người dùng tắt đi thì không bật lại.
_st = Path(os.environ.get("APPDATA", Path.home())) / "Focus Wind" / "state.json"
_d = {}
try:
    _d = json.loads(_st.read_text(encoding="utf-8"))
except FileNotFoundError:
    pass
except Exception:
    _d = None  # file đọc lỗi: không đụng vào
_RAM = isinstance(_d, dict) and bool(_d.get("ram"))  # công tắc tổng "Tối ưu RAM" trong Cài đặt
_AUTO_RAM = isinstance(_d, dict) and not _d.get("ra") and not _d.get("ram") and _low_ram()
_ro = _d.get("ro") if isinstance(_d, dict) else None
if not isinstance(_ro, dict):  # state.json cũ chưa có từng mục: chỉ bật mục an toàn (giảm hiệu ứng).
    # Mục đánh đổi giao diện / có rủi ro trắng màn (GPU, gộp tiến trình, máy yếu) luôn để người dùng tự chọn.
    _ro = {"fx": _RAM, "gpu": False, "rp": False, "low": False}
if _AUTO_RAM:  # lần đầu trên máy RAM thấp: chỉ bật mục an toàn, các mục cờ để người dùng tự chọn
    _ro = {"fx": True, "gpu": False, "rp": False, "low": False}
if _RAM or _AUTO_RAM:  # mỗi mục là 1 checkbox con; đổi xong phải mở lại app mới đổi cờ
    if _ro.get("gpu"):
        _WV_ARGS += " --disable-gpu"  # nhẹ nhất nhưng có máy trắng cửa sổ -> giao diện cảnh báo đỏ + hỏi lại
    if _ro.get("rp"):
        _WV_ARGS += " --renderer-process-limit=1"  # gộp renderer cửa sổ chính + Glint (đo được ~2-5 MB)
    if _ro.get("low"):
        _WV_ARGS += " --enable-low-end-device-mode"
# Nối vào biến môi trường có sẵn (thay vì setdefault): setdefault bị bỏ qua nếu máy đã có biến này,
# làm công tắc "Tối ưu RAM" không có tác dụng mà không báo gì.
_env_args = os.environ.get("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "").strip()
os.environ["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = _env_args + " " + _WV_ARGS if _env_args else _WV_ARGS
from version import APP_VERSION, UPDATE_URL

GLINT_ONLY = "--glint" in sys.argv  # chạy riêng Glint: không có cửa sổ chính, không giao diện chính trong RAM
KEEPER = "--keeper" in sys.argv    # process siêu nhẹ chỉ giữ phím tắt, KHÔNG nạp webview (webview được nạp khi cần)


def _open_arg():
    """Giá trị --open <hành động>: phím tắt mở app kèm chức năng (Pomodoro/ghi chú/âm thanh) lúc app đang đóng."""
    a = sys.argv
    for i, x in enumerate(a):
        if x == "--open" and i + 1 < len(a):
            return a[i + 1]
        if x.startswith("--open="):
            return x[7:]
    return ""


OPEN_ACT = _open_arg()

ROOT = Path(getattr(sys, "_MEIPASS", Path(__file__).parent))
_APPDATA = Path(os.environ.get("APPDATA", Path.home()))
DATA = _APPDATA / "Focus Wind"  # thư mục dữ liệu mới (ghi chú, cài đặt, nhật ký)
_OLD_DATA = _APPDATA / "RWindUI"  # tên thư mục của các bản cũ
if not DATA.exists() and _OLD_DATA.is_dir():
    try:  # chuyển dữ liệu bản cũ sang tên mới; lỗi thì bỏ qua để app vẫn mở bình thường
        shutil.copytree(_OLD_DATA, DATA)
    except Exception:
        pass
DATA.mkdir(parents=True, exist_ok=True)
STATE = DATA / "state.json"
if _AUTO_RAM:  # lần đầu trên máy RAM thấp: bật sẵn Tối ưu RAM (giao diện đọc cờ này từ file)
    try:
        STATE.write_text(json.dumps({**_d, "ra": 1, "ram": True, "fx": False,
                                     "ro": {"fx": True, "gpu": False, "rp": False, "low": False}}, ensure_ascii=False), encoding="utf-8")
    except Exception:
        pass
LOG = DATA / "island.log"  # nhật ký nhỏ để dò lỗi nếu Island vẫn không hiện
_LOG_LOCK = threading.Lock()  # nhiều luồng cùng ghi: giữ mỗi dòng nguyên vẹn, không chen nhau
MP_FILE = DATA / "music.json"  # Trình phát nhạc: playlist + cài đặt (tách khỏi state.json để Glint khỏi nạp lại mỗi lần đổi bài)
MP_NOW_FILE = DATA / "music_now.json"  # trạng thái bài đang phát dùng chung giữa app chính và Glint
_save_lock = threading.Lock()  # ghi state.json an toàn khi nhiều luồng cùng ghi
MAIN_WIN = None  # cửa sổ chính, để báo cho giao diện khi Glint bị bật/tắt bằng phím tắt
MP_NOW = {}  # bài đang có trong Trình phát (giao diện báo sang): title, artist, src, playing, t


def _get_mp_now():
    """Đọc trạng thái nhạc trong app từ bộ nhớ hoặc file dùng chung (cho process Glint)."""
    if MP_NOW and MP_NOW.get("title"):
        return MP_NOW
    try:
        if MP_NOW_FILE.exists():
            d = json.loads(MP_NOW_FILE.read_text(encoding="utf-8"))
            if isinstance(d, dict) and d.get("title") and time.time() - float(d.get("t", 0)) < 7200:
                return d
    except Exception:
        pass
    return {}


def _set_mp_now(d):
    global MP_NOW
    MP_NOW = {"title": str(d.get("title", ""))[:200], "artist": str(d.get("artist", ""))[:80], "src": "Focus Wind",
              "playing": bool(d.get("playing")), "t": time.time()} if d and d.get("title") else {}
    try:
        with _save_lock:
            tmp = MP_NOW_FILE.with_suffix(".tmp")
            tmp.write_text(json.dumps(MP_NOW, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, MP_NOW_FILE)
    except Exception:
        pass

# Dùng bản DLL RIÊNG: ctypes.windll.* là bản dùng chung với pywebview, đặt argtypes lên đó sẽ làm pywebview lỗi.
U, G, DWM, WINMM, SH = (ctypes.WinDLL(n) for n in ("user32", "gdi32", "dwmapi", "winmm", "shell32"))
K = ctypes.WinDLL("kernel32")


class MARGINS(ctypes.Structure):
    _fields_ = [(n, ctypes.c_int) for n in ("l", "r", "t", "b")]


class MONITORINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("rcMonitor", wt.RECT), ("rcWork", wt.RECT), ("dwFlags", wt.DWORD)]


class WINDOWPLACEMENT(ctypes.Structure):  # cỡ + vị trí + trạng thái phóng to của cửa sổ chính
    _fields_ = [("length", wt.UINT), ("flags", wt.UINT), ("showCmd", wt.UINT), ("ptMin", wt.POINT),
                ("ptMax", wt.POINT), ("rcNormal", wt.RECT)]


U.FindWindowW.restype = wt.HWND
U.FindWindowW.argtypes = [wt.LPCWSTR, wt.LPCWSTR]
U.FindWindowExW.restype = wt.HWND
U.FindWindowExW.argtypes = [wt.HWND, wt.HWND, wt.LPCWSTR, wt.LPCWSTR]
U.GetWindowThreadProcessId.restype = wt.DWORD
U.GetWindowThreadProcessId.argtypes = [wt.HWND, ctypes.POINTER(wt.DWORD)]
U.SetWindowPos.argtypes = [wt.HWND, wt.HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.UINT]
U.GetWindowRect.argtypes = [wt.HWND, ctypes.POINTER(wt.RECT)]
U.GetWindowPlacement.argtypes = [wt.HWND, ctypes.POINTER(WINDOWPLACEMENT)]
U.SetWindowPlacement.argtypes = [wt.HWND, ctypes.POINTER(WINDOWPLACEMENT)]
U.MonitorFromRect.argtypes = [ctypes.POINTER(wt.RECT), wt.DWORD]
U.MonitorFromRect.restype = wt.HANDLE
U.SetWindowRgn.argtypes = [wt.HWND, wt.HANDLE, wt.BOOL]
U.GetWindowLongW.argtypes = [wt.HWND, ctypes.c_int]
U.SetWindowLongW.argtypes = [wt.HWND, ctypes.c_int, ctypes.c_long]
U.ShowWindow.argtypes = [wt.HWND, ctypes.c_int]
U.SetForegroundWindow.argtypes = [wt.HWND]
U.GetCursorPos.argtypes = [ctypes.POINTER(wt.POINT)]
U.GetAsyncKeyState.argtypes = [ctypes.c_int]
U.GetAsyncKeyState.restype = ctypes.c_short
U.GetSystemMetrics.argtypes = [ctypes.c_int]
U.MonitorFromPoint.argtypes = [wt.POINT, wt.DWORD]
U.MonitorFromPoint.restype = wt.HANDLE
U.GetMonitorInfoW.argtypes = [wt.HANDLE, ctypes.POINTER(MONITORINFO)]
U.RegisterHotKey.argtypes = [wt.HWND, ctypes.c_int, wt.UINT, wt.UINT]
U.RegisterHotKey.restype = wt.BOOL
U.UnregisterHotKey.argtypes = [wt.HWND, ctypes.c_int]
U.PostThreadMessageW.argtypes = [wt.DWORD, wt.UINT, wt.WPARAM, wt.LPARAM]
U.GetMessageW.argtypes = [ctypes.POINTER(wt.MSG), wt.HWND, wt.UINT, wt.UINT]
U.GetMessageW.restype = ctypes.c_int
U.WaitMessage.argtypes = []
U.TranslateMessage.argtypes = [ctypes.POINTER(wt.MSG)]
U.DispatchMessageW.argtypes = [ctypes.POINTER(wt.MSG)]
K.GetCurrentThreadId.restype = wt.DWORD
U.keybd_event.argtypes = [wt.BYTE, wt.BYTE, wt.DWORD, ctypes.c_size_t]
WNDENUMPROC = ctypes.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
U.EnumWindows.argtypes = [WNDENUMPROC, wt.LPARAM]
U.EnumChildWindows.argtypes = [wt.HWND, WNDENUMPROC, wt.LPARAM]
U.IsWindowVisible.argtypes = [wt.HWND]
U.IsIconic.argtypes = [wt.HWND]
U.GetWindowTextLengthW.argtypes = [wt.HWND]
U.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ctypes.c_int]
try:
    U.GetDpiForWindow.argtypes = [wt.HWND]
    U.GetDpiForWindow.restype = wt.UINT
    U.GetDpiForSystem.restype = wt.UINT
except AttributeError:  # Windows cũ chưa có API DPI theo cửa sổ
    pass
G.CreateRoundRectRgn.restype = G.CreateRectRgn.restype = G.CreateEllipticRgn.restype = wt.HANDLE
G.CreateRoundRectRgn.argtypes = [ctypes.c_int] * 6
G.CreateRectRgn.argtypes = G.CreateEllipticRgn.argtypes = [ctypes.c_int] * 4
G.CombineRgn.argtypes = [wt.HANDLE, wt.HANDLE, wt.HANDLE, ctypes.c_int]
G.DeleteObject.argtypes = [wt.HANDLE]
G.OffsetRgn.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_int]
DWM.DwmSetWindowAttribute.argtypes = [wt.HWND, wt.DWORD, ctypes.c_void_p, wt.DWORD]
DWM.DwmGetWindowAttribute.argtypes = [wt.HWND, wt.DWORD, ctypes.c_void_p, wt.DWORD]
DWM.DwmExtendFrameIntoClientArea.argtypes = [wt.HWND, ctypes.POINTER(MARGINS)]

# class style (CS_DROPSHADOW nằm ở đây): Ptr trên Python 64-bit, bản thường trên 32-bit
_gcl = getattr(U, "GetClassLongPtrW", None) or U.GetClassLongW
_scl = getattr(U, "SetClassLongPtrW", None) or U.SetClassLongW
_gcl.argtypes, _gcl.restype = [wt.HWND, ctypes.c_int], ctypes.c_size_t
_scl.argtypes, _scl.restype = [wt.HWND, ctypes.c_int, ctypes.c_size_t], ctypes.c_size_t

KEYS = {"prev": 0xB1, "play": 0xB3, "next": 0xB0}  # phím media của Windows
NOSIZE, NOMOVE, NOZORDER, NOACTIVATE, FRAMECHANGED, SHOW = 0x1, 0x2, 0x04, 0x10, 0x20, 0x40

# Hotkey constants
MOD_ALT = 0x0001
MOD_CONTROL = 0x0002
MOD_SHIFT = 0x0004
MOD_WIN = 0x0008
MOD_NOREPEAT = 0x4000  # giữ phím không bắn lặp
# tên chức năng -> phím mặc định (người dùng đổi được trong Cài đặt)
HK_ACTIONS = {
    "glint": "ctrl+shift+i",
    "music_play": "ctrl+alt+space",
    "music_next": "ctrl+alt+right",
    "music_prev": "ctrl+alt+left",
    "pomo_toggle": "ctrl+alt+p",
    "pomo_skip": "ctrl+alt+s",
    "pomo_reset": "ctrl+alt+r",
    "note_add": "ctrl+alt+n",
    "amb_toggle": "ctrl+alt+m",
    # phím mới: mặc định để trống ("Chưa đặt") để không chiếm phím của app khác khi người dùng chưa muốn
    "vol_up": "",
    "vol_down": "",
    "vol_mute": "",
    "glint_next": "",
    "glint_prev": "",
    "glint_dock": "",
    "main_toggle": "",
    "glint_style": "ctrl+alt+g",  # đổi kiểu Glint: Viên thuốc <-> Thanh bên Widget
}
HK_IDS = {n: 0xBEEF + i for i, n in enumerate(HK_ACTIONS)}
HK_BY_ID = {v: k for k, v in HK_IDS.items()}
HK_JS = {  # chức năng chạy trong cửa sổ chính
    "pomo_toggle": "window.pomoToggle&&window.pomoToggle()",
    "pomo_skip": "window.pomoSkip&&window.pomoSkip()",
    "pomo_reset": "window.pomoReset&&window.pomoReset()",
    "note_add": "window.noteAdd&&window.noteAdd()",
    "amb_toggle": "window.ambToggle&&window.ambToggle()",
}
HK_MEDIA = {"music_play": "play", "music_next": "next", "music_prev": "prev"}
HK_VOL = {"vol_up": "up", "vol_down": "down", "vol_mute": "mute"}
VK_VOL = {"up": 0xAF, "down": 0xAE, "mute": 0xAD}  # phím âm lượng của Windows

# Default state keys for validation
STATE_KEYS = {'notes', 'acc', 'bg1', 'bg2', 'ib1', 'ib2', 'isl', 'fx', 'seen', 'pt', 'nt', 'pomo', 'hk', 'font',
              'mood', 'gp', 'bgi', 'presets', 'sm', 'sp', 'lnk', 'hks', 'hkv', 'ap', 'amb', 'stats', 'task', 'pq', 'pa', 'ram', 'ro', 'ra', 'eye', 'gh', 'gk', 'gs', 'sb', 'sbp', 'sbp_idx', 'tour'}


def log(*a):
    try:
        with _LOG_LOCK:
            if LOG.exists() and LOG.stat().st_size > 50_000:
                LOG.unlink()
            now = time.time()
            ts = f"{time.strftime('%H:%M:%S', time.localtime(now))}.{int((now % 1) * 1000):03d} (+{time.perf_counter() - _T0:.3f}s) "
            with LOG.open("a", encoding="utf-8") as f:
                f.write(ts + " ".join(map(str, a)) + "\n")
    except Exception:
        pass


def safe(fn):
    """Bọc hàm chạy ở luồng phụ: lỗi được ghi vào island.log thay vì im lặng biến mất."""
    def run(*a):
        try:
            return fn(*a)
        except Exception:
            log(traceback.format_exc())
    return run


def read_state():
    try:
        return json.loads(STATE.read_text(encoding="utf-8"))
    except Exception:
        return {}


def isl_on():
    """Glint đang bật không: True/False, hoặc None nếu không đọc được state.json (đang bị ghi, hỏng).
    Thiếu file hoặc thiếu khoá 'isl' = chưa ai bật = False. Trước đây mặc định True và đọc lỗi cũng tính là bật,
    nên Glint tự hiện lúc khởi động dù đã tắt."""
    for _ in range(3):
        try:
            st = json.loads(STATE.read_text(encoding="utf-8"))
            return bool(st.get("isl", False)) if isinstance(st, dict) else None
        except FileNotFoundError:
            return False
        except Exception:
            time.sleep(0.05)
    return None


_FLAGS = {"sig": None, "d": {}}


def state_flags():
    """Chỉ lấy các cờ isl/fx/gh/gs và chỉ đọc lại file khi nó đổi (không cần parse lại cả state mỗi lần)."""
    try:
        s = STATE.stat()
        sig = (s.st_mtime_ns, s.st_size)
        if sig != _FLAGS["sig"]:
            st = json.loads(STATE.read_text(encoding="utf-8"))
            _FLAGS["d"] = {k: st[k] for k in ("isl", "fx", "gh", "gs") if k in st}
            _FLAGS["sig"] = sig
        return _FLAGS["d"]
    except Exception:
        return _FLAGS["d"]  # file đang bị ghi/hỏng: giữ cờ lần đọc tốt gần nhất, không đoán


def glint_style():
    """Kiểu hiển thị của Glint: 'island' (viên thuốc) hoặc 'sidebar' (thanh bên widget)."""
    return "sidebar" if state_flags().get("gs") == "sidebar" else "island"


def fx_on():
    """Hiệu ứng bật? Dùng state_flags (đã nhớ theo mtime) để hiện/ẩn Glint không phải parse lại cả state.json."""
    return bool(state_flags().get("fx", True))


def glint_prefs():
    """Cài đặt thu gọn của Glint (state.json -> gh), có giá trị mặc định cho bản cũ chưa có mục này."""
    gh = state_flags().get("gh")
    if not isinstance(gh, dict):
        gh = {}
    try:
        delay = float(gh.get("delay", 3))
    except (TypeError, ValueError):
        delay = 3
    return {"on": gh.get("on", True) is not False,
            "delay": max(0.0, min(120.0, delay)),
            "open": "click" if gh.get("open") == "click" else "hover"}


def find(title, tries=100):
    """Tìm cửa sổ theo tiêu đề, chỉ lấy cửa sổ của chính app này (tránh nhầm với cửa sổ khác trùng tên, ví dụ thư mục tên 'Glint')."""
    pid = os.getpid()
    for _ in range(tries):
        h = None
        while True:
            h = U.FindWindowExW(None, h, None, title)
            if not h:
                break
            owner = wt.DWORD(0)
            U.GetWindowThreadProcessId(h, ctypes.byref(owner))
            if owner.value == pid:
                return h
        time.sleep(0.1)
    return None


WIN_RC = DATA / "window.json"


def win_save(h):
    """Nhớ cỡ, vị trí và trạng thái phóng to để lần mở sau giống hệt lần trước."""
    w = WINDOWPLACEMENT()
    w.length = ctypes.sizeof(w)
    if not h or not U.GetWindowPlacement(h, ctypes.byref(w)):
        return
    r = w.rcNormal  # với cửa sổ đang phóng to, đây vẫn là cỡ lúc chưa phóng
    if r.right - r.left < 400 or r.bottom - r.top < 300:  # giá trị rác: giữ nguyên lần lưu trước
        return
    try:
        WIN_RC.write_text(json.dumps({"r": [r.left, r.top, r.right, r.bottom], "max": w.showCmd == 3}),
                          encoding="utf-8")  # 3 = SW_SHOWMAXIMIZED
    except Exception:
        log(traceback.format_exc())


def win_restore(h):
    """Mở lại đúng cỡ/vị trí/phóng to như lần trước. Chưa có file, hoặc cửa sổ nằm ở màn hình đã gỡ -> giữ mặc định."""
    try:
        d = json.loads(WIN_RC.read_text(encoding="utf-8"))
        l, t, r, b = (int(v) for v in d["r"])
    except Exception:
        return
    if r - l < 820 or b - t < 560:  # nhỏ hơn min_size của cửa sổ
        r, b = l + 820, t + 560
    w = WINDOWPLACEMENT()
    w.length = ctypes.sizeof(w)
    w.rcNormal = wt.RECT(l, t, r, b)
    w.showCmd = 3 if d.get("max") else 1  # 3 = phóng to, 1 = cửa sổ thường
    if not U.MonitorFromRect(ctypes.byref(w.rcNormal), 0):  # MONITOR_DEFAULTTONULL: màn hình cũ không còn
        w.rcNormal = wt.RECT(0, 0, r - l, b - t)  # giữ cỡ, bỏ vị trí cũ
    U.SetWindowPlacement(h, ctypes.byref(w))


def dwm(h, attr, value):
    v = ctypes.c_uint(value)
    DWM.DwmSetWindowAttribute(h, attr, ctypes.byref(v), 4)


def style(h, idx, clear=0, add=0):
    v = (U.GetWindowLongW(h, idx) & 0xFFFFFFFF & ~clear) | add
    U.SetWindowLongW(h, idx, ctypes.c_long(v).value)


U.LoadImageW.restype = wt.HANDLE
U.LoadImageW.argtypes = [wt.HINSTANCE, wt.LPCWSTR, wt.UINT, ctypes.c_int, ctypes.c_int, wt.UINT]
U.SendMessageW.restype = wt.LPARAM
U.SendMessageW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
_hicons = []  # phải giữ handle: WM_SETICON không sao chép icon sang cửa sổ


def set_icon(h):
    """Gắn icon.ico lên thanh tiêu đề (pywebview trên Windows chỉ đặt icon cho exe/taskbar)."""
    ico = str(ROOT / "icon.ico")
    for kind, size in ((1, 32), (0, 16)):  # ICON_BIG / ICON_SMALL
        hi = U.LoadImageW(None, ico, 1, size, size, 0x10)  # IMAGE_ICON | LR_LOADFROMFILE
        if hi:
            _hicons.append(hi)
            U.SendMessageW(h, 0x80, kind, hi)  # WM_SETICON


def colorref(hexs):
    """'#rrggbb' -> COLORREF (0x00BBGGRR); None nếu không hợp lệ."""
    s = (hexs or "").lstrip("#")
    if len(s) != 6:
        return None
    try:
        r, g, b = int(s[0:2], 16), int(s[2:4], 16), int(s[4:6], 16)
    except ValueError:
        return None
    return r | (g << 8) | (b << 16)


def paint_titlebar(h, dark, bg="", fg=""):
    """Thanh tiêu đề theo màu app.
    - Windows 10: chỉ có chế độ tối/sáng (thuộc tính 20 cho bản 2004+, 19 cho bản cũ hơn), nên thử cả hai.
    - Windows 11: tô đúng màu nền (35), màu chữ (36), màu viền (34).
    Cuối cùng ép Windows vẽ lại khung (FRAMECHANGED), nếu không thanh tiêu đề có thể vẫn giữ màu trắng cũ."""
    attempt(dwm, h, 20, int(bool(dark)))
    attempt(dwm, h, 19, int(bool(dark)))
    cb, cf = colorref(bg), colorref(fg)
    if cb is not None:
        attempt(dwm, h, 35, cb)
        attempt(dwm, h, 34, cb)
    if cf is not None:
        attempt(dwm, h, 36, cf)
    U.SetWindowPos(h, None, 0, 0, 0, 0, NOMOVE | NOSIZE | NOZORDER | NOACTIVATE | FRAMECHANGED)


def attempt(fn, *a):
    try:
        fn(*a)
    except Exception:
        log(traceback.format_exc())


# --- Hộp thoại "Lưu thành..." của Windows, chạy trên luồng STA riêng ---
# (js_api của pywebview chạy trên luồng HTTP nên KHÔNG được gọi create_file_dialog ở đó)
class OPENFILENAMEW(ctypes.Structure):
    _fields_ = [
        ("lStructSize", wt.DWORD), ("hwndOwner", wt.HWND), ("hInstance", wt.HINSTANCE),
        ("lpstrFilter", wt.LPCWSTR), ("lpstrCustomFilter", wt.LPWSTR), ("nMaxCustFilter", wt.DWORD),
        ("nFilterIndex", wt.DWORD), ("lpstrFile", wt.LPWSTR), ("nMaxFile", wt.DWORD),
        ("lpstrFileTitle", wt.LPWSTR), ("nMaxFileTitle", wt.DWORD), ("lpstrInitialDir", wt.LPCWSTR),
        ("lpstrTitle", wt.LPCWSTR), ("Flags", wt.DWORD), ("nFileOffset", wt.WORD),
        ("nFileExtension", wt.WORD), ("lpstrDefExt", wt.LPCWSTR), ("lCustData", wt.LPARAM),
        ("lpfnHook", ctypes.c_void_p), ("lpTemplateName", wt.LPCWSTR),
        ("pvReserved", ctypes.c_void_p), ("dwReserved", wt.DWORD), ("FlagsEx", wt.DWORD),
    ]


CD = ctypes.WinDLL("comdlg32")
CD.GetSaveFileNameW.argtypes = [ctypes.POINTER(OPENFILENAMEW)]
CD.GetSaveFileNameW.restype = wt.BOOL
OLE = ctypes.WinDLL("ole32")
_save_dlg_lock = threading.Lock()


def ask_save_path(default_name="FocusWind_Notes.md", owner=None, title="Lưu tệp",
                  filt="Markdown (*.md)\0*.md\0Tất cả tệp (*.*)\0*.*\0\0", defext="md", initdir=None):
    """Trả về đường dẫn người dùng chọn, "" nếu hủy, None nếu đang bận/lỗi."""
    if not _save_dlg_lock.acquire(blocking=False):
        return None
    try:
        out = {"path": None}
        done = threading.Event()

        def run():
            try:
                try:
                    OLE.CoInitializeEx(None, 0x2)  # STA cho hộp thoại shell
                except Exception:
                    pass
                buf = ctypes.create_unicode_buffer(1024)
                buf.value = default_name
                ofn = OPENFILENAMEW()
                ofn.lStructSize = ctypes.sizeof(OPENFILENAMEW)
                if owner:
                    ofn.hwndOwner = owner
                ofn.lpstrFilter = filt
                ofn.lpstrFile = ctypes.cast(buf, wt.LPWSTR)
                ofn.nMaxFile = len(buf)
                ofn.lpstrTitle = title
                ofn.lpstrDefExt = defext
                if initdir:
                    ofn.lpstrInitialDir = initdir
                # OVERWRITEPROMPT|HIDEREADONLY|PATHMUSTEXIST|EXPLORER|NOCHANGEDIR
                ofn.Flags = 0x2 | 0x4 | 0x800 | 0x80000 | 0x8
                try:
                    if owner:
                        U.SetForegroundWindow(owner)
                except Exception:
                    pass
                out["path"] = buf.value if CD.GetSaveFileNameW(ctypes.byref(ofn)) else ""
            except Exception:
                log(traceback.format_exc())
                out["path"] = None
            finally:
                done.set()

        threading.Thread(target=run, daemon=True).start()
        done.wait(600)
        return out["path"]
    finally:
        _save_dlg_lock.release()


# --- Trình phát nhạc: chọn file / thả file ---
MP_EXT = {".mp3", ".m4a", ".aac", ".flac", ".wav", ".ogg", ".opus"}  # WebView2 phát được; .wma thì không
MP_MAX = 500  # tối đa bài mỗi danh sách (giao diện giữ cùng con số này)
MP_FILT = "Nhạc (mp3, m4a, aac, flac, wav, ogg, opus)\0*.mp3;*.m4a;*.aac;*.flac;*.wav;*.ogg;*.opus\0Tất cả tệp (*.*)\0*.*\0\0"
CD.GetOpenFileNameW.argtypes = [ctypes.POINTER(OPENFILENAMEW)]
CD.GetOpenFileNameW.restype = wt.BOOL
BG_FILE = DATA / "background.jpg"  # ảnh nền đã thu nhỏ (giao diện thu nhỏ rồi gửi lại qua bg_save)
BG_FILT = "Ảnh (jpg, png, webp, bmp, gif)\0*.jpg;*.jpeg;*.png;*.webp;*.bmp;*.gif\0Tất cả tệp (*.*)\0*.*\0\0"
BG_MIME = {".png": "image/png", ".webp": "image/webp", ".bmp": "image/bmp", ".gif": "image/gif"}
BG_MAX = 40 * 2**20  # ảnh gốc tối đa 40 MB


def ask_open_paths(owner=None, title="Chọn tệp", filt=MP_FILT):
    """Hộp thoại mở nhiều file. Trả về list đường dẫn ([] nếu hủy), None nếu đang bận/lỗi."""
    if not _save_dlg_lock.acquire(blocking=False):
        return None
    try:
        out = {"paths": None}
        done = threading.Event()

        def run():
            try:
                try:
                    OLE.CoInitializeEx(None, 0x2)  # STA cho hộp thoại shell
                except Exception:
                    pass
                buf = ctypes.create_unicode_buffer(1 << 17)  # nhiều file chọn cùng lúc: "thư mục\0file1\0file2\0\0"
                ofn = OPENFILENAMEW()
                ofn.lStructSize = ctypes.sizeof(OPENFILENAMEW)
                if owner:
                    ofn.hwndOwner = owner
                ofn.lpstrFilter = filt
                ofn.lpstrFile = ctypes.cast(buf, wt.LPWSTR)
                ofn.nMaxFile = len(buf)
                ofn.lpstrTitle = title
                # HIDEREADONLY|PATHMUSTEXIST|FILEMUSTEXIST|ALLOWMULTISELECT|EXPLORER|NOCHANGEDIR
                ofn.Flags = 0x4 | 0x800 | 0x1000 | 0x200 | 0x80000 | 0x8
                try:
                    if owner:
                        U.SetForegroundWindow(owner)
                except Exception:
                    pass
                if CD.GetOpenFileNameW(ctypes.byref(ofn)):
                    parts = buf[:].split("\0\0")[0].split("\0")
                    out["paths"] = parts if len(parts) == 1 else [os.path.join(parts[0], f) for f in parts[1:]]
                else:
                    out["paths"] = []
            except Exception:
                log(traceback.format_exc())
                out["paths"] = None
            finally:
                done.set()

        threading.Thread(target=run, daemon=True).start()
        done.wait(600)
        return out["paths"]
    finally:
        _save_dlg_lock.release()


def mp_expand(paths, room=MP_MAX):
    """File nhạc trong các đường dẫn (thư mục thì quét cả thư mục con); dừng khi đủ `room` bài để thả thư mục khổng lồ không làm đứng app."""
    out = []
    for p in paths:
        p = Path(p)
        if p.is_dir():
            for r, ds, fs in os.walk(p):
                ds.sort()
                out += [str(Path(r) / f) for f in sorted(fs) if Path(f).suffix.lower() in MP_EXT]
                if len(out) >= room:
                    return out[:room]
        elif p.is_file() and p.suffix.lower() in MP_EXT:
            out.append(str(p))
    return out[:room]


# --- Khởi động cùng Windows + tạo shortcut ---
RUN_KEY = r"Software\Microsoft\Windows\CurrentVersion\Run"
RUN_NAME = "FocusWind"


def launch_target():
    """(file chạy, tham số) để mở lại chính app này: bản đã build (exe) hoặc chạy bằng Python."""
    if getattr(sys, "frozen", False):
        return sys.executable, ""
    py = Path(sys.executable)
    pw = py.with_name("pythonw.exe")  # pythonw để không hiện cửa sổ đen
    return str(pw if pw.exists() else py), '"%s"' % Path(__file__).resolve()


def autostart_cmd():
    exe, args = launch_target()
    # --keeper: khởi động cùng Windows chỉ cần process phím tắt siêu nhẹ; muốn mở app thì dùng shortcut
    return '"%s"%s --keeper' % (exe, " " + args if args else "")


def autostart_get():
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            v, _ = winreg.QueryValueEx(k, RUN_NAME)
        return str(v).lower() == autostart_cmd().lower()  # đường dẫn cũ (đã dời app) thì coi như chưa bật
    except OSError:
        return False


def autostart_set(on):
    import winreg
    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
        if on:
            winreg.SetValueEx(k, RUN_NAME, 0, winreg.REG_SZ, autostart_cmd())
        else:
            try:
                winreg.DeleteValue(k, RUN_NAME)
            except FileNotFoundError:
                pass


def desktop_dir():
    d = Path(os.environ.get("USERPROFILE", Path.home())) / "Desktop"
    return str(d) if d.is_dir() else None


def create_lnk(path, extra=""):
    """Tạo file .lnk bằng WScript.Shell (có sẵn trong Windows); đường dẫn truyền qua biến môi trường nên không lỗi dấu cách/tiếng Việt.
    extra: tham số thêm sau đường dẫn exe (ví dụ --keeper cho mục khởi động cùng Windows)."""
    exe, args = launch_target()
    args = (args + " " + extra).strip()
    ps = ("$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:FW_LNK);"
          "$s.TargetPath=$env:FW_EXE;$s.Arguments=$env:FW_ARGS;$s.WorkingDirectory=$env:FW_DIR;"
          "$s.IconLocation=$env:FW_EXE+',0';$s.Description='Focus Wind';$s.Save()")
    env = dict(os.environ, FW_LNK=path, FW_EXE=exe, FW_ARGS=args, FW_DIR=str(Path(exe).parent))
    r = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", ps],
                       env=env, capture_output=True, text=True, timeout=30, creationflags=0x08000000)
    if r.returncode != 0 or not Path(path).exists():
        raise RuntimeError((r.stderr or "").strip()[:200] or "Không tạo được shortcut")


def start_menu_lnk():
    """Bản portable không có shortcut nên Windows không tìm thấy app trong menu Start; tạo một lần (bản cài đã có sẵn shortcut của bộ cài)."""
    if getattr(sys, "frozen", False) and Path(sys.executable).with_name("unins000.exe").is_file():
        return
    d = _APPDATA / "Microsoft" / "Windows" / "Start Menu" / "Programs"
    lnk = d / "Focus Wind.lnk"
    if lnk.exists():
        return
    try:
        d.mkdir(parents=True, exist_ok=True)
        create_lnk(str(lnk))
    except Exception:
        log(traceback.format_exc())


def make_shortcuts():
    """--shortcuts: trỏ shortcut Start Menu (và Desktop / Khởi động cùng Windows nếu đang có) về đúng exe đang chạy — bản trong dist."""
    made = []

    def put(p, extra=""):
        try:
            p.parent.mkdir(parents=True, exist_ok=True)
            create_lnk(str(p), extra)
            made.append(str(p))
        except Exception:
            log(traceback.format_exc())

    prog = _APPDATA / "Microsoft" / "Windows" / "Start Menu" / "Programs"
    put(prog / "Focus Wind.lnk")  # menu Start: luôn cập nhật
    cand = [(prog / "Startup" / "Focus Wind.lnk", "--keeper")]  # chỉ sửa cái đã có, không tự bật thêm
    if desktop_dir():
        cand.append((Path(desktop_dir()) / "Focus Wind.lnk", ""))
    for p, extra in cand:
        if p.exists():
            put(p, extra)
    import winreg
    try:  # mục Run của công tắc "Khởi động cùng Windows": đang bật thì ghi lại theo exe hiện tại
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_KEY) as k:
            winreg.QueryValueEx(k, RUN_NAME)
        autostart_set(True)
        made.append(RUN_NAME)
    except OSError:
        pass
    log("shortcut ->", made)
    return made


def set_glint_state(on):
    """Ghi trạng thái bật/tắt Glint vào state.json và báo cho cửa sổ chính để công tắc trong giao diện khớp với phím tắt."""
    try:
        with _save_lock, _state_guard():  # _state_guard: app và keeper cùng ghi state.json không giẫm chân nhau
            st = read_state()
            st["isl"] = bool(on)
            tmp = STATE.with_suffix(".tmp")
            tmp.write_text(json.dumps(st, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, STATE)
    except Exception:
        log(traceback.format_exc())
    try:
        if MAIN_WIN:
            MAIN_WIN.evaluate_js("window.setGlint&&window.setGlint(%s)" % ("true" if on else "false"))
    except Exception:
        log(traceback.format_exc())


def set_glint_style(new, turn_on=False):
    """Ghi kiểu Glint ('island' / 'sidebar') vào state.json (turn_on=True: bật luôn Glint nếu đang tắt) và báo cho
    cửa sổ chính để ô chọn kiểu khớp, tránh việc app lưu đè giá trị cũ. True nếu ghi được."""
    try:
        with _save_lock, _state_guard():
            st = None
            for _ in range(3):  # state.json đang bị ghi dở thì đọc lại, tuyệt đối không ghi đè bằng {} rỗng
                try:
                    st = json.loads(STATE.read_text(encoding="utf-8"))
                    break
                except FileNotFoundError:
                    st = {}
                    break
                except Exception:
                    time.sleep(0.05)
            if not isinstance(st, dict):
                return False
            st["gs"] = new
            if turn_on:
                st["isl"] = True
            tmp = STATE.with_suffix(".tmp")
            tmp.write_text(json.dumps(st, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, STATE)
    except Exception:
        log(traceback.format_exc())
        return False
    try:
        if MAIN_WIN:
            MAIN_WIN.evaluate_js("window.setGlintStyle&&window.setGlintStyle(%s,%s)" % (
                json.dumps(new), "true" if turn_on else "false"))
    except Exception:
        log(traceback.format_exc())
    return True


def toggle_island():
    """Bật/tắt Glint (dùng cho phím tắt toàn cục)."""
    if not ISL.h:
        return
    on = not ISL.vis

    def job():
        (ISL.show if on else ISL.hide)()
        set_glint_state(on)

    threading.Thread(target=safe(job), daemon=True).start()


def parse_hotkey(s):
    """Parse 'ctrl+shift+i' -> {mod: 6, vk: 0x49}; None nếu không hợp lệ."""
    if isinstance(s, dict):
        return s if s.get("vk") else None
    s = (s or "").lower().replace(" ", "")
    if not s:
        return None
    mod = 0
    vk = 0
    key_map = {
        "alt": MOD_ALT, "control": MOD_CONTROL, "ctrl": MOD_CONTROL,
        "shift": MOD_SHIFT, "win": MOD_WIN, "windows": MOD_WIN,
    }
    vk_map = _vk_name_map()
    for p in s.split("+"):
        if p in key_map:
            mod |= key_map[p]
        elif p in vk_map:
            vk = vk_map[p]
    return {"mod": mod, "vk": vk} if vk else None


_VK_EXTRA = {"left": 0x25, "up": 0x26, "right": 0x27, "down": 0x28, "home": 0x24, "end": 0x23,
             "pageup": 0x21, "pagedown": 0x22, "insert": 0x2D, "delete": 0x2E,
             "enter": 0x0D, "tab": 0x09, "backspace": 0x08}
_VK_SHOW = {"space": "Space", "pageup": "PageUp", "pagedown": "PageDown"}


def _vk_name_map():
    return {**{chr(i).lower(): i for i in range(ord('A'), ord('Z') + 1)},
            **{str(i): 0x30 + i for i in range(10)},
            "space": 0x20, **_VK_EXTRA,
            **{f"f{i}": 0x70 + i - 1 for i in range(1, 25)}}


def hotkey_to_string(key_combo):
    """{mod: 6, vk: 0x49} -> 'Ctrl+Alt+I'."""
    if not key_combo or not isinstance(key_combo, dict):
        return ""
    mod = key_combo.get("mod", 0)
    vk = key_combo.get("vk", 0)
    parts = []
    if mod & MOD_CONTROL: parts.append("Ctrl")
    if mod & MOD_SHIFT: parts.append("Shift")
    if mod & MOD_ALT: parts.append("Alt")
    if mod & MOD_WIN: parts.append("Win")
    for k, v in _vk_name_map().items():
        if v == vk:
            parts.append(_VK_SHOW.get(k) or (k.capitalize() if k in _VK_EXTRA else k.upper()))
            break
    return "+".join(parts)


def hk_string(action, st=None):
    """Phím tắt hiện tại của một chức năng ('' = đã tắt). Ưu tiên cài đặt người dùng, rồi phím cũ của Glint, rồi mặc định."""
    st = st if st is not None else read_state()
    hks = st.get("hks") if isinstance(st.get("hks"), dict) else {}
    if action in hks:
        v = hks[action]
    elif action == "glint" and "hk" in st:
        v = st["hk"]
    else:
        v = HK_ACTIONS[action]
    return hotkey_to_string(parse_hotkey(v)) if v else ""


def press_media(name):
    """Điều khiển nhạc: Trình phát trong app nếu nó đang phát (hoặc vừa tạm dừng <10 phút mà nhạc ngoài không phát), còn lại là nhạc ngoài."""
    mp = _get_mp_now()
    if mp.get("title") and MAIN_WIN and (mp["playing"] or (time.time() - mp["t"] < 600 and not (now_playing() or {}).get("playing"))):
        MAIN_WIN.evaluate_js(f"window.mpKey&&window.mpKey('{name}')")  # name chỉ là prev/play/next
        return
    if media_control(name):  # cách chính: không hiện khung âm lượng của Windows
        return
    vk = KEYS.get(name)  # dự phòng: giả lập phím media
    if vk:
        U.keybd_event(vk, 0, 0, 0)
        U.keybd_event(vk, 0, 2, 0)


def mp_active():
    """Trình phát trong app đang là nguồn nhạc chính (cùng điều kiện với press_media)."""
    mp = _get_mp_now()
    return bool(mp.get("title") and MAIN_WIN and (mp["playing"] or (time.time() - mp["t"] < 600 and not (now_playing() or {}).get("playing"))))


def press_volume(kind):
    """Âm lượng nhạc: chỉnh Trình phát trong app nếu nó đang dùng, còn lại dùng phím âm lượng của Windows."""
    if mp_active():
        MAIN_WIN.evaluate_js(f"window.mpVol&&window.mpVol('{kind}')")  # kind chỉ là up/down/mute
        return
    vk = VK_VOL.get(kind)
    if vk:
        U.keybd_event(vk, 0, 0, 0)
        U.keybd_event(vk, 0, 2, 0)


def toggle_main_window():
    """Đang ở phía trước thì thu nhỏ, còn lại thì mở lên và đưa ra trước."""
    h = find("Focus Wind")
    if not h:
        return
    U.GetForegroundWindow.restype = wt.HWND
    fg = U.GetForegroundWindow()
    if U.IsWindowVisible(h) and not U.IsIconic(h) and fg and int(fg) == int(h):
        U.ShowWindow(h, 6)  # SW_MINIMIZE
    else:
        if U.IsIconic(h) or not U.IsWindowVisible(h):
            U.ShowWindow(h, 9)  # SW_RESTORE, chỉ khi đang thu nhỏ/ẩn để không làm mất trạng thái phóng to
        else:
            U.ShowWindow(h, 5)
        U.SetForegroundWindow(h)


def show_main_window():
    """Hiện cửa sổ chính và đưa ra trước (khác toggle_main_window: không bao giờ thu nhỏ)."""
    h = find("Focus Wind")
    if not h:
        return
    U.ShowWindow(h, 9 if (U.IsIconic(h) or not U.IsWindowVisible(h)) else 5)
    U.SetForegroundWindow(h)


def run_hotkey(name):
    """Dispatch phím tắt, đúng ở cả 3 process (app / --glint / --keeper): cửa sổ nằm trong process này thì
    xử lý luôn, không thì gửi qua IPC tới process đang giữ nó; app đóng mà phím cần giao diện thì tự mở app."""

    def job():
        try:
            if ISL.vis:
                ISL.out_since = None  # vừa bấm phím tắt: tính là tương tác
            if name == "glint":
                if ISL.h:  # cửa sổ Glint nằm trong process này (chế độ --glint chạy một mình): giữ nguyên hiệu ứng
                    toggle_island()
                else:
                    on = not bool(isl_on())
                    set_glint_state(on)
                    glint_sync(on)
            elif name in HK_MEDIA:
                if MAIN_WIN:
                    press_media(HK_MEDIA[name])
                elif not ipc_send("app", {"cmd": "music", "arg": HK_MEDIA[name]}):
                    press_media(HK_MEDIA[name])  # app không chạy: điều khiển nhạc ngoài (SMTC)
            elif name in HK_VOL:
                if MAIN_WIN:
                    press_volume(HK_VOL[name])
                elif not ipc_send("app", {"cmd": "vol", "arg": HK_VOL[name]}):
                    press_volume(HK_VOL[name])  # chỉnh âm lượng hệ thống
            elif name in ("glint_next", "glint_prev"):
                if ISL.h:
                    if ISL.vis:
                        ISL.js("window.glintGo&&window.glintGo(%d)" % (1 if name == "glint_next" else -1))
                else:
                    ipc_send("glint", {"cmd": name})  # Glint không chạy thì lệnh bỏ qua
            elif name == "glint_dock":
                if ISL.h:
                    ISL.toggle_dock()
                else:
                    ipc_send("glint", {"cmd": name})
            elif name == "glint_style":
                new = "island" if glint_style() == "sidebar" else "sidebar"
                turn_on = isl_on() is False  # Glint đang tắt thì bật lên luôn để thấy kết quả
                if not set_glint_style(new, turn_on):
                    return
                if ISL.h:  # cửa sổ Glint nằm trong process này
                    if ISL.vis:
                        ISL.out_since = None
                        ISL.set_style(new)
                    elif turn_on:
                        ISL.show()  # show() tự lấy kiểu mới từ state.json
                elif turn_on:
                    glint_sync(True)  # process Glint mở lên sẽ đọc kiểu mới từ state.json
                else:
                    ipc_send("glint", {"cmd": name})
            elif name == "main_toggle":
                if MAIN_WIN:
                    toggle_main_window()
                else:
                    ipc_send("app", {"cmd": "main"})
            elif name in HK_JS:
                if MAIN_WIN:
                    MAIN_WIN.evaluate_js(HK_JS[name])
                elif not ipc_send("app", {"cmd": "js", "arg": name}):
                    open_app_to(name)  # app đang đóng: mở app và chạy luôn chức năng
        except Exception:
            log(traceback.format_exc())

    threading.Thread(target=safe(job), daemon=True).start()


# --- Hotkey worker: đăng ký + vòng lặp message CÙNG một luồng ---
WM_HOTKEY = 0x0312
WM_APP_RELOAD = 0x8000 + 1
_hk_tid = 0
_hk_gen = 0          # tăng sau mỗi lần đăng ký lại, để hotkey_set biết worker đã xong
_hk_ok = {}          # chức năng -> True/False (đăng ký được không), None nếu đã tắt
_hk_suspended = False  # đang ghi phím mới trong Cài đặt: gỡ hết phím tắt
_hk_susp_at = 0.0      # lúc gỡ; quá 30 giây coi như kẹt (app đóng đột ngột) -> tự đăng ký lại
KEYS_OWNER = "app"     # process đang giữ phím tắt toàn cục: "app" | "keeper" | "glint" (ưu tiên keeper > app > glint)


def hotkey_apply():
    """Báo worker đăng ký lại toàn bộ phím tắt theo state.json (đúng luồng của nó)."""
    if _hk_tid:
        U.PostThreadMessageW(_hk_tid, WM_APP_RELOAD, 0, 0)


def hk_suspend(on):
    """Gỡ / đăng ký lại toàn bộ phím tắt (đang ghi phím mới); nhớ thời điểm để tự hồi nếu app đóng đột ngột."""
    global _hk_suspended, _hk_susp_at
    _hk_suspended = bool(on)
    _hk_susp_at = time.time()
    hotkey_apply()


def hk_register_all():
    global _hk_gen
    if KEYS_OWNER != _own_mode():
        for hid in HK_IDS.values():  # nhả phím mình đã giữ trước đó, tránh chặn process mới đăng ký
            U.UnregisterHotKey(None, hid)
        _hk_gen += 1
        return  # process khác đang giữ phím tắt (ưu tiên keeper > app > glint): không đăng ký đè, phím vẫn chạy qua IPC
    st = read_state()
    for name, hid in HK_IDS.items():
        U.UnregisterHotKey(None, hid)
        combo = None if _hk_suspended else parse_hotkey(hk_string(name, st))
        if not combo:
            _hk_ok[name] = None
            continue
        ok = bool(U.RegisterHotKey(None, hid, combo["mod"] | MOD_NOREPEAT, combo["vk"]))
        _hk_ok[name] = ok
        if not ok:
            log("KHÔNG đăng ký được phím tắt:", name, hotkey_to_string(combo))
    _hk_gen += 1


def hotkey_worker():
    """Luồng riêng: đăng ký phím tắt rồi chờ WM_HOTKEY / lệnh đăng ký lại."""
    global _hk_tid
    _hk_tid = K.GetCurrentThreadId()
    hk_register_all()
    msg = wt.MSG()
    while U.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
        if msg.message == WM_HOTKEY and msg.wParam in HK_BY_ID:
            run_hotkey(HK_BY_ID[msg.wParam])
        elif msg.message == WM_APP_RELOAD:
            hk_register_all()
        U.TranslateMessage(ctypes.byref(msg))
        U.DispatchMessageW(ctypes.byref(msg))


# --- Các process: app / --glint / --keeper + IPC qua TCP localhost ---------------------------------
# Một exe, 3 chế độ. state.json (isl) là nguồn chân thật của bật/tắt Glint.
#   app      : cửa sổ chính + server IPC "app" (app.json)
#   --glint  : chỉ cửa sổ Glint (mutex FocusWind_Glint chặn bản kép) + server IPC "glint" (glint.json)
#   --keeper : KHÔNG nạp webview, chỉ giữ phím tắt toàn cục + quản lý process --glint theo state.json
# Phím tắt do MỘT process giữ (ưu tiên keeper > app > glint, quyết định khi mỗi process mở);
# process giữ phím gửi lệnh sang process khác qua IPC (127.0.0.1, cổng ghi trong app.json/glint.json).
KM = ctypes.WinDLL("kernel32", use_last_error=True)  # bản riêng để ctypes.get_last_error() đọc lỗi đúng
KM.CreateMutexW.argtypes, KM.CreateMutexW.restype = [wt.LPCVOID, wt.BOOL, wt.LPCWSTR], wt.HANDLE
KM.OpenMutexW.argtypes, KM.OpenMutexW.restype = [wt.DWORD, wt.BOOL, wt.LPCWSTR], wt.HANDLE
KM.WaitForSingleObject.argtypes, KM.WaitForSingleObject.restype = [wt.HANDLE, wt.DWORD], wt.DWORD
KM.ReleaseMutex.argtypes, KM.ReleaseMutex.restype = [wt.HANDLE], wt.BOOL
KM.CloseHandle.argtypes, KM.CloseHandle.restype = [wt.HANDLE], wt.BOOL
K.TerminateProcess.argtypes, K.TerminateProcess.restype = [wt.HANDLE, wt.UINT], wt.BOOL
K.GetExitCodeProcess.argtypes, K.GetExitCodeProcess.restype = [wt.HANDLE, ctypes.POINTER(wt.DWORD)], wt.BOOL
U.PostMessageW.argtypes, U.PostMessageW.restype = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM], wt.BOOL
WM_CLOSE = 0x0010
WM_QUIT = 0x0012
STILL_ACTIVE = 259
ERROR_EXISTS = 183  # ERROR_ALREADY_EXISTS
MUTEX_ALL = 0x1F0001
# System tray (Win32)
NIF_MESSAGE = 0x00000001
NIF_ICON = 0x00000002
NIF_TIP = 0x00000004
NIM_ADD = 0x00000000
NIM_DELETE = 0x00000002
WM_USER = 0x0400
WM_TRAY = WM_USER + 1
WM_LBUTTONDBLCLK, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU = 0x0203, 0x0204, 0x0205, 0x007B
MF_STRING = 0x00000000
MF_SEPARATOR = 0x00000800
TPM_RETURNCMD, TPM_NONOTIFY = 0x0100, 0x0004
WNDPROC = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)


class WNDCLASSW(ctypes.Structure):  # wintypes không có sẵn cấu trúc này
    _fields_ = [("style", wt.UINT), ("lpfnWndProc", WNDPROC), ("cbClsExtra", ctypes.c_int),
                ("cbWndExtra", ctypes.c_int), ("hInstance", wt.HINSTANCE), ("hIcon", wt.HANDLE),
                ("hCursor", wt.HANDLE), ("hbrBackground", wt.HANDLE), ("lpszMenuName", wt.LPCWSTR),
                ("lpszClassName", wt.LPCWSTR)]


class NOTIFYICONDATAW(ctypes.Structure):
    _fields_ = [("cbSize", wt.DWORD), ("hWnd", wt.HWND), ("uID", wt.UINT), ("uFlags", wt.DWORD),
                ("uCallbackMessage", wt.UINT), ("hIcon", wt.HANDLE), ("szTip", wt.WCHAR * 128),
                ("dwState", wt.DWORD), ("dwStateMask", wt.DWORD), ("szInfo", wt.WCHAR * 256),
                ("uTimeout", wt.UINT), ("szInfoTitle", wt.WCHAR * 64), ("dwInfoFlags", wt.DWORD),
                ("guidItem", ctypes.c_byte * 16), ("hBalloonIcon", wt.HANDLE)]


U.RegisterClassW.argtypes, U.RegisterClassW.restype = [ctypes.POINTER(WNDCLASSW)], wt.ATOM
U.CreateWindowExW.argtypes = [wt.DWORD, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD, ctypes.c_int, ctypes.c_int,
                              ctypes.c_int, ctypes.c_int, wt.HWND, wt.HMENU, wt.HINSTANCE, ctypes.c_void_p]
U.CreateWindowExW.restype = wt.HWND
U.DefWindowProcW.argtypes = [wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM]
U.DefWindowProcW.restype = ctypes.c_ssize_t
U.LoadImageW.argtypes = [wt.HINSTANCE, wt.LPCWSTR, wt.UINT, ctypes.c_int, ctypes.c_int, wt.UINT]
U.LoadImageW.restype = wt.HANDLE
U.CreatePopupMenu.restype = wt.HMENU
U.AppendMenuW.argtypes = [wt.HMENU, wt.UINT, ctypes.c_size_t, wt.LPCWSTR]
U.TrackPopupMenu.argtypes = [wt.HMENU, wt.UINT, ctypes.c_int, ctypes.c_int, ctypes.c_int, wt.HWND, ctypes.c_void_p]
U.TrackPopupMenu.restype = ctypes.c_int
U.DestroyMenu.argtypes = [wt.HMENU]
U.DestroyIcon.argtypes = [wt.HANDLE]
K.GetModuleHandleW.argtypes, K.GetModuleHandleW.restype = [wt.LPCWSTR], wt.HMODULE
SH.Shell_NotifyIconW.argtypes, SH.Shell_NotifyIconW.restype = [wt.DWORD, ctypes.POINTER(NOTIFYICONDATAW)], wt.BOOL
_keeper_mtx = _glint_mtx = None  # giữ handle mutex để Python không thu hồi nhầm
_glint_pid, _glint_at = 0, 0.0   # process Glint do chính mình vừa mở (chờ nó kịp tạo mutex / ghi glint.json)
_glint_killed = False            # vừa chủ động đóng Glint: cho phép mở lại ngay, không coi là lỗi khởi động
_tray_hwnd = 0
_tray_nid = None
_tray_icon = 0
_tray_proc = None                # giữ callback sống: Windows còn gọi nó sau khi hàm tạo đã trả về
_tray_started = False
_shutting_down = False
_quit_requested = False          # menu khay "Thoát hẳn": lần đóng này thoát thật, không ẩn xuống khay


def _own_mode():
    return "keeper" if KEEPER else ("glint" if GLINT_ONLY else "app")


def _mutex_exists(name):
    h = KM.OpenMutexW(MUTEX_ALL, False, name)
    if h:
        KM.CloseHandle(h)
        return True
    return False


@contextlib.contextmanager
def _state_guard():
    """Khoá đọc-ghi state.json GIỮA CÁC PROCESS (app và keeper cùng ghi 'isl'). Chờ tối đa 2 giây."""
    h = None
    try:
        h = KM.CreateMutexW(None, False, "FocusWind_State")
        if h:
            KM.WaitForSingleObject(h, 2000)
    except Exception:
        h = None
    try:
        yield
    finally:
        try:
            if h:
                KM.ReleaseMutex(h)
                KM.CloseHandle(h)
        except Exception:
            pass


def spawn_argv(extra):
    """argv để mở một process khác của chính app này: exe đóng gói, hoặc pythonw + main.py (không hiện cửa sổ đen)."""
    extra = [extra] if isinstance(extra, str) else list(extra)
    if getattr(sys, "frozen", False):
        return [sys.executable] + extra
    py = Path(sys.executable)
    pw = py.with_name("pythonw.exe")
    return [str(pw if pw.exists() else py), str(Path(__file__).resolve())] + extra


def proc_write_info(who, port=None):
    """Ghi pid (+ cổng IPC) của process hiện tại ra app.json/glint.json để process khác tìm tới."""
    try:
        d = {"pid": os.getpid()}
        if port:
            d["port"] = int(port)
        f = DATA / (who + ".json")
        tmp = f.with_suffix(".tmp")
        tmp.write_text(json.dumps(d), encoding="utf-8")
        os.replace(tmp, f)
    except Exception:
        log(traceback.format_exc())


def proc_read_info(who):
    try:
        d = json.loads((DATA / (who + ".json")).read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except Exception:
        return {}


def proc_pid_alive(pid):
    if not pid:
        return False
    try:
        h = K.OpenProcess(0x0400, False, int(pid))  # PROCESS_QUERY_LIMITED_INFORMATION
        if not h:
            return False
        code = wt.DWORD(0)
        ok = bool(K.GetExitCodeProcess(h, ctypes.byref(code)))
        K.CloseHandle(h)
        return ok and code.value == STILL_ACTIVE
    except Exception:
        return False


def ipc_send(who, obj):
    """Gửi một lệnh JSON tới process khác (TCP localhost, cổng trong <who>.json). False = process kia không chạy."""
    try:
        port = int(proc_read_info(who).get("port") or 0)
        if not port:
            return False
        with socket.create_connection(("127.0.0.1", port), timeout=0.3) as c:
            c.sendall((json.dumps(obj) + "\n").encode("utf-8"))
        return True
    except Exception:
        return False


def serve_ipc(who, handler):
    """Server IPC của một process: chỉ nhận 127.0.0.1, mỗi kết nối một dòng JSON rồi đóng. Ghi cổng vào <who>.json."""
    try:
        srv = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        srv.bind(("127.0.0.1", 0))
        srv.listen(8)
        proc_write_info(who, srv.getsockname()[1])
        log("IPC %s sẵn sàng" % who)
        while True:
            try:
                c, _ = srv.accept()
            except OSError:
                time.sleep(0.2)
                continue
            with c:
                try:
                    c.settimeout(2)
                    buf = b""
                    while b"\n" not in buf and len(buf) < 4096:
                        chunk = c.recv(1024)
                        if not chunk:
                            break
                        buf += chunk
                    o = json.loads(buf.split(b"\n", 1)[0].decode("utf-8", "ignore") or "{}")
                    if isinstance(o, dict):
                        handler(o)
                except Exception:
                    log(traceback.format_exc())
    except Exception:
        log("IPC %s lỗi: %s" % (who, traceback.format_exc()))


def app_cmd(o):
    """Lệnh keeper/glint gửi cho app: điều khiển nhạc/âm lượng đúng như phím bấm trực tiếp, chạy JS, thu/mở cửa sổ."""
    c, a = str(o.get("cmd", "")), o.get("arg")
    try:
        if c == "music" and a in ("play", "next", "prev"):
            press_media(a)
        elif c == "vol" and a in VK_VOL:
            press_volume(a)
        elif c == "js" and a in HK_JS and MAIN_WIN:
            MAIN_WIN.evaluate_js(HK_JS[a])
        elif c == "main":
            toggle_main_window()
        elif c == "nav_glint" and MAIN_WIN:
            MAIN_WIN.evaluate_js("window.nav&&nav('widget')")
            toggle_main_window()
        elif c == "nav" and MAIN_WIN and a in ("pomo",):
            MAIN_WIN.evaluate_js("window.nav&&nav('%s')" % a)
            show_main_window()
        elif c == "todo_toggle" and MAIN_WIN and isinstance(a, dict):
            MAIN_WIN.evaluate_js(f"window.sbTodoSync&&window.sbTodoSync({json.dumps(a)})")
        elif c == "amb_cmd" and MAIN_WIN and isinstance(a, dict):
            MAIN_WIN.evaluate_js(f"window.sbAmbSync&&window.sbAmbSync({json.dumps(a)})")
        elif c == "mood_set" and MAIN_WIN and isinstance(a, dict):
            MAIN_WIN.evaluate_js(f"window.sbMoodSync&&window.sbMoodSync({json.dumps(a)})")
    except Exception:
        log(traceback.format_exc())


def glint_cmd(o):
    """Lệnh app/keeper gửi cho process Glint."""
    c = str(o.get("cmd", ""))
    try:
        if c == "hk_suspend":
            hk_suspend(o.get("arg"))
        elif c in ("glint_next", "glint_prev") and ISL.vis:
            ISL.out_since = None  # vừa dùng phím tắt: tính là tương tác, chưa thu gọn
            ISL.js("window.glintGo&&window.glintGo(%d)" % (1 if c == "glint_next" else -1))
        elif c == "glint_dock":
            ISL.out_since = None
            ISL.toggle_dock()
        elif c == "glint_style":
            ISL.out_since = None
            st = glint_style()
            if ISL.vis and st != ISL.style:
                ISL.set_style(st)
    except Exception:
        log(traceback.format_exc())


def keeper_cmd(o):
    """Lệnh app gửi cho keeper (hiện chỉ có: gỡ tạm phím tắt khi giao diện đang ghi phím mới; quit khi thoát hẳn)."""
    c = str(o.get("cmd", ""))
    if c == "hk_suspend":
        hk_suspend(o.get("arg"))
    elif c == "quit":
        log("keeper: nhận lệnh quit")
        U.PostThreadMessageW(_hk_tid, WM_QUIT, 0, 0)  # WM_QUIT để thoát vòng lặp hotkey_worker


def app_running_pid():
    """Process khác đang có cửa sổ Focus Wind (kể cả bản ẩn sau --open)? Trả pid, không thì 0."""
    h = None
    while True:
        h = U.FindWindowExW(None, h, None, "Focus Wind")
        if not h:
            return 0
        owner = wt.DWORD(0)
        U.GetWindowThreadProcessId(h, ctypes.byref(owner))
        if owner.value and owner.value != os.getpid():
            return owner.value


def wake_app(pid):
    """Đưa cửa sổ của bản đang chạy lên trước (bấm shortcut khi app đang chạy ẩn)."""
    h = find_of_pid("Focus Wind", pid)
    if h:
        U.ShowWindow(h, 9 if U.IsIconic(h) else 5)  # SW_RESTORE / SW_SHOW
        U.SetForegroundWindow(h)


def find_of_pid(title, pid, tries=10):
    """Tìm cửa sổ theo tiêu đề THUỘC process chỉ định (find() chỉ tìm trong process hiện tại, không dùng được từ keeper)."""
    if not pid:
        return None
    for _ in range(tries):
        h = None
        while True:
            h = U.FindWindowExW(None, h, None, title)
            if not h:
                break
            owner = wt.DWORD(0)
            U.GetWindowThreadProcessId(h, ctypes.byref(owner))
            if owner.value == pid:
                return h
        time.sleep(0.1)
    return None


def glint_spawn():
    """Mở process --glint (Glint tự thoát nếu bản khác đang chạy nhờ mutex, nên gọi trùng cũng vô hại)."""
    global _glint_pid, _glint_at, _glint_killed
    if _glint_pid and proc_pid_alive(_glint_pid):
        return  # process vừa mở còn đang khởi động, không mở chồng
    if _glint_pid and not _glint_killed and time.time() - _glint_at < 3:
        return  # vừa mở đã tự chết (lỗi WebView2): đừng mở lại mỗi 1,5 giây
    try:
        p = subprocess.Popen(spawn_argv("--glint"), creationflags=0x08000000)  # CREATE_NO_WINDOW
        _glint_pid, _glint_at = p.pid, time.time()
        _glint_killed = False
        log("mở process Glint (pid %s)" % p.pid)
    except Exception:
        log(traceback.format_exc())


def glint_stop():
    """Đóng process Glint: gửi WM_CLOSE để đóng êm, quá 0,5 giây thì kết thúc cứng theo pid đã lưu."""
    global _glint_killed
    pid = int(proc_read_info("glint").get("pid") or 0)
    if not pid and _glint_pid and proc_pid_alive(_glint_pid):
        pid = _glint_pid  # Glint vừa mở, glint.json chưa kịp ghi
    if not pid:  # keeper vừa mở Glint và process còn chưa kịp ghi glint.json: tìm theo cửa sổ
        h = U.FindWindowW(None, "Glint")
        if h:
            owner = wt.DWORD(0)
            U.GetWindowThreadProcessId(h, ctypes.byref(owner))
            pid = owner.value
    if pid and proc_pid_alive(pid):
        _glint_killed = True  # chủ động đóng: lần mở sau được phép ngay
        try:
            h = find_of_pid("Glint", pid)
            if h:
                U.PostMessageW(h, WM_CLOSE, 0, 0)
                for _ in range(5):
                    if not proc_pid_alive(pid):
                        log("đã đóng Glint êm (pid %s)" % pid)
                        break
                    time.sleep(0.1)
            if proc_pid_alive(pid):
                ph = K.OpenProcess(0x0001, False, pid)  # PROCESS_TERMINATE
                if ph:
                    K.TerminateProcess(ph, 0)
                    K.CloseHandle(ph)
                    log("đã kết thúc process Glint (pid %s)" % pid)
        except Exception:
            log(traceback.format_exc())
    # Glint chết là phím tắt do nó giữ cũng được nhả: app đăng ký lại (nếu app mới là chủ phím)
    if _own_mode() == "app" and KEYS_OWNER == "app":
        t = threading.Timer(0.4, hotkey_apply)
        t.daemon = True  # đang thoát app thì không giữ process sống thêm
        t.start()


def stop_keeper():
    """Bảo keeper thoát qua IPC; chờ ngắn, không chết thì kết thúc theo PID đã lưu.
    Chỉ kết thúc cứng khi IPC gửi được: tránh trường hợp pid trong file cũ đã bị process khác dùng lại."""
    sent = ipc_send("keeper", {"cmd": "quit"})
    if not sent:
        return
    pid = int(proc_read_info("keeper").get("pid") or 0)
    if not pid:
        return
    end = time.time() + 1.5
    while time.time() < end and proc_pid_alive(pid):
        time.sleep(0.05)
    if proc_pid_alive(pid):
        try:
            ph = K.OpenProcess(0x0001, False, pid)  # PROCESS_TERMINATE
            if ph:
                K.TerminateProcess(ph, 0)
                K.CloseHandle(ph)
                log("đã kết thúc keeper (pid %s)" % pid)
        except Exception:
            log(traceback.format_exc())


def glint_running():
    if _mutex_exists("FocusWind_Glint"):
        return True
    return bool(_glint_pid) and time.time() - _glint_at < 15 and proc_pid_alive(_glint_pid)  # vừa mở, chưa kịp tạo mutex


def glint_sync(on=None):
    """Đảm bảo process Glint khớp trạng thái isl trong state.json (gọi ở app/keeper; process --glint tự bỏ qua)."""
    if GLINT_ONLY or _shutting_down:
        return  # đang thoát: watcher không được mở lại Glint sau khi đã đóng
    want = isl_on() if on is None else bool(on)
    if want is None:
        return  # không đọc được state.json: không bật cũng không tắt, lần kiểm tra sau (1,5 giây) sẽ xử lý
    try:
        if want and not glint_running():
            glint_spawn()
        elif not want and glint_running():
            glint_stop()
    except Exception:
        log(traceback.format_exc())


def open_app_to(action):
    """Phím cần giao diện được bấm lúc app đang đóng (Pomodoro/ghi chú/âm thanh): mở app và chạy luôn hành động."""
    try:
        subprocess.Popen(spawn_argv(["--open", action]), creationflags=0x08000000)
        log("mở app để chạy:", action)
    except Exception:
        log(traceback.format_exc())


def _reclaim_keys():
    """Process đang giữ phím tắt (keeper/app) vừa thoát: process này nhận lại phím."""
    global KEYS_OWNER, _hk_suspended
    if _hk_suspended and time.time() - _hk_susp_at > 30:
        # app đóng đột ngột lúc đang ghi phím mới: phím tắt bị gỡ mà không ai bật lại
        log("phím tắt bị gỡ quá 30 giây -> tự đăng ký lại")
        hk_suspend(False)
        return
    own = _own_mode()
    if KEYS_OWNER == own or own == "keeper":
        return
    if KEYS_OWNER == "keeper":
        gone = not _mutex_exists("FocusWind_Keeper")
    elif KEYS_OWNER == "app":
        gone = not proc_pid_alive(proc_read_info("app").get("pid"))
    else:
        gone = False
    if gone:
        KEYS_OWNER = own
        hotkey_apply()
        log("nhận lại phím tắt cho %s" % own)


# System tray: cửa sổ ẩn + icon nằm trên một luồng riêng có vòng lặp message của nó.
# Không tạo trên luồng gọi boot() vì pywebview chạy boot ở luồng phụ không bơm message -> icon bấm không ăn.
def _tray_create():
    """Tạo cửa sổ ẩn và icon khay hệ thống. Trả về hwnd (0 = lỗi)."""
    global _tray_hwnd, _tray_nid, _tray_icon, _tray_proc
    if _tray_hwnd:
        return _tray_hwnd
    if _shutting_down:
        return 0
    if _tray_proc is None:
        _tray_proc = WNDPROC(_tray_wndproc)
    wc = WNDCLASSW()
    wc.lpfnWndProc = _tray_proc
    wc.hInstance = K.GetModuleHandleW(None)
    wc.lpszClassName = "FocusWind_Tray"
    if not U.RegisterClassW(ctypes.byref(wc)) and ctypes.get_last_error() != 1410:  # 1410 = class đã đăng ký
        log("tray: RegisterClassW failed", ctypes.get_last_error())
        return 0
    # Cửa sổ thường nhưng không hiện: SetForegroundWindow mới có tác dụng để menu tự đóng khi bấm ra ngoài.
    hwnd = U.CreateWindowExW(0, "FocusWind_Tray", "FocusWind", 0, 0, 0, 0, 0, None, None, wc.hInstance, None)
    if not hwnd:
        log("tray: CreateWindowExW failed", ctypes.get_last_error())
        return 0
    _tray_hwnd = hwnd
    ico = str(ROOT / "icon.ico")
    _tray_icon = U.LoadImageW(None, ico, 1, 16, 16, 0x10)  # IMAGE_ICON | LR_LOADFROMFILE
    if not _tray_icon:
        log("tray: LoadImageW failed", ctypes.get_last_error())
    _tray_nid = NOTIFYICONDATAW()
    _tray_nid.cbSize = ctypes.sizeof(NOTIFYICONDATAW)
    _tray_nid.hWnd = hwnd
    _tray_nid.uID = 1
    _tray_nid.uFlags = NIF_MESSAGE | NIF_TIP | (NIF_ICON if _tray_icon else 0)
    _tray_nid.uCallbackMessage = WM_TRAY
    _tray_nid.hIcon = _tray_icon
    _tray_nid.szTip = "Focus Wind"
    if not SH.Shell_NotifyIconW(NIM_ADD, ctypes.byref(_tray_nid)):
        log("tray: Shell_NotifyIconW ADD failed", ctypes.get_last_error())
        _tray_hwnd = 0  # lần sau thử lại
        return 0
    return hwnd


def _tray_thread():
    """Luồng giữ cửa sổ khay: vừa nhận chuột/menu vừa bơm message cho Windows."""
    global _tray_started
    if not _tray_create():
        _tray_started = False
        return
    msg = wt.MSG()
    while U.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
        U.TranslateMessage(ctypes.byref(msg))
        U.DispatchMessageW(ctypes.byref(msg))


def _tray_start():
    global _tray_started
    if _tray_started:
        return
    _tray_started = True
    threading.Thread(target=_tray_thread, daemon=True).start()


def _tray_wndproc(hwnd, msg, wparam, lparam):
    if msg == WM_TRAY and lparam == WM_LBUTTONDBLCLK:
        _tray_show_main()
        return 0
    if msg == WM_TRAY and lparam in (WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU):
        _tray_show_menu()
        return 0
    return U.DefWindowProcW(hwnd, msg, wparam, lparam)


def _tray_show_menu():
    """Hiện menu chuột phải tại vị trí con trỏ."""
    hmenu = U.CreatePopupMenu()
    U.AppendMenuW(hmenu, MF_STRING, 1, "Mở Focus Wind")
    U.AppendMenuW(hmenu, MF_SEPARATOR, 0, None)
    U.AppendMenuW(hmenu, MF_STRING, 2, "Thoát hẳn")
    p = wt.POINT()
    U.GetCursorPos(ctypes.byref(p))
    U.SetForegroundWindow(_tray_hwnd)  # cần để menu không bị mất focus
    cmd = U.TrackPopupMenu(hmenu, TPM_RETURNCMD | TPM_NONOTIFY, p.x, p.y, 0, _tray_hwnd, None)
    U.DestroyMenu(hmenu)
    U.PostMessageW(_tray_hwnd, 0, 0, 0)  # WM_NULL: đóng menu đúng cách theo tài liệu Shell_NotifyIcon
    if cmd == 1:
        _tray_show_main()
    elif cmd == 2:
        _tray_quit_all()


def _tray_show_main():
    """Hiện lại cửa sổ chính, kể cả khi đang thu nhỏ hoặc ẩn xuống khay."""
    try:
        show_main_window()
    except Exception:
        log("tray: show main failed", traceback.format_exc())


def _tray_quit_all():
    """Menu khay 'Thoát hẳn': nhờ cửa sổ chính đóng như bấm X khi gk tắt."""
    global _quit_requested
    _quit_requested = True
    h = find("Focus Wind", 1)
    if h:
        U.PostMessageW(h, WM_CLOSE, 0, 0)  # để chính luồng giao diện chạy app_close, không gọi destroy từ luồng khay
    elif MAIN_WIN:
        try:
            MAIN_WIN.destroy()  # dự phòng: không tìm thấy cửa sổ theo tiêu đề
        except Exception:
            log("tray: quit failed", traceback.format_exc())


def _tray_remove():
    global _tray_nid, _tray_hwnd, _tray_icon
    hwnd = _tray_hwnd
    if _tray_nid and hwnd:
        _tray_nid.uFlags = 0
        SH.Shell_NotifyIconW(NIM_DELETE, ctypes.byref(_tray_nid))
    if _tray_icon:
        U.DestroyIcon(_tray_icon)
    _tray_nid = None
    _tray_icon = 0
    _tray_hwnd = 0
    if hwnd:
        U.PostMessageW(hwnd, WM_CLOSE, 0, 0)  # kết thúc vòng lặp của luồng khay


def _quit_all():
    """Dọn sạch trước khi process app thoát: chặn watcher, đóng keeper, đóng Glint, xoá icon khay."""
    global _shutting_down
    if _shutting_down:
        return
    _shutting_down = True
    log("thoát hẳn: dọn tiến trình")
    stop_keeper()   # trước Glint để keeper không kịp mở lại Glint
    glint_stop()
    _tray_remove()


def _state_sig():
    try:
        s = STATE.stat()
        return (s.st_mtime_ns, s.st_size)
    except Exception:
        return None


def watch_state():
    """keeper/glint: state.json đổi (app đổi phím tắt / bật tắt Glint) -> đăng ký lại phím + đồng bộ process Glint."""
    sig = _state_sig()
    app_on = proc_pid_alive(proc_read_info("app").get("pid"))
    while True:
        time.sleep(1.5)
        try:
            _reclaim_keys()
            ns = _state_sig()
            if ns != sig:
                sig = ns
                hotkey_apply()
                glint_sync()
            if GLINT_ONLY and KEYS_OWNER != "glint" and ISL_WEB is not None and isl_on() is False:
                log("--glint: Glint đã tắt trong state.json, tự đóng")  # app/keeper còn giữ phím nên không cần ở lại để nhận phím
                ISL_WEB.destroy()
                return
            on = proc_pid_alive(proc_read_info("app").get("pid"))
            if not GLINT_ONLY and app_on and not on and not read_state().get("gk", True):
                glint_stop()  # app vừa đóng và người dùng tắt "giữ Glint chạy sau khi đóng app"
            app_on = on
        except Exception:
            log(traceback.format_exc())


def watch_glint_ui():
    """App: isl đổi do phím tắt (keeper/glint) -> báo giao diện cập nhật công tắc Glint; kèm tự hồi phục process Glint."""
    last = None
    while not _shutting_down:
        time.sleep(1.5)
        try:
            _reclaim_keys()
            on = bool(state_flags().get("isl", False))
            if last is None:
                last = on
            elif on != last:
                last = on
                if MAIN_WIN:
                    MAIN_WIN.evaluate_js("window.setGlint&&window.setGlint(%s)" % ("true" if on else "false"))
            glint_sync()
        except Exception:
            log(traceback.format_exc())


def run_keeper():
    """--keeper: process siêu nhẹ chỉ giữ phím tắt toàn cục, KHÔNG nạp webview nên RAM rất thấp.
    Quản lý process Glint theo state.json (isl); nhạc/âm lượng chạy thẳng, phím cần app thì gửi IPC hoặc mở app."""
    global KEYS_OWNER, _keeper_mtx
    log("chế độ --keeper")
    _keeper_mtx = KM.CreateMutexW(None, False, "FocusWind_Keeper")
    if ctypes.get_last_error() == ERROR_EXISTS:
        log("keeper khác đang chạy, thoát")
        return
    KEYS_OWNER = "keeper"
    threading.Thread(target=serve_ipc, args=("keeper", keeper_cmd), daemon=True).start()
    glint_sync()  # Glint đang bật mà chưa có process thì mở luôn
    threading.Thread(target=watch_state, daemon=True).start()
    hotkey_worker()  # vòng lặp message ở luồng chính: vừa nhận phím tắt vừa giữ process sống


def dpi_scale(h=None):
    """Tỉ lệ logic -> pixel thật của cửa sổ (150% = 1.5). Có cửa sổ thì lấy đúng màn hình chứa nó."""
    try:
        if h:
            return U.GetDpiForWindow(h) / 96.0
    except Exception:
        pass
    try:
        return U.GetDpiForSystem() / 96.0
    except Exception:
        return 1.0


def harden(h):
    """Gỡ MỌI khung/viền/bóng mà Windows hoặc DWM tự thêm quanh cửa sổ (nguyên nhân lộ viền hình chữ nhật)."""
    # kiểu cửa sổ: bỏ caption, viền, thanh kéo, menu hệ thống, nút thu/phóng
    style(h, -16, clear=0x00C00000 | 0x00040000 | 0x00080000 | 0x00020000 | 0x00010000)
    # kiểu mở rộng: bỏ các viền 3D/khung; ẩn khỏi taskbar, không giành focus
    style(h, -20, clear=0x1 | 0x100 | 0x200 | 0x20000 | 0x40000, add=0x80 | 0x08000000)
    # class style: bỏ CS_DROPSHADOW (bóng đổ hình chữ nhật không theo hình viên thuốc)
    try:
        _scl(h, -26, _gcl(h, -26) & ~0x20000)
    except Exception:
        pass
    attempt(dwm, h, 2, 1)            # DWMNCRP_DISABLED: tắt vẽ khung/bóng non-client
    attempt(dwm, h, 3, 1)            # tắt hiệu ứng mở/đóng mặc định của DWM (mình tự làm hiệu ứng riêng)
    attempt(dwm, h, 33, 1)           # Win11: không bo góc kiểu Windows
    attempt(dwm, h, 34, 0xFFFFFFFE)  # Win11: không viền
    attempt(dwm, h, 35, 0xFFFFFFFE)  # Win11: không màu thanh tiêu đề
    attempt(dwm, h, 38, 1)           # Win11 22H2+: DWMSBT_NONE, không Mica/Acrylic phía sau
    # pywebview kéo khung kính vào trong cửa sổ để tạo bóng -> chính là viền hình chữ nhật; thu về 0
    attempt(DWM.DwmExtendFrameIntoClientArea, h, ctypes.byref(MARGINS(0, 0, 0, 0)))
    U.SetWindowPos(h, None, 0, 0, 0, 0, 0x1 | 0x2 | NOZORDER | NOACTIVATE | FRAMECHANGED)


def monitor_rect(x, y):
    """Vùng của màn hình chứa điểm (x, y); None nếu điểm nằm ngoài mọi màn hình."""
    hm = U.MonitorFromPoint(wt.POINT(int(x), int(y)), 0)
    if not hm:
        return None
    mi = MONITORINFO()
    mi.cbSize = ctypes.sizeof(mi)
    return mi.rcMonitor if U.GetMonitorInfoW(hm, ctypes.byref(mi)) else None


class LASTINPUTINFO(ctypes.Structure):
    _fields_ = [("cbSize", wt.UINT), ("dwTime", wt.DWORD)]


U.GetLastInputInfo.argtypes = [ctypes.POINTER(LASTINPUTINFO)]
K.GetTickCount.restype = wt.DWORD


def idle_seconds():
    """Số giây kể từ lần thao tác chuột/phím gần nhất (bất kỳ ứng dụng nào); 0 nếu không đọc được."""
    try:
        li = LASTINPUTINFO()
        li.cbSize = ctypes.sizeof(li)
        if not U.GetLastInputInfo(ctypes.byref(li)):
            return 0.0
        return ((K.GetTickCount() - li.dwTime) & 0xFFFFFFFF) / 1000.0
    except Exception:
        return 0.0


def spring(t):  # lò xo giảm chấn: rơi xuống, lố ~13% rồi nảy về chỗ cũ
    return 1 - math.exp(-6.5 * t) * math.cos(9.0 * t) if t < 1 else 1.0


def in_back(t):  # lùi nhẹ rồi bật lên
    return 2.7 * t ** 3 - 1.7 * t ** 2


def out_cubic(t):
    return 1 - (1 - t) ** 3


def in_quad(t):  # nhanh dần đều: trượt vào mép màn hình, không nảy
    return t * t


def io_smooth(t):
    return t * t * (3 - 2 * t)


def kf_at(kf, ms):
    """Nội suy keyframe [(ms, (w, T, h, rt, rb, e), easing), ...]: w = rộng thân, T = cách mép trên màn hình,
    h = cao, rt/rb = bo góc trên/dưới, e = bề rộng tai. easing của mốc sau áp cho đoạn dẫn tới mốc đó."""
    for i in range(1, len(kf)):
        if ms < kf[i][0]:
            a, b = kf[i - 1], kf[i]
            u = b[2]((ms - a[0]) / (b[0] - a[0]))
            return tuple(p + (q - p) * u for p, q in zip(a[1], b[1]))
    return kf[-1][1]


# Thoát mép trên (nhấp đúp): hiệu ứng số 2 "Thu rồi nở" (px logic, khớp file demo glint_dock_to_pill_effects.html)
# tai thỏ -> co về tab 144x12 (200ms) -> tụt xuống thành viên nhỏ 169x46 (140ms) -> nở thành viên thuốc đầy đủ (480ms)
EXIT_KF = [
    (0, (376, 0, 76, 0, 34, 18), lambda u: u),
    (200, (144, 0, 12, 0, 12, 0), io_smooth),
    (340, (169, 63, 46, 23, 23, 0), io_smooth),
    (820, (376, 48, 76, 34, 34, 0), out_cubic),
]
EXIT_DROP_MS = (200, 340)  # khoảng thời gian cửa sổ trượt xuống 48px (cùng lúc tab -> viên nhỏ)
EXIT_TEXT_MS = 520         # chữ bắt đầu hiện lại
# Ẩn Glint khi đang là tab nhỏ: tab co hẹp lại và chui lên mép trên (cùng nhịp với lúc Glint to thu vào khi ẩn)
TAB_EXIT_MS = 230
# Vào mép trên (nhấp đúp khi đang nổi): cũng "Thu rồi nở" nhưng chạy ngược: thu thành viên nhỏ tại chỗ, bay lên co về tab
# ở mép trên, rồi nở thành tai thỏ. Toạ độ (w, T, h, rt, rb, e) tính trong cửa sổ viên thuốc (T = cách mép trên cửa sổ).
ENTER_SHRINK_MS = 260                     # viên thuốc -> viên nhỏ 169x46, giữ nguyên tâm
ENTER_OPEN_MS = 150                       # tab -> tai thỏ đầy đủ
ENTER_TEXT_MS = 20                        # chữ hiện lại sau khi bắt đầu nở
ENTER_PILL = (376, 0, 76, 34, 34, 0)
ENTER_SMALL = (169, 15, 46, 23, 23, 0)
ENTER_TAB = (144, 0, 12, 0, 12, 0)
ENTER_DOCK = (376, 0, 76, 0, 34, 18)
TAB_EXIT_KF = [
    (0, (144, 0, 12, 0, 12, 0), lambda u: u),
    (TAB_EXIT_MS, (56, -12, 12, 0, 12, 0), in_quad),
]


def smoothstep(a, b, x):
    t = 0.0 if x <= a else 1.0 if x >= b else (x - a) / (b - a)
    return t * t * (3 - 2 * t)


ISL_W, ISL_H = 376, 76  # kích thước Glint (px logic). Nội dung cao ~46px, căn giữa theo chiều dọc nên dư mỗi bên ~15px. Muốn cao/thấp hơn: đổi ISL_H (68 = gọn nhất, 136 = bản cũ bị thừa). ISL_W phải khớp max-width của #isl trong index.html
ISL_R, ISL_EAR = 34, 18  # bo góc viên thuốc; bề rộng mỗi "tai" cong khi dí sát mép trên
PEEK_W, PEEK_H, PEEK_R = 144, 12, 12  # tab lúc thu gọn (px logic); PEEK_W/PEEK_H phải khớp #peek trong index.html
SB_W, SB_H, SB_R = 450, 584, 18  # kích thước chế độ Thanh bên (px logic, vừa lưới 6x7: 7*64 + 6*8 + đầu trang)
SB_PEEK_W, SB_PEEK_H, SB_PEEK_R = 8, 120, 4  # vạch mỏng mép phải lúc thu gọn
ISL_WEB = None  # cửa sổ Glint, để Python báo trạng thái peek/dock/pin cho giao diện
AH_DEBUG = False  # debug auto-hide: bật True thì tick() ghi trạng thái ra island.log mỗi 4 giây


class Island:
    """Cửa sổ viên thuốc: định hình, hiện/ẩn có hiệu ứng, kéo, nhớ vị trí."""

    def __init__(self):
        self.h, self.w, self.ht, self.vis, self.job = None, 0, 0, False, 0
        self.scale = 1.0
        self.style = "island"
        self.diagged = False  # đã ghi log chẩn đoán khung cửa sổ chưa
        self.dock, self._rd = False, None  # dock: đang dí sát mép trên (có tai); _rd: dạng đã dùng để cắt vùng gần nhất
        self.ended = 0     # mã lần kéo gần nhất mà giao diện báo đã nhả chuột
        self.collapsed = False  # đang thu gọn thành tab 144x12 ở mép trên
        self.pinned = False     # ghim: không tự thu gọn
        self.dragging = False   # đang kéo: tạm dừng mọi bộ đếm
        self.busy = False       # đang chạy animation thu gọn/mở
        self._morph = None      # 0..1 khi đang morph vùng cửa sổ; None = dùng hình mặc định
        self.dock_fx = False    # đang chạy hiệu ứng vào/ra mép trên: bỏ qua nhấp đúp và nút dính mép để không chồng hiệu ứng
        self._shape = None      # (rộng, T, cao, bo trên, bo dưới, tai) px thật khi đang chạy hiệu ứng riêng (thoát mép/ẩn tab)
        self._mgrow = False     # hướng morph: True = đang mở (tab -> pill), False = đang thu (pill -> tab)
        self._was_down = False
        self.out_since = None   # thời điểm chuột rời Glint (bắt đầu đếm tự thu gọn)
        self.hover_since = None # thời điểm chuột vào tab (để chờ 120ms)
        self.grace_until = 0.0  # không thu gọn ngay sau khi vừa mở
        self.preview_until = 0.0
        self._pv = None         # vị trí cũ khi xem thử (nếu Glint đang nổi, không gắn mép trên)
        self.lock = threading.RLock()
        self.file = DATA / "island.json"

    # ---------- hình dạng ----------
    def setup(self, scale=None):
        self.h = h = find("Glint")
        if not h:
            log("KHÔNG tìm thấy cửa sổ 'Glint'")
            return False
        U.ShowWindow(h, 0)  # ẩn trước khi gỡ viền để Windows dựng lại khung sạch
        harden(h)
        self.style = glint_style()
        bw, bh = (SB_W, SB_H) if self.style == "sidebar" else (ISL_W, ISL_H)
        try:
            s = float(scale or dpi_scale(h) or 1.0)
            self.scale = s
            U.SetWindowPos(h, None, 0, 0, round(bw * s), round(bh * s), NOMOVE | NOZORDER | NOACTIVATE)
        except Exception:
            log(traceback.format_exc())
        self.w = self.ht = 0
        self.fit()
        self.read_prefs()
        log("setup ok hwnd=%s size=%dx%d want=%dx%d style=%s" % (h, self.w, self.ht, bw, bh, self.style))
        return True

    def read_prefs(self):
        """Đọc ghim đã lưu. Ghim nằm cùng island.json để cửa sổ chính không ghi đè khi lưu state."""
        try:
            p = json.loads(self.file.read_text())
            self.pinned = bool(p.get("pin"))
        except Exception:
            pass

    def js(self, code):
        """Gọi JS trong cửa sổ Glint; lỗi (trang chưa load) thì bỏ qua, không làm hỏng luồng cửa sổ."""
        try:
            if ISL_WEB:
                ISL_WEB.evaluate_js(code)
        except Exception:
            pass

    def push_state(self, sw=False):
        """Đồng bộ trạng thái dock/pin/peek sang giao diện Glint (dùng khi Python đổi trạng thái).
        sw=True: vừa đổi kiểu Glint <-> Thanh bên và cửa sổ đã đổi cỡ xong -> giao diện phát hiệu ứng chuyển ngay lúc này."""
        try:
            self.js("window.glintCfg&&window.glintCfg(%s)" % json.dumps(
                {"pin": bool(self.pinned), "dock": bool(self.dock), "collapsed": bool(self.collapsed),
                 "gs": self.style, "sw": bool(sw), "gh": glint_prefs()}, ensure_ascii=False))
        except Exception:
            pass

    def rect(self):
        r = wt.RECT()
        U.GetWindowRect(self.h, ctypes.byref(r))
        return r

    def px(self, v):  # px logic -> px thật (theo DPI hiện tại)
        bh = SB_H if self.style == "sidebar" else ISL_H
        return round(v * self.ht / bh) if self.ht else round(v * self.scale)

    def region(self, w, ht):
        """Viên thuốc thường; hoặc dạng dí sát mép trên; hoặc chế độ Thanh bên mép phải."""
        if self.style == "sidebar":
            if self._morph is not None:
                return self.morph_region(w, ht, self._morph)
            if self.collapsed:
                pw, ph, pr = min(w, self.px(SB_PEEK_W)), min(ht, self.px(SB_PEEK_H)), max(1, self.px(SB_PEEK_R))
                y0 = (ht - ph) // 2
                return G.CreateRoundRectRgn(w - pw, y0, w + pr + 1, y0 + ph + 1, 2 * pr, 2 * pr)
            r = self.px(SB_R)
            return G.CreateRoundRectRgn(0, 0, w + r + 1, ht + 1, 2 * r, 2 * r)
        if self._shape is not None:
            return self.shape_region(w, ht, self._shape)
        if self._morph is not None:
            return self.morph_region(w, ht, self._morph)
        if not self.dock:
            r = self.px(ISL_R)
            return G.CreateRoundRectRgn(0, 0, w + 1, ht + 1, 2 * r, 2 * r)
        if self.collapsed:
            return self.peek_region(w, ht)
        r = self.px(ISL_R)
        e = self.px(ISL_EAR)
        rg = G.CreateRoundRectRgn(e, -r, w - e + 1, ht + 1, 2 * r, 2 * r)  # góc trên bo nằm ngoài cửa sổ nên không thấy
        self.add_ears(rg, w, e)
        return rg

    def add_ears(self, rg, w, e, left_x=None, right_x=None):
        """Gắn 2 tai lõm vào region. left_x/right_x là mép thân viên thuốc; mặc định sát mép cửa sổ."""
        lx = e if left_x is None else left_x
        rx = w - e if right_x is None else right_x
        for inner, side in ((lx, -1), (rx, 1)):  # tai = hình vuông e x e trừ hình tròn tâm ở mép ngoài
            outer = inner + side * e
            if side < 0:
                ear, hole = G.CreateRectRgn(outer, 0, inner, e), G.CreateEllipticRgn(outer - e, 0, outer + e, 2 * e)
            else:
                ear, hole = G.CreateRectRgn(inner, 0, outer, e), G.CreateEllipticRgn(outer - e, 0, outer + e, 2 * e)
            G.CombineRgn(ear, ear, hole, 4)  # RGN_DIFF
            G.CombineRgn(rg, rg, ear, 2)  # RGN_OR
            G.DeleteObject(hole)
            G.DeleteObject(ear)

    def peek_region(self, w, ht):
        """Tab nhỏ 144x12 ở giữa mép trên. Cửa sổ vẫn giữ nguyên kích thước nên WebView2 không phải reflow."""
        tw = min(w, self.px(PEEK_W))
        th = min(ht, self.px(PEEK_H))
        rr = max(1, self.px(PEEK_R))
        x0 = (w - tw) // 2
        return G.CreateRoundRectRgn(x0, -rr, x0 + tw + 1, th + 1, 2 * rr, 2 * rr)

    def shape_region(self, w, ht, s):
        """Hình tự do: thân rộng bw, cao h, đỉnh ở dòng T của cửa sổ, bo góc trên rt và dưới rb khác nhau, thêm tai e.
        Bo khác nhau = giao của 2 hình chữ nhật bo: một cái vuông phía trên (bo dưới), một cái vuông phía dưới (bo trên)."""
        bw, T, h, rt, rb, e = s
        bw, h, T = max(2, int(round(bw))), int(round(h)), int(round(T))
        if h < 2:
            return G.CreateRectRgn(0, 0, 0, 0)
        rt = max(1, min(int(round(rt)), h // 2, bw // 2))
        rb = max(1, min(int(round(rb)), h - rt, bw // 2))
        x0 = int(round((w - bw) / 2))
        x1 = x0 + bw
        rg = G.CreateRoundRectRgn(x0, T - rb, x1 + 1, T + h + 1, 2 * rb, 2 * rb)
        up = G.CreateRoundRectRgn(x0, T, x1 + 1, T + h + rt + 1, 2 * rt, 2 * rt)
        G.CombineRgn(rg, rg, up, 1)  # RGN_AND
        G.DeleteObject(up)
        ee = int(round(e))
        if ee > 1 and T <= 0:  # tai chỉ có khi thân dí sát mép trên cửa sổ
            self.add_ears(rg, w, ee, x0, x1)
        return rg

    def apply_shape(self, s):
        """Đặt region theo hình tự do s (None = trả về hình mặc định) rồi cắt luôn cửa sổ con."""
        r = self.rect()
        w, ht = r.right - r.left, r.bottom - r.top
        if w <= 0 or ht <= 0:
            return
        self.w, self.ht = w, ht
        self._shape = s
        rg = self.region(w, ht)
        if not U.SetWindowRgn(self.h, rg, True):
            G.DeleteObject(rg)
        attempt(self.clip_children)

    def morph_region(self, w, ht, t):
        """Nội suy tab <-> viên thuốc + tai (hoặc vạch mép phải <-> thanh bên)."""
        t = max(0.0, min(1.0, float(t)))
        if self.style == "sidebar":
            pw, ph = min(w, self.px(SB_PEEK_W)), min(ht, self.px(SB_PEEK_H))
            pr, br = max(1, self.px(SB_PEEK_R)), self.px(SB_R)
            u = smoothstep(0.0, 1.0, t)
            x0 = round((w - pw) * (1.0 - u))
            y0 = round(((ht - ph) // 2) * (1.0 - u))
            y1 = round(((ht + ph) // 2) + (ht - (ht + ph) // 2) * u)
            rr = round(pr + (br - pr) * u)
            return G.CreateRoundRectRgn(x0, y0, w + rr + 1, y1 + 1, 2 * rr, 2 * rr)
        if not self.dock:  # viên thuốc nổi: nở/thu từ giữa, rộng và cao cùng lúc (dùng cho hiện/ẩn)
            w2, h2 = round(w * (0.45 + 0.55 * t)), round(ht * (0.6 + 0.4 * t))
            x0, y0 = (w - w2) // 2, (ht - h2) // 2
            r = min(self.px(ISL_R), h2 // 2)
            return G.CreateRoundRectRgn(x0, y0, x0 + w2 + 1, y0 + h2 + 1, 2 * r, 2 * r)
        emax = self.px(ISL_EAR)
        pw = min(w, self.px(PEEK_W))
        ph = min(ht, self.px(PEEK_H))
        pr = max(1, self.px(PEEK_R))
        br = self.px(ISL_R)
        if self._mgrow:  # tab -> pill: đáy trượt xuống dẫn, xòe ngang theo sát sau — một nhịp dứt khoát
            u = smoothstep(0.3, 1.0, t)
            v = smoothstep(0.0, 0.8, t)
            e_ = smoothstep(0.75, 1.0, t)  # tai mọc sau cùng
        else:            # pill -> tab: nén ngang dẫn, đáy trượt lên theo sát sau (pha chồng nhau, không ngắt quãng)
            p = 1.0 - t
            u = 1.0 - smoothstep(0.0, 0.55, p)
            v = 1.0 - smoothstep(0.2, 1.0, p)
            e_ = 1.0 - smoothstep(0.0, 0.25, p)  # tai co ngay lúc bắt đầu nén
        x0 = round((w - pw) / 2 + (emax - (w - pw) / 2) * u)
        x1 = round((w + pw) / 2 + ((w - emax) - (w + pw) / 2) * u)
        h = round(ph + (ht - ph) * v)
        rr = round(pr + (br - pr) * v)
        rg = G.CreateRoundRectRgn(x0, -rr, x1 + 1, h + 1, 2 * rr, 2 * rr)
        if e_ > 0.02:
            e = round(emax * e_)
            if e > 1:
                self.add_ears(rg, w, e, x0, x1)
        return rg

    def fit(self, force=False):
        """Cắt cửa sổ theo hình dạng hiện tại; làm lại nếu kích thước hoặc dạng đổi (ví dụ chuyển sang màn hình khác DPI).
        force=True: áp lại dù không đổi (sau khi harden() dựng lại khung, hoặc sau khi cửa sổ đã hiện)."""
        r = self.rect()
        w, ht = r.right - r.left, r.bottom - r.top
        key = (w, ht, self.dock, self.collapsed, self.style)
        if (force or key != self._rd) and w > 0 and ht > 0:
            self.w, self.ht, self._rd = w, ht, key
            U.SetWindowRgn(self.h, self.region(w, ht), True)
            attempt(self.clip_children)

    def clip_children(self):
        """Win 11: Chromium của WebView2 nằm trong cửa sổ con và có thể vẽ đè ra ngoài vùng cắt của cửa sổ cha
        (lộ hình chữ nhật quanh viên thuốc) -> cắt luôn mọi cửa sổ con theo đúng hình viên thuốc, tính theo toạ độ riêng của chúng."""
        top, kids = self.rect(), []

        @WNDENUMPROC
        def cb(k, _):
            kids.append(k)
            return True

        U.EnumChildWindows(self.h, cb, 0)
        for k in kids:
            r = wt.RECT()
            if not U.GetWindowRect(k, ctypes.byref(r)):
                continue
            rg = self.region(self.w, self.ht)
            G.OffsetRgn(rg, top.left - r.left, top.top - r.top)
            if not U.SetWindowRgn(k, rg, True):
                G.DeleteObject(rg)  # lỗi thì hệ thống không nhận vùng, tự xoá để khỏi rò rỉ

    def diag(self):
        """Ghi island.log: khung cửa sổ so với khung DWM, kiểu cửa sổ, bản Windows - để dò nếu vẫn lộ khung chữ nhật."""
        r, f = self.rect(), wt.RECT()
        DWM.DwmGetWindowAttribute(self.h, 9, ctypes.byref(f), ctypes.sizeof(f))  # 9 = DWMWA_EXTENDED_FRAME_BOUNDS
        log("diag win=%s rect=%d,%d,%d,%d dwm=%d,%d,%d,%d style=%x ex=%x" % (
            sys.getwindowsversion().build, r.left, r.top, r.right, r.bottom, f.left, f.top, f.right, f.bottom,
            U.GetWindowLongW(self.h, -16) & 0xFFFFFFFF, U.GetWindowLongW(self.h, -20) & 0xFFFFFFFF))

    def set_dock(self, on, x=None, y=None, shape=None):
        """Đổi giữa viên thuốc thường và dạng dí sát mép trên (cửa sổ rộng thêm 2 tai; nội dung giữ nguyên chỗ vì được căn giữa).
        (x, y) = góc trên-trái của VIÊN THUỐC; bỏ trống = giữ chỗ cũ."""
        r, e = self.rect(), self.px(ISL_EAR)
        k = e if self.dock else 0
        pw = r.right - r.left - 2 * k
        x = r.left + k if x is None else x
        y = r.top if y is None else y
        self.dock = bool(on)
        self.collapsed = False  # đổi dạng luôn bắt đầu từ viên thuốc đầy đủ
        self._morph = None
        self._shape = shape  # shape != None: giữ hình đang chạy hiệu ứng qua lần đổi cỡ cửa sổ, không bị lóe hình đầy đủ
        if self.busy:  # đang morph dở: huỷ animation cũ để nó không vẽ đè lên dạng mới
            self.job += 1
        self.busy = False
        k = e if self.dock else 0
        U.SetWindowPos(self.h, wt.HWND(-1), int(x - k), int(y), int(pw + 2 * k), r.bottom - r.top, NOACTIVATE)
        self.fit()
        self.push_state()

    def dock_top(self):
        """Nhấp đúp: bay lên giữa mép trên của màn hình đang chứa Glint rồi dí sát, thêm 2 tai cong hai bên."""
        r, e = self.rect(), self.px(ISL_EAR)
        k = e if self.dock else 0
        pw = self.w - 2 * k
        m = monitor_rect(r.left + self.w // 2, r.top + self.ht // 2)
        left, top, right = (m.left, m.top, m.right) if m else (0, 0, U.GetSystemMetrics(0))
        x = left + (right - left - pw) // 2
        fx = fx_on()
        if fx:
            self.dock_fx = True
            try:
                self.enter_effect(x, top)  # hiệu ứng số 2 "Thu rồi nở" (chiều vào mép)
            except Exception:
                traceback.print_exc()
            finally:
                self.dock_fx = False
            if not self.dock:  # hiệu ứng lỗi giữa chừng: vẫn phải dính mép
                self.set_dock(True, x, top)
        else:
            self.glide(x - k, top)
            self.set_dock(True, x, top)
        self.collapsed = False
        self.out_since = None
        self.hover_since = None
        self.grace_until = time.time() + 1.2
        self.save_pos()
        if not fx:
            self.js("window.glintPop&&window.glintPop()")

    def enter_effect(self, x, top):
        """Viên thuốc nổi -> tai thỏ: (1) thu thành viên nhỏ tại chỗ, (2) viên nhỏ bay lên mép trên và co thành tab,
        (3) tab nở thành tai thỏ, chữ hiện sau khung. (1)(2) chạy trên cửa sổ viên thuốc (cửa sổ tự bay lên); đến mép mới đổi
        sang cửa sổ rộng 2 tai (giữ nguyên hình tab trong lúc đổi) rồi chạy (3)."""
        self.job += 1
        job = self.job
        self.busy = True
        self._busy_t = time.time()
        self.hover_since = None
        r = self.rect()
        x0, y0 = r.left, r.top
        sc = self.ht / ISL_H
        dist = math.hypot(x - x0, top - y0) / sc
        travel = min(380.0, max(100.0, 100.0 + 0.22 * max(0.0, dist - 63.0)))  # đi xa thì bay lâu hơn một chút, gần thì 100ms
        phys = lambda v: tuple(p * sc for p in v)
        self.js("window.glintOut&&window.glintOut(true)")  # chữ mờ đi, nút cũng ẩn

        def shrink(t):
            self.apply_shape(phys(kf_at([(0, ENTER_PILL, lambda u: u), (ENTER_SHRINK_MS, ENTER_SMALL, io_smooth)], t * ENTER_SHRINK_MS)))

        def fly(t):
            u = io_smooth(t)
            self.place(x0 + (x - x0) * u, y0 + (top - y0) * u)
            self.apply_shape(phys(tuple(p + (q - p) * u for p, q in zip(ENTER_SMALL, ENTER_TAB))))

        try:
            self.tween(ENTER_SHRINK_MS, shrink, job)
            if job != self.job:
                return
            self.tween(travel, fly, job)
            if job != self.job:
                return
            self.set_dock(True, x, top, shape=phys(ENTER_TAB))  # đổi sang cửa sổ có tai; vùng cắt vẫn là tab
            self.js("window.glintOut&&window.glintOut(true,1)")  # push_state vừa bỏ chế độ ẩn chữ: ẩn lại ngay (không transition) tới khi khung nở
            self.job += 1
            job = self.job
            self.busy = True
            self._busy_t = time.time()
            threading.Timer(ENTER_TEXT_MS / 1000.0, safe(lambda: job == self.job and self.js("window.glintOut&&window.glintOut(false)"))).start()
            self.tween(ENTER_OPEN_MS, lambda t: self.apply_shape(phys(tuple(
                p + (q - p) * out_cubic(t) for p, q in zip(ENTER_TAB, ENTER_DOCK)))), job)
        finally:
            self._shape = None
            if self.dock:
                self.fit(True)  # trả vùng cắt về hình tai thỏ chuẩn
            if job == self.job:
                self.busy = False

    def undock(self):
        """Nhấp đúp khi đang dí sát mép trên: thoát ra thành viên thuốc nổi, giữ nguyên vị trí ngang."""
        r, e = self.rect(), self.px(ISL_EAR)
        x = r.left + e  # góc trên-trái của VIÊN THUỐC (phần thân, không tính tai)
        m = monitor_rect(r.left + self.w // 2, r.top + self.ht // 2)
        top = m.top if m else 0
        y = top + self.px(48)  # nhích xuống dưới mép trên một đoạn để rõ ràng là đã thoát
        fx = fx_on()
        try:
            if fx:
                self.exit_effect(top)  # hiệu ứng số 2 "Thu rồi nở"; thân thuốc giữ nguyên chỗ theo ngang
            else:
                self.glide(x - e, y)
            self.set_dock(False, x, y)
        finally:
            self.dock_fx = False
        self.collapsed = False
        self.out_since = None
        self.hover_since = None
        self.grace_until = time.time() + 1.2
        self.save_pos()
        if not fx:
            self.js("window.glintPop&&window.glintPop()")

    def exit_effect(self, top):
        """Tai thỏ -> viên thuốc nổi: co về tab ở mép trên, tụt xuống thành viên nhỏ, rồi nở ra (chữ hiện sau khung).
        Cửa sổ giữ nguyên cỡ; chỉ đổi region, và trượt xuống 48px trong lúc tab -> viên nhỏ (viên nhỏ cao 46 nên vẫn lọt trong cửa sổ cao 76)."""
        self.job += 1
        job = self.job
        self.busy = True
        self.dock_fx = True
        self._busy_t = time.time()
        self.hover_since = None
        r = self.rect()
        wx = r.left
        sc = self.ht / ISL_H
        start = EXIT_DROP_MS[0] if self.collapsed else 0  # đang là tab nhỏ thì bỏ qua đoạn co về tab
        a, b = EXIT_DROP_MS
        cur = {"y": 0}
        self.js("window.glintOut&&window.glintOut(true);window.glintPeek&&window.glintPeek(false)")  # chữ mờ đi trước, không hiện dải tab (kể cả khi đang thu dở)
        threading.Timer(max(0.0, (a - start) / 1000.0), safe(lambda: job == self.job and self.js("window.glintDock&&window.glintDock(false)"))).start()
        threading.Timer((EXIT_TEXT_MS - start) / 1000.0, safe(lambda: job == self.job and self.js("window.glintOut&&window.glintOut(false)"))).start()

        def step(t):
            ms = start + (EXIT_KF[-1][0] - start) * t
            w, T, h, rt, rb, e = kf_at(EXIT_KF, ms)
            yo = 0.0 if ms <= a else (48.0 if ms >= b else 48.0 * io_smooth((ms - a) / (b - a)))
            ypx = int(round(yo * sc))
            if ypx != cur["y"]:
                cur["y"] = ypx
                self.place(wx, top + ypx)
            self.apply_shape((w * sc, T * sc - ypx, h * sc, rt * sc, rb * sc, e * sc))

        try:
            self.tween(EXIT_KF[-1][0] - start, step, job)
        finally:
            self._shape = None
            if job == self.job:
                self.busy = False

    def toggle_dock(self):
        """Nhấp đúp: đang dí mép trên thì thoát ra; đang nổi thì dí lên giữa mép trên."""
        if self.style == "sidebar" or not self.h or not self.vis or self.dragging or self.dock_fx:
            return
        if time.time() < self.grace_until:  # vừa mở/thu gọn xong: chờ ổn định, tránh nhấp đúp làm đổi trạng thái liên tục
            return
        if self.dock:
            self.undock()
        else:
            self.dock_top()

    # ---------- vị trí ----------
    def screen(self):  # toàn bộ vùng màn hình ảo (nhiều màn hình)
        return [U.GetSystemMetrics(i) for i in (76, 77, 78, 79)]

    def home(self):
        return (U.GetSystemMetrics(0) - self.w) // 2, max(12, int(self.ht * 0.3))

    def spot(self):
        """(x, y, dí sát?) của viên thuốc lần trước; chế độ Thanh bên luôn neo sát mép phải màn hình."""
        if self.style == "sidebar":
            m = monitor_rect(0, 0)
            if m:
                return m.right - self.w, m.top + (m.bottom - m.top - self.ht) // 2, True
            return U.GetSystemMetrics(0) - self.w, (U.GetSystemMetrics(1) - self.ht) // 2, True
        try:
            p = json.loads(self.file.read_text())
            self.pinned = bool(p.get("pin"))
            if p.get("v") == 2:  # file cũ (trước bản sửa) có thể đã bị ghi đè bằng vị trí Thanh bên -> bỏ qua một lần
                x, y = int(p["x"]), int(p["y"])
                if (x, y) != (0, 0) and monitor_rect(x + self.w // 2, y + self.ht // 2):
                    return x, y, bool(p.get("dock"))
        except Exception:
            pass
        return (*self.home(), False)

    def save_pos(self):
        try:
            if self.style == "sidebar":  # Thanh bên luôn neo mép phải: chỉ lưu ghim, KHÔNG đè vị trí của viên thuốc
                try:
                    p = json.loads(self.file.read_text())
                except Exception:
                    p = None
                if not isinstance(p, dict):
                    p = {"v": 2}
                p["pin"] = self.pinned
                self.file.write_text(json.dumps(p))
                return
            r = self.rect()
            k = self.px(ISL_EAR) if self.dock else 0
            self.file.write_text(json.dumps({"x": r.left + k, "y": r.top, "dock": self.dock, "pin": self.pinned, "v": 2}))
        except Exception:
            pass

    def place(self, x, y, flags=0):
        U.SetWindowPos(self.h, wt.HWND(-1), int(x), int(y), 0, 0, NOSIZE | NOACTIVATE | flags)

    def clamp(self, x, y, cx, cy):  # giữ nguyên viên thuốc trong màn hình đang chứa con trỏ
        m = monitor_rect(cx, cy)
        if m:
            l, t, r, b = m.left, m.top, m.right, m.bottom
        else:
            vx, vy, vw, vh = self.screen()
            l, t, r, b = vx, vy, vx + vw, vy + vh
        return min(max(x, l), r - self.w), min(max(y, t), b - self.ht)

    # ---------- hiệu ứng ----------
    def tween(self, ms, step, job):
        """Chạy step(t) với t: 0 -> 1 theo thời gian thật, nên mượt và nhanh như nhau trên mọi máy."""
        WINMM.timeBeginPeriod(1)  # đồng hồ 1ms chỉ trong lúc chạy hiệu ứng
        try:
            t0 = time.perf_counter()
            while job == self.job:
                t = (time.perf_counter() - t0) * 1000 / ms
                if t >= 1:
                    step(1.0)
                    break
                step(t)
                time.sleep(0.004)
        finally:
            WINMM.timeEndPeriod(1)

    def set_style(self, new_style):
        """Chuyển đổi giữa Viên thuốc (island) và Thanh bên Widget (sidebar)."""
        with self.lock:
            if new_style == self.style or not self.h:
                return
            if self.vis and self.style == "island":
                self.save_pos()  # nhớ chỗ viên thuốc đang đứng để quay lại đúng chỗ khi đổi về
            if self.vis and fx_on():  # kiểu cũ mờ dần + thu nhỏ trước, rồi mới đổi cỡ/vị trí cửa sổ (không bị giật cái "bụp")
                self.js("window.glintSwOut&&window.glintSwOut()")
                time.sleep(0.2)
            self.job += 1
            self.style = new_style
            self.collapsed = False
            self._morph = None
            self._shape = None
            self.busy = False
            self.dragging = False
            self.out_since = None
            self.hover_since = None
            bw, bh = (SB_W, SB_H) if new_style == "sidebar" else (ISL_W, ISL_H)
            s = float(dpi_scale(self.h) or self.scale or 1.0)
            self.scale = s
            rw, rh = round(bw * s), round(bh * s)
            self.w, self.ht = rw, rh
            if new_style == "sidebar":
                self.dock = True
                x, y, _ = self.spot()
                U.SetWindowPos(self.h, wt.HWND(-1), int(x), int(y), rw, rh, NOACTIVATE)
            else:
                x, y, dk = self.spot()
                self.dock = bool(dk)
                e = self.px(ISL_EAR) if self.dock else 0
                U.SetWindowPos(self.h, wt.HWND(-1), int(x - e), int(y), int(rw + 2 * e), rh, NOACTIVATE)
            self.fit(True)
            self.grace_until = time.time() + 1.2
            self.push_state(True)

    def show(self):
        with self.lock:
            if self.vis or not self.h:
                return
            self.job += 1
            job = self.job
            st = glint_style()
            if st != self.style:
                self.style = st
                bw, bh = (SB_W, SB_H) if st == "sidebar" else (ISL_W, ISL_H)
                s = float(dpi_scale(self.h) or self.scale or 1.0)
                self.scale = s
                U.SetWindowPos(self.h, None, 0, 0, round(bw * s), round(bh * s), NOMOVE | NOZORDER | NOACTIVATE)
            self.collapsed = False
            self._morph = None
            self._shape = None
            self.busy = False
            self.dragging = False
            self.out_since = None
            self.hover_since = None
            self.preview_until = 0.0
            self._pv = None
            harden(self.h)
            self.fit(True)  # harden() làm Windows dựng lại khung -> áp lại vùng cắt viên thuốc
            x, y, dk = self.spot()
            if self.style == "sidebar":
                self.dock = True
                self.place(x, y)
                self.fit(True)
            else:
                self.set_dock(dk, x, y)  # đang ẩn nên đổi dạng/chỗ không bị nhấp nháy
            r = self.rect()
            x, y = r.left, r.top
            if fx_on():  # nở ra từ viên nhỏ ngay tại chỗ, khung nở trước, chữ hiện sau ~120ms (cùng kiểu mở tab thu gọn)
                self._mgrow = True
                self.apply_morph(0.0)
                self.js("window.glintOut&&window.glintOut(true,1)")  # giấu chữ ngay, không hiện dải tab trước khi Glint nở
                self.place(x, y, SHOW)
                self.apply_morph(0.0)  # Win 11 có thể bỏ qua vùng cắt đặt lúc còn ẩn
                time.sleep(0.04)  # để WebView2 kịp vẽ
                threading.Timer(0.12, safe(lambda: job == self.job and self.js("window.glintOut&&window.glintOut(false)"))).start()
                self.tween(420, lambda t: self.apply_morph(out_cubic(t)), job)
                if job == self.job:
                    self._morph = None
            self.place(x, y, SHOW)
            self.fit(True)  # Win 11 có thể bỏ qua vùng cắt đặt lúc cửa sổ còn ẩn -> áp lại khi đã hiện
            self.vis = True
            self.grace_until = time.time() + 1.2
            self.push_state()
            mem_target(ISL_WEB, False)  # Glint hiện lại: trả mức bộ nhớ bình thường (không đổi giao diện)
            log("show tại", x, y)
            if not self.diagged:
                self.diagged = True
                attempt(self.diag)
            threading.Timer(0.6, safe(lambda: self.vis and self.fit(True))).start()  # WebView2 đổi cỡ cửa sổ con chậm hơn một nhịp

    def hide(self, fast=False):
        with self.lock:
            if not self.vis:
                return
            self.job += 1
            job = self.job
            self.save_pos()
            r = self.rect()
            if not fast and fx_on() and not self.collapsed:  # thu về viên nhỏ, chữ mờ đi trước
                self._mgrow = False
                self.js("window.glintOut&&window.glintOut()")  # chữ mờ đi, không hiện dải tab lúc ẩn
                self.tween(240, lambda t: self.apply_morph(1.0 - in_quad(t)), job)
            elif not fast and fx_on() and self.dock and self.collapsed:  # đang là tab nhỏ: tab co hẹp lại rồi chui lên mép trên
                self.js("window.glintOut&&window.glintOut(true);window.glintPeek&&window.glintPeek(false)")
                sc = self.ht / ISL_H
                self.tween(TAB_EXIT_MS, lambda t: self.apply_shape(tuple(
                    v * sc for v in kf_at(TAB_EXIT_KF, t * TAB_EXIT_MS))), job)
            U.ShowWindow(self.h, 0)
            self.vis = False
            self.collapsed = False
            self._morph = None
            self._shape = None
            self.busy = False
            self.dragging = False
            self.out_since = None
            self.hover_since = None
            self._pv = None
            self.push_state()
            mem_target(ISL_WEB, True)  # Glint ẩn: cho WebView2 hạ mức bộ nhớ

    def glide(self, x1, y1):
        self.job += 1
        job = self.job
        r = self.rect()
        x0, y0 = r.left, r.top
        if fx_on():
            self.tween(450, lambda t: self.place(x0 + (x1 - x0) * out_cubic(t), y0 + (y1 - y0) * out_cubic(t)), job)
        self.place(x1, y1)

    # ---------- thu gọn / mở lại ----------
    def apply_morph(self, t):
        """Đặt region theo t (0..1) và cắt luôn cửa sổ con. Không đổi kích thước cửa sổ."""
        r = self.rect()
        w, ht = r.right - r.left, r.bottom - r.top
        if w <= 0 or ht <= 0:
            return
        self.w, self.ht = w, ht
        self._morph = t
        rg = self.region(w, ht)
        if not U.SetWindowRgn(self.h, rg, True):
            G.DeleteObject(rg)
        attempt(self.clip_children)

    def collapse(self, fast=False):
        """Thu về tab 144x12. Vẫn để cửa sổ hiện (không ShowWindow(0)) để còn nhận hover."""
        with self.lock:
            if not self.vis or not self.dock or self.collapsed or self.pinned or self.busy or not self.h:
                return
            cfg = glint_prefs()
            if not cfg["on"] or cfg["delay"] <= 0:
                return
            self.job += 1
            job = self.job
            self.busy = True
            self._busy_t = time.time()
            self.hover_since = None
            self.js("window.glintPeek&&window.glintPeek(true)")
            try:
                if fast or not fx_on():
                    self.collapsed = True
                    self._morph = None
                    self.fit(True)
                else:
                    self._mgrow = False
                    self.tween(260, lambda t: self.apply_morph(1.0 - t * t), job)  # tăng dần: bị hút vào mép
                    if job == self.job:
                        self.collapsed = True
                        self._morph = None
                        self.fit(True)
            finally:
                if job == self.job:
                    self.busy = False

    def reveal(self, fast=False):
        """Mở tab thành viên thuốc + tai thỏ."""
        with self.lock:
            if not self.vis or not self.dock or not self.collapsed or self.busy or not self.h:
                return
            self.job += 1
            job = self.job
            self.busy = True
            self._busy_t = time.time()
            self.collapsed = False
            self.hover_since = None
            self.js("window.glintPeek&&window.glintPeek(false)")
            try:
                if fast or not fx_on():
                    self._morph = None
                    self.fit(True)
                else:
                    self._mgrow = True
                    self.tween(280, lambda t: self.apply_morph(1.0 - (1.0 - t) ** 2), job)  # nhả ra nhanh, chậm dần
                    if job == self.job:
                        self._morph = None
                        self.fit(True)
                if job == self.job:
                    self.out_since = None
                    self.grace_until = time.time() + 1.0
            finally:
                if job == self.job:
                    self.busy = False

    def preview(self):
        """Nút 'Thử' trong Cài đặt: mở Glint vài giây rồi trả về trạng thái tự thu gọn."""
        if not self.vis:
            self.show()
        if not self.dock:
            r = self.rect()
            self._pv = (r.left, r.top)
            self.dock_top()
        elif self.collapsed:
            self.reveal()
        self.preview_until = time.time() + 3.0
        self.out_since = None
        threading.Timer(3.2, safe(self.preview_end)).start()

    def preview_end(self):
        """Kết thúc xem thử: thu gọn; nếu lúc đầu Glint đang nổi thì trả về đúng chỗ cũ."""
        if self.pinned:
            self._pv = None
            return
        self.collapse()
        p, self._pv = self._pv, None
        if p and self.vis:
            self.set_dock(False, p[0], p[1])
            self.grace_until = time.time() + 1.2
            self.save_pos()

    def set_pin(self, on):
        self.pinned = bool(on)
        if self.vis:
            self.save_pos()
        self.push_state()
        if self.pinned:
            self.reveal()
        else:
            self.out_since = time.time()
            self.grace_until = time.time() + 1.0

    def hit(self, x, y):
        """Chuột có đang nằm trên phần nhìn thấy của Glint? (tab khi thu gọn, thân khi mở)"""
        r = self.rect()
        if self.style == "sidebar":
            if self.collapsed:
                tw, th = self.px(SB_PEEK_W) + self.px(10), self.px(SB_PEEK_H) + self.px(16)
                y0 = (r.top + r.bottom - th) // 2
                return r.right - tw <= x <= r.right + 4 and y0 <= y < y0 + th
            return r.left <= x <= r.right + 4 and r.top <= y < r.bottom
        if self.collapsed:
            tw, th = self.px(PEEK_W), self.px(PEEK_H)
            x0 = (r.left + r.right - tw) // 2
            return x0 <= x < x0 + tw and r.top <= y < r.top + th
        if self.dock:
            e = self.px(ISL_EAR)
            return r.left + e <= x < r.right - e and r.top <= y < r.bottom
        return r.left <= x < r.right and r.top <= y < r.bottom

    def _dbg(self, cfg=None):
        """Debug auto-hide: mỗi 4 giây ghi 1 dòng island.log với đủ mọi cờ của tick() (tắt bằng AH_DEBUG=False)."""
        now = time.time()
        if now - getattr(self, "_dbg_t", 0.0) < 4.0:
            return
        self._dbg_t = now
        pt = wt.POINT()
        U.GetCursorPos(ctypes.byref(pt))
        r = self.rect()
        log("tick vis=%s busy=%s drag=%s dock=%s col=%s pin=%s on=%s delay=%s open=%s out=%s grace=%+.1f pv=%.1f cur=%d,%d hit=%s rect=%d,%d,%d,%d" % (
            self.vis, self.busy, self.dragging, self.dock, self.collapsed, self.pinned,
            cfg["on"] if cfg else "-", cfg["delay"] if cfg else "-",
            cfg["open"] if cfg else "-",
            "-" if self.out_since is None else round(now - self.out_since, 1),
            self.grace_until - now, self.preview_until - now, pt.x, pt.y, self.hit(pt.x, pt.y),
            r.left, r.top, r.right, r.bottom))

    def tick(self):
        """Một nhịp của bộ đếm: hover tab để mở, rời chuột để thu gọn. Chạy ở luồng nền."""
        if AH_DEBUG:
            self._dbg()
        if not self.h or not self.vis:
            self.out_since = None
            self.hover_since = None
            self._was_down = False
            return
        st = glint_style()
        if st != self.style:
            self.set_style(st)
            return
        now = time.time()
        if self.dragging or self.busy:
            # chốt chặn: mất lệnh nhả chuột hoặc hiệu ứng bị huỷ nửa chừng có thể kẹt cờ vĩnh viễn,
            # khiến tick() im lặng không bao giờ thu gọn -> tự nhả cờ nếu chúng kẹt quá lâu
            if self.dragging and now - getattr(self, "_drag_t", now) > 30:
                log("tick: cờ dragging kẹt quá 30s -> tự nhả")
                self.dragging = False
            if self.busy and now - getattr(self, "_busy_t", now) > 30:
                log("tick: cờ busy kẹt quá 30s -> tự nhả")
                self.busy = False
            if self.dragging or self.busy:
                return
        cfg = glint_prefs()
        if not self.dock:
            if self.collapsed:
                self.reveal(fast=True)
            return
        if self.collapsed:
            if not cfg["on"] or cfg["delay"] <= 0 or self.pinned:
                self.reveal()
                return
            pt = wt.POINT()
            U.GetCursorPos(ctypes.byref(pt))
            inside = self.hit(pt.x, pt.y)
            down = bool(U.GetAsyncKeyState(0x01) & 0x8000)
            click = down and not self._was_down
            self._was_down = down
            if inside and (click or cfg["open"] != "click"):
                if click:
                    self.reveal()
                else:
                    now = time.time()
                    if self.hover_since is None:
                        self.hover_since = now
                    elif now - self.hover_since >= 0.12:
                        self.reveal()
            else:
                self.hover_since = None
            return
        # đang mở: chỉ thu gọn khi chuột ở ngoài, không ghim và đã hết thời gian chờ
        if not cfg["on"] or cfg["delay"] <= 0 or self.pinned:
            self.out_since = None
            return
        pt = wt.POINT()
        U.GetCursorPos(ctypes.byref(pt))
        now = time.time()
        # chỉ thu gọn khi chuột rời Glint VÀ người dùng đã ngừng thao tác (chuột/phím/phím tắt) đủ lâu
        if self.hit(pt.x, pt.y) or idle_seconds() < cfg["delay"]:
            self.out_since = None
            return
        if now < self.grace_until or now < self.preview_until:
            return
        self.collapse()

    # ---------- kéo thả ----------
    def drag_start(self, seq=0):
        """Bắt đầu kéo: một luồng bám theo con trỏ chuột (êm, có độ trôi) cho tới khi giao diện báo đã nhả chuột."""
        if self.style == "sidebar":
            return
        seq = int(seq or 0)
        if not self.h or not self.vis or seq <= self.ended:  # lệnh nhả chuột đến trước lệnh bắt đầu (nhấp rất nhanh)
            return
        if self.collapsed:  # tab nhỏ: cú kéo đầu tiên chỉ để mở, không kéo tab đi
            self.reveal()
            return
        self.dragging = True
        self._drag_t = time.time()
        self.out_since = None
        self.hover_since = None
        self.preview_until = 0.0
        self.job += 1
        pt = wt.POINT()
        U.GetCursorPos(ctypes.byref(pt))
        r = self.rect()
        threading.Thread(target=safe(self._follow), args=(self.job, seq, pt.x, pt.y, r.left, r.top), daemon=True).start()

    def drag_end(self, seq=0):
        self.ended = max(self.ended, int(seq or 0))
        self.dragging = False
        self.out_since = None

    def _follow(self, job, seq, sx, sy, ox, oy):
        # Không phụ thuộc hoàn toàn vào GetAsyncKeyState: khi một cửa sổ chạy quyền admin (Task Manager, PowerShell admin)
        # đang ở trên cùng, Windows (UIPI) báo "không nhấn" cho app thường, nên chỉ dùng nó khi đọc được lúc bắt đầu kéo.
        cx, cy = float(ox), float(oy)
        pt = wt.POINT()
        t0 = last = time.perf_counter()
        # Nếu lúc bắt đầu kéo mà đọc được nút chuột (nút đang nhấn thật) thì dùng luôn để biết khi nào nhả,
        # phòng khi giao diện làm rơi mất sự kiện nhả chuột (nguyên nhân Glint tự bám theo chuột). Nếu đọc không được (UIPI) thì bỏ qua.
        seen = bool(U.GetAsyncKeyState(0x01) & 0x8000)
        up_since = 0.0
        WINMM.timeBeginPeriod(1)
        try:
            while job == self.job:
                now = time.perf_counter()
                if seen:
                    if U.GetAsyncKeyState(0x01) & 0x8000:
                        up_since = 0.0
                    elif not up_since:
                        up_since = now
                released = bool(seen and up_since and now - up_since > 0.15)
                held = self.ended < seq and not released and now - t0 < 20  # 20 giây: chốt chặn nếu mất lệnh nhả chuột
                U.GetCursorPos(ctypes.byref(pt))
                tx, ty = self.clamp(ox + pt.x - sx, oy + pt.y - sy, pt.x, pt.y)
                if self.dock:  # tai thỏ: chỉ trượt ngang dọc mép trên (sang màn hình khác thì theo mép trên màn hình đó)
                    m = monitor_rect(pt.x, pt.y)
                    ty = m.top if m else oy
                now = time.perf_counter()
                k = 1 - math.exp(-(now - last) * 26)  # độ trôi: cửa sổ đuổi theo chuột chứ không giật
                last = now
                cx, cy = cx + (tx - cx) * k, cy + (ty - cy) * k
                self.place(round(cx), round(cy))
                if not held and abs(tx - cx) < 0.6 and abs(ty - cy) < 0.6:
                    break
                time.sleep(0.005)
        finally:
            WINMM.timeEndPeriod(1)
        if job == self.job:
            self.dragging = False  # luồng bám đã kết thúc: nhả dù giao diện có gửi lệnh nhả hay không
            self.place(round(cx), round(cy))
            self.fit()
            self.save_pos()

ISL = Island()


SITES = ("YouTube Music", "YouTube", "SoundCloud", "Spotify", "Zing MP3", "NhacCuaTui", "Apple Music", "Deezer", "TikTok", "Facebook")
APPS = (("spotify", "Spotify"), ("brave", "Brave"), ("chrome", "Chrome"), ("msedge", "Edge"), ("edge", "Edge"),
        ("firefox", "Firefox"), ("opera", "Opera"), ("vivaldi", "Vivaldi"), ("coccoc", "Cốc Cốc"),
        ("applemusic", "Apple Music"), ("zune", "Media Player"), ("vlc", "VLC"))
BROWSERS = {"Brave", "Chrome", "Edge", "Firefox", "Opera", "Vivaldi", "Cốc Cốc"}
site_cache = {}
site_miss = {}  # tiêu đề -> thời điểm được dò lại (dò không ra thì nghỉ 10 giây)


def window_titles():
    out = []

    @WNDENUMPROC
    def cb(h, _):
        n = U.GetWindowTextLengthW(h) if U.IsWindowVisible(h) else 0
        if n:
            buf = ctypes.create_unicode_buffer(n + 1)
            U.GetWindowTextW(h, buf, n + 1)
            out.append(buf.value)
        return True

    U.EnumWindows(cb, 0)
    return out


def norm(t):
    return unicodedata.normalize("NFC", t or "").lower()


def media_source(aumid, title):
    """Đoán nơi đang phát: Spotify, YouTube, SoundCloud... (trình duyệt không cho biết trang, nên dò tiêu đề cửa sổ)."""
    a = norm(aumid)
    app = next((n for k, n in APPS if k in a), None) or (aumid or "").split("!")[-1].replace(".exe", "").strip() or None
    if app not in BROWSERS or not title:
        return app
    if title in site_cache:
        return site_cache[title]
    if site_miss.get(title, 0) > time.time():
        return app
    key = norm(title)[:30]
    for t in window_titles():
        t = norm(t)
        if key in t:  # cửa sổ có tab đang phát nhạc
            for site in SITES:
                if site.lower() in t:
                    if len(site_cache) > 50:
                        site_cache.clear()
                    site_cache[title] = site  # nhớ lại, để chuyển sang tab khác vẫn đúng
                    return site
    if len(site_miss) > 50:
        site_miss.clear()
    site_miss[title] = time.time() + 10
    return app  # chưa chắc là trang nào thì hiện tên trình duyệt


def is_own(aumid):
    """Phiên media của chính Focus Wind (WebView2 / python) - không tính là 'nhạc đang phát'."""
    a = norm(aumid)
    return bool(a) and ("webview2" in a or "rwindui" in a or "focuswind" in a or "focus wind" in a
                        or Path(sys.executable).stem.lower() in a)


def pick_session(mgr):
    cur = mgr.get_current_session()
    if cur and not is_own(cur.source_app_user_model_id):
        return cur
    try:
        others = [x for x in mgr.get_sessions() if not is_own(x.source_app_user_model_id)]
    except Exception:
        return None
    for x in others:
        try:
            if int(x.get_playback_info().playback_status) == 4:
                return x
        except Exception:
            pass
    return others[0] if others else None


def now_playing():
    """Đọc bài đang phát từ Windows (Spotify, SoundCloud/YouTube trên trình duyệt...)."""
    try:
        from winrt.windows.media.control import (
            GlobalSystemMediaTransportControlsSessionManager as Manager,
        )

        async def go():
            session = pick_session(await Manager.request_async())
            if not session:
                return None
            info = await session.try_get_media_properties_async()
            playing = int(session.get_playback_info().playback_status) == 4
            try:
                src = media_source(session.source_app_user_model_id, info.title)
            except Exception:
                log(traceback.format_exc())
                src = None
            return {"title": info.title, "artist": info.artist, "playing": playing, "src": src}

        return asyncio.run(go())
    except Exception:
        return None


def media_control(name):
    """Điều khiển trình phát qua Windows Media Session. Không giả lập phím media nên Windows không bật khung âm lượng."""
    try:
        from winrt.windows.media.control import (
            GlobalSystemMediaTransportControlsSessionManager as Manager,
        )

        async def go():
            s = pick_session(await Manager.request_async())
            if not s:
                return False
            fn = {"prev": s.try_skip_previous_async, "next": s.try_skip_next_async, "play": s.try_toggle_play_pause_async}[name]
            return bool(await fn())

        return asyncio.run(go())
    except Exception:
        log(traceback.format_exc())
        return False


TOAST_PS = r"""
$ErrorActionPreference='Stop'
[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom.XmlDocument,ContentType=WindowsRuntime]
$x=New-Object Windows.Data.Xml.Dom.XmlDocument
$x.LoadXml('<toast><visual><binding template="ToastGeneric"><text></text><text></text></binding></visual><audio silent="true"/></toast>')
$t=$x.GetElementsByTagName('text')
[void]$t.Item(0).AppendChild($x.CreateTextNode($env:RW_T))
[void]$t.Item(1).AppendChild($x.CreateTextNode($env:RW_B))
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Focus Wind').Show([Windows.UI.Notifications.ToastNotification]::new($x))
"""
aumid_ready = False


def toast(title, body):
    """Thông báo Windows qua PowerShell + WinRT (có sẵn trong Windows, không cần cài thêm thư viện)."""
    global aumid_ready
    if not aumid_ready:  # đăng ký tên "Focus Wind" cho thông báo (chỉ ghi vào HKCU, không cần quyền admin)
        import winreg
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, r"Software\Classes\AppUserModelId\Focus Wind") as k:
            winreg.SetValueEx(k, "DisplayName", 0, winreg.REG_SZ, "Focus Wind")
        aumid_ready = True
    exe = os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
    cmd = base64.b64encode(TOAST_PS.encode("utf-16-le")).decode()
    r = subprocess.run([exe, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", cmd],
                       env=dict(os.environ, RW_T=str(title), RW_B=str(body)), stdin=subprocess.DEVNULL,
                       capture_output=True, text=True, timeout=30, creationflags=0x08000000)
    log("toast rc=%s %s" % (r.returncode, (r.stderr or "").strip()[:300]))


# --- Tự dò và cập nhật phiên bản (đọc latest.json ở UPDATE_URL trong version.py) ---
UPD_PREF = DATA / "update.json"  # {"auto": true/false}: bật = báo mọi bản mới; tắt = chỉ báo bản lớn (2.0, 3.0...)
_upd = None  # thông tin bản mới đang chờ người dùng quyết định

# Chạy trong cửa sổ chính: bản lớn = hộp thoại giữa màn hình, bản nhỏ = thẻ nhỏ ở góc phải dưới. Chữ chèn bằng textContent nên an toàn.
UPD_JS = r"""(function(i){
var o=document.getElementById('fw-upd');if(o)o.remove();
if(!document.getElementById('fw-upd-css')){
var s=document.createElement('style');s.id='fw-upd-css';
s.textContent='#fw-upd{position:fixed;z-index:2147483647;font:14px/1.55 "Segoe UI",sans-serif;color:#fff;animation:fwIn .2s ease both}'+
'#fw-upd.major{inset:0;display:flex;align-items:center;justify-content:center;background:rgba(5,7,11,.58);backdrop-filter:blur(6px)}'+
'#fw-upd.minor{right:18px;bottom:18px}'+
'#fw-upd .c{width:min(400px,90vw);border:1px solid rgba(255,255,255,.1);border-radius:16px;padding:20px 22px;box-sizing:border-box;'+
'background:linear-gradient(165deg,#2c3342,#1a1e26 72%);box-shadow:0 26px 70px rgba(0,0,0,.6),inset 0 1px 0 rgba(255,255,255,.07);'+
'animation:fwPop .34s cubic-bezier(.2,.9,.3,1.2) both}'+
'#fw-upd .tag{display:inline-flex;align-items:center;gap:6px;font-size:11px;font-weight:600;letter-spacing:.1em;text-transform:uppercase;color:#4cc2ff}'+
'#fw-upd .tag:before{content:"";width:7px;height:7px;border-radius:50%;background:#4cc2ff;box-shadow:0 0 10px #4cc2ff}'+
'#fw-upd .t{margin:6px 0 0;font-size:20px;font-weight:600;letter-spacing:-.01em}'+
'#fw-upd .n{margin:14px 0 0;padding:10px 12px;max-height:38vh;overflow:auto;white-space:pre-wrap;font-size:13px;color:rgba(255,255,255,.72);'+
'background:rgba(255,255,255,.04);border-radius:10px}'+
'#fw-upd .m{margin-top:10px;font-size:13px;color:#ff8a8a;display:none}'+
'#fw-upd .r{display:flex;gap:8px;justify-content:flex-end;margin-top:16px}'+
'#fw-upd button{border:0;border-radius:10px;padding:9px 16px;font:600 13px "Segoe UI",sans-serif;cursor:pointer;transition:transform .12s,filter .12s}'+
'#fw-upd button:hover{transform:translateY(-1px);filter:brightness(1.12)}'+
'#fw-upd button:active{transform:translateY(0) scale(.97)}'+
'#fw-upd .later{background:rgba(255,255,255,.08);color:#fff}'+
'#fw-upd .go{background:#4cc2ff;color:#08131b}'+
'#fw-upd .go:disabled{opacity:.6;cursor:default;transform:none}'+
'#fw-upd.out{animation:fwFadeOut .22s ease forwards}'+
'#fw-upd.out .c{animation:fwOut .22s ease forwards}'+
'@keyframes fwIn{from{opacity:0}to{opacity:1}}'+
'@keyframes fwPop{from{opacity:0;transform:translateY(14px) scale(.96)}to{opacity:1;transform:none}}'+
'@keyframes fwOut{to{opacity:0;transform:translateX(36px) scale(.98)}}'+
'@keyframes fwFadeOut{to{opacity:0}}'+
'@media (prefers-reduced-motion:reduce){#fw-upd,#fw-upd .c,#fw-upd.out,#fw-upd.out .c{animation:none}}';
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
var closed=false;
function close(){if(closed)return;closed=true;document.removeEventListener('keydown',esc);d.classList.add('out');setTimeout(function(){d.remove()},240)}
function esc(e){if(e.key==='Escape')close()}
later.onclick=close;
document.addEventListener('keydown',esc);
if(i.major)d.onclick=function(e){if(e.target===d)close()};
go.onclick=function(){go.disabled=true;go.textContent='Đang tải...';
pywebview.api.update_install().then(function(r){if(r&&r.ok)return;go.disabled=false;go.textContent='Thử lại';msg.textContent=(r&&r.msg)||'Không cập nhật được';msg.style.display='block'})};
row.append(later,go);c.appendChild(row);d.appendChild(c);document.body.appendChild(d);go.focus()
})(__INFO__)"""


def _ver(s):
    """'1.2' -> (1, 2, 0); không đọc được thì trả (). Đủ 3 số để 1.2 == 1.2.0."""
    try:
        t = tuple(int(x) for x in str(s).strip().lstrip("vV").split("."))
    except ValueError:
        return ()
    return t + (0,) * (3 - len(t))


def update_auto_get():
    try:
        return bool(json.loads(UPD_PREF.read_text(encoding="utf-8")).get("auto", True))
    except Exception:
        return True


def update_fetch():
    """Đọc latest.json: {"version", "url", "notes", "sha256" (tùy chọn)}. Có bản mới hơn thì trả dict, không thì None."""
    if not UPDATE_URL:
        return None
    import urllib.request
    req = urllib.request.Request(UPDATE_URL, headers={"User-Agent": "FocusWind/" + APP_VERSION})
    with urllib.request.urlopen(req, timeout=10) as r:
        d = json.loads(r.read().decode("utf-8"))
    new, cur = _ver(d.get("version")), _ver(APP_VERSION)
    if not new or not cur or new <= cur:
        return None
    return {"version": str(d["version"]), "url": str(d.get("url", "")), "notes": str(d.get("notes", "")),
            "sha256": str(d.get("sha256", "")).lower(), "major": new[0] > cur[0]}


def update_run_installer(info):
    """Tải bộ cài về thư mục tạm, kiểm tra sha256 nếu có, rồi chạy bộ cài (cài đè lên bản đang dùng)."""
    import hashlib
    import tempfile
    import urllib.request
    if not info["url"].lower().startswith("https://"):
        raise ValueError("Link tải phải bắt đầu bằng https://")
    dest = Path(tempfile.gettempdir()) / ("FocusWind-Setup-%s.exe" % info["version"])
    req = urllib.request.Request(info["url"], headers={"User-Agent": "FocusWind/" + APP_VERSION})
    with urllib.request.urlopen(req, timeout=30) as r, dest.open("wb") as f:
        shutil.copyfileobj(r, f)
    if info["sha256"] and hashlib.sha256(dest.read_bytes()).hexdigest() != info["sha256"]:
        dest.unlink()
        raise ValueError("File tải về bị sai mã kiểm tra (sha256)")
    subprocess.Popen([str(dest), "/SILENT", "/NOCANCEL"], close_fds=True, creationflags=0x208)  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP


def update_notify(info):
    global _upd
    _upd = info
    title = "Focus Wind có bản mới " + info["version"]
    threading.Thread(target=safe(lambda: toast(title, "Mở Focus Wind để cập nhật")), daemon=True).start()
    if MAIN_WIN:
        MAIN_WIN.evaluate_js(UPD_JS.replace("__INFO__", json.dumps(info)))


def update_worker():
    seen = None
    time.sleep(10)  # chờ cửa sổ chính mở xong
    while True:
        try:
            info = update_fetch()
            if info and info["version"] != seen and (info["major"] or update_auto_get()):
                seen = info["version"]
                update_notify(info)
        except Exception:
            log("update:", traceback.format_exc())  # mất mạng / link lỗi: im lặng, 6 giờ sau thử lại
        time.sleep(6 * 3600)


class Api:
    """Các hàm JavaScript gọi được (tên bắt đầu bằng _ sẽ được ẩn)."""

    def __init__(self, kind):
        self._kind, self._w, self._h, self._main = kind, None, None, None
        self._cr = (True, "", "")  # (tối?, màu nền, màu chữ) của thanh tiêu đề; nhớ lại để áp dụng khi cửa sổ sẵn sàng
        self._dirty = False  # lưới Widget đang có thay đổi chưa lưu (giao diện báo sang)

    def mode(self):
        return self._kind

    def app_ver(self):  # About: lấy đúng phiên bản trong version.py, khỏi sửa tay trong HTML
        return APP_VERSION

    def open_url(self, url):  # About: chỉ mở 2 link chính thức
        if str(url) in ("https://github.com/Twilight-Stargazing/Focus-Wind", "https://discord.gg/7pWeXW7cns"):
            threading.Thread(target=safe(lambda: os.startfile(str(url))), daemon=True).start()
        return True

    def load(self):
        try:
            return STATE.read_text(encoding="utf-8")
        except OSError:
            return "{}"

    def state_ver(self):  # Glint hỏi nhanh "file có đổi không" để khỏi đọc + parse cả state mỗi giây
        try:
            s = STATE.stat()
            return f"{s.st_mtime_ns}-{s.st_size}"
        except OSError:
            return ""

    def save(self, data):
        try:
            with _save_lock, _state_guard():  # _state_guard: app và keeper cùng ghi state.json không giẫm chân nhau
                tmp = STATE.with_suffix(".tmp")
                tmp.write_text(data, encoding="utf-8")
                os.replace(tmp, STATE)
        except Exception:
            log(traceback.format_exc())

    def title(self, text):
        if self._w:
            self._w.set_title(text)

    def wd_dirty(self, d):  # trang Widget báo có/không có thay đổi chưa lưu
        self._dirty = bool(d)

    def wd_close_ok(self):  # người dùng đã chọn Lưu hoặc Bỏ thay đổi ở hộp thoại lúc đóng
        self._dirty = False
        if self._w:
            self._w.destroy()

    def media(self):  # Trình phát trong app thắng khi nó đang phát, hoặc khi nhạc ngoài không phát
        m, p = now_playing(), _get_mp_now()
        return p if p.get("title") and (p["playing"] or not (m and m["playing"])) else m

    def key(self, name):
        """Phím nhạc trên Glint: app đang mở thì để app tự quyết (Trình phát trong app thắng), không thì nhạc ngoài."""
        if MAIN_WIN:
            press_media(name)
        elif not ipc_send("app", {"cmd": "music", "arg": name}):
            press_media(name)

    def mp_now(self, d):  # Trình phát báo bài đang có / đang phát, để Glint và phím tắt dùng chung
        _set_mp_now(d)

    def todo_toggle(self, note_id, line_idx, checked):
        """Đồng bộ tick to-do từ Widget sang cửa sổ chính hoặc state.json."""
        payload = {"id": note_id, "line": int(line_idx), "done": bool(checked)}
        if MAIN_WIN:
            MAIN_WIN.evaluate_js(f"window.sbTodoSync&&window.sbTodoSync({json.dumps(payload)})")
            return True
        if ipc_send("app", {"cmd": "todo_toggle", "arg": payload}):
            return True
        st = read_state()
        for n in st.get("notes", []):
            if n.get("id") == note_id:
                lines = (n.get("b") or "").split("\n")
                if 0 <= int(line_idx) < len(lines):
                    lines[int(line_idx)] = re.sub(r"\[( |x|X)\]", "[x]" if checked else "[ ]", lines[int(line_idx)], count=1)
                    n["b"] = "\n".join(lines)
                    self.save(json.dumps(st, ensure_ascii=False))
                break
        return True

    def amb_cmd(self, cmd, key="", val=0):
        """Điều khiển âm thanh nền từ Widget sang cửa sổ chính."""
        payload = {"cmd": str(cmd), "key": str(key), "val": val}
        if MAIN_WIN:
            MAIN_WIN.evaluate_js(f"window.sbAmbSync&&window.sbAmbSync({json.dumps(payload)})")
            return True
        ipc_send("app", {"cmd": "amb_cmd", "arg": payload})
        return True

    def mood_set(self, e, n, t=""):
        """Đổi nhanh tâm trạng từ Widget sang cửa sổ chính hoặc state.json."""
        payload = {"e": str(e), "n": str(n), "t": str(t)}
        if MAIN_WIN:
            MAIN_WIN.evaluate_js(f"window.sbMoodSync&&window.sbMoodSync({json.dumps(payload)})")
            return True
        if ipc_send("app", {"cmd": "mood_set", "arg": payload}):
            return True
        st = read_state()
        m = st.setdefault("mood", {})
        if e:
            m["e"] = e
        if n:
            m["n"] = n
        m["t"] = t
        self.save(json.dumps(st, ensure_ascii=False))
        return True

    def mp_pick(self, room=MP_MAX):  # nút "chọn file" của Trình phát
        p = ask_open_paths(self._h, "Chọn file nhạc")
        return mp_expand(p, int(room)) if p else []

    def mp_load(self):
        try:
            return MP_FILE.read_text(encoding="utf-8")
        except OSError:
            return "{}"

    def mp_save(self, data):
        try:
            with _save_lock:
                tmp = MP_FILE.with_suffix(".tmp")
                tmp.write_text(data, encoding="utf-8")
                os.replace(tmp, MP_FILE)
        except Exception:
            log(traceback.format_exc())

    # --- Ảnh nền tùy chỉnh ---
    def bg_pick(self):
        """Chọn ảnh: trả {"ok", "data": data-URI ảnh gốc} để giao diện thu nhỏ + lấy màu rồi gọi bg_save; None nếu huỷ."""
        try:
            ps = ask_open_paths(self._h, "Chọn ảnh nền", BG_FILT)
            if ps is None:
                return {"ok": False, "msg": "Đang mở hộp thoại khác"}
            if not ps:
                return None
            p = Path(ps[0])
            if p.stat().st_size > BG_MAX:
                return {"ok": False, "msg": "Ảnh quá lớn (tối đa 40 MB)"}
            mime = BG_MIME.get(p.suffix.lower(), "image/jpeg")
            return {"ok": True, "data": "data:%s;base64,%s" % (mime, base64.b64encode(p.read_bytes()).decode())}
        except Exception as e:
            log(traceback.format_exc())
            return {"ok": False, "msg": str(e)}

    def bg_save(self, data):
        try:
            head, _, b64 = str(data).partition(",")
            if not head.startswith("data:image/") or len(b64) > 30 * 2**20:
                return False
            raw = base64.b64decode(b64)
            with _save_lock:
                tmp = BG_FILE.with_suffix(".tmp")
                tmp.write_bytes(raw)
                os.replace(tmp, BG_FILE)
            return True
        except Exception:
            log(traceback.format_exc())
            return False

    def bg_load(self):
        try:
            return "data:image/jpeg;base64," + base64.b64encode(BG_FILE.read_bytes()).decode()
        except OSError:
            return ""

    def bg_clear(self):
        try:
            BG_FILE.unlink(missing_ok=True)
        except OSError:
            log(traceback.format_exc())
        return True

    def notify(self, title, body):  # thông báo Windows khi hết giờ Pomodoro
        threading.Thread(target=safe(lambda: toast(title, body)), daemon=True).start()

    def front(self):  # đưa app lên trước khi hết giờ Pomodoro
        if self._h:
            U.ShowWindow(self._h, 9)
            U.SetForegroundWindow(self._h)

    def chrome(self, dark=True, bg="", fg=""):  # thanh tiêu đề tối/sáng + (Win11) đúng màu app
        self._cr = (bool(dark), str(bg or ""), str(fg or ""))
        if self._h:
            paint_titlebar(self._h, *self._cr)

    # --- Dynamic Island ---
    def island(self, on):
        """Công tắc Glint trong giao diện: Glint là process riêng -> ghi state.json và mở/đóng process đó."""
        set_glint_state(bool(on))
        threading.Thread(target=safe(lambda: glint_sync(bool(on))), daemon=True).start()

    def glint_quit(self):
        """Tắt hẳn Glint: ghi trạng thái tắt rồi đóng process (icon nguồn trên Glint hoặc nút trong app)."""
        set_glint_state(False)
        if GLINT_ONLY:  # chính process này là Glint: tự đóng êm, không tự kết thúc cứng
            w = self._w
            threading.Thread(target=safe(lambda: (time.sleep(0.15), w.destroy())), daemon=True).start()
        else:
            glint_stop()
        return {"ok": True}

    def drag_start(self, seq=0):
        ISL.drag_start(seq)

    def drag_to(self, dx, dy):  # giữ lại cho tương thích bản cũ; việc kéo giờ do Python tự bám chuột
        pass

    def drag_end(self, seq=0):
        ISL.drag_end(seq)

    def _to_main(self, name):
        """Hành động cần cửa sổ chính (Pomodoro/ghi chú) bấm từ Glint: gửi IPC nếu app đang mở, không thì mở app kèm hành động."""
        if MAIN_WIN:
            MAIN_WIN.evaluate_js(HK_JS[name])
        elif not ipc_send("app", {"cmd": "js", "arg": name}):
            open_app_to(name)

    def pomo_toggle(self):  # nút bắt đầu/tạm dừng Pomodoro ở Dynamic Island -> chạy trong cửa sổ chính
        self._to_main("pomo_toggle")

    def pomo_skip(self):  # nút Bỏ qua ở Dynamic Island -> sang ngay phiên kế tiếp
        self._to_main("pomo_skip")

    def pomo_reset(self):
        self._to_main("pomo_reset")

    def note_add(self):  # nút Thêm ở Dynamic Island -> tạo ghi chú mới trong cửa sổ chính
        self._to_main("note_add")

    def go_home(self):  # nhấp đúp Glint: đang dí mép trên thì thoát ra; đang nổi thì dí lên giữa mép trên
        threading.Thread(target=safe(ISL.toggle_dock), daemon=True).start()

    # --- Glint: tự thu gọn / ghim ---
    def glint_cfg(self):
        return {"pin": bool(ISL.pinned), "dock": bool(ISL.dock), "collapsed": bool(ISL.collapsed),
                "gs": ISL.style, "gh": glint_prefs()}

    def pick_shortcut_file(self):
        """Mở File Explorer để chọn app, shortcut (.lnk) hoặc tệp bất kỳ."""
        ps = ask_open_paths(self._h, "Chọn tệp hoặc ứng dụng",
                            "Ứng dụng & Shortcut (*.exe;*.lnk;*.bat;*.cmd)\0*.exe;*.lnk;*.bat;*.cmd\0Tất cả tệp (*.*)\0*.*\0\0")
        if ps is None:
            return {"ok": False, "msg": "Đang mở hộp thoại khác"}
        if not ps:
            return {"ok": False, "msg": ""}
        return {"ok": True, "path": ps[0]}

    def run_shortcut(self, action, target=""):
        """Chạy một nút shortcut từ Thanh bên: mở app/tệp, mở web hoặc chạy lệnh Focus Wind."""
        act, tgt = str(action or ""), str(target or "").strip()
        try:
            if act == "app":
                if not tgt:
                    return {"ok": False, "msg": "Chưa chọn tệp"}
                threading.Thread(target=safe(lambda: os.startfile(tgt)), daemon=True).start()
                return {"ok": True}
            if act == "web":
                if not tgt:
                    return {"ok": False, "msg": "Chưa nhập địa chỉ web"}
                url = tgt if "://" in tgt else "https://" + tgt
                threading.Thread(target=safe(lambda: os.startfile(url)), daemon=True).start()
                return {"ok": True}
            if act == "cmd":
                if tgt == "pomo_open":  # mở app, vào thẳng trang Pomodoro
                    if MAIN_WIN:
                        MAIN_WIN.evaluate_js("window.nav&&nav('pomo')")
                        self.front()
                    elif not ipc_send("app", {"cmd": "nav", "arg": "pomo"}):
                        open_app_to("")
                elif tgt in HK_JS:
                    self._to_main(tgt)
                elif tgt in HK_MEDIA:
                    self.key(HK_MEDIA[tgt])
                elif tgt == "main_toggle":
                    if MAIN_WIN:
                        self.front()
                    elif not ipc_send("app", {"cmd": "main"}):
                        open_app_to("")
                elif tgt == "glint_edit":
                    if MAIN_WIN:
                        MAIN_WIN.evaluate_js("window.nav&&nav('widget')")
                        self.front()
                    elif not ipc_send("app", {"cmd": "nav_glint"}):
                        open_app_to("")
                return {"ok": True}
            return {"ok": False, "msg": "Loại shortcut không hợp lệ"}
        except Exception as e:
            log(traceback.format_exc())
            return {"ok": False, "msg": str(e)}

    def glint_pin(self, on):
        ISL.set_pin(bool(on))
        return bool(ISL.pinned)

    def glint_collapse(self):  # bấm vào thân Glint: chỉ thu gọn khi cài đặt là chế độ "Bấm"
        if glint_prefs()["open"] == "click":
            threading.Thread(target=safe(ISL.collapse), daemon=True).start()
        return True

    def glint_reveal(self):
        threading.Thread(target=safe(ISL.reveal), daemon=True).start()
        return True

    def glint_preview(self):
        threading.Thread(target=safe(ISL.preview), daemon=True).start()
        return True

    def hotkeys_get(self):
        st = read_state()
        return {n: hk_string(n, st) for n in HK_ACTIONS}

    def hotkeys_suspend(self, on):
        """Giao diện đang ghi phím mới: gỡ tạm phím tắt để bấm trúng phím đang dùng cũng không kích hoạt chức năng."""
        hk_suspend(on)
        if KEYS_OWNER != "app":  # keeper/glint đang giữ phím: bảo process đó gỡ/đăng ký lại theo
            ipc_send(KEYS_OWNER, {"cmd": "hk_suspend", "arg": bool(on)})
        return True

    def hotkeys_reset(self):
        """Đặt lại toàn bộ phím tắt về mặc định (phím mới mặc định là 'Chưa đặt')."""
        global _hk_suspended
        _hk_suspended = False
        with _save_lock:
            st = read_state()
            st["hks"] = {"glint": HK_ACTIONS["glint"]}  # ghi rõ để phím Glint cũ (st['hk']) không đè lại
            tmp = STATE.with_suffix(".tmp")
            tmp.write_text(json.dumps(st, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, STATE)
        if KEYS_OWNER != "app":  # process giữ phím sẽ tự đọc lại state.json trong ~1,5 giây
            ipc_send(KEYS_OWNER, {"cmd": "hk_suspend", "arg": False})
        else:
            gen = _hk_gen
            hotkey_apply()
            for _ in range(60):
                if _hk_gen != gen:
                    break
                time.sleep(0.025)
        return {"ok": True, "hks": st["hks"], "keys": {n: hk_string(n) for n in HK_ACTIONS}}

    def hotkey_set(self, action, key_str=""):
        """Đặt phím tắt cho một chức năng; chuỗi rỗng = tắt phím tắt. Trả về {ok, msg, text, hks}."""
        global _hk_suspended
        if action not in HK_ACTIONS:
            return {"ok": False, "msg": "Chức năng không tồn tại"}
        key_str = (key_str or "").strip()
        txt = ""
        if key_str:
            hk = parse_hotkey(key_str)
            if not hk or not (hk["mod"] or 0x70 <= hk["vk"] <= 0x87):
                return {"ok": False, "msg": "Cần kèm Ctrl, Alt, Shift hoặc Win (hoặc dùng phím F1-F24)"}
            txt = hotkey_to_string(hk)
            st = read_state()
            for other in HK_ACTIONS:
                if other != action and hk_string(other, st).lower() == txt.lower():
                    return {"ok": False, "msg": "Phím này đã dùng cho chức năng khác"}

        def write(val):
            with _save_lock:
                st = read_state()
                hks = dict(st.get("hks") or {})
                if val is None:
                    hks.pop(action, None)
                else:
                    hks[action] = val
                st["hks"] = hks
                tmp = STATE.with_suffix(".tmp")
                tmp.write_text(json.dumps(st, ensure_ascii=False), encoding="utf-8")
                os.replace(tmp, STATE)
                return hks

        old = (read_state().get("hks") or {}).get(action)

        def apply_and_wait():
            if KEYS_OWNER != "app":
                return  # process khác giữ phím (keeper/glint): nó tự đọc lại state.json trong ~1,5 giây
            gen = _hk_gen
            hotkey_apply()
            for _ in range(60):  # tối đa ~1.5 giây
                if _hk_gen != gen:
                    break
                time.sleep(0.025)

        _hk_suspended = False
        if KEYS_OWNER != "app":
            ipc_send(KEYS_OWNER, {"cmd": "hk_suspend", "arg": False})
        hks = write(txt)
        apply_and_wait()
        if txt and KEYS_OWNER == "app" and not _hk_ok.get(action):  # Windows từ chối (phím đang bị app khác chiếm): trả lại như cũ
            hks = write(old)
            apply_and_wait()
            return {"ok": False, "msg": "Phím này đang bị ứng dụng khác dùng, hãy chọn tổ hợp khác", "hks": hks}
        return {"ok": True, "text": txt, "hks": hks}

    # --- Khởi động cùng Windows / shortcut ---
    def autostart_get(self):
        try:
            return autostart_get()
        except Exception:
            log(traceback.format_exc())
            return False

    def autostart_set(self, on):
        try:
            autostart_set(bool(on))
            return True
        except Exception:
            log(traceback.format_exc())
            return False

    def make_shortcut(self):
        """Mở hộp thoại 'Lưu thành...' để người dùng chọn nơi lưu, rồi tạo shortcut tại đó."""
        try:
            path = ask_save_path("Focus Wind.lnk", self._h, "Tạo shortcut Focus Wind",
                                 filt="Shortcut (*.lnk)\0*.lnk\0\0", defext="lnk", initdir=desktop_dir())
            if path is None:
                return {"ok": False, "msg": "Đang mở hộp thoại khác"}
            if not path:
                return {"ok": False, "msg": "Đã hủy"}
            if not path.lower().endswith(".lnk"):
                path += ".lnk"
            create_lnk(path)
            return {"ok": True, "path": path}
        except Exception as e:
            log(traceback.format_exc())
            return {"ok": False, "msg": str(e)}

    # --- Cập nhật phiên bản ---
    def update_auto_get(self):
        return update_auto_get()

    def update_auto_set(self, on):
        UPD_PREF.write_text(json.dumps({"auto": bool(on)}), encoding="utf-8")
        return True

    def update_install(self):
        """Nút 'Cập nhật ngay': tải bộ cài, chạy nó rồi đóng app để bộ cài ghi đè file."""
        try:
            if not _upd:
                return {"ok": False, "msg": "Chưa có bản mới"}
            update_run_installer(_upd)
        except Exception as e:
            log(traceback.format_exc())
            return {"ok": False, "msg": str(e)}
        if MAIN_WIN:
            MAIN_WIN.destroy()
        return {"ok": True}

    def uninstall(self):
        """Nút 'Gỡ cài đặt': giao diện đã hỏi xác nhận, ở đây chạy bộ gỡ của Inno Setup. Bộ gỡ chỉ xoá file trong {app}; DATA nằm ở AppData nên được giữ."""
        unins = Path(sys.executable).with_name("unins000.exe")
        if not (getattr(sys, "frozen", False) and unins.is_file()):
            return {"ok": False, "msg": "Chỉ gỡ được bản đã cài bằng bộ cài"}
        try:
            autostart_set(False)  # giá trị Run do app tự ghi, bộ gỡ không biết để xoá
            lnk = str(read_state().get("lnk", ""))  # shortcut gần nhất do nút "Tạo shortcut" tạo (vị trí người dùng tự chọn)
            if lnk.lower().endswith(".lnk"):
                Path(lnk).unlink(missing_ok=True)
            (_APPDATA / "Microsoft" / "Windows" / "Start Menu" / "Programs" / "Focus Wind.lnk").unlink(missing_ok=True)
        except Exception:
            log(traceback.format_exc())
        # đợi ~2s cho app thoát hẳn rồi mới chạy bộ gỡ (nếu không FocusWind.exe còn bị khoá); /SILENT = bỏ hộp hỏi lần 2
        subprocess.Popen('cmd /c ping -n 3 127.0.0.1 >nul & "%s" /SILENT' % unins, close_fds=True, creationflags=0x08000200)
        if MAIN_WIN:
            MAIN_WIN.destroy()
        return {"ok": True}

    def export_notes(self, ids=None):
        """Xuất các ghi chú được chọn (ids) ra file .md; không truyền ids thì xuất tất cả."""
        try:
            st = read_state()
            notes = st.get("notes", [])
            if ids is not None:
                want = {int(i) for i in ids if isinstance(i, (int, float))}
                notes = [n for n in notes if isinstance(n.get("id"), (int, float)) and int(n["id"]) in want]
            if not notes:
                return {"ok": False, "msg": "Không có ghi chú"}
            lines = ["# Ghi chú Focus Wind\n"]
            for n in sorted(notes, key=lambda x: 1 if x.get("s") else 0, reverse=True):
                star = "⭐ " if n.get("s") else ""
                title = n.get("t") or "Không tiêu đề"
                body = n.get("b", "")
                lines.append(f"## {star}{title}\n")
                if body:
                    lines.append(body + "\n")
                lines.append("---\n")
            md = "\n".join(lines)

            path = ask_save_path("FocusWind_Notes.md", self._h, "Xuất ghi chú ra Markdown")
            if path is None:
                return {"ok": False, "msg": "Đang mở hộp thoại khác"}
            if not path:
                return {"ok": False, "msg": "Đã hủy"}
            if not path.lower().endswith(".md"):
                path += ".md"
            Path(path).write_text(md, encoding="utf-8")
            return {"ok": True, "path": path}
        except Exception as e:
            log(traceback.format_exc())
            return {"ok": False, "msg": str(e)}


def watch_glint():
    """Bộ đếm của Glint: hover tab để mở, rời chuột đủ lâu thì thu gọn. Nhịp ~90ms, rất nhẹ."""
    log("watch_glint start")  # debug auto-hide: chứng minh luồng đã chạy
    while True:
        try:
            ISL.tick()
        except Exception:
            log(traceback.format_exc())
        time.sleep(0.09)


class PROCESSENTRY32W(ctypes.Structure):
    _fields_ = [("dwSize", wt.DWORD), ("cntUsage", wt.DWORD), ("th32ProcessID", wt.DWORD),
                ("th32DefaultHeapID", ctypes.c_size_t), ("th32ModuleID", wt.DWORD), ("cntThreads", wt.DWORD),
                ("th32ParentProcessID", wt.DWORD), ("pcPriClassBase", ctypes.c_long), ("dwFlags", wt.DWORD),
                ("szExeFile", wt.WCHAR * 260)]


K.CreateToolhelp32Snapshot.argtypes, K.CreateToolhelp32Snapshot.restype = [wt.DWORD, wt.DWORD], wt.HANDLE
K.Process32FirstW.argtypes = K.Process32NextW.argtypes = [wt.HANDLE, ctypes.POINTER(PROCESSENTRY32W)]
K.Process32FirstW.restype = K.Process32NextW.restype = wt.BOOL
K.OpenProcess.argtypes, K.OpenProcess.restype = [wt.DWORD, wt.BOOL, wt.DWORD], wt.HANDLE
K.K32EmptyWorkingSet.argtypes = [wt.HANDLE]
K.CloseHandle.argtypes = [wt.HANDLE]
K.GetCurrentProcessId.restype = wt.DWORD


_MEMT_OK = None  # None = chưa thử; True/False = CoreWebView2 có hỗ trợ MemoryUsageTargetLevel hay không


def mem_target(win, low):
    """Báo WebView2 hạ mức bộ nhớ (Low) khi cửa sổ bị ẩn/thu nhỏ, trả lại Normal khi hiện.
    Không đổi giao diện: chỉ là gợi ý để Chromium thu bộ đệm sớm hơn. Gọi trên luồng UI của WinForms."""
    global _MEMT_OK
    if _MEMT_OK is False:
        return False
    try:
        from Microsoft.Web.WebView2.Core import CoreWebView2MemoryUsageTargetLevel as Lv
        from System import Action
    except Exception:  # bản WebView2 quá cũ không có API này: tắt hẳn, khỏi thử lại
        _MEMT_OK = False
        log("mem_target: không có MemoryUsageTargetLevel", traceback.format_exc())
        return False
    ctrl = getattr(win, "native", None)
    if ctrl is None:  # cửa sổ chưa dựng xong: lần sau gọi lại, không kết luận vội
        return False

    def apply():
        try:
            cwv = getattr(getattr(ctrl, "webview", None), "CoreWebView2", None)
            if cwv is None:
                return
            cwv.MemoryUsageTargetLevel = Lv.Low if low else Lv.Normal
            log("memory target:", "Low" if low else "Normal")
        except Exception:
            log("mem_target apply:", traceback.format_exc())

    try:
        ctrl.BeginInvoke(Action(apply))  # BeginInvoke: không chặn luồng gọi, không thể deadlock
    except Exception:  # lỗi tạm thời (handle chưa sẵn sàng): giữ nguyên, lần sau thử lại
        log("mem_target invoke:", traceback.format_exc())
        return False
    _MEMT_OK = True
    return True


def trim_memory():
    """Bảo Windows thu hồi RAM đang giữ của Focus Wind và các tiến trình WebView2 con (trang nhớ tự nạp lại khi cần dùng)."""
    snap = K.CreateToolhelp32Snapshot(0x2, 0)  # TH32CS_SNAPPROCESS
    if not snap or snap == ctypes.c_void_p(-1).value:
        return
    parent, e = {}, PROCESSENTRY32W()
    e.dwSize = ctypes.sizeof(e)
    ok = K.Process32FirstW(snap, ctypes.byref(e))
    while ok:
        parent[e.th32ProcessID] = e.th32ParentProcessID
        ok = K.Process32NextW(snap, ctypes.byref(e))
    K.CloseHandle(snap)
    me = K.GetCurrentProcessId()

    def mine(p):  # p là chính app hoặc tiến trình con cháu của app
        for _ in range(8):
            if p == me:
                return True
            p = parent.get(p)
            if not p:
                return False
        return False

    for pid in [p for p in parent if mine(p)]:
        h = K.OpenProcess(0x0500, False, pid)  # PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA
        if h:
            K.K32EmptyWorkingSet(h)
            K.CloseHandle(h)


def trim_worker(main_api):
    """Cửa sổ chính vừa bị thu nhỏ/ẩn -> chờ 3 giây cho trang yên rồi bảo Windows thu hồi RAM.
    Đồng thời báo WebView2 hạ mức bộ nhớ (Low) khi ẩn và trả lại Normal khi hiện.
    Không đụng dữ liệu: chỉ đẩy trang ra bộ nhớ ảo, mở lại là dùng tiếp."""
    was = None
    while True:
        time.sleep(1.5)
        try:
            h = main_api._h
            mini = bool(h) and (bool(U.IsIconic(h)) or not bool(U.IsWindowVisible(h)))
            if mini != was:
                prev, was = was, mini
                log("trim: mini=%s iconic=%s vis=%s" % (mini, bool(U.IsIconic(h)), bool(U.IsWindowVisible(h))))
                if mini:
                    mem_target(main_api._w, True)  # hạ mức bộ nhớ ngay khi ẩn
                    time.sleep(3)
                    if U.IsIconic(h) or not U.IsWindowVisible(h):
                        trim_memory()
                elif prev is not None:
                    mem_target(main_api._w, False)  # hiện lại: trả về mức bình thường (lúc mới mở không cần gọi)
        except Exception:
            log(traceback.format_exc())


@safe
def mp_on_drop(e):
    try:
        fs = e["dataTransfer"]["files"]
        ps = mp_expand([f["pywebviewFullPath"] for f in fs if f.get("pywebviewFullPath")])
        if ps and MAIN_WIN:
            MAIN_WIN.evaluate_js(f"window.mpAdd&&window.mpAdd({json.dumps(ps)})")
    except Exception:
        log(traceback.format_exc())


def mp_bind_drop(win):
    """Thả file/thư mục nhạc vào cửa sổ -> Trình phát. Cần pywebview >= 5; bản cũ hơn thì còn nút chọn file."""
    try:
        from webview.dom import DOMEventHandler
        win.events.loaded.wait(20)
        win.dom.document.events.drop += DOMEventHandler(mp_on_drop, False, False)  # giao diện tự chặn mặc định khi kéo file
    except Exception:
        log("thả file không dùng được:", traceback.format_exc())


def boot(main_api):
    main_api._h = find("Focus Wind")
    if main_api._h:
        attempt(set_icon, main_api._h)  # icon cho thanh tiêu đề, không chỉ icon taskbar
        if OPEN_ACT:
            U.ShowWindow(main_api._h, 0)  # --open: giữ cửa sổ ẩn, Pomodoro/ghi chú vẫn chạy mà không bật màn hình
        else:
            attempt(win_restore, main_api._h)  # mở lại đúng cỡ/vị trí/phóng to như lần trước
    main_api.chrome(*main_api._cr)
    main_api._w.events.loaded.wait(20)
    log("main webview loaded")
    main_api.chrome(*main_api._cr)  # áp dụng lại khi cửa sổ đã hiện hẳn (lần đầu đôi khi Windows vẽ đè lại màu trắng)
    global KEYS_OWNER
    if _mutex_exists("FocusWind_Keeper"):
        KEYS_OWNER = "keeper"  # keeper đang giữ phím tắt: app không đăng ký lại, phím đi qua IPC
    threading.Thread(target=hotkey_worker, daemon=True).start()  # phím tắt hoạt động cả khi Glint/keeper lỗi
    threading.Thread(target=serve_ipc, args=("app", app_cmd), daemon=True).start()  # nhận lệnh từ keeper/glint
    threading.Thread(target=mp_bind_drop, args=(main_api._w,), daemon=True).start()
    threading.Thread(target=trim_worker, args=(main_api,), daemon=True).start()
    threading.Thread(target=update_worker, daemon=True).start()
    threading.Thread(target=start_menu_lnk, daemon=True).start()  # shortcut menu Start (chỉ tạo khi thiếu)
    threading.Thread(target=watch_glint_ui, daemon=True).start()  # công tắc Glint khớp khi phím tắt bật/tắt
    _tray_start()  # icon khay hệ thống (luồng riêng, có vòng lặp message)
    glint_sync()  # Glint là process riêng: isl bật mà chưa có thì mở (keeper không chạy vẫn dùng được)
    if OPEN_ACT in HK_JS:  # phím Pomodoro/Ghi chú/Âm thanh mở app lúc app đóng: chạy luôn hành động
        try:
            MAIN_WIN.evaluate_js(HK_JS[OPEN_ACT])
        except Exception:
            log(traceback.format_exc())


def glint_start(island_win, scale):
    """Dựng Glint rồi chạy luồng nền của nó. Dùng chung cho app đầy đủ và chế độ --glint."""
    if not ISL.setup(scale):
        return
    if isl_on() is True:
        ISL.show()
    if not ISL.vis:
        mem_target(island_win, True)  # Glint đang ẩn lúc mở app: hạ mức bộ nhớ
    threading.Thread(target=watch_glint, daemon=True).start()


def boot_glint(island_win):
    """Chế độ --glint: chỉ có cửa sổ Glint. Glint đang tắt thì thoát luôn, không giữ tiến trình rỗng."""
    island_win.events.loaded.wait(20)
    log("glint webview loaded")
    if isl_on() is not True:  # tắt, chưa từng bật, hoặc không đọc được state: không hiện (app/keeper sẽ mở lại khi đúng là đang bật)
        log("--glint: Glint đang tắt, thoát")
        island_win.destroy()
        return
    global KEYS_OWNER
    if _mutex_exists("FocusWind_Keeper"):
        KEYS_OWNER = "keeper"  # keeper giữ phím: process này chỉ nhận lệnh qua IPC
    elif proc_pid_alive(proc_read_info("app").get("pid")):
        KEYS_OWNER = "app"
    else:
        KEYS_OWNER = "glint"  # chạy một mình: chính process này giữ phím tắt
    threading.Thread(target=serve_ipc, args=("glint", glint_cmd), daemon=True).start()  # nhận lệnh dock/bài kế tiếp từ app/keeper
    threading.Thread(target=hotkey_worker, daemon=True).start()  # chạy một mình thì tự giữ phím tắt
    threading.Thread(target=watch_state, daemon=True).start()  # app đổi phím tắt / keeper thoát thì tự điều chỉnh
    glint_start(island_win, dpi_scale())


def make_island(base, isl_api):
    import webview  # nạp lười: process --keeper không bao giờ cần webview
    opts = dict(js_api=isl_api, width=ISL_W, height=ISL_H, min_size=(300, 56), x=-3000, y=-3000, frameless=True,
                on_top=True, easy_drag=False, resizable=False, focus=False, background_color="#111111")
    try:
        return webview.create_window("Glint", base + "#island", shadow=False, **opts)
    except TypeError:  # bản pywebview cũ không có tham số shadow
        return webview.create_window("Glint", base + "#island", **opts)


def run_glint():
    """python main.py --glint: chỉ cửa sổ Glint (không tạo cửa sổ chính, không nạp giao diện chính)."""
    global ISL_WEB, _glint_mtx
    log("chế độ --glint")
    _glint_mtx = KM.CreateMutexW(None, False, "FocusWind_Glint")
    if ctypes.get_last_error() == ERROR_EXISTS:  # đã có Glint chạy: thoát, không mở bản nữa
        log("Glint đã chạy ở process khác, thoát")
        return
    import webview
    isl_api = Api("island")  # _main để None: nút Pomodoro/Thêm ghi chú trên Glint đi qua IPC tới app (hoặc tự mở app)
    island = make_island((ROOT / "ui" / "index.html").as_uri(), isl_api)
    ISL_WEB = island
    isl_api._w = island
    ico = ROOT / "icon.ico"
    webview.start(boot_glint, (island,), icon=str(ico) if ico.is_file() else None)


def run():
    if "--shortcuts" in sys.argv:  # build.bat gọi sau khi build: trỏ shortcut về exe trong dist
        make_shortcuts()
        return
    if KEEPER:
        return run_keeper()
    if GLINT_ONLY:
        return run_glint()
    pid = app_running_pid()
    if pid:  # đã có bản chạy (kể cả bản ẩn sau --open): đánh thức nó thay vì mở đè hai bản
        if OPEN_ACT in HK_JS:
            ipc_send("app", {"cmd": "js", "arg": OPEN_ACT})
        wake_app(pid)
        return
    # Prewarm Glint: nếu Glint đang bật và không ở chế độ Tối ưu RAM / máy RAM thấp -> nạp song song ngay từ đầu
    _want_glint = isinstance(_d, dict) and bool(_d.get("isl", False))
    if _want_glint and not (_RAM or _AUTO_RAM):
        log("prewarm glint")
        glint_sync(True)
    log("app start")
    import webview
    log("webview args:", os.environ.get("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", ""))
    main_api = Api("main")
    base = (ROOT / "ui" / "index.html").as_uri()
    try:
        main = webview.create_window("Focus Wind", base + "#main", js_api=main_api, width=1100, height=720,
                                     min_size=(820, 560), background_color="#202020", hidden=bool(OPEN_ACT))
    except TypeError:  # pywebview cũ không có tham số hidden
        main = webview.create_window("Focus Wind", base + "#main", js_api=main_api, width=1100, height=720,
                                     min_size=(820, 560), background_color="#202020")
    global MAIN_WIN
    MAIN_WIN = main
    main_api._w = main

    def app_close():
        global _quit_requested
        if _shutting_down:  # đang dọn để thoát: cho đóng, không hỏi lại
            return True
        if main_api._dirty:  # còn thay đổi Widget chưa lưu: chặn đóng rồi nhờ giao diện hỏi (luồng phụ: evaluate_js đồng bộ sẽ treo WebView2)
            _quit_requested = False  # hủy ý định thoát từ khay, chờ người dùng xử lý Widget trước
            threading.Thread(target=safe(lambda: main.evaluate_js("window.wdCloseAsk&&window.wdCloseAsk()")), daemon=True).start()
            return False
        win_save(main_api._h)  # nhớ cỡ/vị trí để lần sau y như vậy
        try:
            if read_state().get("gk", True) and not _quit_requested:
                if MAIN_WIN:  # gk bật: ẩn cửa sổ xuống khay, app/Pomodoro/Glint/keeper vẫn chạy
                    MAIN_WIN.hide()
                _tray_start()
                return False  # chặn đóng cửa sổ chính
        except Exception:
            log(traceback.format_exc())
        _quit_all()  # gk tắt hoặc menu khay "Thoát hẳn": dọn sạch rồi cho process thoát
        return True

    main.events.closing += app_close
    ico = ROOT / "icon.ico"
    webview.start(boot, (main_api,), icon=str(ico) if ico.is_file() else None)  # Glint không còn nằm trong app: process riêng


if __name__ == "__main__":
    run()
