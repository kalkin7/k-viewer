# k-viewer 기술 결정 기록

## 2026-12-26 · M1 TXT 디코딩·페이지네이션·입력 API
- **인코딩 판별(`crates/formats`)**: `encoding_rs = "0.8.44"`를 도입해 `EUC_KR`로 CP949를 처리. `BOM → 엄격 UTF-8 → 무BOM UTF-16 NUL 분포 휴리스틱 → 한국어 우선 CP949` 순으로 판별하며, 항상 `File::open` 읽기 전용으로만 연다.
- **뷰포트 우선 조판(`crates/layout`)**: 대용량 TXT에서도 첫 본문과 페이지 넘김이 `1ms` 미만으로 유지되도록 `layout_one_page`는 현재 화면 높이를 채우는 문단까지만 토크나이즈·측정한다. 개행 없는 초장문(100k 자)은 `8 KiB` 접두사로 잘라 처리하고, `byte_range` 기반으로 전진을 보장한다.
- **MSRV 호환성**: `is_multiple_of`(Rust 1.87+) 대신 `% LINE_INDEX_STRIDE == 0`을 사용해 워크스페이스 `rust-version = "1.85"`를 유지.
- **GPUI 0.3.0 입력 API 확인**:
  - 휠 이벤트 메서드는 `on_scroll_wheel`(deprecated)이 아니라 `on_scroll`을 사용.
  - 파일 대화상자는 `cx.prompt_for_paths(PathPromptOptions)` (`oneshot::Receiver`)로 비동기 호출.
  - 탐색기 드래그 앤 드롭은 `.on_drop::<ExternalPaths>`로 수신.
- **어두운 테마 대비 수정**: 어두운 테마(`ThemePreset::Dark`)의 강조색을 `#276C60`에서 `#90CBB8`로 분리해 활성 버튼 가독성을 확보.

## 2026-12-25 · 명세 1.2 UI/UX 결정 및 M0 고정
- 커스텀 타이틀바(CSD), Overlay 패널, 단일 창 + 탭(`D11`, Windows Mutex + Named Pipe IPC), 본문 드래그 선택·복사(`Ctrl+C`), 최근 파일·최근 폴더(각 최대 20개).
- Rust `1.101.0-x86_64-pc-windows-msvc`, GPUI `=0.3.0`, `gpui_platform = "=0.3.0"` (`d3d11` + `DirectWrite`), `RenderImage`는 BGRA 순서, `open_window`는 `.detach()` 호출.
