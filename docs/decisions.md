# k-viewer 기술 결정 기록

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
