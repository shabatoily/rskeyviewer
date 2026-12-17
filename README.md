# rskeyviewer

macOS용 Rust 네이티브 키뷰어 초기 버전. D·F·J·K 물리 키를 고정 표시.

## 실행

macOS에서 Rust 2024 에디션 지원 도구와 Xcode Command Line Tools 필요.

```sh
cargo run --release
```

- 첫 실행 시 macOS의 입력 모니터링 권한 요청 확인. 거부된 경우 시스템 설정 → 개인정보 보호 및 보안 → 입력 모니터링에서 요청한 앱을 허용한 뒤 재실행.
- 다른 앱에 포커스가 있어도 키보드 누름과 뗌 이벤트 수신. 대상 키만 화면에 반영하며 입력 내용은 저장하지 않음.
- 창을 닫으면 종료. 키 선택과 레이아웃 편집은 [다음 단계](./docs/ROADMAP.md)에서 구현 예정.

## 검증

```sh
cargo fmt --check
cargo test
cargo clippy --all-targets -- -D warnings
```
