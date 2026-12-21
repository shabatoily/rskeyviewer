#!/bin/bash
set -euo pipefail
unset INSTALL_DIR
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME="$work/home" PATH="$work/mock:$work/home/.local/bin:/usr/bin:/bin"
export FIXTURES="$work/releases"
mkdir -p "$work/mock" "$HOME/.local/bin" "$FIXTURES"
cat > "$work/mock/curl" <<'MOCK'
#!/bin/sh
set -eu
while [ "$1" != -o ]; do shift; done
case "$3" in
    https://github.com/shabatoily/rskeyviewer/releases/latest/download/SHA256SUMS|\
    https://github.com/shabatoily/rskeyviewer/releases/download/v0.1.0/*)
        cp "$FIXTURES/${3##*/}" "$2" ;;
    *) exit 1 ;;
esac
MOCK
cat > "$work/mock/uname" <<'MOCK'
#!/bin/sh
case "$1" in
    -s) echo Darwin ;;
    -m) echo "$CPU" ;;
esac
MOCK
printf '#!/bin/sh\necho 0\n' > "$work/mock/sysctl"
chmod +x "$work/mock/"*
for arch in aarch64 x86_64; do
    file="rskeyviewer-v0.1.0-$arch-apple-darwin.tar.gz"
    echo "$arch" > "$work/rskeyviewer"
    COPYFILE_DISABLE=1 tar -czf "$FIXTURES/$file" -C "$work" rskeyviewer
    (cd "$FIXTURES" && shasum -a 256 "$file" >> SHA256SUMS)
done
export CPU=arm64
sh install.sh
bin="$HOME/.local/bin/rskeyviewer"
test -x "$bin"
test "$(command -v rskeyviewer)" = "$bin"
test "$(cat "$bin")" = aarch64
export CPU=x86_64
INSTALL_DIR="$work/custom bin" sh install.sh v0.1.0
test "$(cat "$work/custom bin/rskeyviewer")" = x86_64
if sh install.sh v01.0.0; then exit 1; fi
echo invalid > "$FIXTURES/$file"
if sh install.sh; then exit 1; fi
test "$(cat "$bin")" = aarch64

# 배포용 ARM64 실행 파일을 실제 패키징 형식으로 설치한 뒤 원본과 대조
binary=${1:-target/release/rskeyviewer}
test "$(lipo -archs "$binary")" = arm64
export CPU=arm64
file=rskeyviewer-v0.1.0-aarch64-apple-darwin.tar.gz
COPYFILE_DISABLE=1 tar -czf "$FIXTURES/$file" -C "$(dirname "$binary")" rskeyviewer
(cd "$FIXTURES" && shasum -a 256 "$file" > SHA256SUMS)
sh install.sh
cmp "$binary" "$bin"
test -x "$bin"
