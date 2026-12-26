# k-viewer v0.1.6 검증표 (`T01`–`T23`)

최종 갱신: 2026-12-26 · 환경: Windows 11 Pro (`10.0.26300`), RTX 5060 Ti, `3840×2160 / 150% / 120Hz`, `rustc 1.101.0`, `gpui = "=0.3.0"`.

상태 구분:
- **자동 통과**: `cargo test --workspace --locked` 단위/통합 테스트로 통과 (총 81개, `v0.1.6`)
- **릴리스 실측 통과**: `target\release\k-viewer.exe` 또는 ZIP 추출 포터블 실행으로 통과
- **수동·환경별 미검증**: 현재 자동화 환경에서 사람 육안 또는 별도 하드웨어가 필요해 미실행으로 분리 기록

| ID | 항목 | 상태 | 근거 / 명령 | 비고 및 수동 확인 절차 |
|---|---|---|---|---|
| T01 | 다중 인코딩(UTF-8/BOM, UTF-16 LE/BE, CP949)·청크·64 KiB 샘플 경계 | 자동 통과 + 실파일 스모크 통과 | `formats::tests::t01_all_encodings_*`, `t01_chunk_boundary_*`, `t01_sample_boundary_split_in_cp949_and_utf8_bom_is_confident` | `v0.1.1`: 실제 485 KiB CP949 소설(`65,535`바이트 경계 분할) 오탐 수정 및 읽기 전용 스모크 통과 |
| T02 | 빈 파일·단일 글자·10만 자·조합형·이모지·긴 URL (320/1200) | 자동 통과 | `formats::tests::t02_edge_inputs_decode_cleanly`, `layout::tests::t02_single_page_pagination_handles_edges_at_320_and_1200`, `t02_100k_no_newline_makes_clean_forward_progress` | — |
| T03 | 1만 문단 한 쪽·두 쪽 전진/역진 및 홀수 끝 무가짜 빈 쪽 | 자동 통과 | `layout::tests::t03_single_and_spread_cover_all_paragraphs_without_fake_blank_page` | — |
| T04 | 책갈피 위치 유지(크기·폭·모드 전환·재시작) | 자동 통과 / 일부 수동 미검증 | `layout::tests::t04_bookmark_anchor_survives_font_resize_width_and_mode_switches`, `store::history::tests::t04_bookmarks_deduplicate_persist_and_undo_delete` | 실제 100%→150% 다중 모니터 이동 시 글자 선명도는 수동 확인 필요 |
| T05 | EPUB 2 NCX·EPUB 3 nav, 역순 spine, 한글 경로, 삽화, 각주 왕복, `<ruby>` 루비 주석 | 자동 통과 | `formats::epub::tests::t05_epub2_*`, `t05_epub3_*`, `t05_epub_ruby_renders_clean_parenthesized_annotations`, `layout::tests::t05_rich_layout_*` | `v0.1.4`: `<rp>` 생략 및 `<rt>` 위첨자 괄호 병기 추가 |
| T06 | 누락 그림·깨진 ZIP·암호화·경로 이탈·크기 폭탄·외부 URL 차단 (`.zip`/`.7z`) | 자동 통과 | `formats::epub::tests::t06_*`, `formats::zip_txt::tests::t06_zip_txt_enforces_traversal_and_size_limits`, `formats::sevenz_txt::tests::t06_7z_txt_enforces_traversal_and_size_limits`, `zip_safe::tests::zip64_eocd_offset_overflow_rejected_safely` | `v0.1.4`: 순수 Rust `.7z` 경로 이탈·항목 수·단일·전체 한도 및 암호화/중첩 차단 추가 |
| T07 | 검색 중 책 전환 취소·격리 및 실패 열기 복구 | 자동 통과 | `k_viewer::tests::t07_stale_search_guard_and_cancellation` | 실제 창 크기 20회 연속 리사이즈 체감은 수동 확인 권장 |
| T08 | 한글 IME 조합 보호·WM_CHAR 영문/공백 입력·플로팅 검색 바·검색 취소 복귀 | 자동 통과 / 실IME 수동 미검증 | `reader_core::search::tests::t08_*`, `k_viewer::search_input::tests::t08_ime_composition_state_guards_enter_and_reader_keys`, `k_viewer::search_input::tests::windows_wm_char_keys_are_not_consumed_in_keydown`, `k_viewer::tests::floating_search_cycle_on_enter` | `v0.1.6`: `on_key_down` `WM_CHAR` 통과 수정(`77dc66b`), 우상단 플로팅 검색 바+`[목록]` 하이브리드 및 `Enter`/`Shift+Enter` 순환(`ecf692a`). Microsoft 한글 IME 실조합(Space/방향키/Enter/Esc) 수동 확인 필요 |
| T09 | 파일 이동 추적·동일 경로 타 파일 격리·손상 설정 보존 | 자동 통과 | `store::history::tests::t09_moved_file_keeps_progress_and_replaced_file_is_isolated`, `store::settings::tests::t15_preserves_unknown_fields_and_does_not_overwrite_corrupt_file`, `k_viewer::tests::review_close_tab_left_of_active_and_pending_hash_commit` | `settings_parse_error` 덮어쓰기 보호·Windows `MoveFileExW` 원자적 교체·대용량 백그라운드 BLAKE3 반영(`b403dca`) |
| T10 | 원본 파일 해시 불변(읽기 전용) | 자동 통과 | `formats::tests::t10_load_txt_is_strictly_read_only_and_builds_sparse_index`, `k_viewer::tests::t10_read_only_invariant_across_encoding_cleanup_search_and_bookmark` | — |
| T11 | 한글·공백 경로 정규화 및 동일 책 인식 | 자동 통과 / 탐색기 드롭 수동 미검증 | `k_viewer::tests::t11_korean_space_path_normalization_and_same_book_identity`, `k-viewer.exe --m2-verify "한글 소설.txt"` | 파일 대화상자·탐색기 드래그 앤 드롭 실조작은 수동 확인 필요 |
| T12 | TXT 회차 긍정 6개·부정 제외, 재탐색 시 위치 유지 | 자동 통과 | `reader_core::chapters::tests::t12_*`, `k_viewer::tests::t12_txt_chapter_rescan_keeps_position_and_maps_cleaned_view` | — |
| T13 | ZIP/7Z TXT 자연 정렬(`2화 < 10화`), 단일 즉시 열기, 위치·책갈피 격리 | 자동 통과 + 릴리스 실측 통과 | `formats::zip_txt::tests::t13_*`, `formats::sevenz_txt::tests::t13_*`, `k_viewer::tests::t13_zip_txt_bookkey_isolation_and_single_open_end_to_end`, `k-viewer.exe --m2-verify` 단일 TXT ZIP(`296.60 ms`) | `v0.1.4`: `.7z` 자연 정렬·단일 즉시 열기·`7z:` `BookKey` 격리 및 폴더 목록 `.7z` 지원 추가 |
| T14 | 글꼴(바탕/맑은 고딕), 받침·한자·이모지·테마 3종 가독성 | 수동·환경별 미검증 | M0 DirectWrite 정확 매칭(`exact_match=true`, 설치 글꼴 393종) 확인 | 16/20/28px × 100/125/150/200% 배율 실제 스크린샷 육안 판단 필요 |
| T15 | `settings.default.json`·스키마·외부 수정·색상 변경 비재배치·단축키 편집·시작 동작 | 자동 통과 | `k_viewer::tests::t15_settings_default_and_schema_json_and_color_only_preserves_layout_key`, `k_viewer::tests::shortcut_assign_conflict_remove_and_reset`, `k_viewer::tests::startup_behavior_settings_and_session_restore_targets`, `reader_core::tests::all_commands_match_default_keybindings_and_actions`, `format_keystroke_spec_round_trips_with_key_combo`, `store::settings::tests::t15_*`, `slot_deletion_clamping_and_partial_recovery` | `v0.1.3`: `startup`(`start_screen`/`restore_last`) 설정·세션 복원 필터·단축키 헬퍼 충돌/별칭 중복 방지 반영 |
| T16 | 연속 100회 페이지 넘김 지연 및 1 MiB/50 MiB 시작·메모리 | 릴리스 실측 통과 / 스크롤·GPU 수동 미검증 | `k-viewer.exe --m6-bench` (`miss p95 0.187 ms`, `hit p95 0.019 ms`), 1 MiB 10회 중앙값 `338.85 ms`, 50 MiB 3회 `424.68–481.49 ms` | 30초 연속 스크롤 프레임 간격(`p95 18ms`), 1080p 내장 그래픽, GPU 엔진 추적 미측정 |
| T17 | 좌우 클릭 경계(499/500), 10px 드래그 제외, 좌우 교환·유지 | 자동 통과 | `k_viewer::tests::t17_click_zone_boundaries_drag_threshold_and_swap_persistence` | 실제 GUI 클릭/드래그 수동 확인 권장 |
| T18 | 집중 모드(`F10`) 저장·전체 화면(`F11`) 비저장 및 직전 최대화 복원 | 자동 통과 | `k_viewer::tests::t18_focus_chrome_persists_while_fullscreen_is_transient`, `k_viewer::tests::bookmark_sorting_and_fullscreen_state_preservation` | `v0.1.4`: 전체 화면 해제 시 직전 최대화/일반 창 상태 복원 로직 반영 |
| T19 | 설정 초기화·독서 기록 삭제 완전 분리 | 자동 통과 | `k_viewer::tests::t19_reset_settings_and_clear_history_are_strictly_isolated`, `store::history::tests::t19_t23_*` | — |
| T20 | 양쪽 정렬(`0.5em` 상한, 오른쪽 오차 1px 이내, 비강제 블록) | 자동 통과 | `layout::tests::justify_*`, `t04_t20_t22_*`, `t05_rich_layout_*` | — |
| T21 | 다중 탭 + Windows 단일 인스턴스 IPC 핸드오프 | 자동 통과 + 릴리스 실측 통과 | `k_viewer::ipc::tests::t21_single_instance_ipc_handoff`, `review_close_tab_left_of_active_and_pending_hash_commit`, 2프로세스 릴리스 실측(`HandoffMs=35.6 ms`, `SecondaryExitCode=0`) | 앞쪽 탭 닫기 인덱스 보정·`ERROR_PIPE_CONNECTED`·상대 경로 절대화 반영(`b403dca`) |
| T22 | 드래그 선택·`Ctrl+C` 복사(가상 공백·`U+FFFC` 제외) | 자동 통과 / 실클립보드 수동 미검증 | `layout::tests::t04_t20_t22_anchor_justify_selection_and_cache_budget` | 실제 GUI 드래그 후 메모장 붙여넣기 수동 확인 권장 |
| T23 | 최근 파일·폴더 최대 20개·개별 삭제·Overlay 패널 | 자동 통과 / GUI 수동 미검증 | `store::history::tests::t19_t23_recent_files_folders_and_clear_history`, 모든 `.absolute()` 오버레이 `.occlude()` 적용 확인 | 오버레이 바깥 클릭 및 집중 모드 가장자리 표시 수동 확인 권장 |

## 배포 패키지 및 깨끗한 실행 검증

- 패키지: `dist/k-viewer-0.1.6-windows-x64.zip` (`8.09 MiB`, `8,484,956 bytes`)
- SHA256: `680311d3c315225c908b26b2174c77bca83666043287921114980018aff11186`
- `k-viewer.exe`: `20.80 MiB` (`21,810,688 bytes`, PE Subsystem = `2` `Windows GUI`, `.rsrc` 커스텀 아이콘 ID `1` 포함)
- 깨끗한 임시 폴더 압축 해제 + `portable.flag` 검증 (`v0.1.6`, `--instance kv-v016-clean-smoke2`):
  - `k-viewer.exe --version` → `k-viewer 0.1.6`
  - `k-viewer.exe --instance kv-v016-clean-smoke2 --m2-verify .\samples\한글 소설.txt` → `exit=0`, `startup_to_first_body_ms: 292.14` (`wall_ms: 369.73`)
  - 포터블 `data\settings.json` 및 `data\history.sqlite3` 자동 생성 확인
- 외부 라이선스(`THIRD_PARTY_NOTICES.md`): Windows x64 빌드 그래프 **344개 크레이트, 카피레프트 0건** (`sevenz-rust2` Apache-2.0 포함)
