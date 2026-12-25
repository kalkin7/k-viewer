# k-viewer 성능 및 실기기 검증 기록

## 측정 환경 (M0 기준)
- 일시: 2026-12-25
- OS: Microsoft Windows 11 Pro (`10.0.26300`, 64비트)
- GPU: NVIDIA GeForce RTX 5060 Ti (드라이버 `32.0.16.2140`)
- 디스플레이: `3840×2160`, `120Hz`, 배율 `150%` (`scale_factor = 1.50`)
- 빌드: `release` (`rustc 1.101.0-x86_64-pc-windows-msvc`, `gpui = "=0.3.0"`, `d3d11` + `DirectWrite`)
- 실행 파일 크기: `14.13 MiB` (`target\release\k-viewer.exe`)

## M0 측정 결과 (`--m0-check`)

| 항목 | 1회차 (냉각, 내장 표본) | 2회차 (예열, `tests/fixtures/한글 소설.txt`) | 비고 |
|---|---:|---:|---|
| 2프레임 도달 시간 (`elapsed_to_frame_2_ms`) | `753.88 ms` | `367.50 ms` | 프로세스 시작 → 실제 창 2프레임 렌더 완료 |
| 최대 전용 작업 집합 (`PeakWorkingSetMiB`) | `82.78 MiB` | — | 목표 `100 MiB` 이내 |
| 최대 Private Bytes (`PeakPrivateBytesMiB`) | `103.15 MiB` | — | 참고 열 |
| 열거된 시스템 글꼴 수 | `393` | `393` | DirectWrite 한국어 로케일 |
| `바탕` 매칭 | `바탕 (exact_match=true)` | `바탕 (exact_match=true)` | 정확 매칭 확인 |
| `맑은 고딕` 매칭 | `맑은 고딕 (exact_match=true)` | `맑은 고딕 (exact_match=true)` | 정확 매칭 확인 |
| 양쪽 정렬 행 수 / 전체 행 수 | `5 / 14` | `6 / 16` | `column_width_px = 760.0` |
| 양쪽 정렬 오른쪽 끝 최대 오차 | `0.000 px` | `32.773 px` | 2회차는 긴 URL/단어로 인한 `0.5em` 공백 확장 상한 적용 결과 (R02c 의도 동작) |
| 한글+공백 CLI 경로 인식 | — | 통과 (`title: 한글 소설.txt`) | T11 경로 인자 기초 확인 |

## 아직 측정하지 않은 항목
- `1080p / 100% / 60Hz` 내장 그래픽 기준선 (M1–M2에서 별도 측정)
- `1 MiB` / `50 MiB` 한글 TXT 시작 시간(10회 반복 중앙값) 및 30초 대기 메모리
- 페이지 넘김(적중/미적중 각 100회) 지연 및 30초 연속 스크롤 프레임 간격
- 작업 관리자/그래픽 추적 도구를 통한 GPU 엔진 사용률 확인
