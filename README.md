# rskeyviewer

macOS용 Rust 네이티브 키뷰어. 선택한 물리 키의 눌림 상태, 누적 횟수와 최근 1초 입력 수(KPS) 표시.

## 실행

macOS에서 Rust 2024 에디션 지원 도구와 Xcode Command Line Tools 필요.

```sh
cargo run --release
```

- 첫 실행 시 macOS의 입력 모니터링 권한 요청 확인. 거부된 경우 시스템 설정 → 개인정보 보호 및 보안 → 입력 모니터링에서 요청한 앱을 허용한 뒤 재실행.
- 다른 앱에 포커스가 있어도 키보드 누름과 뗌 이벤트 수신. 대상 키만 화면에 반영하며 입력 내용은 저장하지 않음.
- 종료하려면 메뉴 막대의 **RS Keys**로 편집 화면을 열고 창 닫기.

## 키 등록과 편집

1. **Add keys**를 누른 뒤 편집 창에서 표시할 키를 차례로 입력. 중복 키는 기존 항목을 강조. **Finish**로 등록 종료, **Undo batch**로 이번 등록 취소.
2. 키를 드래그해 이동하고 오른쪽 아래 모서리를 드래그해 크기 조절. **Grid**로 8단위 격자 맞춤 전환. 선택 후 **Remove**로 삭제.
3. **Counts**와 **KPS**로 숫자 표시, **On top**으로 항상 위, **Clear BG**로 투명 배경, **Click thru**로 클릭 통과 전환.
4. **Done**으로 저장 후 보기 전환. **Cancel**로 이전 구성 복원. 등록된 키가 없으면 편집 화면 유지.
5. 클릭 통과 중에도 macOS 메뉴 막대의 **RS Keys**를 눌러 편집 복귀.

배치와 옵션은 `~/Library/Application Support/rskeyviewer/settings.json`에 저장. 편집 중에는 집계를 멈추고 KPS 초기화. 키별 누적 횟수는 앱 종료 전까지 유지. [세션 기록](./docs/ROADMAP.md)은 다음 단계에서 구현 예정.

## 검증

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```
