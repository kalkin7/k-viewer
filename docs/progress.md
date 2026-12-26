# k-viewer 진행 기록

## v0.1.6 마이너 업데이트 (완료 · 2026-12-26)

### 완료한 항목
- **검색·이동 입력창 `WM_CHAR` 영문/숫자/공백 입력 버그 수정 (`77dc66b`)**:
  - `apps/k-viewer/src/search_input.rs`: `should_consume_keydown_in_input(is_composing, ctrl, alt, key)` 헬퍼를 추가하고 무조건적 `cx.stop_propagation()`을 제거하여, 인쇄 가능 키(영문·숫자·기호·Space)·AltGr(`ctrl && alt`)·IME 조합 키가 `TranslateMessage()` → `WM_CHAR` → `replace_text_in_range` 경로로 정상 전달되도록 수정.
  - `apps/k-viewer/src/main.rs`: `goto_input`에 `.with_id("goto-input-box")` 부여.
- **우상단 플로팅 검색 바 하이브리드 UI, 무음 복사, 자동 닫힘 토스트 (`ecf692a`)**:
  - `apps/k-viewer/src/search_input.rs`: `SubmitCallback`에 `shift: bool` 매개변수 추가(`Shift+Enter` 역순환) 및 `select_all()` 메서드 추가.
  - `apps/k-viewer/src/panels.rs`: `render_floating_search_bar()`(우상단 `.occlude()` 적용, `search_input` 단일 마운트, `n/m` 카운터, `▲`/`▼`/`목록`/`×`, 빈 입력 시 최근 검색어 칩 최대 5개) 추가 및 좌측 `검색` 패널 중복 입력창 제거(결과 항목 클릭 시 목록 자동 닫힘).
  - `apps/k-viewer/src/main.rs`: `copy_selection()` 복사 알림 완전 제거, 일시 안내 메시지는 2.5초 자동 닫힘 하단 토스트(`#transient-toast`, `.occlude()`)로 분리하고 경고·오류·인코딩·DB·충돌·책갈피 삭제 되돌리기는 상단 고정 배너로 유지. `Enter`/`Shift+Enter` 검색 결과 순환(`should_cycle_on_search_submit`), `Esc` 닫기 순서 정리 및 단위 테스트 추가.
- **버전 동기화 및 리뷰 수정 (`v0.1.6`)**:
  - 독립 리뷰 수정: `open_or_focus_tab`·`open_zip_txt_entry`의 `encoding_warning`을 `set_persistent_status()`로 통일해 활성 토스트 타이머에 의해 사라지던 버그 수정(`MEDIUM`), `open_adjacent_file`이 새로 발생한 인코딩 경고를 이동 토스트로 덮어쓰지 않도록 보호(`LOW`), `reset_search_for_session_change`에서 빈 좌측 `검색` 패널 자동 닫기(`LOW`).
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.6`, 외부 의존성 변경 0건), `THIRD_PARTY_NOTICES.md`(344개 크레이트, 카피레프트 0건), `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md`, `apps/k-viewer/src/main.rs` 모듈 주석 갱신.

### 검증 결과 (`v0.1.6`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **81개**: `reader-core` 21, `formats` 20, `layout` 12, `store` 8, `k-viewer` 20)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`20.80 MiB`** / `21,810,688 bytes`)
- `k-viewer.exe --version` → `k-viewer 0.1.6`
- 배포 패키지: `dist/k-viewer-0.1.6-windows-x64.zip` (`8.09 MiB` / `8,484,956 bytes`, SHA256 `680311d3c315225c908b26b2174c77bca83666043287921114980018aff11186`)
- 깨끗한 임시 폴더 포터블 스모크(`--instance kv-v016-clean-smoke2 --m2-verify`, `portable.flag`) → `exit=0`, `startup_to_first_body_ms: 292.14`, `wall_ms: 369.73`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인

---

## v0.1.5 패치 (완료 · 2026-12-26)

### 완료한 항목
- **`v0.1.4` 독립 리뷰 메모 6건(`MEDIUM` 1건 + `LOW` 5건) 전면 수정**:
  - `open_zip_txt_entry -> bool` 반환값 추가로 압축 내부 인접 파일 이동 실패 시 `status_banner` 오표시/거짓 `true` 반환 차단 (`MEDIUM`).
  - 폴더 인접 파일 이동 전 이전 `error_banner` 초기화로 이미 열린 탭 전환 시 거짓 `false` 반환 방지 (`LOW`).
  - `Ctrl+G` 잘못된 입력 시 모달 내부 인라인 경고(`goto_error`) 표시 (`LOW`).
  - `inspect_archive_txt_file_with_kind` 추가 및 `open_zip_member_by_ref`·압축 내부 이동에서 명시적 `ArchiveKind` 사용 (`LOW`).
  - `search_history` `INSERT OR REPLACE` 전환으로 같은 초 내 재검색 MRU 순서 엄격 보장 및 단위 테스트 강화 (`LOW`).
  - `validate_7z_archive_limits`에서 `EncoderMethod::ID_AES256_SHA256` 사전 검사로 헤더 비암호화+스트림 암호화 `.7z`를 목록 단계에서 즉시 차단 (`LOW`).
- **버전 동기화 (`v0.1.5`)**:
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.5`, 외부 의존성 변경 0건), `THIRD_PARTY_NOTICES.md`(344개 크레이트, 카피레프트 0건), `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md`, `apps/k-viewer/src/main.rs` 모듈 주석 갱신.

### 검증 결과 (`v0.1.5`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **79개**: `reader-core` 21, `formats` 20, `layout` 12, `store` 8, `k-viewer` 18)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`20.76 MiB`** / `21,768,192 bytes`)
- `k-viewer.exe --version` → `k-viewer 0.1.5`
- 배포 패키지: `dist/k-viewer-0.1.5-windows-x64.zip` (`8.08 MiB` / `8,474,674 bytes`, SHA256 `d9b8fd2dc0bdaabbd63faa63730e836798ddb2f8e7f3bdeb2d7d629bb1357315`)
- 깨끗한 임시 폴더 포터블 스모크(`--instance kv-v015-clean-smoke --m2-verify`, `portable.flag`) → `exit=0`, `startup_to_first_body_ms: 325.14`, `wall_ms: 402.67`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인

---

## v0.1.4 마이너 업데이트 (완료 · 2026-12-26)

### 완료한 항목
- **이지뷰어 비교 분석 기반 8개 독서 편의 기능 추가 (`14fdacf`)**:
  - **폴더·아카이브 이전/다음 파일 바로 열기 (`Alt+PageUp` / `Alt+PageDown`)**: 압축(ZIP/7Z) 내부 인접 항목 우선 이동 후 같은 폴더 자연 정렬 지원 파일(`.txt`/`.epub`/`.zip`/`.7z`) 순회, `text.next_file_at_end` 옵션 추가.
  - **위치/줄 이동 모달 (`Ctrl+G`)**: `parse_goto_input`(`1200`, `1200줄`, `L1200`, `#1200`, `45%`) 및 `line_number_to_byte_offset`, `.occlude()` 적용 중앙 오버레이 모달 및 한글 IME 안전 입력창 연동.
  - **마우스 휠 즉시 조절**: `Shift+휠`(행간 `±0.1배`, `1.1–2.5`), `Ctrl+Shift+휠`(자간 `±0.1px`, `-1.0–5.0`), `Ctrl+휠`(글자 크기 `±1px`) 분리 처리 및 즉시 저장.
  - **검색어 히스토리 (SQLite `schema_version = 2`)**: `search_history` 테이블(MRU, 최대 50개, 개별/전체 삭제, `clear_history()` 연동), 좌측 `검색` 패널 칩 UI 및 `text.search_history` ON/OFF 토글.
  - **EPUB 후리가나·루비(`<ruby>` / `<rt>` / `<rp>`)**: `<rp>` 생략 및 `<rt>` 위첨자 괄호 표기(`漢字(かんじ)`, `無林(무림)`) 렌더링.
  - **순수 Rust `.7z` 무해제 TXT 지원 (`sevenz-rust2` `0.20.2`, Apache-2.0)**: `crates/formats/src/sevenz_txt.rs`, `T06` 보안 한도 재사용, 솔리드 블록 비대상 스택 드레인, 암호화/중첩 압축 차단, `7z:<blake3>:<idx>:<path>` `BookKey` 및 `|7z|` 가상 경로 격리·세션 복원 연동.
  - **책갈피 정렬 (`최신순` / `문서 위치순`)**: `text.bookmark_sort`(`date_desc`/`position_asc`) 토글 및 즉시 재정렬.
  - **전체 화면 해제 시 직전 창 상태 복원**: `F11`·`Esc`·하단 버튼 진입 시 `is_maximized()` 보존, 해제 시 최대화 복원(`zoom_window`), `state.json` 비전체 화면 원칙(`T18`) 유지.
- **버전 동기화 (`v0.1.4`)**:
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.4`, `14fdacf`에서 `sevenz-rust2` 계열 3개 순수 Rust 크레이트만 추가), `THIRD_PARTY_NOTICES.md`(344개 크레이트, 카피레프트 0건, `sevenz-rust2` 직접 의존성 등재), `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md`, `apps/k-viewer/src/main.rs` 모듈 주석 갱신.

### 검증 결과 (`v0.1.4`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **79개**: `reader-core` 21, `formats` 20, `layout` 12, `store` 8, `k-viewer` 18)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`20.75 MiB`** / `21,760,512 bytes`)
- `k-viewer.exe --version` → `k-viewer 0.1.4`
- 배포 패키지: `dist/k-viewer-0.1.4-windows-x64.zip` (`8.08 MiB` / `8,474,846 bytes`, SHA256 `a4731fe6272f3196d938fdf1416dd44989ec610d47cc65acc6bcb26b118cf074`)
- 깨끗한 임시 폴더 포터블 스모크(`--instance kv-v014-clean-smoke --m2-verify`, `portable.flag`) → `exit=0`, `startup_to_first_body_ms: 263.55`, `wall_ms: 337.53`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인

---

## v0.1.3 마이너 업데이트 (완료 · 2026-12-26)

### 완료한 항목
- **시작 동작 설정(`StartScreen` / `RestoreLast`) 및 `v0.1.2` 비차단 `LOW` 리뷰 5건 반영 (`109a210`)**:
  - `crates/reader-core`: `StartupBehavior` enum 및 `Settings.startup`(기본값 `start_screen`, `#[serde(default)]` 하위 호환, `SettingsSlot`·`LayoutKey` 비포함) 추가.
  - `crates/store`: `load_settings_detailed` 부분 손상 복구 시 유효한 `startup` 값 보존.
  - `docs/settings.schema.json`, `docs/settings.default.json`: `startup` 스키마·기본값 반영.
  - `apps/k-viewer`: 탭 열기·전환·닫기 시 `state.json` 세션 탭 즉시 저장(`save_session_tabs_now`), 파일 인자 없는 실행에서 `restore_last` 선택 시 기존 탭·활성 탭 자동 복원(사라지거나 열 수 없는 파일 건너뛰기 및 배너 안내·정리, ZIP 멤버 가상 경로 지원), `조작·문서` 탭 `시작 동작` 버튼(`시작 화면 표시` / `마지막 파일 다시 열기`) 추가.
  - `v0.1.2` 비차단 `LOW` 5건 반영: 단축키 충돌 검사 시 대상 키·명령 매칭, `append` 시 `KeyCombo` 정규화 별칭 중복 제거, 미사용 `logo.svg`·`settings-ga.svg` 디스크 삭제, 순수 단축키 헬퍼(`apply_shortcut_assignment`/`remove_shortcut_at`/`reset_all_shortcuts`) 직접 단위 테스트, `small_btn` `.whitespace_nowrap()` 적용.
- **버전 동기화 (`v0.1.3`)**:
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.3`, 외부 의존성 변경 0건), `THIRD_PARTY_NOTICES.md`, `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md`, `apps/k-viewer/src/main.rs` 모듈 주석 갱신.

### 검증 결과 (`v0.1.3`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **71개**: `reader-core` 20, `formats` 16, `layout` 12, `store` 7, `k-viewer` 16)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`20.09 MiB`** / `21,061,632 bytes`)
- `k-viewer.exe --version` → `k-viewer 0.1.3`
- 배포 패키지: `dist/k-viewer-0.1.3-windows-x64.zip` (`7.85 MiB` / `8,228,754 bytes`, SHA256 `6e1f4e42f9ec9527cd01902078319fc68cf5b704705e8444e8c94abcc0a6c5b6`)
- 깨끗한 임시 폴더 포터블 스모크(`--instance kv-v013-clean-smoke --m2-verify`, `portable.flag`) → `exit=0`, `startup_to_first_body_ms: 334.48`, `wall_ms: 413.9`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인

---

## v0.1.2 마이너 업데이트 (완료 · 2026-12-26)

### 완료한 항목
- **인앱 `단축키` 편집 탭 및 설정 버튼 기어 아이콘 개선 (`4ec31c5`)**:
  - `crates/reader-core`: `CommandMeta`, `ALL_COMMANDS`(4개 분류 `파일·탭`/`이동`/`보기·서체`/`도구` 총 34개 명령), `command_label()`, `effective_keys_for()`, `format_keystroke_spec()` 추가. `KeyCombo::normalize_key_name`에서 `" "`를 `.trim()` 전에 `"space"`로 매핑하도록 버그 수정.
  - `crates/store`: `save_settings_checked`가 `raw_root["keys"]`를 전체 교체해 단축키 제거·초기화가 디스크에 정확히 반영되도록 수정.
  - `apps/k-viewer`: 통합 `환경 설정` 패널(4개 탭: `서체·보기` / `색상` / `조작·문서` / `단축키`)로 개편하고 `tb-settings` 아이콘을 `settings-ga.svg`에서 기어 아이콘(`assets/icons/settings.svg`)으로 교체. 키 캡처·중복 충돌 경고·개별 추가/삭제(`+`/`×`)·단축키만 기본값 복원·`되돌리기` 스냅샷 연동 구현(미사용 `logo.svg`·`settings-ga.svg`는 `EmbeddedAssets`에서 제외).
- **버전 동기화 (`v0.1.2`)**:
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.2`, 외부 의존성 변경 0건), `THIRD_PARTY_NOTICES.md`, `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md`(`rc.exe` 빌드 전제·`단축키` 탭 안내 포함), `apps/k-viewer/src/main.rs` 모듈 주석 갱신.

### 검증 결과 (`v0.1.2`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **70개**: `reader-core` 20, `formats` 16, `layout` 12, `store` 7, `k-viewer` 15)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`20.01 MiB`** / `20,982,784 bytes`)
- `k-viewer.exe --version` → `k-viewer 0.1.2`
- 배포 패키지: `dist/k-viewer-0.1.2-windows-x64.zip` (`7.84 MiB` / `8,217,782 bytes`, SHA256 `9cc4a2338363ca8d77888d47e277e97f410d27542dd42886c2728c084c5e6d33`)
- 깨끗한 임시 폴더 포터블 스모크(`--instance kv-v012-clean-smoke --m2-verify`, `portable.flag`) → `exit=0`, `startup_to_first_body_ms: 346.46`, `data\settings.json`·`data\history.sqlite3` 자동 생성 확인

---

## v0.1.1 패치 (완료 · 2026-12-26)

### 완료한 항목
- **인코딩 64 KiB 샘플 경계 오탐 수정 (`65fb1e6`, `crates/formats/src/lib.rs`)**:
  - `decode_probe_non_eof(enc, bytes)`(`last = false`)를 추가해 `UTF-8 BOM`, `BOM 없는 UTF-16`(짝수 정렬), `CP949(EUC_KR)` 샘플 끝 분할 멀티바이트 문자를 오류로 오판하지 않도록 수정(실제 파일 끝 손상 바이트 경고는 `stream_decode()`에서 유지).
  - 회귀 테스트 `t01_sample_boundary_split_in_cp949_and_utf8_bom_is_confident` 추가.
- **커스텀 앱 아이콘 적용 (`4d099dc`, `apps/k-viewer/`)**:
  - `assets/k-viewer.ico`(16–256px 10종 32비트 ICO), `assets/icons/k-viewer.png`(256×256 추출 PNG), `assets/k-viewer.rc`(`1 ICON "k-viewer.ico"`), `build.rs`(Windows SDK `rc.exe` 링크) 추가.
  - 탐색기 실행 파일 아이콘, 창·작업 표시줄·Alt+Tab(`gpui_platform_windows::load_icon`), 커스텀 타이틀바 좌측 로고(`render_app_icon`)에 모두 적용.
- **버전 동기화 (`v0.1.1`)**:
  - `Cargo.toml`, `Cargo.lock`(워크스페이스 5개 크레이트만 `0.1.1`, 외부 의존성 변경 0건), `THIRD_PARTY_NOTICES.md`, `scripts/generate-notices.ps1`, `scripts/package-windows.ps1`, `README.md` 갱신.

### 검증 결과 (`v0.1.1`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **67개**: `reader-core` 18, `formats` 16, `layout` 12, `store` 7, `k-viewer` 14)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`19.87 MiB`**, PE Subsystem = `2` `Windows GUI`, `.rsrc` 리소스 섹션 확인)
- `k-viewer.exe --version` → `k-viewer 0.1.1`
- 배포 패키지: `dist/k-viewer-0.1.1-windows-x64.zip` (`7.81 MiB` / `8,192,297 bytes`, SHA256 `cc6bb4744583106bd4a46a441eb5ccf57fdc2c6eafe4d65506b3c13a5d4690c1`)

---

## 독립 리뷰 수정 및 2차 재리뷰 통과 (완료 · 2026-12-26 · 커밋 `b403dca`)

### 1차 독립 리뷰 판정 및 수정 사항 (`CHANGES_REQUESTED` → `b403dca` 수정 → 2차 `PASS`)
- **CRITICAL/HIGH 7건 수정 완료**:
  1. `SearchInput` Windows 비-IME 인쇄 키 이중 입력 제거(`apps/k-viewer/src/search_input.rs`)
  2. TXT 4 MiB 초과 · EPUB/ZIP 16 MiB 초과 백그라운드 BLAKE3 해시 및 `pending` 진행 위치 커밋 연결(`apps/k-viewer/src/main.rs`)
  3. 손상된 `settings.json` 덮어쓰기 보호(`settings_parse_error` 플래그 유지, 다시 읽기/초기화 성공 시에만 해제)
  4. `clear_slot()` 삭제 시 `settings.json`의 `slots`를 전체 교체해 실제 디스크 삭제 반영(`crates/store/src/settings.rs`)
  5. `ViewMode::Scroll` 휠 스크롤 건너뛰기 수정(`compute_scroll_advance` 줄 단위 전진 + 잔여 픽셀 보존)
  6. `close_tab`에서 앞쪽 탭(`idx < active_tab`) 닫기 시 활성 인덱스 보정
  7. 릴리스 `WINDOWS_GUI` 서브시스템 적용(`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`) 및 `--version`/`--m2-verify`/`--m6-bench` 비패닉 stdout 출력(`write_all` + `flush`)
- **MEDIUM 7건 및 선별 LOW 6건 수정 완료**:
  - ZIP64 EOCD `checked_add(56)` 오버플로우 가드 + `MAX_CENTRAL_DIR_BYTES` (64 MiB) (`zip_safe.rs`)
  - EPUB `read_resource_bytes` 누적 해제량(`Arc<AtomicU64>`) 한도 검증 (`epub.rs`)
  - Windows `MoveFileExW(REPLACE_EXISTING | WRITE_THROUGH)` 원자적 교체 (`settings.rs`, `state.rs`)
  - 부분 손상 `settings.json` 복구 시 `slots` 포함 및 `weight`(100–900)/`gap_px`(0–200) 클램프
  - IPC `ERROR_PIPE_CONNECTED` 허용, 상대 경로 `std::path::absolute` 정규화, `Drop` null 가드, `PIPE_ACCESS_INBOUND | PIPE_REJECT_REMOTE_CLIENTS` (`ipc.rs`)
  - `Action::Recent`/`Action::ToggleToc` 탭 전환 순서 수정
  - `cleaned_display: Option<Arc<str>>` zero-copy 및 `ReadingCanvas` 프레임당 `RichSection` 복제 제거
  - `wcag_contrast_ratio` 잘못된 hex `1.0` 반환, `save_window_state_now` 가상 경로 사용, `undo_delete_bookmark` 오류 처리, `encoding_warning` 배너 안내, `zip-picker-backdrop` `on_mouse_up` 전파 차단
- **2차 독립 재리뷰 결과**: **`PASS`** (CRITICAL/HIGH 7건 + MEDIUM 7건 `FIXED`, 신규 회귀 결함 0건)

### 최종 검증 결과 (`b403dca`)
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **66개**: `reader-core` 18, `formats` 15, `layout` 12, `store` 7, `k-viewer` 14)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`18.51 MiB`**, PE Subsystem = `2` `Windows GUI`)
- 최종 배포 패키지: `dist/k-viewer-0.1.0-windows-x64.zip` (`7.21 MiB` / `7,565,140 bytes`, SHA256 `4974820bfcc4877c0953376fedb51d4db0aedaa6f3a1c54cbdac976e75afa83b`)

---

## M6 배포 준비·패키징·전체 회귀 및 성능 검증 (완료 · 2026-12-26)

### 완료한 항목
- 라이선스·외부 고지·배포 기본 설정:
  - `LICENSE` (MIT License) 추가
  - `scripts/generate-notices.ps1` 작성 및 `THIRD_PARTY_NOTICES.md` 생성 (Windows x64 빌드 그래프 외부 크레이트 **341개**, 카피레프트 **0건**)
  - `docs/settings.default.json` 추가 (`R07` 계약: `docs/settings.schema.json`과 동반 배포)
  - `.gitignore`에 `/dist` 추가
- 첫 실행 기본 설정 생성 보완 (`apps/k-viewer/src/main.rs`):
  - 깨끗한 포터블 검증에서 `data\settings.json`이 첫 실행 시 자동 생성되지 않던 점을 발견해, `KViewerApp::new`에서 미존재 시 `save_settings_checked`로 전체 기본 설정을 생성하도록 수정(쓰기 불가 시 세션 전용 안내)
- CLI 및 회귀 테스트 보강 (`apps/k-viewer/src/main.rs`):
  - `--version` / `-V` (`k-viewer 0.1.0`), `--m6-bench`(실제 DirectWrite 100페이지 미적중/적중 벤치마크) 추가
  - 누락 회귀 테스트 5개 추가: `t11_korean_space_path_normalization_and_same_book_identity`, `t15_settings_default_and_schema_json_and_color_only_preserves_layout_key`, `t17_click_zone_boundaries_drag_threshold_and_swap_persistence`, `t18_focus_chrome_persists_while_fullscreen_is_transient`, `t19_reset_settings_and_clear_history_are_strictly_isolated`
- 패키징 및 깨끗한 추출 실행:
  - `scripts/package-windows.ps1` 작성 및 `dist/k-viewer-0.1.0-windows-x64.zip` (`7.21 MiB`, SHA256 `8fe18c122ce2afb70648f9a1ca42ee59a494333f6e4718f1197722bd48f5556f`) 생성
  - 깨끗한 임시 폴더 압축 해제 + `portable.flag` 검증: `--version`, `--m2-verify` (`exit=0`, `340.58 ms`), `data\settings.json`·`history.sqlite3` 생성, `dumpbin /dependents` 비표준 외부 DLL 0건 확인
- 문서 정리:
  - `README.md` v0.1.0 최종 사용자·개발자 문서화
  - `docs/verification.md` 신규 작성 (`T01`–`T23` 전체 검증표, 자동/실측/미검증 분리 표기)
  - `docs/performance.md` M6 최종 벤치마크(1 MiB 10회 중앙값 `338.85 ms`, 100p 미적중 p95 `0.187 ms` / 적중 p95 `0.019 ms`, 50 MiB 3회 `424.68–481.49 ms`, 1 MiB ZIP `336.47 ms`, IPC `35.6 ms`) 기록

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **62개** 테스트 통과: `reader-core` 18, `formats` 14, `layout` 12, `store` 6, `k-viewer` 12)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`18.49 MiB`**)
- `scripts/generate-notices.ps1` → `THIRD_PARTY_NOTICES.md` (341개, copyleft 0건)
- `scripts/package-windows.ps1 -SkipBuild` → `dist/k-viewer-0.1.0-windows-x64.zip` (`7.21 MiB`) + `.sha256`

### 미확인·수동/환경별 미검증 항목
- `T14` 실제 픽셀 크기 스크린샷(16/20/28px × 100/125/150/200% 배율, 밝은/종이/어두운 테마) 육안 판단
- `T08` Windows Microsoft 한글 IME 실조합 및 `T22` GUI 드래그→클립보드 붙여넣기
- `1080p / 100% / 60Hz` 내장 그래픽 기준선, 30초 연속 스크롤 프레임 간격(`p95 18ms`), GPU 엔진 추적
- 50 MiB TXT는 원문 전체 UTF-8 문자열을 메모리에 보유해 `PeakWS ~157 MiB`로 100 MiB 일반 기준을 초과(향후 대용량 청크 스트리밍 뷰어 최적화 대상; 시작 시간은 `424–481 ms`)

### 다음 한 가지 작업
- 수동 실기기 검수(`T14`, `T08` IME, `T22`, 내장 그래픽 스크롤) 수행 후 원격 게시 승인 시 태그 `v0.1.0` 및 GitHub Release 배포.

---

## M5 한국어 편의 기능 (완료 · 2026-12-26)

### 완료한 항목
- `crates/reader-core`:
  - `chapters.rs`: `R06` TXT 회차 자동 인식(`is_txt_chapter_heading`, `detect_txt_chapters`, `txt_toc_entries`, `current_txt_chapter_index`, `next_txt_chapter_offset`, `prev_txt_chapter_offset`). ‘제 1장’, ‘제12화 귀환’, ‘003화’, ‘프롤로그’, ‘에필로그’, ‘외전 2’, 대칭 장식 괄호 및 영문 키워드를 인식하고 80자 초과 줄·조사 결합·본문 문장(`그는 3화를 읽었다.`, `외전 본문.`)·숫자 단독 줄을 제외. 0건 검출 시 `처음으로` 항목만 반환 (`T12` 단위 테스트 3개)
  - `text_cleanup.rs`: `is_chapter_heading_line`이 `chapters::is_txt_chapter_heading`을 재사용하도록 정리
  - `lib.rs`: `zip_txt_book_key`, `format_zip_member_path`, `parse_zip_member_path` 추가 및 왕복 단위 테스트
- `crates/formats`:
  - `zip_safe.rs`: `ZipEntryInfo`, `entry_index`/`cp949_path` 메타, `entry_infos()`, `read_entry_by_index()`, `read_entry_meta()` 통합, `ZipBuilder::add_raw_bytes_entry()` 추가(기존 `SafeZipArchive` 보안 한도 및 EPUB 호환 유지)
  - `zip_txt.rs`: 디스크 미해제 순수 Rust ZIP 내부 TXT 카탈로그/디코더(`inspect_zip_txt_*`, `load_zip_txt_entry_*`). `.txt`만 표시, 중첩 `.zip` 차단(`NestedArchiveNotSupported`), 자연 정렬(`2화.txt < 10화.txt`), 단일 항목 즉시 선택, UTF-8 플래그 우선 + CP949 파일명 후보 지원, `T06` 보안 한도 재사용 (`T13`·`T06` 테스트 4개)
- `crates/store`:
  - `folder.rs`: `.txt`·`.epub`·`.zip` 비재귀 자연 정렬 지원 및 테스트 갱신
- `apps/k-viewer`:
  - `main.rs`: `ZipTxtSource`/`ZipPickerState`, `BookContent::Txt`에 `chapters`·`zip_source` 추가, 가상 ZIP 멤버 경로(`|zip|`) 파싱 및 중복 탭 검사, 단일 TXT ZIP 즉시 열기 / 다중 TXT 선택 오버레이, 외부 ZIP BLAKE3 + 내부 정규화 경로 + 항목 순번 `BookKey` 격리 저장·이동 추적, 인코딩 재로드·최근 파일·드래그 앤 드롭·IPC `.zip` 연결, `settings.text.detect_chapters` 토글·재탐색(저장 위치 불변), TXT `Ctrl+PageUp`/`Ctrl+PageDown` 회차 이동 및 `Alt+←` 정리 모드 오프셋 복원, `Esc` 시 `zip_picker` 최우선 닫기, `--m2-verify` 리포트에 `txt_chapters_count`/`zip_entry` 추가, 통합 테스트 `T12`·`T13` 추가
  - `panels.rs`: 폴더 빈 상태 문구 `.zip` 반영, 좌측 `목차` 탭 TXT 회차 목록·토글·`다시 탐색`·`ZIP 목록`·`더 보기` 연결, 우측 `조작·문서` 탭 `회차 자동 인식` 토글 추가, 반투명 `render_zip_picker_overlay`(UTF-8/CP949 파일명 후보 전환, 중첩 압축 제외 안내, `.occlude()`) 추가

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **57개** 테스트 통과: `reader-core` 18, `formats` 14, `layout` 12, `store` 6, `k-viewer` 7)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`18.47 MiB`**)
- `k-viewer.exe --m2-verify` (`tests\fixtures\한글 소설.txt`) → 통과 (`0`, `startup_to_first_body_ms=300.58 ms`, `WallMs=374.1 ms`, `layout_revisions=1`, `txt_chapters_count=1`)
- `k-viewer.exe --m2-verify` (임시 단일 TXT `.zip`) → 통과 (`0`, `startup_to_first_body_ms=296.60 ms`, `WallMs=361.7 ms`, `layout_revisions=1`, `txt_chapters_count=2`, `zip_entry=단편.txt`)

### 미확인·수동 확인 필요 항목
- 실제 장편 다중 TXT `.zip`(UTF-8·CP949 혼재 파일명 및 수십 개 회차)을 GUI로 열어 선택 오버레이, 파일명 후보 전환, 회차별 이어읽기 위치 격리 및 `Ctrl+PageUp`/`Ctrl+PageDown` 수동 확인

### 다음 한 가지 작업
- **M6 배포**: 사용법·지원 범위·외부 라이선스 고지(`THIRD_PARTY_NOTICES.md` 등)·Windows x64 ZIP 패키징·전체 회귀 및 성능 검증 (`T14`–`T23`).

---

## M4 독서 도구 (완료 · 2026-12-26)

### 완료한 항목
- `crates/reader-core`:
  - `search.rs`: 순수 Rust 한글 자모 NFD→NFC 조합 + 영문 소문자 정규화, 정확한 원문 UTF-8 역매핑, 겹치는 청크 기반 다중 섹션 검색(시작 위치 중복 제거), 취소 콜백 지원 (`T08` 단위 테스트 3개)
  - `text_cleanup.rs`: `R03-3` 연속 빈 줄 정리·강제 개행 연결(명시적 회차 제목·구분선·들여쓰기·대사 시작·문장 종결 보호) 및 양방향 UTF-8 오프셋 매핑(`CleanedTextView`, 숨겨진 위치는 다음 표시 글자로 스냅) (단위 테스트 2개)
  - `AsyncGenerationGuard`(`session_id`/`query_id` 원자적 세대 가드 및 `make_cancel_fn`) 추가
- `crates/store`:
  - `history.rs` / `lib.rs`: `BookmarkRecord` CRUD(`list_bookmarks`, `find_bookmark_at`, `add_bookmark` 중복 방지, `delete_bookmark` 되돌리기용 반환, `restore_bookmark`), 재실행 영속성 `T04` 테스트 추가
- `crates/layout`: `t04_bookmark_anchor_survives_font_resize_width_and_mode_switches` 추가(18px→28px, 폭 360→760, 한 쪽·두 쪽·스크롤 전환 시 책갈피 문장 유지 검증)
- `apps/k-viewer`:
  - `assets/icons/search.svg`, `bookmark.svg` 추가 및 `EmbeddedAssets` 임베딩(총 19종)
  - `search_input.rs`: GPUI `EntityInputHandler` + `ElementInputHandler` 기반 한글 IME 조합 안전 입력창(`marked_range` 조합 중 Enter 검색 제출 차단, 포커스 중 모든 키 `stop_propagation()`으로 본문 단축키 누출 차단, `T08` 테스트)
  - `canvas.rs`: 검색 일치/현재 일치 하이라이트 사각형(`match_bg`/`active_match_bg`, `LayoutKey` 비포함으로 비재배치 보장)
  - `panels.rs` & `main.rs`: 좌측 `책갈피`(생성 날짜 KST `YYYY-MM-DD`, 발췌, 삭제 즉시 되돌리기)·`검색`(100건 단위 `더 보기`, 이전/다음/취소), 상단 검색·책갈피 아이콘, 백그라운드 비동기 검색 + `AsyncGenerationGuard` 취소(`Esc` 시 원래 위치 복귀, 결과 선택 시 확정), `F3`/`Shift+F3`/`Ctrl+B`/`F2`/`Shift+F2`, 우측 설정 `TXT 문단 정리`(빈 줄·강제 개행·원문 보기 토글), 열기 실패 배너(`다시 시도`·`다른 파일 열기`), 100ms 리사이즈 디바운스 추적
  - `T07`·`T10` 통합 테스트 추가(책 전환 시 이전 검색 취소/격리, 인코딩·정리·검색·책갈피 전후 원본 BLAKE3 불변)

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **47개** 테스트 통과: `reader-core` 14, `layout` 12, `formats` 10, `store` 6, `k-viewer` 5)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`18.24 MiB`**)
- `k-viewer.exe --m2-verify` (`tests\fixtures\한글 소설.txt`) → 통과 (`0`, `startup_to_first_body_ms=265.63 ms`, `WallMs=336.0 ms`, `layout_revisions=1`)
- `k-viewer.exe --m2-verify` (빈 시작 상태 메모리 기준) → 통과 (`0`, `startup_to_first_body_ms=290.96 ms`, `PeakWS=54.23 MiB`, `PeakPriv=99.04 MiB`)

### 미확인·수동 확인 필요 항목
- Windows 한글 IME(Microsoft IME) 실사용으로 `검색` 입력창 조합 중 Space·방향키·Enter·Esc 동작과 `F3`/`Shift+F3` 강조 이동 수동 확인
- 실제 장편 TXT에서 `강제 개행 연결`·`연속 빈 줄 정리`·`원문 보기` 전환 체감 확인

### 다음 한 가지 작업
- **M5 한국어 편의 기능**: `R06` TXT 회차 자동 인식(6종 긍정/3종 부정 테스트 `T12`), ZIP 내부 TXT 자연 정렬·선택·BookKey 격리 읽기(`T13`, `T06` 보안 한도 재사용).

---

## M3 EPUB 2·3 (완료 · 2026-12-26)

### 완료한 항목
- `crates/reader-core`: `SectionId::epub_spine`, `BlockKind`, `BlockAlignHint`, `BlockAnnotation`, `InlineSpan`, `LinkTarget`, `SectionImage`, `TocItem`, `RichSection`, `NavHistory`(`MAX_NAV_HISTORY = 50`) 추가
- `crates/formats`:
  - `zip_safe.rs`: 디스크 미해제 순수 Rust `SafeZipArchive` (`flate2` + `crc32fast`, ZIP64 Extra Field 및 Central Directory 기반 Data Descriptor 지원, CRC32 검증, 경로 이탈·절대 경로·드라이브 문자 거부, 항목 1만 개 / 단일 항목 `128 MiB` / 전체 해제량 `512 MiB` 한도), `ZipBuilder` 테스트 도우미
  - `epub.rs`: DRM 없는 가변형 EPUB 2·3 파서 (`container.xml` → `encryption.xml` 글꼴 난독화만 허용 → OPF 고정판형 검사 → manifest/spine → EPUB 3 `nav` / EPUB 2 NCX 목차 → XHTML `RichSection`), HTML 명명 엔티티 치환, 스크립트·외부 URL 차단, 깨진 XML 장 폴백, 디코딩 전 이미지 `2천만 픽셀` 검사, `epub_fixtures` 합성 EPUB 2/3 생성기
  - `T05`·`T06` 자동 테스트(EPUB 2 NCX·EPUB 3 `nav`, 역순 spine, 한글/퍼센트 인코딩 경로, `linear=no` 순회 제외·링크 허용, `#id`·각주 왕복, 누락 삽화 대체문, 외부 리소스 차단, 깨진 ZIP/암호화/고정판형 구분 오류, 경로 이탈·항목 수·128 MiB 단일 폭탄·전체 한도·2천만 픽셀 차단)
- `crates/layout`: `InlineStyle`, `LaidOutImage`, `ImageMetricsProvider`, `TextMeasurer::measure_styled`, `HitMap::link_at`, `layout_rich_page` / `layout_rich_spread_page` / `layout_rich_scroll_slice` / `find_last_rich_page_start`, 비율 보존 삽화 및 제목·코드·캡션 비강제 양쪽 정렬(`R02c`)
- `crates/store`: `folder.rs`에서 `.txt` 및 `.epub` 비재귀 자연 정렬 목록 지원
- `apps/k-viewer`:
  - `image_cache.rs`: `32 MiB` 바이트 상한 BGRA `RenderImage` `ImageLruCache` 및 디코딩 전 픽셀 한도 검사
  - `canvas.rs`: 인라인 스타일(굵기·기울임·밑줄·제목·보조색·링크·위첨자), 비율 보존 `paint_image` 및 대체문 박스, 색상 제외 `LayoutKey`(`section_index` 포함)
  - `panels.rs`: 좌측 `목차` 탭(수준별 들여쓰기, 현재 장 강조, 클릭 점프, `Alt+←` 이전 위치 복귀 버튼)
  - `main.rs`: `BookContent::Txt | Epub`, 탭/드래그 앤 드롭/열기 대화상자 `.epub` 연결, `linear=no` 순회 제외 및 장 이동, 본문 링크/각주 히트 테스트 우선 처리, `Alt+←` 뒤로 가기, 복사 시 `U+FFFC` 제거, SQLite 진행 위치 저장·복원, 탭 닫기 시 이미지 캐시 정리, `--m2-verify` EPUB 보고

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **37개** 테스트 통과: `formats` 10, `layout` 11, `reader-core` 9, `store` 5, `k-viewer` 2)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`17.79 MiB`**)
- `k-viewer.exe --m2-verify` (합성 EPUB 3 스모크) → 통과 (`0`, `startup_to_first_body_ms=296.67 ms`, `PeakWS=61.81 MiB`, `spine_count=2`, `toc_count=2`, `image_cache_bytes=4`)

### 미확인·수동 확인 필요 항목
- 실제 장편 EPUB 2/3 파일(다양한 삽화·다중 각주)을 GUI로 열어 목차 점프, 각주 왕복, 삽화 렌더링 품질 수동 체험 확인
- 본문 `#id` 점프의 정확한 줄 단위 스크롤 정렬은 후속 실사용 피드백으로 다듬기 가능

### 다음 한 가지 작업
- **M4 독서 도구**: `R05` 본문 검색(한글 IME 조합 안전)·책갈피 UI/DB 연결, `R03` 빈 줄/강제 개행 정리, 비동기 취소·오류 복구 (`T04`·`T07`·`T08`·`T10`).

---

## M2 공통 조판과 위치 (완료 · 2026-12-26)

### 완료한 항목
- **M2.1 설정 UX 개선 (2026-12-26)**:
  - 즉시 적용·저장 모델로 전환 (바깥 클릭·`×`·`Esc`·`닫기` 시 변경 유지, 명시적 `되돌리기` 버튼으로 패널 열기 전 스냅샷 복구)
  - 설정 저장 슬롯 3개(`settings.json`의 `slots`: 저장·불러오기·삭제)
  - 설치된 Windows DirectWrite 전체 글꼴 열거·선택기(`추천 한글` / `전체 (N종)` 필터 + 굵기 `300`–`700` 선택 + 라이브 미리보기 글꼴 반영)
  - 계획서 `R02a`/`R07` 및 `docs/settings.schema.json` 동기화
- `crates/reader-core`: `Anchor` JSON 직렬화 및 `resolve_anchor_in_text`, `WindowState`, `wcag_contrast_ratio`, `natural_cmp`, `KeyCombo`/`KeyMap` 정규화 및 중복 키 충돌 검출
- `crates/store`:
  - `settings.rs`: R07 `settings.json` 로드/병합/원자적 저장(미지 필드 보존, 손상 파일 미덮어쓰기, 외부 변경 충돌 감지, 설정만 초기화 `T15`/`T19`)
  - `history.rs`: SQLite `history.sqlite3` (`books`, `paths`, `recent_folders`, `progress.raw_byte_offset_hint`, `bookmarks`, `pending`), 스트리밍 BLAKE3 해시, 이동/이름 변경 기록 연결 및 동일 경로 타 파일 격리(`T09`), 최근 파일·최근 폴더 각 최대 20개 및 개별 삭제(`T23`), 기록만 삭제(`T19`)
  - `state.rs` (`state.json`) 및 `folder.rs` (비재귀 자연 정렬 폴더 목록)
- `crates/layout`:
  - `should_use_spread`, `SpreadSlice`, `layout_spread_page` (홀수 끝 가짜 빈 쪽 없음 `T03`)
  - `layout_scroll_slice` (동일 조판 결과 연속 스크롤)
  - `extract_selected_text` / `selection_rects_for_lines` (양쪽 정렬 가상 공백 제외 선택·복사 `T22`)
  - `LayoutByteCache` (`12 MiB` LRU 바이트 상한)
- `apps/k-viewer` (모듈 분리: `ipc.rs`, `canvas.rs`, `panels.rs`, `main.rs`):
  - Windows Single Instance IPC(`CreateMutexW` + Named Pipe, `SingleInstanceGuard`를 `KViewerApp`이 소유하도록 수정해 2프로세스 핸드오프 **`20.3 ms`** 통과 `T21`)
  - 다중 탭(`BookTab`, 2권 이상일 때 34px 슬림 탭 바, 가운데 클릭/`×`/`Ctrl+W`/`Ctrl+Tab`/`Ctrl+Shift+Tab`)
  - 시작 화면(최근 파일·최근 폴더 각 목록과 개별 삭제) 및 Overlay 좌/우 패널(본문 비재배치, 바깥 클릭 닫기 `T23`)
  - 집중 모드(`F10`, 12px/600ms 오버레이) 및 전체 화면(`F11`, 독립 동작 `T18`)
  - 본문 드래그 선택(`> 4px`) + `Ctrl+C` 클립보드 복사(`T22`), 하단 진행률 시크바
  - `KeyMap` 기반 단축키 디스패치, 500ms 디바운스 위치 저장 및 창 닫기/탭 전환 즉시 저장
- `docs/settings.schema.json` 추가

### 실행한 명령과 결과
- `cargo fmt --all -- --check` → 통과 (`0`)
- `cargo clippy --workspace --all-targets --locked -- -D warnings` → 통과 (`0`, 경고 0건)
- `cargo test --workspace --locked` → 통과 (`0`, 총 **28개** 테스트 통과: `formats` 5, `layout` 10, `reader-core` 7, `store` 5, `k-viewer` 1)
- `cargo build --release --locked --bin k-viewer` → 통과 (`0`, **`15.65 MiB`**)
- `k-viewer.exe --m2-verify` (1 MiB 한글 TXT) → 통과 (`0`, `319.26 ms`, `57.82 MiB` WS)
- 실제 2프로세스 단일 인스턴스 IPC 테스트 (`T21`) → 통과 (`PrimaryAlive=True SecondaryExited=True SecondaryExitCode=0 HandoffMs=20.3`)

### 미확인·수동 확인 필요 항목
- 실제 GUI에서 두 쪽/스크롤 전환·드래그 복사·집중 모드 12px/600ms·시크바·외부 `settings.json` 편집 후 `다시 읽기` 수동 체험 확인
- `T04` 책갈피 항목은 M4에서 완료 예정, `T17`–`T20`의 EPUB/검색/ZIP 연계 항목은 M3–M5에서 추가 검증
- 설정 패널 내 개별 8종 색상 `#RRGGBB` 직접 입력 UI는 현재 `settings.json` 편집 + `다시 읽기`로 지원(후속 UI 보강 가능)

### 다음 한 가지 작업
- **M3 EPUB**: `R04` DRM 없는 가변형 EPUB 2·3 파서(`container.xml`, OPF, spine, NCX/nav, XHTML 공통 블록/인라인, 삽화, `#id`·각주 왕복 링크, ZIP 보안 한도 검사) 및 `T05`·`T06` 검증.

---

## M1 TXT 세로 흐름 (완료 · 2026-12-26 · 커밋 `fc0fc11`)
- 다중 인코딩/스트리밍 TXT, 뷰포트 우선 한 쪽 보기, 1 MiB 한글 TXT 벤치마크 통과.

## M0 기술 검증 (완료 · 2026-12-25 · 커밋 `6d4535e`)
- Rust `1.101.0`, VS 2022 Build Tools `17.14.47`, Windows 11 SDK `fxc.exe`, GPUI `=0.3.0` 고정 및 한글 렌더링 검증 완료.
