# Bản đồ dự án Focus Wind (đọc file này trước, đừng quét cả thư mục)

App desktop Windows: **Python 3 + pywebview (WebView2), chạy offline**. Không framework, không bundler, không test, không git.
Toàn bộ code thật nằm trong **2 file**: `main.py` (backend) và `ui/index.html` (frontend).
Số dòng dưới đây rà lại ngày 01/12/2026 (khay hệ thống, Pomodoro 3 chế độ, tour 5 bước).

## Bảng file

| Đường dẫn | Loại | Vai trò |
|---|---|---|
| `main.py` (~3.812 dòng, 168 KB) | **Hệ thống / backend** | Toàn bộ logic Python: Win32, 3 process, IPC, khay hệ thống, Glint, phím tắt, media, update, API cho JS |
| `ui/index.html` (~2.022 dòng, 253 KB) | **UI (duy nhất)** | CSS + HTML + JS của cửa sổ chính lẫn Glint; 2 chế độ chia bằng `#isl` / `#app` |
| `ui/sounds/*.mp3` (6 file, ~13 MB) | Tài nguyên | Sound effect: city, fire, lofi, rain, typing, wind |
| `icon.ico` (183 KB) | Tài nguyên | Icon app, taskbar, cả `<img src="../icon.ico">` trong HTML |
| `version.py` | **Hệ thống** | `APP_VERSION` = `1.4.0` (nguồn duy nhất của số phiên bản) + `UPDATE_URL` (latest.json trên GitHub) |
| `FocusWind.spec` | Build | PyInstaller onedir, gom `ui/` + `icon.ico` |
| `build.bat` | Build | venv → pip install → pyinstaller → `--shortcuts` → Inno Setup; lấy version từ `version.py` |
| `installer.iss` | Build | Bộ cài Inno Setup (nhận `/DAppVersion` từ build.bat) |
| `dist/FocusWind/FocusWind.exe` + `dist/FocusWind/_internal/` | **Sản phẩm build** | Không sửa, không đọc |
| `dist/FocusWind-Setup.exe` (~26 MB) | Sản phẩm build | Bộ cài |
| `build/FocusWind/*` | Rác PyInstaller | Không đọc |
| `.venv/` (hàng nghìn file) | Môi trường | **Không đọc**, chỉ dùng để chạy/build |
| `__pycache__/` | Rác | Không đọc |

## `main.py` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 1–150 | Import, cờ WebView2, `_low_ram` + cấu hình **Tối ưu RAM** đọc từ `state.json` trước khi tạo cửa sổ, `_open_arg`/`OPEN_ACT` (`--open`), đường dẫn `DATA`/`STATE`/`LOG`/`MP_FILE`/`MP_NOW_FILE`, DLL user32/gdi32/dwmapi/winmm/shell32/kernel32 |
| 151–275 | Struct Win32 + khai báo `argtypes`, bảng phím tắt (`HK_ACTIONS`/`HK_IDS`/`HK_JS`/`HK_MEDIA`/`HK_VOL`), `STATE_KEYS` (key hợp lệ của state.json) |
| 276–477 | `log`, `safe`, `read_state`, `state_flags`, `glint_style`, `fx_on`, `glint_prefs`, helper cửa sổ (`find`, `win_save/restore`, `dwm`, `style`, `set_icon`, `paint_titlebar`, `attempt`) |
| 478–624 | Hộp thoại chọn file/lưu file bằng Win32 API (`ask_save_path`, `ask_open_paths`, `mp_expand`) |
| 625–799 | Shortcut Desktop/Start Menu, khởi động cùng Windows, bật/tắt Glint (`launch_target`, `autostart_*`, `create_lnk`, `make_shortcuts`, `set_glint_state`, `toggle_island`) |
| 800–1050 | **Phím tắt toàn cục**: parse, đăng ký, worker, phím media/âm lượng (`parse_hotkey`, `press_media`, `press_volume`, `run_hotkey`, `hotkey_apply`, `hk_suspend`, `hk_register_all`, `hotkey_worker`) |
| 1051–1483 | **Đa tiến trình**: mutex, `spawn_argv`, IPC qua file/socket (`ipc_send`/`serve_ipc`), `app_cmd`/`glint_cmd`/`keeper_cmd`, `glint_spawn/stop`, **`stop_keeper`** (IPC quit + chờ + PID fallback), `glint_sync` (+ chặn mở lại khi `_shutting_down`), `open_app_to`, `_reclaim_keys`; kèm hằng số + struct khay (`WNDCLASSW`, `NOTIFYICONDATAW`, `WNDPROC`) ở 1072–1128 |
| **1484–1623** | **Khay hệ thống (Win32, không thư viện ngoài)**: `_tray_create` (cửa sổ ẩn + `Shell_NotifyIconW`), `_tray_thread`/`_tray_start` (luồng riêng bơm `GetMessageW`), `_tray_wndproc` (nhấp đúp mở, chuột phải menu), `_tray_show_menu`, `_tray_show_main` (dùng `show_main_window`: mở cả khi đang thu nhỏ/ẩn), `_tray_quit_all` (đặt `_quit_requested` rồi `WM_CLOSE` cửa sổ chính), `_tray_remove`, `_quit_all` (keeper → Glint → icon khay) |
| 1624–1691 | `watch_state`/`watch_glint_ui` (watcher dừng khi `_shutting_down`), `run_keeper` |
| 1692–1756 | DPI, `harden` cửa sổ, toạ độ màn hình, đo thời gian idle |
| 1757–1828 | Hàm easing + keyframe cho animation Glint (`spring`, `in_back`, `out_cubic`, `in_quad`, `io_smooth`, `kf_at`, `smoothstep`) + hằng số kích thước (`ISL_*`, `SB_W/SB_H`, `PEEK_*`) |
| **1829–2740** | **`class Island`** — toàn bộ hành vi Glint: dock mép trên, morph, kéo, ẩn/hiện, region, peek, animation, **Thanh bên Widget** (`SB_W/SB_H` = 450×584 cho lưới 6×7) |
| 2741–2869 | Media session (winrt): bài đang phát, điều khiển Spotify/YouTube (`window_titles`, `media_source`, `now_playing`, `media_control`) |
| 2870–3013 | `toast` (thông báo nổi trong app) + tự cập nhật (`update_fetch`, `update_worker`, `update_notify`) |
| **3014–3520** | **`class Api`** — cầu nối JS↔Python (`pywebview.api.*`): load/save state, ghi chú, todo, nhạc, media, ảnh nền, mood, phím tắt, cài đặt, tối ưu RAM, xuất .md, gỡ cài đặt, cập nhật, `wd_dirty`/`wd_close_ok` |
| 3521–3661 | Watcher Glint toàn màn hình, `mem_target`/`trim_memory` (giảm RAM), kéo–thả file vào cửa sổ để thêm nhạc |
| 3662–3812 | **Điểm vào**: `boot` (gọi `_tray_start`), `glint_start`, `boot_glint`, `make_island`, `run_glint`, `run` + `app_close` (Widget chưa lưu → hỏi; `gk` bật và không có `_quit_requested` → ẩn xuống khay; còn lại `_quit_all`), `if __name__ == "__main__"` |

Tham số dòng lệnh: `--glint` (chỉ cửa sổ Glint), `--keeper` (chỉ giữ phím tắt, không nạp webview), `--open <action>` (mở app kèm chức năng), `--shortcuts` (tạo shortcut lúc build).

## `ui/index.html` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 2–531 | `<style>`: biến CSS (màu, font), layout, dark/light, animation, CSS riêng của Glint và **Thanh bên Widget** (lưới 6 cột × 7 hàng) |
| 532–542 | Khung app + sidebar 6 mục: Ghi chú, Âm nhạc, Pomodoro, Tâm trạng, Glint, Cài đặt |
| 543–546 | Trang Ghi chú (danh sách + editor + tìm + xuất .md); gợi ý danh sách trống / tìm không thấy nằm ở JS dòng 916 |
| 547–563 | Trang Âm nhạc (Trình phát / Hiệu ứng / preset / hẹn giờ tắt dần) |
| 564–581 | Trang Pomodoro: 3 chế độ (`down`/`until`/`up`), ô giờ hẹn + cảnh báo vàng `#pUntilWarn`, hàng đợi việc, lịch sử, thống kê |
| 582–588 | Trang Tâm trạng (tên + emoji + dòng chữ chạy trên Glint) |
| 589–606 | Trang Glint (bật/tắt, kiểu Viên thuốc / Thanh bên, tự thu gọn, trang hiển thị); công tắc `#sGk` = “Thu nhỏ xuống khay khi bấm X” |
| 607–610 | Trang Widget (lưới 6×7, nhiều trang, Lưu / Hoàn nguyên / Đặt lại) |
| 611–658 | Trang Cài đặt (Giao diện / Thông báo / Hiệu năng / Hệ thống / Phím tắt / Giới thiệu); nút “Xem lại hướng dẫn” chạy lại tour |
| 659–662 | `#hz` (vùng rê mép trái), DOM của Glint (`#isl`), toast dùng chung (`#ts`) |
| 663–2022 | `<script>`: state + `mig()` (704, máy cũ `seen=true` → `tour=true`), helper DOM, render lưới Widget, **Pomodoro 3 chế độ** (`untilTarget` 1120, `modeUi` 1121, `pdraw` 1114, `setPomoMode` 1130, reset Bấm giờ 1726), widget stats (`sbFocusStats` 1394), **tour 5 bước** (1977–2005), khởi động + tự chạy tour cho máy mới (2010/2020), Glint (`ctrl+alt+G`), hộp thoại Widget chưa lưu (`wdAsk`/`wdCloseAsk`) |

Quy ước: id ngắn kiểu `nn`, `mpPp`, `pTabs`; chuỗi UI là tiếng Việt; comment tiếng Việt.

## Dữ liệu lúc chạy (không nằm trong repo)

`%APPDATA%\Focus Wind\`
- `state.json` — **tất cả** cài đặt + ghi chú + lịch sử Pomodoro + phím tắt + mood + widget (một JSON duy nhất, ghi atomic qua `.tmp`)
- `music.json` — playlist + vị trí bài đang phát
- `music_now.json` — bài đang phát trong Trình phát, dùng chung giữa app chính và Glint (có hạn 2 giờ)
- `island.log` — log lỗi (tự xoá khi > 50 KB)

Bản cũ dùng `%APPDATA%\RWindUI\`: `main.py` tự copy sang thư mục mới lần đầu chạy.

## Kiến trúc tiến trình

- `FocusWind.exe` — cửa sổ chính, giữ `state.json`, chạy Pomodoro/phím tắt. Khi `gk` bật, bấm X chỉ ẩn cửa sổ: process vẫn sống và giữ một **luồng khay** (`_tray_thread`) với icon + menu “Mở Focus Wind” / “Thoát hẳn”.
- `--glint` — cửa sổ Glint riêng (viên thuốc hoặc thanh bên), đọc state định kỳ.
- `--keeper` — tiến trình nền giữ phím tắt khi app đóng; giao tiếp bằng IPC (`ipc_send` / `serve_ipc`).

Thoát hẳn (`gk` tắt khi bấm X, hoặc menu khay): `app_close` → `_quit_all` đặt `_shutting_down` (chặn watcher mở lại Glint), `stop_keeper` (IPC quit, chờ 1,5 giây, fallback `TerminateProcess`), `glint_stop`, gỡ icon khay, rồi trả `True` để pywebview đóng nốt và process kết thúc.

## Khi cần sửa gì thì đọc ở đâu

| Việc | Đọc |
|---|---|
| Giao diện, CSS, chữ, bố cục | `ui/index.html` vùng `<style>` + `<section class=page>` tương ứng |
| Hành vi Glint (dock, ẩn, morph, widget) | `main.py` `class Island` (1829–2740) + JS `island()` / `renderSbGrid()` |
| Hàm JS gọi được từ Python | `main.py` `class Api` (3014–3520) |
| Đóng app / khay / thoát hẳn | `main.py` 1484–1624 (`_tray_*`, `_quit_all`), `stop_keeper` (1407), `app_close` (~3787) + `_shutting_down` (1126) |
| Chặn đóng app khi Widget chưa lưu | `main.py` `app_close` (~3787) + `Api.wd_dirty/wd_close_ok` + JS `wdCloseAsk` |
| Lưu/đọc cài đặt, ghi chú | `read_state`/`state_flags` (~299) + `Api.load/save` |
| Phím tắt | 800–1050 + bảng `HK_ACTIONS` (~239) + JS `hotkeysInit()` |
| Nhạc, media ngoài | 2742–2870 + `Api.media/mp_*` + JS `musicInit()`/`mpInit()` |
| Pomodoro, thống kê, 20-20-20 | JS 1097–1300 (3 chế độ + reset Bấm giờ ở 1726) + `Api.pomo_*` |
| Tour lần đầu / xem lại | JS 1976–2005 + `mig()` 704 + `init()` 2020 + nút `#tourAgain` (~1719) |
| Tối ưu RAM | `main.py` 27–75 + `Api` (`ro` flags) + HTML `data-st=perf` |
| Build, phiên bản | `version.py`, `FocusWind.spec`, `build.bat`, `installer.iss` |

## Đừng đọc (tiết kiệm token)

`.venv/`, `build/`, `dist/`, `__pycache__/`, `ui/sounds/*.mp3`, `icon.ico`. Chỉ mở khi thật sự cần build/debug bản đóng gói.
