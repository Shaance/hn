#!/bin/sh
# Install the optional companion without retaining a checkout or download dependency.
set -eu
if [ "$#" -ne 1 ]; then
    echo "Usage: $0 /path/to/terminal-browser-v0.16.4" >&2
    exit 2
fi
if [ "$(uname -s)" != Darwin ]; then
    echo "The hn browser companion currently supports macOS with Ghostty and Rex." >&2
    exit 1
fi
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
source_dir=$(CDPATH= cd -- "$1" && pwd -P)
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/hn"
install_dir="$data_dir/terminal-browser-v0.16.4"
launcher="$HOME/.local/bin/terminal-browser"
original=aff539740b9854e32755ffa17275245f124889db749131d04f677222b8327bda
patched=a7b828e34eb35b659c70877612ce2d68bdd81e7ec253cc907b38f63f9a323dde

if [ "$(cat "$source_dir/VERSION")" != v0.16.4 ]; then
    echo "Expected terminal-browser v0.16.4; source left unchanged." >&2
    exit 1
fi
source_hash=$(shasum -a 256 "$source_dir/cli/dist/main.js" | cut -d ' ' -f 1)
if [ "$source_hash" != "$original" ] && [ "$source_hash" != "$patched" ]; then
    echo "Unrecognized terminal-browser bundle; source left unchanged." >&2
    exit 1
fi

# Quote the fixed destination so spaces, apostrophes and shell metacharacters work.
launcher_contents() {
    quoted=$(printf '%s' "$1/bin/terminal-browser" | sed "s/'/'\\\\''/g")
    printf '#!/bin/sh\nexec '\''%s'\'' "$@"\n' "$quoted"
}

legacy_launcher_matches() {
    line=$(sed '1d' "$launcher")
    prefix="exec '"
    suffix="/bin/terminal-browser' \"\$@\""
    case "$line" in
        "$prefix"*/hn/terminal-browser-v0.13.4"$suffix")
            old_dir=${line#"$prefix"}
            old_dir=${old_dir%"$suffix"}
            # Decode only the quoting used by hn and compare the full launcher.
            old_dir=$(printf '%s' "$old_dir" | sed "s/'\\\\''/'/g")
            launcher_contents "$old_dir" | cmp -s - "$launcher"
            ;;
        *) return 1 ;;
    esac
}

if [ -e "$launcher" ] || [ -L "$launcher" ]; then
    if [ -L "$launcher" ] || [ ! -f "$launcher" ] ||
        { ! launcher_contents "$install_dir" | cmp -s - "$launcher" &&
          ! legacy_launcher_matches; }; then
        echo "$launcher already exists. Move it aside before installing this companion." >&2
        exit 1
    fi
fi

mkdir -p "$data_dir" "$(dirname -- "$launcher")"
work=$(mktemp -d "$data_dir/.terminal-browser.XXXXXX")
trap 'rm -rf "$work"' EXIT HUP INT TERM
launcher_contents "$install_dir" > "$work/launcher"
chmod 755 "$work/launcher"

if [ -e "$install_dir" ] || [ -L "$install_dir" ]; then
    if [ -L "$install_dir" ] ||
        [ "$(cat "$install_dir/VERSION")" != v0.16.4 ] ||
        [ "$(shasum -a 256 "$install_dir/cli/dist/main.js" | cut -d ' ' -f 1)" != "$patched" ]; then
        echo "$install_dir already exists with different contents; left unchanged." >&2
        exit 1
    fi
else
    ditto "$source_dir" "$work/distribution"
    if [ "$source_hash" = "$original" ]; then
        patch -d "$work/distribution" -p1 < "$script_dir/terminal-browser-v0.16.4.patch"
    fi
    if [ "$(shasum -a 256 "$work/distribution/cli/dist/main.js" | cut -d ' ' -f 1)" != "$patched" ]; then
        echo "Companion patch verification failed." >&2
        exit 1
    fi
    mv "$work/distribution" "$install_dir"
fi
DO_NOT_TRACK=1 "$install_dir/bin/terminal-browser" --version
DO_NOT_TRACK=1 "$install_dir/bin/terminal-browser" config set telemetry.usage off
mv -f "$work/launcher" "$launcher"
printf '\nInstalled companion: %s\n' "$install_dir"
printf 'Launcher: %s\n' "$launcher"
printf 'terminal-browser usage telemetry is off. To turn it back on, run: terminal-browser config set telemetry.usage on\n'
case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) printf '\nAdd this to your shell configuration, then open a new shell:\nexport PATH="$HOME/.local/bin:$PATH"\n' ;;
esac
printf '\nRun hn in Ghostty or Rex. For Ghostty Cmd+W setup, see scripts/ghostty/README.md.\n'
