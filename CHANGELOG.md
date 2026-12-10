# Changelog — Focus Wind

<!-- Ghi thay đổi mới ở TRÊN CÙNG (mới nhất trước). Đăng update xong thì xoá hết nội dung, để lại khung này. -->

## [2.0.1] — 10/12/2026

### Glint
- Bỏ thời gian chờ tự thu gọn: Glint thu gọn ngay khi chuột rời khỏi nó (trước đây phải chờ 3–60 giây). Ô "Thu gọn sau (giây)" trong Cài đặt được bỏ theo.
- Sửa hình vùng cửa sổ (region) ở chế độ Thanh bên và viên thu gọn: luôn nằm trọn trong cửa sổ nên kéo ra giữa màn hình không còn bị cắt mất nửa hình.
- Kéo Thanh bên: tự bám mép trái/phải theo nửa màn hình mà con trỏ đang ở, viên thu gọn nằm ngay dưới con trỏ, hình cập nhật ngay khi đổi bên.

### Widget (Thanh bên)
- **Sửa lỗi không kéo được thanh âm lượng sound effect**: khi đồng bộ âm lượng, lưới widget không còn bị dựng lại giữa lúc đang kéo.
- Thanh âm lượng ở widget tô đúng vạch theo mức đang chọn.

### Cài đặt
- Bố cục 2 cột kiểu "mở folder": danh sách mục bên trái, nội dung bên phải kèm breadcrumb "Cài đặt › <mục>".

### Pomodoro
- Bỏ nút "Bỏ qua" ở màn hình chính (lệnh `pomo_skip` vẫn dùng được qua phím tắt).

### Ghi chú
- Chế độ Xem: bôi đen và copy được chữ trong ghi chú.

### Trình phát nhạc
- Kéo-thả đổi thứ tự bài hát và kéo bài sang playlist khác bằng Pointer Events (WebView2 chặn kéo-thả HTML5 nội bộ trang).
- Sửa lỗi bài đang phát bị lệch: cửa sổ Rust không còn ghi đè bài/tiêu đề khi JS đang là nguồn chính.
