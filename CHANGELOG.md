# Changelog — Focus Wind

<!-- Ghi thay đổi mới ở TRÊN CÙNG (mới nhất trước). Đăng update xong thì xoá hết nội dung, để lại khung này. -->

## [Chưa phát hành]

### 11/12/2026 — 2.0.2: một nguồn version + tự ghi latest.json khi build
- **Một nguồn version:** thêm file `VERSION`; `build.bat` đọc file này rồi tự đồng bộ sang `src-tauri/Cargo.toml` và `src-tauri/tauri.conf.json` (qua `scripts/sync-version.ps1`) và truyền cho bộ cài. Đổi phiên bản chỉ cần sửa `VERSION`.
- **Tự ghi `latest.json` khi build:** sau khi tạo bộ cài, `build.bat` gọi `scripts/write-latest.ps1` để cập nhật `version`, `url` (link tải đúng repo) và `sha256` của bộ cài vừa build, giữ nguyên phần `notes`.
