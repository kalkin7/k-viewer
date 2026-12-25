# k-viewer 기술 결정 기록

## 2026-12-26 · 1차/2차 독립 리뷰 반영 결정 (`b403dca`)
- **`WINDOWS_GUI` 서브시스템 + 비패닉 CLI 출력**: 릴리스 빌드에서 콘솔 창이 뜨지 않도록 `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`를 적용하고, `--version`/`--m2-verify`/`--m6-bench`는 `write_all` + `flush`로 파이프 종료 시 패닉을 방지한다.
- **Windows 원자적 파일 교체 (`MoveFileExW`)**: 기존 `settings.json`/`state.json`을 삭제한 뒤 `rename`하는 비원자적 구간을 제거하기 위해 `kernel32::MoveFileExW` (`MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`)를 사용한다.
- **손상 `settings.json` 보호 & 슬롯 삭제 영속화**: `settings_parse_error`가 있는 동안 일반 저장을 차단하고, 정상 저장 시 `slots` 객체만 전체 교체해 다른 섹션의 미지 필드는 유지하면서 삭제된 슬롯을 디스크에서 제거한다.
- **제로 카피 렌더링 & 백그라운드 해시**: `cleaned_display: Option<Arc<str>>`와 `ReadingCanvas`의 `epub_book` 직접 참조로 프레임당 대용량 복제를 없애고, 임계치 초과 TXT/EPUB/ZIP은 `pending_hash_docs` 큐로 백그라운드 BLAKE3 해시 후 `pending` 진행 위치를 커밋한다.

## 2026-12-26 · M6 배포·라이선스·첫 실행 설정·벤치마크 결정
- **MIT + 외부 고지 자동 생성 (`scripts/generate-notices.ps1`)**: `Cargo.lock` 기반 `cargo metadata --filter-platform x86_64-pc-windows-msvc`에서 Windows x64 빌드 그래프의 외부 크레이트 341개를 결정론적으로 추출해 `THIRD_PARTY_NOTICES.md`를 생성한다. 카피레프트(GPL/LGPL/AGPL/SSPL) 의존성은 0건이다.
- **첫 실행 `settings.json` 자동 생성 (`apps/k-viewer/src/main.rs`)**: `store::load_settings_detailed`는 단위 테스트에서 부작용 없이 동작하도록 읽기 전용을 유지하고, 실제 앱 진입점(`KViewerApp::new`)에서만 파일 미존재 시 `save_settings_checked`로 전체 기본 설정을 원자적으로 생성해 `R07`과 포터블 첫 실행 요구를 만족시킨다.
- **릴리스 검증 플래그 (`--version` / `--m6-bench`)**: 단일 인스턴스 IPC 진입 전에 `--version`/`-V`를 즉시 처리하고, `--m6-bench`로 실제 DirectWrite 셰이핑 기반 100페이지 미적중/적중 지연과 캐시 바이트 사용량을 재현 가능하게 측정한다.
- **50 MiB TXT 메모리 기록 원칙**: 현재 인메모리 `Arc<str>` 설계에서 50 MiB TXT는 시작 `424–481 ms`로 빠르나 `PeakWS ~157 MiB`로 일반(1 MiB) 목표 `100 MiB`를 초과한다. 이를 축소·누락하지 않고 [docs/performance.md](docs/performance.md)에 사실대로 분리 기록했다.

## 2026-12-26 · M5 TXT 회차 자동 인식·ZIP 내부 TXT 결정
- **TXT 회차 패턴 및 키워드 경계 규칙 (`crates/reader-core/src/chapters.rs`)**: 숫자+단위 패턴(`제 1장`, `제12화 귀환`, `003화` 등)은 직후 경계(끝/공백/구두점)를 요구해 조사 결합(`3화를`)을 배제하고, `프롤로그`·`에필로그`·`외전` 같은 독립 키워드는 뒤에 숫자나 구분 기호가 오지 않으면 일반 문장(`외전 본문.`, `프롤로그는 길었다.`)으로 간주해 오탐을 차단한다. `text_cleanup.rs`도 동일 판별 함수를 재사용한다.
- **`SafeZipArchive` 인덱스·CP949 파일명 후보 (`crates/formats/src/zip_safe.rs`, `zip_txt.rs`)**: 기존 `SafeZipArchive`의 보안 한도(`10,000` 항목 / 단일 `128 MiB` / 전체 `512 MiB` / 경로 이탈 거부)를 그대로 재사용하면서 Central Directory 순번(`entry_index`) 기반 조회와 비-UTF-8 플래그 항목의 CP949(`EUC_KR`) 후보 경로를 제공한다. 중첩 `.zip`은 목록에서 제외하며 `.zip`만 든 아카이브는 `NestedArchiveNotSupported` 오류로 거부한다.
- **ZIP TXT `BookKey` 및 가상 경로 (`crates/reader-core/src/lib.rs`)**: 외부 ZIP 파일의 BLAKE3 해시, 항목 순번, 정규화 내부 경로를 조합한 `zip:<blake3>:<entry_index>:<internal_path>`를 SQLite `books.hash`에 저장해 같은 ZIP 내 각 TXT의 진행 위치·책갈피를 격리하고, 외부 ZIP 이동 시에도 기록을 이어받는다. `paths.path` 및 최근 파일 재진입에는 `<zip_path>|zip|<entry_index>|<internal_path>` 가상 경로를 사용한다.

## 2026-12-26 · M4 검색·IME·책갈피·TXT 정리 결정
- **순수 Rust 한글 자모 NFC 검색 (`crates/reader-core/src/search.rs`)**: 새 크레이트 추가 없이(`Cargo.lock` 불변) Unicode 3.12 한글 자모 합성 규칙과 ASCII 소문자화를 직접 구현하고, 모든 정규화 문자마다 원문 UTF-8 바이트 범위를 역매핑해 겹치는 청크 경계 중복 제거 검색(`T08`)을 제공한다.
- **GPUI `EntityInputHandler` IME 조합 가드 (`apps/k-viewer/src/search_input.rs`)**: `marked_range`가 활성화되어 있는 동안 Enter 제출과 모든 독서 단축키(`Space`, 방향키, 숫자 등)를 차단한다. 검색 강조(`match_bg`/`active_match_bg`)는 `canvas::LayoutKey`에서 제외해 검색 중 페이지 경계가 흔들리지 않는다.
- **`CleanedTextView` 양방향 매핑 및 `AsyncGenerationGuard`**: TXT 표시 정리(`R03-3`)는 `base_text`를 수정하지 않고 표시 뷰와 양방향 스팬 테이블을 유지한다. 진행 위치·책갈피·검색 결과는 항상 원문 오프셋 기준이며, 숨겨진 빈 줄 위치는 다음 표시 글자로 스냅한다. 회차 제목 휴리스틱은 빈 줄 직후 짧은 일반 문장을 잘못 보호하지 않도록 명시적 패턴과 괄호 제목으로 제한했다. `AsyncGenerationGuard`는 책 전환/닫기 시 `session_id`와 `query_id`를 동시에 올려 진행 중 검색을 즉시 취소한다(`T07`).
- **추가 의존성 없는 KST 날짜 표기**: 책갈피 생성 일시는 `chrono` 등 외부 크레이트 없이 순수 Rust(Howard Hinnant civil-from-days)로 `YYYY-MM-DD`(KST) 형식으로 렌더링한다.

## 2026-12-26 · M3 EPUB 2·3 파서·ZIP 보안·삽화 캐시 결정
- **순수 Rust `SafeZipArchive` (`flate2` + `crc32fast`)**: 기존 `Cargo.lock`에 이미 포함된 크레이트를 재사용해 외부 무거운 ZIP 의존성 추가 없이 Central Directory 기반 Data Descriptor 호환, ZIP64 extra field, CRC32 검증, 경로 이탈 거부 및 스트리밍 해제 한도(`10,000`개 항목 / 단일 `128 MiB` / 전체 `512 MiB`)를 직접 강제한다.
- **`roxmltree` + HTML 명명 엔티티 치환**: EPUB 2 XHTML의 `&nbsp;`, `&mdash;` 등 일반 HTML 엔티티를 숫자 참조로 치환해 파싱 호환성을 확보했다. `META-INF/encryption.xml`에서는 IDPF/Adobe 글꼴 난독화(`.ttf`/`.otf`/`.woff`/`.woff2`)만 허용하고 본문 암호화는 `EncryptedContent`로 거부한다.
- **`RichSection` 및 `32 MiB` BGRA 이미지 캐시**: 본문 기준 문자열 규칙(문단 `\n`, 삽화 `U+FFFC`)과 `id_offsets`(인라인 `#id`를 `flush_block` 시점까지 지연해 구분 개행 `+1` 오차 방지)를 통일했다. 삽화는 디코딩 전 `into_dimensions()`로 `2천만 픽셀` 한도를 검사하고, `RgbaImage`의 R/B 채널을 교환해 GPUI `RenderImage`(BGRA)로 캐싱한다.

## 2026-12-26 · 설정 패널 UX 변경 (사용자 확정)
- **즉시 적용·유지 모델**: 기존 `R02a`의 `적용/취소` 모델 대신, 변경 즉시 반영·저장하고 바깥 클릭·`×`·`Esc`·`닫기` 시 변경을 유지한다. 패널 열기 전으로 돌아가려면 하단 `되돌리기` 버튼을 명시적으로 누른다.
- **설정 슬롯(3개)**: `settings.json`의 선택적 `slots`(`"1"`–`"3"`)에 `name`, `view`, `font`, `theme`을 저장해 프리셋처럼 저장·불러오기·삭제할 수 있다.
- **시스템 전체 글꼴 선택기**: 하드코딩 2종(`바탕`/`맑은 고딕`) 대신, 설정 패널 최초 열기 시 DirectWrite `all_font_names()`로 설치 글꼴 전체를 중복 제거·정렬해 `추천 한글` / `전체 (N종)` 필터와 굵기(`300`–`700`) 선택기를 제공한다.

## 2026-12-26 · M2 조판·저장·IPC 결정
- **SQLite 및 해시**: `rusqlite = "0.32"` (`bundled`) + `blake3 = "1"`을 `crates/store`에 도입. `PRAGMA user_version = 1`, `foreign_keys = ON`, `journal_mode = WAL`.
- **Windows Single Instance IPC(`apps/k-viewer/src/ipc.rs`)**: `windows-sys = "0.61"` (`Win32_System_Pipes`, `Win32_System_IO`, `Win32_System_Threading`, `Win32_Storage_FileSystem`)로 명명된 Mutex + Named Pipe 구현.
  - **발견·수정**: `gpui::Application::run(move |cx| ...)`은 초기화 클로저를 한 번 실행한 뒤 해제하므로, 클로저 안에서 `let _ = &guard;`로 참조만 잡으면 Mutex 핸들이 즉시 닫힌다. **`SingleInstanceGuard`를 `KViewerApp` 엔티티가 직접 소유**하도록 변경해 창이 닫힐 때까지 단일 인스턴스 잠금이 유지되도록 수정.
- **색상 변경 비재배치**: `canvas::LayoutKey`에서 모든 색상 필드를 제외해 테마/색상만 변경해도 레이아웃 캐시와 페이지 경계가 재계산되지 않게 보장(`T15`).
- **설정·기록 분리(`T19`)**: `settings.json`(보기·서체·테마·단축키), `state.json`(창 크기·열린 탭 세션), `history.sqlite3`(책 해시·위치·최근 파일/폴더·책갈피)를 완전히 분리.

## 2026-12-26 · M1 TXT 디코딩·페이지네이션·입력 API
- `encoding_rs = "0.8.44"`, 뷰포트 우선 `layout_one_page`, MSRV `1.85` 유지, GPUI `on_scroll`/`prompt_for_paths`/`ExternalPaths`, 어두운 테마 강조색 `#90CBB8`.

## 2026-12-25 · 명세 1.2 UI/UX 결정 및 M0 고정
- 커스텀 타이틀바(CSD), Overlay 패널, 단일 창 + 탭(`D11`), 본문 드래그 선택·복사(`Ctrl+C`), 최근 파일·최근 폴더(각 최대 20개).
- Rust `1.101.0-x86_64-pc-windows-msvc`, GPUI `=0.3.0`, `gpui_platform = "=0.3.0"` (`d3d11` + `DirectWrite`).
