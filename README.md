# rskeyviewer

macOS용 Rust 네이티브 키뷰어. 선택한 물리 키의 눌림 상태, 누적 횟수와 최근 1초 입력 수(KPS) 표시.

[기능 명세](docs/FEATURES.md) · [UI/UX](docs/UI-UX.md) · [Rust 모듈 구조](docs/ARCHITECTURE.md#현재-rust-코드-구조) · [개발 로드맵](docs/ROADMAP.md)

## 실행

macOS에서 Rust 2024 에디션 지원 도구와 Xcode Command Line Tools 필요.

```sh
cargo run --release
```

- 첫 실행 시 macOS의 입력 모니터링 권한 요청 확인. 거부된 경우 시스템 설정 → 개인정보 보호 및 보안 → 입력 모니터링에서 요청한 앱을 허용한 뒤 재실행.
- 절전 또는 입력 감지 중단 시 집계 일시 정지. **RS Paused**가 표시되면 입력 모니터링 권한 확인 후 **Retry input monitoring** 선택. 복구되지 않으면 앱 재실행.
- 다른 앱에 포커스가 있어도 키보드 누름과 뗌 이벤트 수신. 선택한 키의 초별 횟수만 집계. 입력 문자열과 개별 입력 순서는 저장하지 않음.
- 종료하려면 메뉴 막대의 **RS Keys → Quit** 선택.

## 키 등록과 편집

1. **Add keys**를 누른 뒤 편집 창에서 표시할 키를 차례로 입력. 중복 키는 기존 항목을 강조. **Finish**로 등록 종료, **Undo batch**로 이번 등록 취소.
2. 키를 드래그해 이동하고 오른쪽 아래 모서리를 드래그해 크기 조절. **Grid**로 8단위 격자 맞춤 전환. 선택 후 **Remove**로 삭제.
3. **Counts**와 **KPS**로 숫자 표시, **On top**으로 항상 위, **Clear BG**로 투명 배경, **Click thru**로 클릭 통과 전환.
4. **Done**으로 저장 후 보기 전환. **Cancel**로 이전 구성 복원. 등록된 키가 없으면 편집 화면 유지.
5. 클릭 통과 중에도 macOS 메뉴 막대의 **RS Keys → Edit layout**으로 편집 복귀.

배치와 옵션은 `~/Library/Application Support/rskeyviewer/settings.json`에 저장. 편집 중에는 집계를 멈추고 KPS 초기화.

## 프리셋과 외형

- 편집 창 제목에 현재 프리셋 이름 표시. **New**로 빈 프리셋 생성, **Duplicate**로 복제, **Rename**으로 이름 변경, **Delete**로 삭제. 마지막 프리셋 삭제 시 빈 Default 생성.
- **Switch** 또는 **RS Keys → Switch preset**으로 전환. 입력이 있는 기존 세션은 전환 전에 저장하고 새 집계 시작. 이미 저장한 기록의 프리셋 이름은 변경·삭제 후에도 유지.
- **All keys**에서 공통 설정 변경. 키 선택 후 **Selected**로 개별 조정, **Use common**으로 개별 설정 해제.
- **Normal / Pressed**에서 배경색, 문자색, 테두리 색과 두께 조절. 키와 카운트의 글꼴 및 크기는 별도 설정. **Release fade**는 키 해제 효과의 지속 시간으로 기본값 0ms.
- **Apply**로 편집 화면에 반영하고 **Hold to preview**를 누른 채 눌림 상태 확인. 놓으면 해제 효과 재생. 미리보기는 통계에서 제외. **Done**으로 저장.
- 기존 단일 배치는 Default로 불러오고 첫 저장 시 프리셋 형식으로 전환. 이전 버전으로 돌아갈 경우를 대비해 기존 설정 파일 보관 권장.

## 통계와 기록

- **RS Keys → Statistics & history**에서 현재 세션의 초별 입력량과 키별 횟수·비율 확인. 통계 창을 닫아도 집계 유지.
- 막대에 마우스를 올리면 해당 초의 횟수 표시. 클릭 또는 드래그로 구간 선택. 방향키로 이동하고 Shift와 함께 눌러 범위 확장.
- **Peak**로 완료된 초 중 입력량이 가장 많은 첫 구간 선택. **All seconds**로 전체 범위 복귀. 그래프는 한 번에 60초 표시.
- **End session**으로 저장 후 집계 정지. **Start new**로 새 세션 시작. **Reset**은 확인 후 현재 집계만 버리고 재시작.
- 왼쪽 목록에서 이전 기록 조회. **Delete selected** 또는 **Delete all**은 확인 후 저장된 기록만 삭제. **Current session**으로 실시간 화면 복귀.
- 입력이 있는 세션은 수동 종료 또는 정상적인 앱 종료 시 `~/Library/Application Support/rskeyviewer/sessions/`에 JSON으로 저장. 강제 종료 시 미저장 기록 유실 가능.

## 검증

[성능 측정 이력](./benchmark/README.md) · [부분 렌더링 및 텍스트 캐싱 적용 후 재측정](./benchmark/2026-12-18-macos-03/README.md)

M4 Pro · macOS 15.7.4 · Release에서 4키 합성 입력으로 측정. 유휴 60초 동안 추가 그리기 0회. 10 KPS에서 평균 CPU 3.18% / 8.14%, 100 KPS에서 13.29% / 14.06% (페이드 끔 / 150ms, 단일 코어 기준). 최대 RSS 32.20 MiB. 실제 게임 부하와 장시간 메모리 변화는 미측정.

```sh
cargo fmt --check
cargo check
cargo test --all-features
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test --release input_during_history_read -- --ignored --nocapture
cargo run --release --features latency-check -- --check-latency
```

- 기록 조회 중 상태 처리와 macOS 콜백 처리 각각 p99 100µs 초과 시 실패.
- 마지막 명령은 macOS 그래픽 세션에서 임시 창 사용. 입력 감시와 시스템 이벤트 전송 없이 4키 합성 이벤트를 콜백에 직접 전달. 설정과 기록 파일 접근 없음.
- 해제 효과 0ms·150ms 설정에서 각각 8,000건 측정. 콜백부터 화면 갱신 요청까지와 AppKit 그리기 작업을 별도 집계. 그리기 시간은 참고값이며 실제 모니터 표시 지연 및 해제 애니메이션 전체 재생 시간은 측정 범위에서 제외.
