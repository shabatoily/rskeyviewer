# rskeyviewer 기술 아키텍처

macOS 구현 · Windows 확장 계획 · [기능 명세](./FEATURES.md) · [UI/UX 명세](./UI-UX.md) · [개발 로드맵](./ROADMAP.md)

Rust 단일 실행 파일. 현재 macOS에서 전역 입력, 편집, 오버레이와 기록 조회 지원. Windows용 네이티브 구현은 [macOS 종합 검증](./ROADMAP.md#5-macos-종합-검증) 이후 진행 예정.

## 1. 모듈 경계

### 현재 Rust 코드 구조

`src/main.rs`에서 시작해 화살표 방향으로 주요 호출·참조 관계를 표시. 점선은 테스트 또는 `latency-check` 기능을 켠 빌드에서만 포함되는 모듈.

```mermaid
flowchart TB
    entry["main.rs<br/>실행 진입점"]
    subgraph mac["src/platform/macos/ · 네이티브 앱"]
        viewer["mod.rs · Viewer / State<br/>전역 입력 · 상태 전환 · 갱신 예약"]
        ui["ui.rs<br/>레이아웃 편집 · 부분 렌더링"]
        render["render.rs · TileCache / Rate<br/>타일 및 지표 렌더링"]
        history["history.rs<br/>통계 창 · 기록 조회"]
        appearance["appearance.rs<br/>프리셋 전환 · 스타일 편집"]
        labels["labels.rs<br/>키 코드별 표시 이름"]
        latency["latency.rs<br/>입력 지연 검사"]
        builtins["builtins.rs<br/>기본 배치 · 기존 설정 병합"]
        viewer --> builtins
        viewer --> ui
        viewer --> history
        viewer -.-> latency
        latency -.-> fadeProbe["fade_probe.rs<br/>페이드 비교 실험"]
        ui --> appearance
        ui --> labels
        ui --> render
        render --> labels
        history --> render
        history --> labels
    end
    subgraph shared["src/ · 공통 로직"]
        messages["messages.rs<br/>언어 선택 · 표시 형식"]
        messages --> catalog["messages/catalog.rs<br/>번역 항목 정의"]
        messages --> locales["locales/en.json · ko.json<br/>내장 번역 리소스"]
        keys["keys.rs · Key / Kps<br/>키 강조 상태 · 초당 입력 수"]
        stats["stats.rs · Session / Record<br/>세션 집계 · 구간 통계"]
        layout["layout.rs · Layout / Tile<br/>키 배치 · 크기"]
        presets["presets.rs · Presets / Style<br/>프리셋 관리 · 설정 저장"]
        storage["storage.rs<br/>redb 저장 · 구간 조회"]
        storage --> db[("history.redb")]
        layout <-->|Layout · Style| presets
        presets -->|전환 전 저장| storage
        storage -->|Record| stats
    end
    entry -->|macOS · platform::run| viewer
    viewer --> logging["logging.rs<br/>로그 필터 · 파일 순환"]
    viewer --> keys
    viewer --> stats
    builtins --> presets
    viewer --> presets
    appearance --> presets
    ui --> layout
    ui --> messages
    appearance --> messages
    history --> messages
    history --> storage
```

- `main.rs`의 `#[path]` 속성으로 `platform/macos/mod.rs`를 `platform` 모듈로 직접 연결. macOS 이외의 대상에서는 지원 안내 출력 후 종료.
- [messages.rs](../src/messages.rs)에서 `RSKEYVIEWER_LANG` → macOS `NSLocale::preferredLanguages` 순으로 지원 언어 탐색. 지역 코드와 대소문자 무시. 일치하는 언어가 없으면 영어 사용
- [영어](../locales/en.json)·[한국어](../locales/ko.json) 리소스는 바이너리에 포함. 시작 시 선택된 언어만 [Catalog](../src/messages/catalog.rs)로 역직렬화하고 `OnceLock`으로 공유. 입력마다 파일 접근이나 문자열 키 검색 없음
- 번역 항목 추가 시 두 JSON 파일과 구조체를 함께 변경. 동적 값의 중괄호 자리표시자 유지. 원본 문자열을 빌려 쓰므로 따옴표·줄바꿈 등 JSON 이스케이프가 필요한 값은 사용하지 않음
- 물리 키·마우스 타일 표기는 [labels.rs](../src/platform/macos/labels.rs)에 유지. 저장 데이터와 연결되는 프리셋 이름과 글꼴 식별자도 번역 대상에서 제외.
- 입력 경로는 `mod.rs`의 `on_event` → `State::input` → `ui.rs`의 `Viewer::queue_key` 순서. 메인 큐에서 `Viewer::flush_keys` → `Viewer::invalidate_key` 실행. 실제 렌더링은 AppKit의 `drawRect:` 호출 시 수행.
- `layout.rs`는 타일과 레이아웃에 `Style`을 적용하고, `presets.rs`는 프리셋별 `Layout`을 관리.

### 확장 계획

[마우스 입력 확장](./MOUSE.md#4-구현-방향)은 별도 수신 전용 탭 사용. 키보드와 세션 시계 및 렌더링 예약 공유.

Windows 지원 시 플랫폼 선택을 `platform/mod.rs`로 분리하고 `platform/windows/` 추가 예정. 현재 `Viewer`와 `State`가 담당하는 편집·보기 전환 및 세션 제어는 공통 `app.rs`로 분리할 후보.

- 입력 판정·집계·배치·파일 형식은 공통 모듈에서 재사용. 창과 입력 이벤트 수명, 메인 스레드 제약, 네이티브 API 호출은 플랫폼 모듈에 격리.

## 2. 플랫폼별 구현

| 영역 | macOS 구현 | Windows 계획 |
| --- | --- | --- |
| Rust 바인딩 | objc2 계열 AppKit·Core Graphics·Core Foundation 바인딩 | windows |
| 입력 | CGEventTap, listenOnly | Raw Input, RIDEV_INPUTSINK, WM_INPUT |
| 창과 메뉴 | AppKit NSWindow, NSStatusItem | Win32 창, 알림 영역 메뉴 |
| 오버레이 | 테두리 없는 NSWindow, NSView 부분 렌더링 | 계층화 창, Direct2D·DirectWrite, 알파 합성 |
| 이벤트 대기 | AppKit 메인 런 루프 | Win32 메시지 루프 |

- macOS는 [수신 전용 이벤트 탭](https://developer.apple.com/documentation/coregraphics/cgeventtapoptions/listenonly)으로 누름·뗌과 보조 키 변경을 관찰. 보조 키는 좌우 각각의 상태로 판정. 시작 시 권한이 없으면 허용 및 재실행 안내 후 종료. 실행 중 감지 중단 시 집계 일시 정지.
- Windows에서는 앱 소유 창 한 곳에서 [백그라운드 키보드 입력](https://learn.microsoft.com/en-us/windows/win32/inputdev/about-raw-input)을 수신. [RAWKEYBOARD](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-rawkeyboard)의 MakeCode와 E0/E1 접두사를 함께 사용하고 BREAK로 뗌 판정 예정.
- macOS 물리 키 코드는 `u16`. `layout.rs`에서 키보드 0~127, 마우스 128~132 범위와 중복 여부 검증. 편집 중에는 `labels.rs`에서 표시 이름을 찾을 수 있는 키만 등록. 플랫폼 간 키 코드 변환은 미구현.

- 게임 입력을 소비하거나 합성하지 않음. 투명 창 합성 비용, 클릭 통과, 보조 키 동작, 독점 전체 화면 호환성은 실기기 검증 대상.

## 3. 입력과 렌더링

```text
OS 입력 → 물리 키 변환 → 등록 여부 → 눌림 상태 변경 → 표시 갱신 요청
                                        └ 새 누름 + 집계 중 → 통계 갱신
OS 렌더링 요청 → 변경된 키·숫자·그래프 렌더링
기록 파일 작업 → 작업 스레드 → DispatchQueue::main → 결과 반영
```

- `mod.rs`의 입력 콜백에서 자동 반복을 제외하고 `State::input`에서 감지 상태·편집 여부·등록 여부와 눌림 전이 확인. 유효한 새 누름만 세션에 집계. 편집용 등록은 포커스를 받은 `Canvas`에서 별도 처리.
- `keys.rs`의 `Key`는 누름 시점부터 최소 32ms 강조. 첫 렌더링 전에 떼어도 `pending_draw`로 첫 강조 프레임 보존. 페이드 중 재입력 시 즉시 다시 강조. 집계에는 실제 입력 시각 사용.
- 누름·해제마다 입력 상태와 집계를 즉시 반영. `dirty_keys`에 키보드·마우스 코드를 중복 없이 등록하고 첫 등록에서만 메인 큐에 작업 하나 예약. 대기 중 레이아웃 변경에 대비해 처리 시 현재 인덱스 사용.
- `ui.rs`의 `invalidate_key`는 키 코드별 인덱스로 타일 하나를 찾아 갱신 요청. `draw`는 전체 배치 순서를 유지하며 AppKit의 갱신 사각형과 겹치는 후보만 `needsToDrawRect`로 재확인. 편집·창 재구성 등에는 전체 갱신 사용.
- [render.rs](../src/platform/macos/render.rs)의 `TileCache`가 타일별 최종 스타일, 외곽 경로, 색상 보관. 키 코드, 위치·크기, 공통·개별 스타일, 카운트 표시 여부가 달라지면 해당 타일 캐시 교체.
- 테두리 두께별로 실제 사용한 경로와 텍스트 영역만 생성(0~6). 같은 두께에서 색상만 바뀌면 이전 글꼴과 문자열 측정값 재사용. 숫자가 바뀌면 새 너비 확인 후 영역을 초과하거나 이전 글꼴이 축소된 경우 다시 맞춤.
- 별도 레이어를 가진 `KpsView`에 KPS·CPS 표시. `Rate`가 지표마다 최대 4개 레이아웃을 보관하고 변경된 88×24 영역만 갱신 요청. 첫 입력과 0 복귀는 즉시 요청하고, 연속 변경은 각 지표마다 33ms 간격으로 병합. 집계와 타일 강조에는 이 제한을 적용하지 않음.
- `Viewer::pending`의 타일별 기한과 KPS·CPS 만료 및 표시 갱신 기한인 `kps_at` 중 가장 이른 시각에 일회성 `NSTimer` 하나 예약. 기한 변경 시 기존 타이머 취소. 타일 만료 시 진행 중인 페이드도 함께 갱신. KPS만 만료되면 타일 갱신 생략. 페이드 갱신 간격은 최대 16ms로 요청.
- `history.rs`의 통계 창은 현재 세션 표시 중 입력에 따른 갱신 요청만 50ms 단위로 병합. 초 경계와 사용자 조작은 별도 처리. 기록 파일 작업과 프리셋 전환은 `Viewer::job`에서 한 번에 한 건 처리하고 메인 큐로 결과 전달. 편집 완료 시 설정 저장은 동기 처리.

## 4. 상태와 시간

보기·편집 모드, 감지 가능 여부, 수동 종료 여부를 별도로 관리. 통계 창 표시 여부는 집계 조건에 영향 없음.

| 상황 | 처리 |
| --- | --- |
| 보기, 등록 키 있음, 감지 가능, 수동 종료 전 | 세션 시계 진행, 새 누름 집계 |
| 편집 진입, 감지 중단 또는 마지막 키 제거 | 경과 시간과 누적값 보존, 시계 정지, 강조와 KPS 초기화 |
| 감지 재개 또는 편집 종료 | 현재 눌린 키를 기준 상태로 동기화. 이미 눌린 키는 뗀 뒤 다시 눌러야 집계 |
| 세션 종료 | 입력이 있으면 저장 후 집계 정지. 키 강조는 계속 제공 |
| 새 세션 시작 또는 초기화 확인 | 누적값과 히스토리 초기화. 누른 채인 키는 새 입력에서 제외 |
| 프리셋 전환 | 이전 세션 저장 성공 후 전환. 새 구성으로 상태 동기화 후 집계 |
| 키 제거 후 같은 세션에서 재등록 | 표시 대상만 변경. 기존 키별 통계 유지 |

- 경과 시간은 단조 시계에서 정지 구간을 제외해 계산. 달력 시각은 기록 목록과 정렬에만 사용. 시스템 절전 진입·복귀는 감지 중단·재개로 처리.
- 편집 초안은 적용 중인 프리셋과 분리. 완료 시 저장 성공 후 교체하고 취소 시 폐기. 개별 키 스타일은 공통 설정과 다른 값만 저장.

## 5. 집계 자료구조

| 데이터 | 표현 | 갱신 방식 |
| --- | --- | --- |
| 등록·눌림 상태 | `State.tile_index`, `[Key; INPUTS]` | 편집 종료·프리셋 전환·감지 재개 시 인덱스 재구성. 입력 시 키 코드로 직접 조회 |
| 실시간 KPS | `VecDeque<Duration>` | 새 누름과 KPS 표시 갱신 시 1초 이상 지난 항목 제거 |
| 전체 이력 | `Counts.all`의 `Series` | 입력이 있는 초마다 초 번호와 전체 누적 횟수 저장 |
| 키별 이력 | `BTreeMap<u16, Series>` | 해당 키를 누른 초와 키별 누적 횟수 저장 |
| 최고 구간 | `Counts.peak` | 이전 구간 최댓값을 캐시하고 마지막 입력 구간의 완료 여부는 조회 시 판정 |

- `stats.rs`의 `Series`는 같은 초에 다시 누르면 마지막 누적값만 증가. 빈 초는 저장하지 않음. 구간 `[start, end)`의 합은 두 경계 직전의 누적값을 각각 이진 탐색한 뒤 차감.
- `Counts::frequency`는 키별 구간 합계를 내림차순 정렬. 최고 구간은 완료된 초만 비교하고 동률이면 첫 구간 유지. 완료된 초가 없으면 최고값 없음.
- 정상 저장 후 시계열별 최근 60초와 그 이전 최대 두 누적값 유지. 다음 저장까지 새 입력 추가. 저장 실패 시 미저장 이력 유지.

## 6. 로컬 저장과 실패 처리

macOS 저장 경로는 `~/Library/Application Support/rskeyviewer/`. Windows 저장 경로는 미구현.

| 파일 | 저장 내용 |
| --- | --- |
| `settings.json` | 현재 프리셋 이름 `active`, 이름별 배치와 스타일 `layouts`, 기본 프리셋 추가 여부 `builtins_installed` |
| `sessions/history.redb` | 세션 메타데이터, 키보드·마우스 초별 누적값 |

- `platform/macos/builtins.rs`에서 설정 파일이 없으면 MacBook을 선택하고 편집으로 시작. 기존 설정에는 동명 배치를 보존하며 기본 프리셋을 병합. 저장 후에는 삭제한 기본 프리셋을 자동 복구하지 않음.
- `presets.rs`에서 이전 단일 배치를 Default로 불러오고 다음 저장 시 프리셋 형식으로 변환. 설정 읽기 실패 시 원본을 보존하고 시작 중단.
- [redb 저장과 구간 조회](./STORAGE.md). 첫 입력 이후 60초 단위 일회성 저장 예약. 커밋 성공 후 메모리 정리. 작업 실패 시 재시도.
- 세션 종료·정상 종료·프리셋 전환 시 입력이 있는 세션 저장. 설정 교체 실패 시 새로 생성한 세션만 삭제하고 기존 주기 저장분 유지. 강제 종료 시 미저장 기록 유실 가능.
- 입력 문자열, 개별 입력 시각, 포인터 좌표, 활성 앱 정보는 저장 대상에서 제외.

### 진단 로그

- [logging.rs](../src/logging.rs)에서 `log`와 `flexi_logger` 초기화. `RUST_LOG` 기본값 `info`. 로그 디렉터리 초기화 실패 시 표준 오류 출력으로 전환
- [입력 갱신](../src/platform/macos/ui.rs) 시 디버그 레벨 활성화 여부를 먼저 확인. 콜백 밖에서 세션 합계만 초당 최대 1회 기록. 별도 타이머 없음
- [저장 처리](../src/storage.rs)에서 redb 커밋 완료 후 디버그 로그 기록. 히스토리 저장 실패는 오류 레벨로 처리
- `--check-latency` 실행은 사용자 로그를 변경하지 않도록 로거 초기화 생략. [로그 위치와 실행 예시](../README.md#로그) 참조

## 7. 검증 계획

[macOS 합성 입력 재측정](../benchmark/2026-12-18-macos-03/README.md)에서 유휴 60초 추가 렌더링 0회, 입력 6,300회 집계 일치 확인. 아래 게임 부하 검증과 실제 1시간 연속 실행은 미완료.

- 공통 로직은 가상 시각과 입력 열로 테스트. [기능 명세의 계산 예시](./FEATURES.md#계산-예시), 정확히 1초인 경계, 자동 반복, 동시 입력, 정지와 재개, 저장 실패 후 재시도 포함.
- 양쪽 OS에서 릴리즈 빌드로 동일한 게임 장면과 그래픽 설정, 프레임 제한, 주사율 유지. 앱 미실행과 아래 조건을 각각 3회 이상 비교. 장비·OS·빌드와 측정 도구 기록.

| 조건 | 측정 항목 | 초기 목표 |
| --- | --- | --- |
| 보기 창만 표시, 효과 종료 후 60초 무입력 | 자체 렌더링 요청 수, CPU 시간, 깨우기 횟수 | 자체 주기적 렌더링 0회 |
| 게임 부하 중 4키 반복·동시 입력 | 기준 입력 대비 횟수, 콜백 진입부터 상태 반영까지 p99 | 누락·중복 0건, p99 100µs 이하 |
| 같은 장면에서 오버레이 켜기 전후 | 게임 프레임 시간 p50·p95·p99, CPU·GPU 사용량 | 미실행 반복 측정의 변동 범위와 비교 |
| 빠른 탭과 해제 효과 | 입력부터 첫 강조 표시까지 지연, 한 프레임 내 탭 누락 | 처리 시간과 화면 표시 지연을 별도 보고 |
| 1시간 연속 입력과 기록 조회 | 상주 메모리, 시간당 증가량, 저장 크기, 조회 중 입력 지연 | 세션 종료 후 이전 기록 메모리 해제 확인 |

화면 표시 지연은 고속 촬영 등으로 확인. 내부 타임스탬프만으로 실제 표시 시각을 추정하지 않음. 수치 목표는 초기 가설이며 OS별 기준 측정 후 조정.
