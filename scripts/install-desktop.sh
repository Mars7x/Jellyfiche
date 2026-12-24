#!/bin/sh
# Install Jellyfiche for the current user (no system-wide changes).
# --auto-update enables periodic local source builds.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
bin=${JELLYFICHE_BIN_DIR:-$HOME/.local/bin}
config=${XDG_CONFIG_HOME:-$HOME/.config}
icons="$data/icons/hicolor"
units="$config/systemd/user"
temporary=""
trap 'rm -f "$temporary"' EXIT

refresh() {
    gtk-update-icon-cache -q -t -f "$icons" 2>/dev/null || true
    update-desktop-database -q "$data/applications" 2>/dev/null || true
}

host() {
    if [ -f /run/.containerenv ] && command -v distrobox-host-exec >/dev/null 2>&1; then
        distrobox-host-exec "$@"
    else
        "$@"
    fi
}

stop_updates() {
    if [ -f "$units/jellyfiche-update.timer" ]; then
        host systemctl --user disable --now jellyfiche-update.timer
        host systemctl --user stop jellyfiche-update.service
        rm -f "$units/jellyfiche-update.timer" "$units/jellyfiche-update.service"
        host systemctl --user daemon-reload
    fi
}

# Jellyfiche used to be called Aera: an Aera this script installed goes once
# Jellyfiche is in its place. Its settings are carried over by the app.
remove_aera() {
    entry="$data/applications/aera.desktop"
    if [ -f "$units/aera-update.timer" ]; then
        auto=true
        host systemctl --user disable --now aera-update.timer
        host systemctl --user stop aera-update.service
        rm -f "$units/aera-update.timer" "$units/aera-update.service"
        host systemctl --user daemon-reload
    fi
    # Only what is this app's: its entry names it and runs the copy in $bin.
    if [ -f "$entry" ] && grep -qx 'Name=Aera' "$entry" &&
       grep -qxF "Exec=\"$bin/aera\"" "$entry"; then
        rm -f "$bin/aera" "$icons/scalable/apps/aera.svg" "$entry"
        refresh
        echo "Removed Aera, as Jellyfiche was called"
    fi
}

# A word for a systemd unit file: quoted, with its own escapes, and % (a
# specifier there) doubled.
unit_word() {
    printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/%/%%/g')"
}

publish_file() {
    source=$1
    destination=$2
    mode=$3
    if [ -f "$destination" ] && cmp -s "$source" "$destination"; then
        return
    fi
    mkdir -p "$(dirname "$destination")"
    temporary=$(mktemp "$destination.XXXXXX")
    install -m "$mode" "$source" "$temporary"
    mv -f "$temporary" "$destination"
    temporary=""
}

install_entry() {
    mkdir -p "$data/applications"
    temporary=$(mktemp "$data/applications/jellyfiche.desktop.XXXXXX")
    desktop=$temporary
    # The desktop entry spec's quoting: \, ", ` and $ escaped inside the
    # quotes, then every backslash doubled again for the string, and %
    # (a field code) doubled.
    executable=$(printf '%s' "$bin/jellyfiche" | sed 's/[\\"`$]/\\&/g; s/\\/\\\\/g; s/%/%%/g')
    while IFS= read -r line; do
        case "$line" in
            Exec=*)
                printf 'Exec="%s"\n' "$executable" ;;
            *) printf '%s\n' "$line" ;;
        esac
    done < "$root/data/jellyfiche.desktop" > "$desktop"
    changed=false
    if ! cmp -s "$desktop" "$data/applications/jellyfiche.desktop" ||
       ! cmp -s "$root/data/icons/hicolor/scalable/apps/jellyfiche.svg" "$icons/scalable/apps/jellyfiche.svg"; then
        changed=true
    fi
    publish_file "$desktop" "$data/applications/jellyfiche.desktop" 644
    rm -f "$desktop"
    temporary=""
    publish_file "$root/data/icons/hicolor/scalable/apps/jellyfiche.svg" "$icons/scalable/apps/jellyfiche.svg" 644
    if [ "$changed" = true ]; then
        refresh
    fi
    install_picker
}

# What the desktop needs to know of the file picker: that it's there, and how
# to start it. It's used only once the desktop is told to (docs/usage.md).
picker=org.freedesktop.impl.portal.desktop.jellyfiche.service
install_picker() {
    publish_file "$root/data/jellyfiche.portal" "$data/xdg-desktop-portal/portals/jellyfiche.portal" 644
    mkdir -p "$data/dbus-1/services"
    temporary=$(mktemp "$data/dbus-1/services/jellyfiche.XXXXXX")
    service=$temporary
    # D-Bus splits Exec as a shell does.
    executable=$(printf '%s' "$bin/jellyfiche" | sed "s/'/'\\\\''/g")
    while IFS= read -r line; do
        case "$line" in
            Exec=*) printf "Exec='%s' --portal\n" "$executable" ;;
            *) printf '%s\n' "$line" ;;
        esac
    done < "$root/data/$picker" > "$service"
    publish_file "$service" "$data/dbus-1/services/$picker" 644
    rm -f "$service"
    temporary=""
}

enable_updates() {
    mkdir -p "$units"
    service="$units/jellyfiche-update.service"
    timer="$units/jellyfiche-update.timer"
    # Systemd's argument syntax accepts quoted strings as separate arguments.
    # The explicit environment reaches the build container as well as native hosts.
    if [ -f /run/.containerenv ] && command -v distrobox-host-exec >/dev/null 2>&1; then
        container=$(sed -n 's/^name="\(.*\)"$/\1/p' /run/.containerenv)
        distrobox=$(host sh -c 'command -v distrobox') || {
            echo "Can't find distrobox on the host for automatic updates" >&2
            exit 1
        }
        prefix="$(unit_word "$distrobox") enter --name $(unit_word "$container") -- "
    else
        prefix=""
    fi
    # Systemd's PATH doesn't include rustup's, so the build finds cargo
    # where this shell does.
    cargo=$(command -v cargo) || {
        echo "Can't find cargo for automatic updates" >&2
        exit 1
    }
    path="PATH=$(dirname "$cargo"):/usr/local/bin:/usr/bin:/bin"
    cat > "$service" <<EOF
[Unit]
Description=Build and update Jellyfiche from local source
ConditionPathExists=$(printf '%s' "$root/scripts/install-desktop.sh" | sed 's/%/%%/g')

[Service]
Type=oneshot
ExecStart=${prefix}/usr/bin/env CARGO_NET_OFFLINE=true $(unit_word "$path") $(unit_word "XDG_DATA_HOME=$data") $(unit_word "JELLYFICHE_BIN_DIR=$bin") $(unit_word "$root/scripts/install-desktop.sh")
EOF
    cat > "$timer" <<'EOF'
[Unit]
Description=Periodically update Jellyfiche

[Timer]
OnCalendar=*:0/5
Persistent=true

[Install]
WantedBy=timers.target
EOF
    host systemctl --user daemon-reload
    host systemctl --user enable --now jellyfiche-update.timer
}

auto=false
build=true
for arg in "$@"; do
    case "$arg" in
        --auto-update) auto=true ;;
        --no-build) build=false ;;
        --remove)
            stop_updates
            rm -f "$bin/jellyfiche" "$icons/scalable/apps/jellyfiche.svg" "$data/applications/jellyfiche.desktop"
            rm -f "$data/xdg-desktop-portal/portals/jellyfiche.portal" "$data/dbus-1/services/$picker"
            refresh
            echo "Removed Jellyfiche from $bin and $data"
            exit 0 ;;
        *) printf '%s\n' 'Usage: scripts/install-desktop.sh [--auto-update] [--no-build] [--remove]' >&2; exit 2 ;;
    esac
done

# Build before replacing the installed binary; previews use its own worker mode.
if [ "$build" = true ]; then
    command -v cargo >/dev/null 2>&1 || {
        echo "Jellyfiche needs Rust to build: install it from https://rustup.rs and run this again" >&2
        exit 1
    }
    command -v cc >/dev/null 2>&1 || {
        echo "Jellyfiche needs a C linker (cc): install gcc (Fedora), build-essential (Debian, Ubuntu) or base-devel (Arch)" >&2
        exit 1
    }
    (cd "$root" && cargo build --release --locked -p jellyfiche)
fi
publish_file "$root/target/release/jellyfiche" "$bin/jellyfiche" 755
install_entry
echo "Installed Jellyfiche to $bin/jellyfiche"
remove_aera
if [ "$auto" = true ]; then
    enable_updates
fi
