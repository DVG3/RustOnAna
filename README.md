# RustOnAna

> Trình xem và học giải phẫu 3D trên desktop và máy tính bảng Android, viết bằng Rust — ngoại tuyến, nhẹ, song ngữ Việt / Anh.
>
> Offline 3D anatomy viewer & study app for desktop and Android tablets written in Rust — fast, custom-rendered, bilingual Vietnamese / English.

![RustOnAna screenshot](docs/screenshot.png)

**Tải bản chạy sẵn / Download prebuilt builds:** [GitHub Releases — `v0.2.1`](https://github.com/DVG3/RustOnAna/releases/tag/v0.2.1). Windows x64 portable: giải nén và chạy `anatomy-app.exe` hoặc `Run RustOnAna.bat` (không cần Rust hay VC++ runtime). Android arm64: cài `RustOnAna-v0.2.1-android-arm64.apk` (Android 8.0+). / Windows x64 portable zip and Android arm64 APK, both offline.

[Tiếng Việt](#tiếng-việt) · [English](#english) · [Dữ liệu & ghi công](#dữ-liệu--ghi-công--data--attribution) · [Giấy phép](#giấy-phép--license)

---

## Tiếng Việt

### Giới thiệu

**RustOnAna** là ứng dụng desktop xem và học giải phẫu 3D, dựng bằng **Rust** với **egui/eframe** và renderer **wgpu** tự viết. Ứng dụng chạy hoàn toàn ngoại tuyến trên mô hình giải phẫu **Z-Anatomy** (phái sinh từ **BodyParts3D**), giao diện song ngữ Việt / Anh.

Dữ liệu pack mặc định (`za-anatomy`) gồm:

- **3.896 cấu trúc** giải phẫu, **9 hệ cơ quan**, **1.941 node** cây phân loại
- **~4,0 triệu tam giác** (2,3 triệu đỉnh), 171 vật liệu
- **1.398 ghi chú** giải phẫu (nguồn Wikipedia qua Z-Anatomy)
- Bản dịch tiếng Việt dạng overlay (`i18n/vi.json`)

Ứng dụng phục vụ **học tập và tham khảo**, không phải công cụ chẩn đoán hay phẫu thuật.

### Tính năng

- **Khung 3D mượt**: renderer wgpu offscreen, render theo nhu cầu, FXAA, tùy chọn MSAA 4×, đường viền/hốc theo không gian màn hình.
- **Ánh sáng & màu dễ nhìn**: studio PBR-lite cố định, ACES filmic tone mapping, tùy chọn **màu pastel** giữ sắc gốc của vật liệu, có thể chỉnh độ viền, làm tối hốc, độ tương phản và khử răng cưa trong **Cài đặt**.
- **Cây phân loại & tìm kiếm**: lọc theo hệ cơ quan, tìm kiếm tiếng Anh / tiếng Việt (có dấu hoặc không dấu), ẩn/hiện từng cấu trúc hoặc cả nhánh.
- **Công cụ học**:
  - Chọn (`V`), **Dao mổ** (`K`) ẩn cấu trúc với **Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z)** hoàn tác / làm lại, Làm mờ (`F`), Cô lập (`I`), Điểm mốc (`L`).
  - Ghi chú giải phẫu, điểm mốc (landmark) dạng ghi chú hoặc dạng cấu trúc để dùng trong bài thi.
  - Nhấp đúp để lấy nét cấu trúc; nhấp đơn để xem chi tiết.
- **Làm bài kiểm tra**:
  - **Ba dạng câu hỏi**:
    - **Tìm cấu trúc** (`Locate`): nhấp cấu trúc đúng trong khung 3D.
    - **Viết tên** (`Writing`): cấu trúc đích được tô sáng; dùng **Dao mổ** (`K`) ẩn các cấu trúc che khuất rồi gõ tên bằng **tiếng Anh hoặc tiếng Việt** (không phụ thuộc ngôn ngữ giao diện), nhấn `Enter` để nộp. Chấm điểm ngoại tuyến, tất định bằng bộ chấm `anatomy-grader` (không ML/LLM, dưới 1 ms): nhận diện tên tiếng Anh / tiếng Việt / Latinh, viết tắt và từ đồng nghĩa; tha lỗi nhỏ như sai chính tả, thiếu dấu, thiếu bên/cấu trúc loại, thứ tự từ theo chế độ **Tiêu chuẩn** (hiển thị vàng “Được chấp nhận kèm cảnh báo” và vẫn tính đúng); chế độ **Nghiêm ngặt** chỉ chấp nhận đáp án chính xác. Các lỗi nghiêm trọng (sai bên, sai loại cấu trúc, sai bộ phận/đối lập, nhầm cấu trúc khác, thiếu dấu làm đổi nghĩa) luôn bị tính sai.
    - **Trắc nghiệm** (`Multiple choice`): cấu trúc đích được tô sáng; dùng **Dao mổ** (`K`) để xem, sau đó chọn 1 trong **5 đáp án** (chỉ có 1 đáp án đúng; đáp án nhiễu được chọn theo loại cấu trúc / hệ cơ quan và loại trừ tên trùng nghĩa).
  - Cấu trúc đích được **bảo vệ khỏi Dao mổ** trong hai dạng Viết tên / Trắc nghiệm; các cấu trúc khác vẫn ẩn được bình thường.
  - Điểm mốc và thanh khoảng dung sai chỉ áp dụng cho dạng **Tìm cấu trúc**.
  - Nguồn câu hỏi theo **hệ cơ quan** hoặc **cây cấu trúc** (Specification).
  - Chọn nhiều hệ, vùng cơ thể dùng chung / riêng, bao gồm biến thể, điểm mốc dạng cấu trúc.
  - Hẹn giờ không / tổng thời gian / mỗi câu, tỉ lệ trừ điểm, lưu **mẫu đề** (preset).
  - Phản hồi đúng/sai, tô sáng đáp án, xem lại câu sai.
  - **Đặt lại giữa các câu**: chỉ đặt lại các **hệ đang hiện** (xóa ẩn bằng dao mổ, làm mờ, cô lập; đường/mặt phẳng tham chiếu luôn ẩn). Các **hệ đang ẩn được giữ nguyên**; nếu câu Viết tên / Trắc nghiệm có cấu trúc đích nằm trong hệ đang ẩn hoàn toàn, hệ đó được tự động bật để tô sáng đích.
- **Song ngữ & lưu cục bộ**: chuyển Việt/Anh, cài đặt và landmark lưu ở `%APPDATA%\RustOnAna\store.json`.

### Phím tắt & thao tác

| Thao tác | Cách dùng |
|---|---|
| Xoay camera | Kéo chuột giữa, chuột phải, hoặc `Alt` + kéo chuột trái |
| Di chuyển (pan) | `Shift` + kéo (chuột trái hoặc chuột giữa/phải) |
| Thu phóng | Cuộn chuột |
| Chọn cấu trúc | Nhấp trái; nhấp đúp để lấy nét (ngoài bài thi) |
| Chọn / Dao mổ / Làm mờ / Cô lập / Điểm mốc | `V` / `K` / `F` / `I` / `L` |
| Hoàn tác / làm lại dao mổ | `Ctrl+Z` / `Ctrl+Y` hoặc `Ctrl+Shift+Z` |
| Bỏ chọn / đóng hộp thoại | `Esc` |
| Nộp câu trả lời / câu tiếp theo (trong bài thi) | `Enter` (bài Viết tên: `Enter` trong ô nhập) |

### Cài đặt & chạy

Yêu cầu: **Rust 1.95+** (edition 2024). Ứng dụng được phát triển và kiểm thử trên Windows 10/11 x64.

```powershell
# Chạy bản release (dùng pack mặc định assets/packs/za-anatomy)
cargo run --release --bin anatomy-app

# Hoặc nhấp đúp Run RustOnAna.bat trên Windows
```

Đường dẫn pack có thể đổi bằng `--pack <DIR>` hoặc biến môi trường `RUSTONANA_PACK`. Nếu chỉ có file `.exe` mà thiếu pack, ứng dụng sẽ báo không tải được gói giải phẫu.

### Bản portable (máy không cài Rust)

```powershell
cargo build --release --bin anatomy-app
```

Sao chép ra thư mục chạy:

```text
RustOnAna/
  anatomy-app.exe          # lấy từ target/release/anatomy-app.exe
  packs/za-anatomy/        # copy từ assets/packs/za-anatomy
  Run.bat                  # tùy chọn: start "" "%~dp0anatomy-app.exe"
```

- Máy đích **không cần cài Rust**.
- Cần **Visual C++ Redistributable 2015–2022 x64** (file `VCRUNTIME140.dll`); Windows 10/11 thường đã có sẵn. Có thể cài VC++ Redistributable hoặc build tĩnh với `RUSTFLAGS="-C target-feature=+crt-static"`.
- Không copy cả thư mục `target/release` — chỉ cần file `.exe` và thư mục pack.
- `Run RustOnAna.bat` gọi `cargo run` nên chỉ dùng khi có Rust; trên máy đích hãy chạy trực tiếp `anatomy-app.exe`.

### Cấu trúc workspace

| Crate | Vai trò |
|---|---|
| `crates/anatomy-core` | Mô hình dữ liệu, tìm kiếm, camera, trạng thái scene (không phụ thuộc GPU/cửa sổ) |
| `crates/anatomy-data` | Loader pack `anatomy.json` + `model.glb`, buffer GPU, i18n overlay/JSONL |
| `crates/anatomy-render` | Renderer wgpu: pass hình học + post-pass (FXAA, viền, hốc), shader WGSL, palettes, MSAA |
| `crates/anatomy-app` | Thư viện ứng dụng dùng chung + binary desktop (egui/eframe, UI, bài thi, landmark, lưu trữ, nền tảng Android) |
| `crates/anatomy-android` | cdylib mỏng cho Android `NativeActivity`, gọi vào `anatomy_app::run_android` |
| `crates/anatomy-grader` | Bộ chấm đáp án Viết tên ngoại tuyến, tất định, song ngữ (xem [`crates/anatomy-grader/README.md`](crates/anatomy-grader/README.md)) |
| `crates/anatomy-cli` | Công cụ offline: build pack từ dữ liệu Blender, `pack reorganize`, export/import i18n, `info` |
| `tools/zanatomy_export/export.py` | Script export chạy trong Blender headless để tạo dữ liệu thô |

### Build pack dữ liệu từ nguồn

Pack prebuilt nằm trong `assets/packs/za-anatomy/` (được gitignore). Quy trình dựng lại:

1. Export từ Blender 5.1 với `Startup.blend` (trích từ `Z-Anatomy.zip`):

```powershell
blender -b Startup.blend --python tools/zanatomy_export/export.py -- --out assets/raw/za
```

2. Build pack runtime:

```powershell
cargo run --release --bin anatomy-cli -- pack build
# tùy chọn: --raw DIR --out DIR --error F --ratio F --min-tris N
```

3. Công cụ i18n:

```powershell
cargo run --release --bin anatomy-cli -- i18n export-names
cargo run --release --bin anatomy-cli -- i18n import-names --file FILE
cargo run --release --bin anatomy-cli -- i18n export-notes --system N --out FILE
cargo run --release --bin anatomy-cli -- info
```

Kiểm thử:

```powershell
cargo test --workspace
```

### Android (máy tính bảng arm64, đã kiểm tra trên Galaxy Tab S9+)

Cùng mã nguồn với bản Windows: `anatomy-app` là thư viện + binary desktop, còn `anatomy-android` là cdylib mỏng chạy trong `RustOnAnaActivity` (lớp con Java của `NativeActivity`, đồng thời cầu nối `InputConnection` cho bàn phím ảo) qua eframe/winit/wgpu. Bản desktop không cần Android SDK và vẫn dùng `--pack` / `RUSTONANA_PACK` như cũ.

Yêu cầu: Android SDK (platform 36, build-tools 36), NDK `28.2.13676358`, JDK 17, Rust target `aarch64-linux-android`, và `cargo-ndk`. Script tự tìm NDK trong `ANDROID_HOME\ndk` và JDK 17 trong `D:\Programming\Tools\jdk17`.

```powershell
cargo install cargo-ndk --locked
.\tools\android\build.ps1 -Variant Release    # tạo dist\RustOnAna-Release-android-arm64.apk
.\tools\android\build.ps1 -Variant Debug      # tạo dist\RustOnAna-Debug-android-arm64.apk
.\tools\android\install.ps1 -Variant Release  # cài + chạy qua D:\MyPrograms\Android\platform-tools\adb.exe
```

- Bản `Release` dùng signing config debug hiện có trong `android/app/build.gradle.kts` (cài đặt được, chưa phải signing Play Store).
- APK chỉ chứa `arm64-v8a`; vài trăm MB đầu tiên là pack Z-Anatomy (`anatomy.json`, `model.glb`, `i18n/vi.json`) được Gradle đóng gói từ `assets/packs/za-anatomy`.
- Lần chạy đầu tiên, luồng nền chép pack ra bộ nhớ riêng của ứng dụng (`/data/user/0/com.rustonana.app/files/packs/za-anatomy`) và hiển thị tiến độ; các lần sau bỏ qua bước chép.
- `store.json` nằm trong `/data/user/0/com.rustonana.app/files/store.json`. Ứng dụng không xin quyền mạng hay bộ nhớ ngoài.
- Cảm ứng trong khung 3D: kéo một ngón để xoay, kéo hai ngón để di chuyển, chụm hai ngón để thu phóng, chạm để chọn, chạm đúp để lấy nét. Nút Hoàn tác / Làm lại và các nút công cụ được phóng to cho cảm ứng.
- Trong bài thi trên Android: dùng nút **Nộp câu trả lời / Câu tiếp theo** trên bảng bài thi; nút **Quay lại** của hệ thống được chuyển thành `Esc` (đóng hộp thoại, bỏ chọn, thoát cô lập).
- **Gõ tiếng Việt trên Android**: bàn phím ảo dùng Telex/VNI hoặc tiếng Anh hoạt động trong ô tìm kiếm, bài thi Viết tên, ô tên/ghi chú điểm mốc và tên mẫu đề. `RustOnAnaActivity` cung cấp `InputConnection` thật và chuyển các sự kiện IME (preedit/commit/xóa) sang egui; xóa lùi khi đang ghép dấu xóa đúng từng ký tự và không làm hiện lại ký tự cũ. Thanh bên khóa độ rộng khi đang gõ để kết quả tìm kiếm không tự mở rộng panel.
- Build Android không bật `accesskit` của eframe vì tính năng này chỉ tương thích với `android-game-activity`, không tương thích với `android-native-activity`.
- Chỉ build lại APK (bỏ qua Rust): `.\tools\android\build.ps1 -Variant Debug -SkipRust`; xem log: `adb -s <serial> logcat -s RustOnAna`.

---

## English

### Overview

**RustOnAna** is an offline desktop 3D anatomy viewer and study app built in **Rust** with **egui/eframe** and a custom **wgpu** renderer. It runs entirely offline on the **Z-Anatomy** anatomy model (derived from **BodyParts3D**) and ships with a bilingual Vietnamese / English interface.

The default `za-anatomy` pack contains **3,896 anatomical structures**, **9 organ systems**, **1,941 taxonomy nodes**, **~4.0 million triangles**, and **1,398 anatomy notes** (sourced from Wikipedia via Z-Anatomy), plus a Vietnamese translation overlay.

This project is for **education and reference only**; it is not a diagnostic or surgical tool.

### Features

- **Smooth 3D viewport**: custom wgpu offscreen renderer, render-on-demand, FXAA, optional 4× MSAA, screen-space contours and cavity shading.
- **Pleasant studio look**: fixed PBR-lite studio rig, ACES filmic tone mapping, optional **pastel palette** preserving each material's original hue, adjustable contours, cavity darkening, contrast and anti-aliasing in **Settings**.
- **Taxonomy & search**: system filters, English/Vietnamese search (with or without diacritics), show/hide individual structures or subtrees.
- **Study tools**: Select (`V`), **Knife** (`K`) hide with **Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z)** undo/redo, Fade (`F`), Isolate (`I`), Landmark (`L`), anatomy notes, note/structure landmarks, double-click focus.
- **Exams**:
  - **Three question types**:
    - **Locate**: click the correct structure in the 3D viewport.
    - **Writing**: the target structure is highlighted; use **Knife** (`K`) to hide blocking structures, then type its name in **English or Vietnamese** (regardless of UI language) and press `Enter` to submit. Grading is offline and deterministic via the `anatomy-grader` crate (no ML/LLM, under 1 ms): recognizes English / Vietnamese / Latin names, abbreviations and synonyms; **Standard** mode accepts minor differences (typos, missing diacritics, omitted side/structure type, spacing, word order) as yellow “Accepted with warning” and counts them correct; **Strict** mode counts only exact answers. Hard errors (opposite side, wrong structure type, opposing modifier, identifier mismatch, confused structure, guarded missing diacritics) are always wrong.
    - **Multiple choice**: the target is highlighted; use **Knife** (`K`) to expose it, then pick 1 of **5 answers** (exactly one correct; distractors are chosen by inferred structure type / organ system and deduplicated by answer equivalence).
  - The highlighted target is **protected from Knife** in Writing / Multiple-choice; other structures remain cuttable.
  - Landmark questions and the landmark tolerance slider apply to **Locate** only.
  - System or specification (tree) question pools, multi-system/shared regions, variants, structure landmarks, no/total/per-question timers, penalty ratio, saved presets, answer feedback, wrong-question review.
  - **Per-question reset**: only **visible systems** are reset (knife cuts, fades, isolate cleared; reference helpers stay hidden). **Hidden systems stay untouched**; if a Writing / Multiple-choice target belongs to a fully hidden system, that system is turned on automatically so the target can be highlighted.
- **Bilingual & local**: Vietnamese/English toggle; settings and landmarks are stored in `%APPDATA%\RustOnAna\store.json`.

### Controls

| Action | Input |
|---|---|
| Orbit camera | Middle/right drag, or `Alt` + left drag |
| Pan | `Shift` + drag |
| Zoom | Mouse wheel |
| Select / focus | Left click; double-click to focus (outside exams) |
| Tools | `V`, `K`, `F`, `I`, `L` |
| Knife undo / redo | `Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z` |
| Clear selection / close modal | `Esc` |
| Submit / next question (exam) | `Enter` (Writing: `Enter` in the text field) |

### Run & build

```powershell
cargo run --release --bin anatomy-app   # or Run RustOnAna.bat on Windows
cargo test --workspace
```

Override the pack with `--pack <DIR>` or `RUSTONANA_PACK`. Requires Rust 1.95+ (edition 2024).

**Portable build (no Rust on target machine):** copy `target/release/anatomy-app.exe` together with `packs/za-anatomy/` (or `assets/packs/za-anatomy/`). The target needs Windows 10/11 x64 and the Visual C++ 2015–2022 x64 runtime (`VCRUNTIME140.dll`, usually already installed); alternatively build with `RUSTFLAGS="-C target-feature=+crt-static"`. Do not copy the whole `target/release` folder.

**Workspace layout:**

| Crate | Role |
|---|---|
| `crates/anatomy-core` | Data model, search, camera, scene state (GPU/windowing agnostic) |
| `crates/anatomy-data` | Pack loader (`anatomy.json` + `model.glb`), GPU buffers, i18n overlay/JSONL |
| `crates/anatomy-render` | Custom wgpu renderer: geometry pass + post pass (FXAA, contours, cavity), WGSL shaders, palettes, MSAA |
| `crates/anatomy-app` | Shared app library + desktop binary (egui/eframe UI, exams, landmarks, storage, Android platform glue) |
| `crates/anatomy-android` | Thin Android `NativeActivity` cdylib calling `anatomy_app::run_android` |
| `crates/anatomy-grader` | Offline deterministic bilingual Writing answer grader (see [`crates/anatomy-grader/README.md`](crates/anatomy-grader/README.md)) |
| `crates/anatomy-cli` | Offline tooling: pack build from Blender export, `pack reorganize`, i18n export/import, `info` |
| `tools/zanatomy_export/export.py` | Blender headless export script producing raw data |

**Pack pipeline:** `tools/zanatomy_export/export.py` (Blender headless) → `cargo run --release --bin anatomy-cli -- pack build` → `anatomy.json`, `model.glb`, `manifest.toml`, `build_report.json`, `i18n/names_vi.jsonl`.

### Android (arm64 tablets, verified on Galaxy Tab S9+)

The same source builds for Windows and Android. `anatomy-app` is now a shared rlib plus the desktop binary; `anatomy-android` is a small cdylib loaded by `RustOnAnaActivity` (a Java `NativeActivity` subclass that also hosts the IME `InputConnection` bridge) through eframe/winit/wgpu. Desktop builds do not need the Android SDK and keep `--pack` / `RUSTONANA_PACK`.

Requirements: Android SDK (platform 36, build-tools 36), NDK `28.2.13676358`, JDK 17, Rust target `aarch64-linux-android`, and `cargo-ndk`. The scripts look for the NDK under `ANDROID_HOME\ndk` and JDK 17 under `D:\Programming\Tools\jdk17`.

```powershell
cargo install cargo-ndk --locked
.\tools\android\build.ps1 -Variant Release    # writes dist\RustOnAna-Release-android-arm64.apk
.\tools\android\build.ps1 -Variant Debug      # writes dist\RustOnAna-Debug-android-arm64.apk
.\tools\android\install.ps1 -Variant Release  # adb install -r + launch on the connected tablet
```

- The `Release` variant currently uses the debug signing config in `android/app/build.gradle.kts` (installable, not Play Store–signed).
- The APK is `arm64-v8a` only. Gradle stages only the runtime pack (`anatomy.json`, `model.glb`, `i18n/vi.json`, `manifest.toml`) from `assets/packs/za-anatomy`; the pack is not duplicated in git.
- On first launch a worker thread extracts the bundled pack to app-private storage (`files/packs/za-anatomy`) with visible progress, then loads it. Later launches validate file sizes and skip extraction.
- `store.json` lives in app-private storage on Android. The app requests no network or external-storage permissions.
- Touch controls in the 3D view: one-finger drag orbits, two-finger drag pans, pinch zooms, tap selects, double-tap focuses. Toolbar, overlay and modal buttons use larger touch targets on Android; on portrait widths the chooser hides while the details panel is open.
- Exam actions use the on-panel **Submit answer / Next question** buttons. Android's Back gesture/key is mapped to `Esc` (closes overlays/dialogs, clears selection, exits isolate).
- **Vietnamese typing on Android**: the soft keyboard (Telex/VNI or English) works in the search box, Writing exam answer field, landmark name/note and preset name fields. `RustOnAnaActivity` provides a real `InputConnection` and forwards IME preedit/commit/delete events to egui; backspace during composition removes one character at a time without resurrecting deleted characters. The left sidebar keeps its width while typing so search results do not expand the panel.
- eframe's `accesskit` feature is disabled because it requires `android-game-activity` and does not compile with `android-native-activity`.
- Rebuild only the APK (skip Rust): `.\tools\android\build.ps1 -Variant Debug -SkipRust`. Logs: `adb -s <serial> logcat -s RustOnAna`.

---

## Dữ liệu & ghi công / Data & attribution

RustOnAna sử dụng và phái sinh dữ liệu giải phẫu từ các nguồn sau. Khi phân phối lại bất kỳ file nào trong `assets/` (đặc biệt `model.glb`, `anatomy.json`, `notes.json`/ghi chú) hoặc bản đóng gói, bạn phải giữ đầy đủ ghi công và giấy phép dưới đây.

### Z-Anatomy

- **Tác giả / Authors:** Lluís Vinent Juanico (Z-Anatomy project), với đóng góp của Gauthier Kervyn.
- **Nguồn / Source:** <https://github.com/LluisV/Z-Anatomy>
- **Giấy phép / License:** **Creative Commons Attribution-ShareAlike 4.0 International (CC BY-SA 4.0)** — <https://creativecommons.org/licenses/by-sa/4.0/>
- **Thay đổi bởi RustOnAna / Changes made by RustOnAna:** mô hình được export từ `Startup.blend` của Z-Anatomy bằng script `tools/zanatomy_export/export.py`; tách phần renderable, giới hạn tessellation của curve, đóng các lỗ nhỏ trên bề mặt (cap boundary loops), đơn giản hóa lưới bằng `meshopt`, đóng gói thành GLB + JSON (metres, Z-up), thêm giao diện tìm kiếm/cây/bài kiểm tra, lưu landmark và tùy chọn render màu pastel. Dữ liệu phái sinh từ Z-Anatomy được phân phối dưới **CC BY-SA 4.0** (ShareAlike).

### BodyParts3D

> **BodyParts3D, © The Database Center for Life Science licensed under CC Attribution 4.0 International.**

- **Giấy phép / License:** Creative Commons Attribution 4.0 International (**CC BY 4.0**) — <https://creativecommons.org/licenses/by/4.0/>
- **Trang giấy phép chính thức / Official license page:** <https://dbarchive.biosciencedbc.jp/en/bodyparts3d/lic.html> (cập nhật 2025-02-27; thay thế dòng CC BY-SA 2.1 Japan cũ trong một số file nguồn).
- **Dữ liệu / Dataset:** <https://dbarchive.biosciencedbc.jp/en/bodyparts3d/download.html>
- **Trích dẫn / Citation:** Mitsuhashi et al. (2009), *BodyParts3D: 3D structure database for anatomical concepts*, Nucleic Acids Research, <https://doi.org/10.1093/nar/gkn613>
- Mô hình Z-Anatomy được xây dựng dựa trên BodyParts3D; RustOnAna kế thừa dữ liệu này qua Z-Anatomy và thực hiện các thay đổi nêu ở trên. BodyParts3D là cơ thể nam trưởng thành tham chiếu (TARO MRI + hiệu chỉnh minh họa), không đầy đủ mọi biến thể giải phẫu.

### Wikipedia

- Các **ghi chú giải phẫu** trong pack được trích từ Wikipedia thông qua các text block của Z-Anatomy.
- **Giấy phép / License:** **CC BY-SA 4.0** — <https://creativecommons.org/licenses/by-sa/4.0/> (ghi công Wikipedia / Wikimedia Foundation; giữ liên kết nguồn `source_url` khi có).
- Nội dung đã được cắt gọn/định dạng lại khi đưa vào pack.

### Giấy phép / License

- **Mã nguồn RustOnAna:** **MIT** — xem [`LICENSE`](LICENSE).
- **Mô hình, ghi chú, bản dịch và dữ liệu giải phẫu phái sinh:** **CC BY-SA 4.0** theo Z-Anatomy và các giấy phép nêu trên. Giấy phép MIT không thay thế các nghĩa vụ ghi công/ShareAlike của dữ liệu.
- Các thư viện Rust sử dụng giấy phép riêng của từng crate (xem `Cargo.toml`, `Cargo.lock`).

### Miễn trừ trách nhiệm / Disclaimer

Nội dung và mô hình chỉ nhằm mục đích **học tập, giảng dạy và tham khảo**. Không sử dụng cho chẩn đoán, điều trị, phẫu thuật hoặc quyết định y tế. Mô hình đã được đơn giản hóa và chỉ đại diện cho một cơ thể nam tham chiếu.
