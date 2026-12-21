#!/bin/sh
set -eu

fail() {
    printf 'Error: %s\n' "$*" >&2
    exit 1
}

on_path() {
    case ":${PATH:-}:" in
        *:"$1":*) return 0 ;;
        *) return 1 ;;
    esac
}

[ "$#" -le 1 ] || fail "Usage: install.sh [vX.Y.Z]"
[ "$(uname -s)" = Darwin ] || fail "Only macOS is supported."
case "$(uname -m)" in
    arm64) arch=aarch64 ;;
    x86_64)
        arch=x86_64
        # Rosetta 터미널에서도 네이티브 바이너리 선택
        if [ "$(sysctl -in sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
            arch=aarch64
        fi ;;
    *) fail "Unsupported CPU architecture." ;;
esac

dir=${INSTALL_DIR:-}
if [ -z "$dir" ]; then
    for candidate in "$HOME/.local/bin" "$HOME/bin" /usr/local/bin "$HOME/.cargo/bin" /opt/homebrew/bin; do
        if on_path "$candidate" && [ -d "$candidate" ] && [ -w "$candidate" ]; then
            dir=$candidate
            break
        fi
    done
    dir=${dir:-"$HOME/.local/bin"}
fi
case "$dir" in
    /*) ;;
    *) fail "INSTALL_DIR must be an absolute path." ;;
esac

base=https://github.com/shabatoily/rskeyviewer/releases
target=$arch-apple-darwin
valid_tag() {
    case "$1" in *[!v0-9.]*) return 1 ;; esac
    printf '%s\n' "$1" | grep -Eq '^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$'
}
download() {
    curl --proto '=https' --proto-redir '=https' -fsSL --retry 2 --connect-timeout 15 -o "$2" "$1"
}

tag=${1:-latest}
if [ "$tag" = latest ]; then
    source_url=$base/latest/download
else
    valid_tag "$tag" || fail "Expected a release tag such as v0.1.0."
    source_url=$base/download/$tag
fi

tmp=$(mktemp -d "${TMPDIR:-/tmp}/rskeyviewer.XXXXXXXX")
stage=
cleanup() {
    [ -z "$stage" ] || rm -f "$stage"
    rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

download "$source_url/SHA256SUMS" "$tmp/sums" || fail "Cannot download release checksums. Check the release tag and network."
# 최신 버전이 설치 도중 변경되어도 같은 태그에서 바이너리 다운로드
file=$(awk -v suffix="-$target.tar.gz" 'index($2,suffix) {print $2}' "$tmp/sums")
version=${file#rskeyviewer-}
version=${version%-$target.tar.gz}
valid_tag "$version" && [ "$file" = "rskeyviewer-$version-$target.tar.gz" ] || fail "Invalid release manifest."
[ "$tag" = latest ] || [ "$version" = "$tag" ] || fail "Release version mismatch."
download "$base/download/$version/$file" "$tmp/$file" || fail "Cannot download $file."
awk -v file="$file" '$2 == file {print $1 "  " file}' "$tmp/sums" > "$tmp/check"
(cd "$tmp" && shasum -a 256 -c check) || fail "Checksum verification failed."
[ "$(tar -tzf "$tmp/$file")" = rskeyviewer ] || fail "Unexpected archive contents."

mkdir -p "$dir"
dest=$dir/rskeyviewer
[ ! -L "$dest" ] && [ ! -d "$dest" ] || fail "Refusing to replace a link or directory: $dest"
# 같은 파일 시스템에서 검증된 파일만 원자적으로 교체
stage=$(mktemp "$dir/.rskeyviewer.XXXXXXXX")
tar -xOzf "$tmp/$file" rskeyviewer > "$stage"
[ -s "$stage" ] || fail "Empty executable."
chmod 755 "$stage"
mv -f "$stage" "$dest"
stage=
printf 'Installed rskeyviewer %s at %s\n' "$version" "$dest"
if ! on_path "$dir"; then
    printf 'Add this directory to PATH in your shell profile: %s\n' "$dir"
fi
