# redb 주기 저장 검증

2026-12-21 · macOS 15.7.4 arm64 · Release · redb 5.0.1 · 캐시 2MiB

## 합성 시각으로 8시간 분량 처리

[저장 테스트](../../src/storage.rs)의 `eight_hour_checkpoints`에서 D·F·J·K 순환 입력. 100 KPS로 분당 6,000회 입력 후 실제 임시 DB에 저장. 각 저장 후 메모리에 유지한 이력 크기 확인. 마지막 저장 후 DB 재개방 및 키별 누적값·최고 구간 확인.

| 지표 | 결과 |
| --- | ---: |
| 입력 합계 / 키별 횟수 | 2,880,000 / 720,000 |
| 저장 횟수 | 480 |
| 저장 후 시계열 데이터 최대 개수 | 310 |
| 저장 후 시계열 벡터 최대 할당 용량 합계 | 10,240 B |
| DB 파일 크기 | 15,433,728 B |
| 저장 시간 p50 / p99 | 23.84ms / 41.83ms |

- 마지막 Release 전체 테스트 기준. 저장 시간은 DB 열기부터 트랜잭션 커밋 및 연결 반환까지의 경과 시간. 입력 콜백 지연과 별개.
- 310개는 키 4개와 전체 그래프에서 각 60초 및 이전 누적값 2개를 유지한 결과. 벡터 용량에 맵, 스냅샷, 저장 중 캐시, 운영체제 메모리 제외.
- 동일 패턴의 [1시간 JSON 측정](../2026-12-21-viewer/input.csv)은 229,947 B. 8시간으로 단순 환산한 약 1.75MiB보다 DB 파일이 큼. 세션 전체를 읽지 않고 구간 조회 가능.
- 합성 입력 가속 테스트. 실제 8시간 실행, 앱 RSS 추이, 게임 부하, SQLite 대비 비용은 미측정.

## macOS 타이머와 세션 종료

[AppKit 검증](../../src/platform/macos/latency.rs)의 `history` 시나리오에서 임시 경로 사용. 실제 입력 감시 없이 키와 클릭 각 1회 처리 후 60.30초에 첫 저장 확인. 클릭 1회 추가 후 세션 종료. DB 재조회 결과 세션 1개, 키 1회, 클릭 2회.

## 재현

```sh
cargo test --release --locked -- --include-ignored --test-threads=1 --nocapture
cargo build --release --locked --features latency-check
target/release/rskeyviewer --check-latency history
```
