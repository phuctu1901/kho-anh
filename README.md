<div align="center">
  <img src="kho_anh/icons/128x128@2x.png" alt="Kho Ảnh" width="96" height="96" />
  <h1>Kho Ảnh</h1>
  <p><strong>Thư viện ảnh và video gia đình chạy 100% ngoại tuyến trên Windows &amp; macOS — giao diện dòng thời gian kiểu Immich, không cần máy chủ.</strong></p>
  <p>
    <a href="https://khoanh.1labs.space">Trang chủ &amp; Demo tương tác</a> ·
    <a href="https://khoanh.1labs.space/downloads/KhoAnh-Setup-0.1.0-x64-full-ai.exe">Tải bộ cài Windows Full AI (.exe)</a> ·
    <a href="https://app.1labs.space/s/351ba5c4977d2c47e456a724b3e947d4b75fb1ec535e164d">1Labs Software Hub</a> ·
    <a href="https://github.com/phuctu1901/kho-anh/releases">Phát hành</a>
  </p>
</div>

---

> **English summary:** **Kho Ảnh** (*"Photo Store"*) is a local-first, serverless desktop photo and video library for Windows 10/11 and macOS built with **Rust, Tauri 2, Svelte 5, SQLite, and ONNX Runtime (DirectML / CoreML)**. It delivers an Immich-style justified timeline, Live Photo & Android Motion Photo playback, multilingual Vietnamese semantic search (`ViT-B-16-SigLIP2`), on-device face clustering (`buffalo_l`), read-only iPhone & Android USB import plus an embedded Immich-compatible Wi-Fi upload server (`:2283`), end-to-end encrypted Google Drive backup (`age` X25519), and reversible duplicate/corrupt-file cleanup powered by an enhanced `czkawka_core` engine.

---

## Tổng quan giao diện

![Tổng quan Kho Ảnh — dòng thời gian, tìm kiếm tiếng Việt trên thiết bị và chế độ ổ cứng rời ngoại tuyến](docs/screenshots/kho-anh-overview.png)

<p align="center">
  <img src="docs/screenshots/kho-anh-map-vietnam.png" alt="Bản đồ chủ quyền Việt Nam — Hoàng Sa, Trường Sa" width="49%" />
  <img src="docs/screenshots/kho-anh-phone-import.png" alt="Nhập ảnh iPhone & Android qua USB chỉ đọc và Wi-Fi Immich" width="49%" />
</p>

---

## Vì sao có Kho Ảnh?

Khi ảnh và video từ nhiều đời iPhone, Android dồn về máy tính hoặc ổ SSD rời tới hàng chục nghìn tệp, người dùng gia đình thường kẹt giữa hai lựa chọn:
- **Dựng máy chủ tự quản (như Immich):** trải nghiệm duyệt ảnh rất tốt nhưng đòi hỏi Docker, PostgreSQL, máy bật 24/7 và công bảo trì mỗi lần cập nhật breaking change.
- **Dùng trình xem thư mục hoặc công cụ dọn tệp truyền thống:** rút ổ SSD rời ra là không xem hay tìm lại được gì; một số trình quét tệp còn báo “ảnh hỏng” oan hàng nghìn ảnh JPEG tốt của iPhone/Android do có gắn bản đồ độ sáng (MPF gain map) hoặc đuôi video Ảnh động.

**Kho Ảnh** gộp cả hai nhu cầu — **thưởng thức kỷ niệm hàng ngày** và **bảo trì, sao lưu kho lưu trữ an toàn** — vào một ứng dụng máy tính duy nhất:

1. **Chỉ mở đọc thư mục ảnh gốc:** Kho Ảnh giữ nguyên cấu trúc thư mục sẵn có của bạn, tự theo dõi tệp mới trực tiếp (`FSEvents` trên macOS, `ReadDirectoryChangesW` trên Windows). Không một tệp nào bị xoá hay di chuyển nếu bạn không chủ động xác nhận; mọi thao tác dọn đều đi qua **Thùng rác** có hoàn tác.
2. **Ổ SSD rời rút ra vẫn duyệt và tìm kiếm bình thường:** cơ sở dữ liệu SQLite và bộ đệm ảnh thu nhỏ nằm trên ổ máy tính. Khi ổ chứa ảnh gốc đang rút, toàn bộ dòng thời gian, khuôn mặt, album và tìm kiếm AI vẫn hoạt động với nhãn **Ngoại tuyến** rõ ràng.
3. **AI đa ngữ chạy 100% trên máy (đóng gói sẵn Offline):**
   - **Tìm kiếm ngữ nghĩa tiếng Việt (`ViT-B-16-SigLIP2`):** gõ tiếng Việt có dấu hoặc không dấu (*“bãi biển lúc hoàng hôn”*, *“con mèo nằm trên ghế gỗ”*, *“biên lai chuyển khoản”*), kết hợp lọc theo tên tệp, ngày chụp hoặc đời máy ảnh.
   - **Gom nhóm khuôn mặt (`buffalo_l` SCRFD + ArcFace):** tự động gom theo từng người để đặt tên, gộp hoặc ẩn hoàn toàn ngoại tuyến.
   - **Tăng tốc phần cứng:** chạy **DirectML GPU** trên Windows 10/11 (AMD, Intel, NVIDIA — tự tách luồng `ArcFace` CPU ổn định và tự lùi về CPU nếu máy không có GPU DirectX 12) và **CoreML** trên macOS.
4. **Nhập ảnh iPhone & Android song song qua USB và Wi-Fi:**
   - **Cáp USB chỉ đọc:** Windows WPD (`GENERIC_READ`, tự loại trừ ổ SSD/USB lưu trữ di động `WPDBusEnum`) và macOS (`ImageCaptureCore` cho iPhone + bộ khách USB MTP thuần Rust `nusb` cho Android, hỗ trợ video 4K `> 4 GiB`). Tự động bỏ qua `Android/data`, `.thumbnails` và tôn trọng `.nomedia`.
   - **Đồng bộ không dây qua ứng dụng Immich chính chủ:** nhúng sẵn máy chủ tương thích giao thức Immich tại cổng `2283`; mở app Immich trên iOS/Android trỏ về địa chỉ LAN của máy tính để tự đẩy ảnh mới, Live Photo và Ảnh động về kho (đối chiếu băm `BLAKE3` chống chép trùng).
   - **Phát trực tiếp Live Photo & Motion Photo:** ghép cặp ảnh + `.MOV` của iPhone và đọc trực tiếp luồng MP4 nhúng cuối tệp JPEG/HEIC của Samsung, Google Pixel, Xiaomi, OPPO.
5. **Bản đồ ảnh chụp chuẩn chủ quyền Việt Nam:** gom cụm toạ độ GPS, hiển thị bản đồ tiếng Việt khẳng định rõ chủ quyền **Quần đảo Hoàng Sa (TP. Đà Nẵng)** và **Quần đảo Trường Sa (Tỉnh Khánh Hòa)** cùng lớp địa danh 18 đảo trực thuộc, có lưu đệm mảnh bản đồ để xem ngoại tuyến.
6. **Bốn công cụ dọn dẹp & quy hoạch kho ảnh an toàn:**
   - **Ảnh trùng tuyệt đối (`BLAKE3`)** và **Ảnh gần giống (3 mức độ khắt khe)** đặt cạnh nhau để chọn giữ tấm nét nhất.
   - **Kiểm hỏng JPEG / HEIC chính xác:** đã loại bỏ lỗi báo hỏng giả trên ảnh iPhone có MPF gain map / Motion Photo trailer, đồng thời tự dò tìm **Bản tốt** lành lặn trong kho trước khi đề xuất dọn.
   - **Sắp xếp thư mục theo ngày chụp (`YYYY/MM`):** trích ngày từ EXIF → tên tệp → thư mục, chép khác ổ luôn kiểm lại `BLAKE3` trước khi xoá nguồn và ghi nhật ký `.photo-organizer` để hoàn tác nguyên trạng 1 chạm.
7. **Sao lưu Google Drive mã hóa đầu-cuối (`age` X25519):** mã hóa tệp ngay trên máy trước khi tải lên bằng OAuth client của riêng bạn (quyền hẹp `drive.file`), cất khoá trong macOS Keychain / Windows Credential Manager kèm mã khôi phục một lần, chính sách chỉ thêm (*append-only*) và không tốn băng thông tải lại khi bạn đổi tên hay sắp xếp lại thư mục trên máy.

---

## Tải về & Cài đặt (`v0.1.0`)

Trang giới thiệu và tải trực tiếp (hỗ trợ tạm dừng/nối tệp `HTTP 206 Range`): **https://khoanh.1labs.space**  
Trang phân phối tổng hợp trên 1Labs Software Hub: **https://app.1labs.space/s/351ba5c4977d2c47e456a724b3e947d4b75fb1ec535e164d**

| Gói phát hành | Nền tảng | Dung lượng | Mã băm kiểm tra `SHA-256` |
|---|---|---|---|
| [**`KhoAnh-Setup-0.1.0-x64-full-ai.exe`**](https://khoanh.1labs.space/downloads/KhoAnh-Setup-0.1.0-x64-full-ai.exe)<br/>Bộ cài Kho Ảnh đầy đủ (đóng gói sẵn `DirectML.dll`, `FFmpeg` và đủ 8 mô hình AI ONNX offline) | Windows 10 / 11 (x64) | `1,61 GiB`<br/>(`1.723.503.232` B) | `152e2cb658411037a615602ca527b8c4c2b57c546d8a3f8aab9dbc131118ef8b` |
| [**`Krokiet-kho-anh-windows-x64.exe`**](https://khoanh.1labs.space/downloads/Krokiet-kho-anh-windows-x64.exe)<br/>Công cụ quét dọn tệp đa năng Krokiet bản lẻ chạy ngay (100% tiếng Việt) | Windows 10 / 11 (x64) | `62 MiB`<br/>(`65.454.592` B) | `80c2a70486438b5c2f58b3973e30864db0b545ba285f37da436aa42f55842653` |
| [**`Krokiet-kho-anh.dmg`**](https://khoanh.1labs.space/downloads/Krokiet-kho-anh.dmg)<br/>Công cụ quét dọn tệp đa năng Krokiet bản lẻ cho macOS | macOS (Apple Silicon) | `23 MiB`<br/>(`23.712.438` B) | `c3226476cf91acf7e47f3e10749a9f6c8a32a5974e55dfc5e23887fc0ad46f83` |

> **Lưu ý trên Windows:** Bộ cài cài gọn vào `%LOCALAPPDATA%\Programs\Kho Ảnh` (không yêu cầu quyền Admin) và tự tạo lối tắt trên Desktop & Start Menu. Ở lần mở đầu tiên, nếu Windows SmartScreen hiện bảng *“Windows protected your PC”* (do tệp phát hành trực tiếp chưa mua chứng chỉ EV thương mại), hãy đối chiếu khớp mã `SHA-256` ở trên rồi chọn **More info → Run anyway**.

---

## Số liệu đo kiểm thực tế

Đo trực tiếp trên máy tính Windows 11 Pro sử dụng GPU tích hợp **AMD Radeon 780M** qua DirectML với kho ảnh gia đình thực tế **30.193 tệp** (`136 GB`):

| Hạng mục | Kết quả trên DirectML GPU | Ghi chú kỹ thuật |
|---|---|---|
| Nạp mô hình tìm kiếm ngữ nghĩa (`ViT-B-16-SigLIP2`) | **3,55 giây** | Nạp lười khi cần, tự giải phóng RAM sau khi phân tích xong |
| Nạp mô hình khuôn mặt (`buffalo_l`) | **0,41 giây** | SCRFD chạy DirectML GPU, ArcFace `112×112` chạy CPU đa luồng |
| Tốc độ phân tích nội dung ảnh | **52 ms / ảnh** | Nhanh gấp **7,5 lần** CPU (`389 ms/ảnh`), độ khớp cosine `1.000000` |
| Báo hỏng giả trên ảnh JPEG iPhone có MPF gain map | **0 / 2.587 ảnh** | Đã sửa tận gốc lỗi báo hỏng oan `2.587` ảnh tốt của bộ quét cũ |
| Bộ nhớ RAM khi duyệt dòng thời gian thông thường | **46 – 130 MB** | Phân tích AI chạy nền trên pool giải mã riêng, không chặn tạo ảnh thu nhỏ |

---

## Kiến trúc mã nguồn (Cargo Workspace)

Kho mã nguồn được tổ chức thành một Cargo Workspace thống nhất (Rust Edition 2024):

| Thư mục / Crate | Vai trò |
|---|---|
| `kho_anh/` | Ứng dụng Desktop chính **Kho Ảnh** (Tauri 2 + SQLite WAL + giao thức `kho://` truyền ảnh/video `Range` 206 + theo dõi thư mục trực tiếp) |
| `kho_anh/ui/` | Giao diện người dùng **Svelte 5 + TypeScript + Vite** (100% tiếng Việt tại `src/lib/i18n/vi.ts`, hệ thống thiết kế trong `PRODUCT.md` & `DESIGN.md`) |
| `kho_anh_ml/` | Bộ suy luận AI trên thiết bị qua ONNX Runtime (`ort`): tìm kiếm đa ngữ `ViT-B-16-SigLIP2__webli` và nhận diện/gom cụm khuôn mặt `buffalo_l` (CoreML trên macOS, DirectML + CPU trên Windows) |
| `kho_anh_iphone/` | Nhập ảnh & video chỉ đọc qua USB từ iPhone và Android (`ImageCaptureCore` + USB MTP thuần Rust `nusb` trên macOS; WPD COM trên Windows; bộ lọc thư mục thông minh & lịch sử hoàn tác theo đợt) |
| `kho_anh_server/` | Máy chủ HTTP nhúng tương thích giao thức Immich (`:2283`) để ứng dụng Immich trên iPhone / Android tự động sao lưu ảnh, video 4K, Live Photo và Motion Photo qua Wi-Fi nội bộ |
| `kho_anh_backup/` | Sao lưu & khôi phục Google Drive mã hóa đầu-cuối (`age` X25519, OAuth PKCE `drive.file`, lưu khoá vào Keychain / Windows Credential Manager, tải lên nối tiếp resumable) |
| `landing/` | Trang giới thiệu sản phẩm, bản mô phỏng giao diện tương tác và máy chủ `serve.py` hỗ trợ tải nối tiếp `HTTP 206` (đang chạy tại `https://khoanh.1labs.space`) |
| `czkawka_core/` | Lõi quét đa luồng Rust (kế thừa từ Czkawka và mở rộng thêm: sửa giải mã JPEG MPF/Motion Photo, kiểm hỏng HEIC thuần Rust, ghép đôi ảnh hỏng với *Bản tốt*, công cụ *Sắp xếp thư mục theo ngày chụp* có kiểm `BLAKE3` & nhật ký hoàn tác) |
| `krokiet/` | Công cụ dọn dẹp tệp đa năng giao diện Slint bản độc lập — đã Việt hoá 100% và bổ sung thẻ *Sắp xếp ảnh* |

---

## Tự biên dịch từ mã nguồn

### Yêu cầu môi trường
- **Rust** toolchain mới nhất (hỗ trợ Edition 2024)
- **Node.js 22+** và **pnpm** (cho giao diện `kho_anh/ui`)
- **macOS 13+** (Xcode Command Line Tools) hoặc **Windows 10/11 x64** (MSVC Build Tools + WebView2; đóng gói bộ cài cần Inno Setup 6)

### Chạy phát triển & đóng gói trên macOS
```bash
# Cài đặt gói giao diện và kiểm tra kiểu TypeScript / Svelte
pnpm --dir kho_anh/ui install
pnpm --dir kho_anh/ui check

# Chạy thử giao diện với dữ liệu giả lập (không cần thư viện ảnh thật)
pnpm --dir kho_anh/ui dev   # mở http://localhost:1420/?fixture

# Đóng gói ứng dụng Kho Ảnh.app cho macOS
cd kho_anh && cargo tauri build
```

### Đóng gói bản đầy đủ AI trên Windows 10/11 (PowerShell)
> **Quan trọng:** Khi biên dịch `kho_anh.exe` độc lập ngoài `cargo tauri build`, bắt buộc bật `--features kho_anh/custom-protocol` để nhúng `kho_anh/ui/dist` vào tệp thực thi. Kịch bản `build_windows.ps1` đã tự động hoá toàn bộ quy trình này:

```powershell
# Biên dịch kho_anh.exe (DirectML + custom-protocol), gom DirectML.dll, FFmpeg, 8 mô hình ONNX
# và đóng gói ra dist\KhoAnh-Setup-0.1.0-x64-full-ai.exe qua Inno Setup 6:
powershell -ExecutionPolicy Bypass -File kho_anh\windows\build_windows.ps1 -BundleModels -ModelsSource "C:\duong-dan-models-onnx"
```

### Chạy kiểm thử
```bash
cargo test -p kho_anh -p kho_anh_ml -p kho_anh_iphone -p kho_anh_backup -p kho_anh_server
```

---

## Giấy phép & Ghi công nguồn gốc

- **Kho Ảnh** (`kho_anh`, `kho_anh_ml`, `kho_anh_iphone`, `kho_anh_backup`, `kho_anh_server`, `landing`) được phát hành theo giấy phép **MIT**.
- Dự án được xây dựng dựa trên và mở rộng lõi quét tệp đa luồng `czkawka_core` (**MIT**) cùng công cụ lẻ `krokiet` (**GPL-3.0-only**) từ dự án gốc [Czkawka / Krokiet](https://github.com/qarmin/czkawka) của tác giả **Rafał Mikrut (`@qarmin`)** — xin trân trọng ghi công tác giả và cộng đồng đóng góp upstream.
- Biểu tượng kế thừa trong các công cụ Czkawka/Krokiet gốc tuân theo [CC BY 4.0](LICENSE_CC_BY_4_ICONS).
