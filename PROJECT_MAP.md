# Bản đồ dự án Focus Wind (đọc file này trước, đừng quét cả thư mục)

App desktop Windows: **Tauri v2 (Rust) + WebView2, chạy offline**. Không bundler JS, không framework frontend; toàn bộ backend Rust gom trong 1 file (`src-tauri/src/main.rs`) và toàn bộ UI nằm trong 1 file (`ui/index.html`).
Cập nhật ngày 11/12/2026 (bản **2.0.2** — một nguồn version `VERSION` + `build.bat` tự ghi `latest.json`).

## Bảng file

| Đường dẫn | Loại | Vai trò |
|---|---|---|
| `src-tauri/src/main.rs` (~4.892 dòng) | **Backend Rust (duy nhất)** | Toàn bộ lõi: dữ liệu JSON, âm thanh `rodio`, Windows Media Session, Glint Win32, phím tắt toàn cục, khay hệ thống, hủy/tạo WebView2, Pomodoro ngầm, autostart, cập nhật |
| `src-tauri/Cargo.toml` | Cấu hình Rust | Khai báo crate (`tauri` v2, `rodio`, `windows`, `reqwest`, `sha2`, `rfd`, `walkdir`) và profile release (`opt-level = "s"`, `lto = "thin"`, `strip = true`) |
| `src-tauri/.cargo/config.toml` | Cấu hình Cargo | Đặt `jobs = 2` để tránh tràn bộ nhớ ảo Windows (`os error 1455`) khi biên dịch |
| `src-tauri/tauri.conf.json` | Cấu hình Tauri | `frontendDist: "../ui"`, `withGlobalTauri: true`, cửa sổ `main`, đóng gói `sounds/*.mp3` |
| `src-tauri/capabilities/default.json` | Phân quyền Tauri v2 | Quyền `core:default`, `notification:default` cho cửa sổ `main` và `glint` |
| `src-tauri/build.rs` | Build Tauri | `tauri_build::build()` |
| `src-tauri/icons/icon.ico` | Tài nguyên | Icon exe & khay hệ thống |
| `ui/index.html` (~2.190 dòng) | **UI (duy nhất)** | HTML + CSS + JS của cửa sổ chính (`#app`) và Glint (`#isl`), nối `api(...)` sang `window.__TAURI__.core.invoke('api_call', ...)` |
| `ui/icon.ico` | Tài nguyên | Icon hiển thị trong giao diện (`<img src="icon.ico">`) |
| `sounds/*.mp3` (6 file, ~13,8 MB) | Tài nguyên | Sound effect nền: `city`, `fire`, `lofi`, `rain`, `typing`, `wind` (do `rodio` phát trực tiếp từ đĩa) |
| `build.bat` | Build | Đọc version từ `VERSION` → đồng bộ sang `Cargo.toml`/`tauri.conf.json` → `cargo build --release` → gom `dist/FocusWind/` → Inno Setup ra `dist/FocusWind-Setup.exe` → tự ghi `latest.json` |
| `VERSION` | Build | Phiên bản app (**nguồn duy nhất** — sửa ở đây, build.bat tự đồng bộ) |
| `scripts/sync-version.ps1` | Build | Đồng bộ `VERSION` → `src-tauri/Cargo.toml` + `src-tauri/tauri.conf.json` |
| `scripts/write-latest.ps1` | Build | Cập nhật `latest.json` (version + url + sha256, giữ `notes`) sau khi có bộ cài |
| `installer.iss` | Build | Bộ cài Inno Setup (cùng `AppId` với bản 1.5.0 để nâng cấp không mất dữ liệu; startup dùng cờ `--tray`; nhận version qua `/DAppVersion`) |
| `latest.json` | Phát hành | Thông tin bản mới nhất (`version`, `url`, `notes`, `sha256`) — `build.bat` tự ghi |
| `.gitignore` | Git | Bỏ qua `src-tauri/target/`, `dist/`, `build/`, `*.log`, `*.tmp` |
| `src-tauri/target/` | **Rác biên dịch** | Không đọc, không commit |
| `dist/FocusWind/` + `dist/FocusWind-Setup.exe` | **Sản phẩm build** | Không sửa, không đọc, không commit |

## `src-tauri/src/main.rs` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 1–122 | Import, hằng số kích thước Glint (`ISL_*`, `SB_*`, `PEEK_*`), bảng 17 phím tắt `HK_ACTIONS`, `UPDATE_URL`, `RUN_KEY_SUB` |
| 123–308 | **1. Trạng thái & Dữ liệu**: `AppState`, `%APPDATA%\Focus Wind\` (tự copy từ `RWindUI` nếu nâng cấp từ bản cũ), `write_atomic` |
| 309–692 | **2. Lõi âm thanh `rodio`**: `AudioEngine` (6 kênh sound effect lặp vô hạn + trình phát nhạc offline, seek, fade), `mp_pick`, `mp_expand` |
| 693–1010 | **3. Windows Media Session**: bắt bài đang phát & điều khiển Spotify/YouTube/trình duyệt (`now_playing_external`, `media_control_external`, `press_media`, `press_volume`, `step_track_headless`) |
| 1011–2486 | **4. Glint & Thanh bên Widget 6×7**: `GlintCtrl`, `harden_glint_hwnd`, `build_region` / `clip_children`, animation morph/dock/undock/collapse/reveal (thu gọn ngay khi chuột rời khỏi Glint, không còn thời gian chờ), kéo–thả `glint_drag_start` (Thanh bên thu gọn bám mép + cập nhật hình theo con trỏ trong lúc kéo), tự ẩn khi fullscreen (`is_fullscreen_other`), `start_glint_watcher` |
| 2487–2706 | **5. Phím tắt toàn cục**: `RegisterHotKey`, vòng lặp `GetMessageW`, `dispatch_hotkey`, `start_hotkey_thread` |
| 2707–2795 | **6. Khay hệ thống & WebView2**: nhớ vị trí/cỡ cửa sổ (`win.json`), `show_or_recreate_main` (tạo lại WebView2 khi mở từ khay), `quit_all` |
| 2796–3130 | **7. Hệ thống**: Autostart Registry (`--tray`), tạo shortcut `.lnk`, tự kiểm tra & tải cập nhật `latest.json` (`UPD_JS`, `update_install`), `uninstall_app` |
| 3131–4022 | **8. Lõi Pomodoro (Rust) & luồng nền**: tick 250ms, nhắc nghỉ mắt 20-20-20, `start_bg_worker` khi cửa sổ chính đóng xuống khay (theo cài đặt `bgPomo`) |
| 4023–4048 | **9. Win32 helper**: tô màu thanh tiêu đề Windows 11 (`DwmSetWindowAttribute`) |
| 4049–4148 | **10. Nghiệp vụ**: `bg_pick`, `bg_save`, `export_notes` (xuất `.md` qua `rfd`) |
| 4149–4732 | **11. Cầu nối `api_call`**: `#[tauri::command] async fn api_call(...)` xử lý toàn bộ lệnh từ JS |
| 4733–4892 | **12. Khởi chạy & sự kiện cửa sổ**: `main()`, `single-instance` (`--open`), menu khay, `DragDrop` thêm nhạc, `CloseRequested` (hủy WebView2 khi `gk` bật), `RunEvent::ExitRequested` |

## `ui/index.html` — bản đồ theo vùng dòng

| Dòng | Nội dung |
|---|---|
| 1–583 | `<style>`: CSS biến màu/font, `body.nofx` + `@media (prefers-reduced-motion:reduce)`, layout, Glint & lưới Widget 6×7 |
| 584–725 | Khung `#app` (6 mục sidebar) + các trang: Ghi chú, Âm nhạc, Pomodoro (3 chế độ), Tâm trạng, Glint, Widget, Cài đặt (danh sách dọc kiểu "mở folder" `#sTabs` + breadcrumb `#setCrumb`, kèm công tắc `#sBgPomo`) |
| 726–805 | Cầu nối `IS_TAURI` + `api(n, ...a)`, `DEF`/`DEF2`/`KEYS`, `mig()`, `save()`, `later()`, hiệu ứng, `theme()`, bảng màu |
| 806–995 | Ảnh nền, font Windows, điều hướng `nav()`, trình soạn & xem Markdown Ghi chú (chế độ Xem cho bôi đen/copy chữ), xuất `.md` |
| 996–1185 | Âm nhạc + sound effect (gửi sang `rodio`: `amb_set`/`amb_pause`/`amb_fade`), hẹn giờ tắt dần, Trình phát nhạc (`MA` proxy gọi `mp_cmd` + đồng bộ `audio_state`); kéo-thả đổi thứ tự bài hát bằng Pointer Events (WebView2 chặn HTML5 DnD) |
| 1186–1474 | Pomodoro 3 chế độ (`down`/`until`/`up`), nhắc nghỉ mắt 20-20-20, hàng đợi việc, lịch sử, thống kê SVG/heatmap |
| 1475–1636 | Thanh bên Widget 6×7: dựng lưới, kéo thả, đổi cỡ, nhiều trang, template; slider sound effect ở widget tự cập nhật tại chỗ (`data-amb`) khi cửa sổ chính đổi âm lượng |
| 1637–1778 | Đồng bộ 2 chiều (`sbTodoSync`, `sbAmbSync`, `sbAmbWidget`, `sbMoodSync`), Glint (`island()`) |
| 1779–1880 | Tâm trạng, phím tắt toàn cục & trong app |
| 1881–2190 | `main()`: Cài đặt, Tour 5 bước (`TOUR`), `init()` (khôi phục Pomodoro đang chạy & chạy `pending_action`) |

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
- Cửa sổ chính và Glint là **hai WebView2 riêng biệt** cùng nạp `ui/index.html`: đồng bộ một chiều Rust → cửa sổ đích qua `window.*Sync` (ví dụ `amb_set` báo sang cả `main` lẫn `glint`).

## Khi cần sửa gì thì đọc ở đâu

| Việc | Đọc |
|---|---|
| Giao diện, CSS, bố cục, JS | `ui/index.html` theo vùng dòng tương ứng |
| Cầu nối lệnh JS ↔ Rust | `src-tauri/src/main.rs` hàm `api_call` (4149–4732) |
| Âm thanh offline & sound effect | `src-tauri/src/main.rs` mục 2 (`AudioEngine`, 309–692) + `ui/index.html` (996–1185) |
| Media ngoài (Spotify/YouTube) | `src-tauri/src/main.rs` mục 3 (693–1010) |
| Glint & Thanh bên Widget | `src-tauri/src/main.rs` mục 4 (`GlintCtrl`, 1011–2486) + `ui/index.html` (1475–1778) |
| Khay, hủy/tạo WebView2, đóng app | `src-tauri/src/main.rs` mục 6 (2707–2795) & mục 12 (4733–4892) |
| Phím tắt toàn cục | `src-tauri/src/main.rs` mục 5 (2487–2706) + `ui/index.html` (1826–1880) |
| Build, đóng gói bộ cài | `build.bat`, `installer.iss`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` |

## Đừng đọc (tiết kiệm token)

`src-tauri/target/`, `dist/`, `sounds/*.mp3`, `icon.ico`, `ui/icon.ico`, `src-tauri/icons/icon.ico`.
