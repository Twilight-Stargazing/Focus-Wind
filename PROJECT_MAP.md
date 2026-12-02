# Bản đồ dự án Focus Wind (đọc file này trước, đừng quét cả thư mục)

App desktop Windows: **Tauri v2 (Rust) + WebView2, chạy offline**. Không bundler JS, không framework frontend; toàn bộ backend Rust gom trong 1 file (`src-tauri/src/main.rs`) và toàn bộ UI nằm trong 1 file (`ui/index.html`).
Cập nhật ngày 02/12/2026 (bản **2.0.0** — chuyển hoàn toàn từ Python/pywebview sang Tauri v2 + Rust).

## Bảng file

| Đường dẫn | Loại | Vai trò |
|---|---|---|
| `src-tauri/src/main.rs` (~3.810 dòng) | **Backend Rust (duy nhất)** | Toàn bộ lõi: dữ liệu JSON, âm thanh `rodio`, Windows Media Session, Glint Win32, phím tắt toàn cục, khay hệ thống, hủy/tạo WebView2, Pomodoro ngầm, autostart, cập nhật |
| `src-tauri/Cargo.toml` | Cấu hình Rust | Khai báo crate (`tauri` v2, `rodio`, `windows`, `reqwest`, `sha2`, `rfd`, `walkdir`) và profile release (`opt-level = "s"`, `lto = "thin"`, `strip = true`) |
| `src-tauri/.cargo/config.toml` | Cấu hình Cargo | Đặt `jobs = 2` để tránh tràn bộ nhớ ảo Windows (`os error 1455`) khi biên dịch |
| `src-tauri/tauri.conf.json` | Cấu hình Tauri | `frontendDist: "../ui"`, `withGlobalTauri: true`, cửa sổ `main`, đóng gói `sounds/*.mp3` |
| `src-tauri/capabilities/default.json` | Phân quyền Tauri v2 | Quyền `core:default`, `notification:default` cho cửa sổ `main` và `glint` |
| `src-tauri/build.rs` | Build Tauri | `tauri_build::build()` |
| `src-tauri/icons/icon.ico` | Tài nguyên | Icon exe & khay hệ thống |
| `ui/index.html` (~2.044 dòng) | **UI (duy nhất)** | HTML + CSS + JS của cửa sổ chính (`#app`) và Glint (`#isl`), nối `api(...)` sang `window.__TAURI__.core.invoke('api_call', ...)` |
| `ui/icon.ico` | Tài nguyên | Icon hiển thị trong giao diện (`<img src="icon.ico">`) |
| `sounds/*.mp3` (6 file, ~13,8 MB) | Tài nguyên | Sound effect nền: `city`, `fire`, `lofi`, `rain`, `typing`, `wind` (do `rodio` phát trực tiếp từ đĩa) |
| `build.bat` | Build | Đọc version từ `src-tauri/Cargo.toml` → `cargo build --release` → gom `dist/FocusWind/` → Inno Setup ra `dist/FocusWind-Setup.exe` |
| `installer.iss` | Build | Bộ cài Inno Setup (cùng `AppId` với bản 1.5.0 để nâng cấp không mất dữ liệu; startup dùng cờ `--tray`) |
| `latest.json` | Phát hành | Thông tin bản mới nhất (`version`, `url`, `notes`, `sha256`) |
| `.gitignore` | Git | Bỏ qua `src-tauri/target/`, `dist/`, `build/`, `*.log`, `*.tmp` |
| `src-tauri/target/` | **Rác biên dịch** | Không đọc, không commit |
| `dist/FocusWind/` + `dist/FocusWind-Setup.exe` | **Sản phẩm build** | Không sửa, không đọc, không commit |

## `src-tauri/src/main.rs` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 1–117 | Import, hằng số kích thước Glint (`ISL_*`, `SB_*`, `PEEK_*`), bảng 17 phím tắt `HK_ACTIONS`, `UPDATE_URL`, `RUN_KEY_SUB` |
| 118–280 | **1. Trạng thái & Dữ liệu**: `AppState`, `%APPDATA%\Focus Wind\` (tự copy từ `RWindUI` nếu nâng cấp từ bản cũ), `write_atomic` |
| 281–660 | **2. Lõi âm thanh `rodio`**: `AudioEngine` (6 kênh sound effect lặp vô hạn + trình phát nhạc offline, seek, fade), `mp_pick`, `mp_expand` |
| 661–978 | **3. Windows Media Session**: bắt bài đang phát & điều khiển Spotify/YouTube/trình duyệt (`now_playing_external`, `media_control_external`, `press_media`, `press_volume`, `step_track_headless`) |
| 979–2352 | **4. Glint & Thanh bên Widget 6×7**: `GlintCtrl`, `harden_glint_hwnd`, `build_region` / `clip_children`, animation morph/dock/undock/collapse/reveal, kéo–thả `glint_drag_start`, tự ẩn khi fullscreen (`is_fullscreen_other`), `start_glint_watcher` |
| 2353–2576 | **5. Phím tắt toàn cục**: `RegisterHotKey`, vòng lặp `GetMessageW`, `dispatch_hotkey`, `start_hotkey_thread` |
| 2577–2655 | **6. Khay hệ thống & WebView2**: nhớ vị trí/cỡ cửa sổ (`win.json`), `show_or_recreate_main` (tạo lại WebView2 khi mở từ khay), `quit_all` |
| 2656–2919 | **7. Hệ thống**: Autostart Registry (`--tray`), tạo shortcut `.lnk`, tự kiểm tra & tải cập nhật `latest.json` (`UPD_JS`, `update_install`), `uninstall_app` |
| 2920–3032 | **8. Luồng nền**: `start_bg_worker` chạy Pomodoro & nhắc nghỉ mắt 20-20-20 khi WebView2 cửa sổ chính đang đóng xuống khay (theo cài đặt `bgPomo`) |
| 3033–3058 | **9. Win32 helper**: tô màu thanh tiêu đề Windows 11 (`DwmSetWindowAttribute`) |
| 3059–3142 | **10. Nghiệp vụ**: `bg_pick`, `bg_save`, `export_notes` (xuất `.md` qua `rfd`) |
| 3143–3682 | **11. Cầu nối `api_call`**: `#[tauri::command] async fn api_call(...)` xử lý toàn bộ lệnh từ JS |
| 3683–3810 | **12. Điểm vào**: `main()`, `single-instance` (`--open`), menu khay, `DragDrop` thêm nhạc, `CloseRequested` (hủy WebView2 khi `gk` bật), `RunEvent::ExitRequested` |

## `ui/index.html` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 1–532 | `<style>`: CSS biến màu/font, `body.nofx` + `@media (prefers-reduced-motion:reduce)`, layout, Glint & lưới Widget 6×7 |
| 533–663 | Khung `#app` (6 mục sidebar) + các trang: Ghi chú, Âm nhạc, Pomodoro (3 chế độ), Tâm trạng, Glint, Widget, Cài đặt (kèm công tắc `#sBgPomo`) |
| 664–743 | Cầu nối `IS_TAURI` + `api(n, ...a)`, `DEF`/`DEF2`/`KEYS`, `mig()`, `save()`, `later()`, `theme()` |
| 744–935 | Ảnh nền, font Windows, điều hướng `nav()`, trình soạn & xem Markdown Ghi chú, xuất `.md` |
| 936–1115 | Sound effect (gửi sang `rodio`: `amb_set`/`amb_pause`/`amb_fade`), hẹn giờ tắt dần, Trình phát nhạc (`MA` proxy gọi `mp_cmd` + đồng bộ `audio_state`) |
| 1116–1325 | Pomodoro 3 chế độ (`down`/`until`/`up`), nhắc nghỉ mắt 20-20-20, hàng đợi việc, lịch sử, thống kê SVG/heatmap |
| 1326–1607 | Thanh bên Widget 6×7, đồng bộ 2 chiều (`sbTodoSync`, `sbAmbSync`, `sbMoodSync`), `island()` |
| 1608–2044 | Tâm trạng, Phím tắt toàn cục & trong app, Cài đặt, Tour 5 bước, `init()` (khôi phục Pomodoro đang chạy & chạy `pending_action`) |

Tham số dòng lệnh: `--tray` (chạy ẩn ngay xuống khay khi khởi động cùng Windows), `--open <action>` (truyền lệnh vào app đang chạy qua single-instance).

## Dữ liệu lúc chạy (`%APPDATA%\Focus Wind\`)

- `state.json` — toàn bộ ghi chú, cài đặt, lịch sử Pomodoro, phím tắt, tâm trạng, widget (ghi atomic qua `.tmp`, giữ nguyên schema từ bản 1.5.0)
- `music.json` — playlist + cài đặt trình phát
- `music_now.json` — bài đang phát dùng chung giữa cửa sổ chính và Glint
- `background.jpg` — ảnh nền đã thu nhỏ
- `island.json` — vị trí, trạng thái ghim/dock của Glint
- `win.json` — vị trí, kích thước và trạng thái phóng to của cửa sổ chính
- `update.json` — tùy chọn tự kiểm tra cập nhật (`{"auto": true/false}`)

## Kiến trúc tiến trình & tối ưu RAM

- **1 tiến trình Rust duy nhất** (`FocusWind.exe`) quản lý khay hệ thống, âm thanh (`rodio`), phím tắt toàn cục, Pomodoro chạy ngầm và các cửa sổ WebView2 (`main`, `glint`).
- Khi bật *"Thu nhỏ xuống khay"* (`gk`) và bấm `X`: cửa sổ `main` **đóng và hủy hẳn WebView2** để giải phóng RAM; lõi Rust + nhạc + phím tắt + Glint vẫn chạy nền. Bấm mở lại từ khay sẽ tạo lại WebView2 mới và khôi phục trạng thái.

## Khi cần sửa gì thì đọc ở đâu

| Việc | Đọc |
|---|---|
| Giao diện, CSS, bố cục, JS | `ui/index.html` theo vùng dòng tương ứng |
| Cầu nối lệnh JS ↔ Rust | `src-tauri/src/main.rs` hàm `api_call` (3143–3682) |
| Âm thanh offline & sound effect | `src-tauri/src/main.rs` mục 2 (`AudioEngine`, 281–660) + `ui/index.html` (936–1115) |
| Media ngoài (Spotify/YouTube) | `src-tauri/src/main.rs` mục 3 (661–978) |
| Glint & Thanh bên Widget | `src-tauri/src/main.rs` mục 4 (`GlintCtrl`, 979–2352) + `ui/index.html` (1326–1607) |
| Khay, hủy/tạo WebView2, đóng app | `src-tauri/src/main.rs` mục 6 (2577–2655) & mục 12 (3683–3810) |
| Phím tắt toàn cục | `src-tauri/src/main.rs` mục 5 (2353–2576) + `ui/index.html` (1649–1700) |
| Build, đóng gói bộ cài | `build.bat`, `installer.iss`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` |

## Đừng đọc (tiết kiệm token)

`src-tauri/target/`, `dist/`, `sounds/*.mp3`, `icon.ico`, `ui/icon.ico`, `src-tauri/icons/icon.ico`.
