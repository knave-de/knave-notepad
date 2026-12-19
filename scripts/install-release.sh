#!/usr/bin/env bash
# Installs the prebuilt knave-notepad bundle. Never builds anything.
# Shipped as install.sh inside the release tarball. --uninstall reads no other
# bundle file, so the website installer can keep just install.sh and BUILDINFO
# for an offline uninstall.
set -euo pipefail

usage() {
    cat <<'USAGE'
Usage: ./install.sh [--user | --system] [--uninstall]

Installs the precompiled knave-notepad binary, desktop launcher, and icon. Defaults to --user. --system installs below $PREFIX (default /usr/local) and
uses sudo only when a destination is not writable. --uninstall removes exactly
the files that installation writes for the selected mode.
USAGE
}

mode=user
uninstall=0
while (($# > 0)); do
    case $1 in
        --user) mode=user ;;
        --system) mode=system ;;
        --uninstall) uninstall=1 ;;
        -h | --help) usage; exit 0 ;;
        *) usage >&2; exit 2 ;;
    esac
    shift
done

bundle_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)

if [[ $mode == user ]]; then
    share_dir=${XDG_DATA_HOME:-"$HOME/.local/share"}
    bin_dir=${XDG_BIN_HOME:-"$HOME/.local/bin"}
else
    prefix=${PREFIX:-/usr/local}
    share_dir="$prefix/share"
    bin_dir="$prefix/bin"
fi
app_dir="$share_dir/applications"
icon_dir="$share_dir/icons/hicolor/scalable/apps"

binary="$bin_dir/knave-notepad"
desktop_file="$app_dir/knave-notepad.desktop"
icon_file="$icon_dir/knave-notepad.svg"

# Every file install writes, so uninstall removes exactly this set.
targets=("$binary" "$desktop_file" "$icon_file")

privilege=()
run() { ${privilege[@]+"${privilege[@]}"} "$@"; }

writable_directory() {
    local destination=$1
    while [[ ! -e $destination ]]; do
        destination=$(dirname -- "$destination")
    done
    [[ -d $destination && -w $destination && -x $destination ]]
}

# Escalate only when a destination is not writable by the current user.
# Uninstall only touches files that exist.
if [[ $mode == system && $(id -u) -ne 0 ]]; then
    for path in "${targets[@]}"; do
        if [[ $uninstall -eq 1 && ! -e $path ]]; then continue; fi
        if ! writable_directory "$(dirname -- "$path")"; then
            if ! command -v sudo >/dev/null 2>&1; then
                printf 'System installation needs root privileges, but sudo was not found. Run as root or use --user.\n' >&2
                exit 1
            fi
            sudo -v
            privilege=(sudo)
            break
        fi
    done
fi

refresh_caches() {
    if command -v update-desktop-database >/dev/null 2>&1 && [[ -d $app_dir ]]; then
        run update-desktop-database "$app_dir" || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [[ $mode == system && -d $share_dir/icons/hicolor ]]; then
        run gtk-update-icon-cache -q -t "$share_dir/icons/hicolor" 2>/dev/null || true
    fi
}

if [[ $uninstall -eq 1 ]]; then
    for path in "${targets[@]}"; do
        run rm -f -- "$path"
        printf 'Removed %s\n' "$path"
    done
    refresh_caches
    exit 0
fi

run install -Dm755 "$bundle_dir/knave-notepad" "$binary"
run install -Dm644 "$bundle_dir/data/knave-notepad.desktop" "$desktop_file"
run install -Dm644 "$bundle_dir/data/icons/knave-notepad.svg" "$icon_file"
refresh_caches
printf 'Installed knave-notepad (%s)\n  binary: %s\n  launcher: %s\n  icon: %s\n' \
    "$mode" \
    "$binary" "$desktop_file" "$icon_file"
