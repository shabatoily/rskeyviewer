# GitHub Actions 테스트와 릴리즈

> 워크플로 병합 후 적용. 현재 [Cargo.toml](../Cargo.toml)의 버전은 `0.1.0`. 첫 릴리즈 후보 태그는 `v0.1.0`.

## 1. 배포 흐름

| 이벤트 | 워크플로 | 실행 결과 |
| --- | --- | --- |
| `main`에 PR 병합 | [ci.yml](../.github/workflows/ci.yml) | 병합된 커밋 테스트 및 빌드 |
| 새 버전 태그 푸시 | [release.yml](../.github/workflows/release.yml) | 태그 검증 → 테스트 → 아키텍처별 빌드 → GitHub Release 게시 |

- 병합 검증은 [push 이벤트](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#push)의 `branches: [main]` 사용. 병합 방식과 관계없이 반영된 커밋 검사. 직접 푸시도 검사 대상이며 브랜치 보호 규칙으로 제한 권장
- `main` 병합만으로 버전 변경이나 릴리즈 생성 없음. 배포 시점은 관리자가 태그로 결정
- 릴리즈는 `push.tags: ['v*']`와 `github.event.created == true` 조건 사용. 태그 삭제·이동 제외. 로컬 생성만으로 실행되지 않으므로 태그 한 개씩 원격에 푸시
- `ci.yml`에 `workflow_call`도 선언. 태그 실행에서 같은 검증 작업을 재사용해 병합 검사와 태그 푸시 사이의 시간차에 관계없이 대상 커밋 재검증
- 저장소의 문서 전용 변경은 기존 `[skip ci]` 규칙 유지. [워크플로 건너뛰기](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs)를 방지하려면 릴리즈 대상 커밋 메시지에 해당 지시어 제외

## 2. 버전 관리

[Semantic Versioning](https://semver.org/lang/ko/) 형식의 `MAJOR.MINOR.PATCH` 사용. 초기에는 정식 숫자 버전만 배포. 관리자가 증가 단위를 선택하고 [cargo-release](https://github.com/crate-ci/cargo-release/blob/master/docs/reference.md)가 버전 계산과 태그 생성 담당. 커밋 분석에 따른 자동 결정과 프리릴리즈 제외.

| 변경 | 예시 | 기준 |
| --- | --- | --- |
| PATCH | `0.1.0` → `0.1.1` | 기존 동작과 호환되는 버그 수정·성능 개선 |
| MINOR | `0.1.1` → `0.2.0` | 기능 추가. 1.0 이전 호환성 변경도 이 단계에서 릴리즈 노트에 명시 |
| MAJOR | `1.2.0` → `2.0.0` | 1.0 이후 기존 동작·설정·기록 호환성 중단 |

- 버전 원본은 `Cargo.toml`의 `[package].version`. 첫 배포는 현재 버전 사용 가능
- 다음 배포부터 `develop` 대상 버전 변경 PR에서 `cargo release version`으로 버전 증가. [Cargo.lock](../Cargo.lock)의 `rskeyviewer` 버전 변경 확인 후 두 파일 함께 커밋. 무관한 의존성 변경 제외
- 태그는 패키지 버전에 `v`를 붙인 값과 정확히 일치. `cargo metadata --locked --no-deps --format-version 1` 결과에서 패키지 이름으로 조회
- 태그 전체 형식은 `^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$`. 선행 0, 접미사, 버전 불일치 시 게시 중단
- 앱 버전과 설정·히스토리 저장 형식 버전은 독립 관리. 저장 형식 변경 시 [저장 정책](STORAGE.md)에 따른 기존 데이터 처리 방법을 릴리즈 노트에 명시

## 3. 공통 검증

[GitHub 호스팅 macOS 러너](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)에서 Rust stable과 rustfmt·Clippy 사용. 실행 로그에 커밋 SHA, `rustc -Vv`, `cargo -V`, `sw_vers` 기록.

```sh
cargo fmt --check
cargo check --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --release --locked
bash tests/install.sh
```

- `macos-15`에서 공통 검증 실행. 하나라도 실패하면 후속 게시 중단
- [기존 검증 절차](../README.md#검증) 중 입력 모니터링 권한, GUI 조작, 시간 임계값이 필요한 검사는 별도 실기기 검증. 공유 러너의 성능 편차를 배포 차단 기준에서 제외
- 배포 빌드는 기본 기능만 사용. 벤치마크용 `latency-check` 비활성화

## 4. 태그 검증과 패키징

1. 전체 이력과 태그를 가져온 뒤 실행 대상 커밋 SHA 확정. 주석 태그도 커밋까지 역참조. `git merge-base --is-ancestor HEAD origin/main`으로 `main` 이력에 포함된 커밋인지 확인
2. 버전 규칙 확인 후 공통 검증 실행. 같은 태그의 게시 완료 릴리즈가 있으면 덮어쓰기 금지
3. 아래 두 러너에서 동일 커밋을 체크아웃하고 `cargo test --locked --target <target>` 및 `cargo build --release --locked --target <target>` 실행
4. `target/<target>/release/rskeyviewer`의 실행 권한과 `lipo -archs` 결과 확인. 실행 권한 보존을 위해 단일 실행 파일을 `tar.gz`로 압축해 각각 별도 Actions 아티팩트로 전달
5. 게시 작업에서 두 압축 파일의 이름·내용 확인 후 `sha256sum`으로 `SHA256SUMS` 생성. 두 빌드가 모두 성공한 경우에만 세 파일을 같은 릴리즈에 첨부

| 대상 | 러너 | Rust target | 첫 릴리즈 첨부 파일 예시 |
| --- | --- | --- | --- |
| Apple Silicon | `macos-15` | `aarch64-apple-darwin` | `rskeyviewer-v0.1.0-aarch64-apple-darwin.tar.gz` |
| Intel | `macos-15-intel` | `x86_64-apple-darwin` | `rskeyviewer-v0.1.0-x86_64-apple-darwin.tar.gz` |

[현재 진입점](../src/main.rs) 기준 macOS만 지원. Windows 빌드 제외. 초기 배포물은 터미널 실행용 바이너리이며 `.app`·DMG·Developer ID 서명·공증은 별도 과제. 다운로드 시 Gatekeeper가 실행을 제한할 수 있으므로 첫 공개 전 두 아키텍처에서 다운로드·실행·입력 모니터링 권한 확인 필요.

## 5. 게시 권한과 실패 처리

- 기본 `GITHUB_TOKEN` 권한은 `contents: read`. 게시 작업에만 `contents: write` 부여. 저장소의 `v*` 태그 생성·수정·삭제 권한은 릴리즈 담당자로 제한 권장
- 태그별 동시 실행 한 건으로 제한. 게시 직전 원격 태그의 커밋과 빌드 SHA 재확인
- [GitHub CLI](https://cli.github.com/manual/gh_release_create)의 `gh release create`에 `--verify-tag`, `--generate-notes`, `--draft` 사용. 초안에 바이너리 두 개와 체크섬 파일이 모두 있는지 확인 후 공개
- 릴리즈 노트에 대상 CPU별 파일 선택 방법, 체크섬 확인, 압축 해제 및 `./rskeyviewer` 실행, [첫 실행 권한](../README.md#소스에서-실행), 호환성 변경 사항 포함
- 러너·네트워크 장애는 같은 실행 재시도. 미완성 초안이 남으면 태그와 첨부 상태를 확인하고 해당 초안만 정리한 뒤 재실행
- 코드 수정이 필요하면 새 버전과 태그로 재배포. 공개 태그 이동 및 기존 첨부 파일 교체 금지

## 6. cargo-release 운영 절차

릴리즈 담당자 로컬에서 실행. GitHub Actions는 태그 검증과 바이너리 배포 담당. 전체 릴리즈 명령 대신 단계별 명령만 사용해 버전 변경 커밋과 태그 대상 커밋 분리.

### 최초 준비

```sh
cargo install cargo-release --version 1.1.2 --locked
cargo release --version
```

저장소 루트의 [release.toml](../release.toml) 설정. crates.io 게시와 브랜치 자동 푸시 비활성화.

```toml
publish = false
push = false
tag-name = "v{{version}}"
tag-message = "Release {{tag_name}}"
allow-branch = ["chore/release-*", "main"]
```

### 버전 변경 PR

첫 배포 `v0.1.0`은 버전 변경 생략. 이후 패치 릴리즈 예시로 `0.1.0` → `0.1.1` 적용. 기능 추가나 주요 변경은 두 명령의 `patch`를 각각 `minor` 또는 `major`로 교체.

```sh
git fetch origin develop --tags
git switch -c chore/release-0.1.1 origin/develop
cargo release version patch
cargo release version patch --execute
git diff -- Cargo.toml Cargo.lock
cargo check --locked
cargo test --locked
```

- 첫 `cargo release version` 명령은 변경 예정 버전 확인용 모의 실행. 예상한 버전일 때만 `--execute` 실행
- 저장소 커밋 절차에 따라 두 파일을 `chore: bump version to 0.1.1`로 커밋 후 `develop` 대상 PR 생성
- 이 단계에서는 태그 생성 금지. 변경 사항을 통합한 뒤 `develop` → `main` PR 병합

### 병합 후 태그 생성과 배포

첫 배포를 포함해 동일 절차 적용. 변경 사항 없는 로컬 `main`에서 실행. 아래 SHA가 원격 `main` 및 CI 성공 커밋과 일치하는지 먼저 확인.

```sh
git fetch origin main --tags
git switch main
git merge --ff-only origin/main
git status --short
git rev-parse HEAD origin/main
cargo release tag
```

모의 실행 성공 후 현재 패키지 버전으로 태그 생성. 아래 예시의 `v0.1.0`은 배포 버전에 맞게 교체. 기존 태그는 도구가 건너뛸 수 있으므로 원격에 아직 없는 새 태그인지 확인.

```sh
cargo release tag --execute
git rev-parse HEAD 'v0.1.0^{commit}'
```

두 SHA가 같을 때만 해당 태그 한 개를 푸시해 GitHub Actions 실행.

```sh
git push origin refs/tags/v0.1.0
```

## 7. 바이너리 설치

[install.sh](../install.sh)는 공개 릴리즈에 인증 없이 접근 가능한 경우 사용. [사용자 설치 방법](../README.md#macos-설치) 참조.

- 최신 릴리즈의 `SHA256SUMS`에서 CPU별 파일명과 태그를 읽고 해당 버전의 고정 URL로 다운로드. Rosetta 터미널에서도 Apple Silicon 선택
- 설치 위치는 `INSTALL_DIR` 절대 경로 우선. 미지정 시 `~/.local/bin`, `~/bin`, `/usr/local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin` 순으로 현재 PATH에 포함된 쓰기 가능한 디렉터리 탐색. 없으면 `~/.local/bin` 생성
- 체크섬과 압축 파일 구성을 확인한 뒤 같은 디렉터리에서 실행 파일 교체. 기존 심볼릭 링크·디렉터리 교체 거부. 체크섬은 전송 오류 검사용으로 서명 검증과 별개
- [설치 테스트](../tests/install.sh)는 가상 다운로드 응답 사용. 실제 GitHub 배포 후 다운로드 검증 별도 진행

## 8. 배포 검증 체크리스트

- [ ] `main` 병합 시 테스트 실행, 태그 없이는 릴리즈 미생성
- [ ] 잘못된 태그 형식, 버전 불일치, `main` 외부 커밋은 게시 전 차단
- [ ] 테스트 실패 또는 한쪽 아키텍처 빌드 실패 시 공개 릴리즈 없음
- [ ] 정상 태그 한 개에 릴리즈 한 개, 실행 파일 압축본 두 개와 `SHA256SUMS` 첨부
- [ ] 다운로드한 세 파일을 같은 폴더에 두고 `shasum -a 256 -c SHA256SUMS` 통과. 각 CPU에서 압축 해제 후 실행 확인
- [ ] 같은 실행 재시도 시 기존 공개 릴리즈와 첨부 파일 보존
