# rskeyviewer

macOS용 Rust 네이티브 키뷰어. 선택한 키와 마우스 버튼의 눌림 상태, 누적 횟수와 최근 1초 입력 수(KPS·CPS) 표시.

[기능 명세](docs/FEATURES.md) · [UI/UX](docs/UI-UX.md) · [Rust 모듈 구조](docs/ARCHITECTURE.md#현재-rust-코드-구조) · [개발 로드맵](docs/ROADMAP.md) · [남은 작업](docs/TODO.md) · [테스트 및 배포](docs/RELEASE.md)

## macOS 설치

[GitHub Releases](https://github.com/shabatoily/rskeyviewer/releases)에 첫 바이너리 게시 후 사용 가능. Apple Silicon·Intel 자동 선택, SHA-256 확인 후 설치. Rust 설치 불필요.

```sh
curl -fsSL https://raw.githubusercontent.com/shabatoily/rskeyviewer/main/install.sh -o install.sh
sh install.sh
rskeyviewer
```

- 최신 공개 버전 설치·업데이트는 `sh install.sh`, 버전 지정은 `sh install.sh v0.1.0`
- 현재 사용자 `PATH`에서 쓰기 가능한 표준 경로 우선 사용. 설치 경로 지정 예시 `INSTALL_DIR="$HOME/.local/bin" sh install.sh`
- 적절한 경로가 없으면 `~/.local/bin` 사용. 이 경로가 `PATH`에 없으면 `~/.zshrc`에 아래 한 줄을 추가하고 새 터미널에서 실행

```sh
export PATH="$HOME/.local/bin:$PATH"
```

- 설치 경로 확인은 `command -v rskeyviewer`. 스크립트에서 관리자 권한 요청 및 셸 설정 파일 수정 없음
- Developer ID 서명 및 공증 미적용. macOS 보안 정책에 따라 실행이 제한될 수 있음

## 소스에서 실행

macOS에서 Rust 2024 에디션 지원 도구와 Xcode Command Line Tools 필요.

```sh
cargo run --release
```

- 첫 실행 시 macOS의 입력 모니터링 권한 요청 확인. 거부된 경우 시스템 설정 → 개인정보 보호 및 보안 → 입력 모니터링에서 요청한 앱을 허용한 뒤 재실행.
- 절전 또는 입력 감지 중단 시 집계 일시 정지. **RS Paused**가 표시되면 입력 모니터링 권한 확인 후 **Retry input monitoring** 선택. 복구되지 않으면 앱 재실행.
- 다른 앱에 포커스가 있어도 키보드 누름과 뗌 이벤트 수신. 선택한 키와 마우스 버튼의 초별 횟수만 집계. 입력 문자열과 개별 입력 순서는 저장하지 않음.
- 실행 중인 버전은 앱 메뉴 또는 **RS Keys** 메뉴의 **rskeyviewer 정보**(영어 **About rskeyviewer**)에서 확인.
- 종료하려면 메뉴 막대의 **RS Keys → Quit** 선택.

## 표시 언어

실행 시 macOS 선호 언어 목록에서 한국어와 영어 중 먼저 나오는 언어 사용. 둘 다 없으면 영어 사용. 특정 언어로 실행하려면 아래 명령 중 하나 선택.

```sh
RSKEYVIEWER_LANG=ko rskeyviewer
RSKEYVIEWER_LANG=en rskeyviewer
```

소스 실행 시 `RSKEYVIEWER_LANG=ko cargo run --release` 사용. 언어 변경은 앱 재실행 시 반영. 키와 마우스 버튼의 타일 표기, 프리셋 이름, 저장된 통계는 그대로 유지. 이 문서의 메뉴 이름은 영어 기준.

## 기본 프리셋

첫 실행 시 **MacBook** 배치를 편집 화면에서 확인. **Done**을 누르면 표시된 키 전체의 집계 시작. 첫 화면에서 **Cancel**은 초기 배치를 복원하고 편집 유지. **Switch…**로 다른 배치 선택 가능.

![MacBook 기본 프리셋의 77키 배치](docs/images/macbook.png)

| 프리셋 | 표시 키 |
| --- | --- |
| MacBook | ANSI 배열 77키, F1~F12와 역 T자 방향키 포함. Touch ID 제외 |
| WASD | W·A·S·D, 왼쪽 Shift·Control, Space |
| WASD + Mouse | WASD 7키와 좌·우 클릭, KPS·CPS 표시 |
| 4 Keys | D·F / J·K |
| 7 Keys | S·D·F / Space / J·K·L |
| Empty | 직접 등록용 빈 배치 |

기존 사용자는 현재 프리셋 유지. **RS Keys → Switch preset…**에서 선택. 같은 이름의 사용자 배치는 유지하고 없는 기본 프리셋만 추가. 기본 프리셋도 수정·복제·삭제 가능. MacBook 배치는 영문 각인 기준이며 키보드 설정에 따라 기능 키가 macOS에서 먼저 처리될 수 있음.

## 키 등록과 편집

왼쪽 캔버스에서 키 배치 조정. 오른쪽 [설정 패널](docs/UI-UX.md#2-편집-화면)에서 키 배치, 숫자 표시, 오버레이, 외형, 프리셋을 그룹별로 설정.

1. 빈 배치에서 시작하려면 **Switch… → Empty** 선택. **Add keys**를 누른 뒤 편집 창에서 표시할 키를 차례로 입력. 중복 키는 기존 항목을 강조. **Finish**로 등록 종료, **Undo batch**로 이번 등록 취소.
2. 새 키의 초기 크기는 내장 MacBook 프리셋의 키별 비율 적용. 키를 드래그해 이동하고 오른쪽 아래 모서리를 드래그해 크기 조절. **Grid**로 8단위 격자 맞춤 전환. 선택 후 **Remove**로 삭제.
3. **Counts**와 **KPS**로 숫자 표시, **On top**으로 항상 위, **Clear BG**로 투명 배경, **Click thru**로 클릭 통과 전환.
4. **Done**으로 저장 후 보기 전환. **Cancel**로 이전 구성 복원. 등록된 키가 없으면 편집 화면 유지.
5. 다시 설정하려면 ⌘Tab으로 앱을 활성화한 뒤 Apple 로고 옆 **rskeyviewer → Edit layout** 선택. 다른 앱 사용 중에는 오른쪽 **RS Keys → Edit layout**으로 바로 편집 가능. **Done** 또는 **Cancel**로 보기 복귀 시 기존 오버레이의 왼쪽 위 위치 유지.

배치와 옵션은 `~/Library/Application Support/rskeyviewer/settings.json`에 저장. 편집 중에는 집계를 멈추고 KPS·CPS 초기화.

## 마우스 클릭 표시

- **Edit layout → Mouse**에서 원하는 버튼 선택 후 **Done**. 좌·우·가운데 클릭과 보조 버튼 2개 지원. 버튼을 모두 해제하면 마우스 이벤트 구독 중단.
- **Show CPS**로 최근 1초 클릭 수 표시. **Click thru**는 오버레이 아래 창으로 클릭을 전달하며 집계와 독립적으로 동작.
- **Statistics & history → Mouse**에서 클릭 합계, 초별 그래프와 버튼별 빈도 확인. [마우스 기능 명세](docs/MOUSE.md) 참조.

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
- 입력이 있으면 약 60초 간격으로 `~/Library/Application Support/rskeyviewer/sessions/history.redb`에 저장. 세션 종료·정상 종료·프리셋 전환 시 남은 입력 저장.
- 비정상 종료 후 마지막 저장분까지 **Statistics & history**에서 조회. 아직 저장하지 못한 입력은 유실 가능. 이전 버전의 개별 JSON 기록은 목록에 표시되지 않으며 자동 변환·삭제하지 않음. [저장 구조와 복구](docs/STORAGE.md) 참조.

## 로그

기본 로그 파일은 `~/Library/Logs/rskeyviewer/rskeyviewer_rCURRENT.log`. 기본 레벨은 `info`. 파일당 약 5 MiB, 현재 파일 외에 이전 파일 최대 3개 보관. 오류는 표준 오류로도 출력.

| 레벨 | 기록 내용 |
| --- | --- |
| `info` | 앱 시작·종료, 입력 감지 상태 변경, 설정 저장, 세션 시작·종료 및 삭제 |
| `debug` | 입력 활동 중 초당 최대 한 번 세션 누적 횟수, 히스토리 저장 시 경과 시간과 누적 횟수 |
| `error` | 입력 감지, 설정 및 기록 저장·조회·삭제 실패 |

```sh
RUST_LOG=debug rskeyviewer
RUST_LOG=info,rskeyviewer::input=debug rskeyviewer
RUST_LOG=info,rskeyviewer::storage=debug rskeyviewer
tail -F ~/Library/Logs/rskeyviewer/rskeyviewer_rCURRENT.log
```

소스 실행 시 `RUST_LOG=debug cargo run --release` 사용. 로그 레벨은 실행 시 결정. 디버그 모드에서도 키 코드, 입력 문자, 개별 입력 순서, 마우스 좌표 및 활성 앱 정보 제외.

## 검증

[벤치마크 실행 방법](./benchmark/README.md#macos-벤치마크-실행) · [성능 측정 이력](./benchmark/README.md) · [부분 렌더링 및 텍스트 캐싱 적용 후 재측정](./benchmark/2026-12-18-macos-03/README.md)

[타일 캐시 전후 비교](benchmark/2026-12-21-macos-01/README.md)에서 MacBook 77키 동기 렌더링 p99 중앙값 131.31 → 113.19µs(교차 측정). 앱 전체 CPU 절감은 확인되지 않음. 변경 후 10 KPS 평균 CPU 2.85% / 8.66% (페이드 0ms / 150ms, 단일 코어 기준). M4 Pro · macOS 15.7.4 · Release, D·F·J·K 합성 입력 기준. 실제 게임 부하와 장시간 메모리 변화는 미측정.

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
- 해제 효과 0ms·150ms 설정에서 각각 8,000건 측정. 입력 콜백 진입부터 갱신 대상 등록까지의 지연과 AppKit 동기 렌더링 시간을 별도 집계. 동기 검사는 메인 큐 대기 없이 4개 키의 갱신 요청을 직접 처리. 실제 메인 큐를 거친 첫 강조 렌더링은 [일괄 갱신 실험](benchmark/2026-12-21-macos-04/README.md)에서 측정. 렌더링 시간은 참고값이며 실제 모니터 표시 지연 및 해제 애니메이션 전체 재생 시간은 측정 범위에서 제외.
