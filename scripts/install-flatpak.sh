#!/bin/sh
# Builds Jellyfiche's Flatpak from this checkout and installs it for the
# current user, in place of one installed before without Flatpak. Installs
# Flathub's builder if it isn't there. Rust and everything else come from the
# Flatpak SDK, so the computer needs only flatpak and git.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
id=io.github.Mars7x.Jellyfiche
data=${XDG_DATA_HOME:-$HOME/.local/share}
units=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
if ! flatpak info org.flatpak.Builder >/dev/null 2>&1; then
    flatpak install --user --noninteractive flathub org.flatpak.Builder
fi

# Workaround: without rofiles-fuse, whose fusermount fails inside the builder on
# Ubuntu. It only guards the builder's cache, which one module hardly needs.
flatpak run org.flatpak.Builder --user --install --force-clean --disable-rofiles-fuse \
    --state-dir="$root/target/flatpak-state" --install-deps-from=flathub \
    "$root/target/flatpak-build" "$root/packaging/flatpak/$id.yml"

# What scripts/install-desktop.sh installed until 2026.12.26, and Aera, as
# Jellyfiche was called. Their settings and previews stay: they're Jellyfiche's.
for old in jellyfiche aera; do
    entry="$data/applications/$old.desktop"
    program=$(sed -n 's/^Exec="\(.*\)"$/\1/p' "$entry" 2>/dev/null || true)
    if [ -z "$program" ]; then
        continue
    fi
    if [ -f "$units/$old-update.timer" ]; then
        systemctl --user disable --now "$old-update.timer" || true
        rm -f "$units/$old-update.timer" "$units/$old-update.service"
        systemctl --user daemon-reload || true
    fi
    rm -f "$program" "$entry" "$data/icons/hicolor/scalable/apps/$old.svg" \
        "$data/dbus-1/services/org.freedesktop.impl.portal.desktop.$old.service"
    echo "Removed $program, installed without Flatpak"
done
# The file picker, where it's been offered to other apps, is this one's now.
if [ -f "$data/xdg-desktop-portal/portals/jellyfiche.portal" ]; then
    flatpak run --user "$id" --offer-picker
fi
echo "Installed Jellyfiche. Open it from the app grid, or: flatpak run $id"
