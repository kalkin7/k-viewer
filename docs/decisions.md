# k-viewer 기술 결정 기록

## 2026-12-25 · 명세 1.2 UI/UX 결정
1. **커스텀 타이틀바(CSD)**: Win32 기본 캡션 크롬을 숨기고 `TitlebarOptions::appears_transparent = true` 및 `WindowControlArea::{Drag, Min, Max, Close}`로 통합.
2. **Overlay 패널**: 좌측 탐색 패널(목차·책갈피·폴더·최근·검색)과 우측 설정 패널 모두 본문 위에 겹쳐 본문 재배치를 방지.
3. **단일 창 + 탭 (`D11`)**: Windows Mutex + Named Pipe IPC 기반 단일 인스턴스로 동작하고, 2권 이상 열릴 때만 슬림 탭 바를 표시.
4. **본문 드래그 선택 및 복사(`Ctrl+C`)**: 4 논리 px 초과 드래그 시 `HitMap`으로 기준 원문 UTF-8 범위를 선택하고, 양쪽 정렬용 가상 공백을 제외한 텍스트를 복사.
5. **최근 파일·최근 폴더**: 각각 최대 20개까지 요청 시 조회하고 개별 삭제 지원 (`history.sqlite3`의 `recent_folders` 테이블).

## 2026-12-25 · M0 툴체인 및 GPUI 고정
- **Rust 툴체인**: `1.101.0-x86_64-pc-windows-msvc` (`rust-toolchain.toml` 고정, `rustfmt`/`clippy` 포함).
- **GPUI 버전**: crates.io의 `gpui = "=0.3.0"`, `gpui_platform = "=0.3.0"` 고정 (`gpui_platform_windows 0.3.0` 기본 백엔드는 `d3d11` + `DirectWrite`).
- **Windows API 확인 사항**:
  - `gpui::App::open_window`는 `Task<Result<WindowHandle<T>>>`를 반환하므로 `.detach()`로 호출.
  - `Element` 구현 시 `gpui`가 `IntoElement` blanket impl을 제공하므로 중복 구현 불필요.
  - `RenderImage`는 **BGRA** 채널 순서를 기대함 (`image::Rgba([b, g, r, a])`).
  - `gpui_platform_windows::direct_write`는 시스템 로케일 기준으로 글꼴 이름을 열거하며, Windows 11 한국어 환경에서 `"바탕"` 및 `"맑은 고딕"`이 정확 매칭됨을 실측 확인.
- **자간·양쪽 정렬 전략**: `crates/layout`에 `TextMeasurer` 트레이트를 주입하고, 앱에서는 렌더링과 동일한 `WindowTextSystem::shape_line`으로 폭을 측정한 뒤 세그먼트(자간 != 0일 때 자소) 단위로 `ShapedLine::paint`를 호출.
- **셰이더 컴파일**: `fxc.exe` 경로를 `GPUI_FXC_PATH`로 지정 가능 (`C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\fxc.exe`).
