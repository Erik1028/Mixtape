#!/bin/bash
# Makes Mixtape-x86_64.AppImage from what `cargo build --release -p mixtape-app` built. Run it from the project's folder;
# it needs appimagetool, and Debian's or Ubuntu's fonts-open-sans, fonts-roboto-unhinted, fonts-cascadia-code,
# fonts-liberation and libxkbcommon-x11-0.
set -euo pipefail
to=target/AppDir
rm -rf "$to"
share=$to/usr/share
mkdir -p "$to/usr/bin" "$to/usr/lib/spare" "$share/mixtape/fonts" "$share/applications" "$share/icons/hicolor/256x256/apps"

cp target/release/mixtape-rust "$to/usr/bin/mixtape"
cp packaging/linux/AppRun "$to/AppRun"
chmod +x "$to/AppRun" "$to/usr/bin/mixtape"
cp packaging/linux/Mixtape.desktop "$to/"
cp packaging/linux/Mixtape.desktop "$share/applications/"
cp packaging/linux/Mixtape.png "$to/"
cp packaging/linux/Mixtape.png "$share/icons/hicolor/256x256/apps/"
cp THIRD-PARTY.txt LICENSE "$share/mixtape/"

# The letters it is drawn with.
font() {
    local file
    file=$(find /usr/share/fonts -iname "$1" | head -1)
    [ -n "$file" ] || { echo "there is no $1"; exit 1; }
    cp -L "$file" "$share/mixtape/fonts/"
}
for f in OpenSans-Regular.ttf OpenSans-SemiBold.ttf RobotoCondensed-Regular.ttf RobotoCondensed-Bold.ttf \
    LiberationSans-Regular.ttf LiberationSans-Bold.ttf; do font "$f"; done
font 'CascadiaMono*.[ot]tf'
for p in fonts-open-sans fonts-roboto-unhinted fonts-cascadia-code fonts-liberation; do
    cp -L "/usr/share/doc/$p/copyright" "$share/mixtape/fonts/$p.txt"
done

for l in libxkbcommon-x11.so.0 libxkbcommon.so.0 libxcb-xkb.so.1; do cp -L "/usr/lib/x86_64-linux-gnu/$l" "$to/usr/lib/spare/"; done

ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" --appimage-extract-and-run "$to" target/Mixtape-x86_64.AppImage
ls -l target/Mixtape-x86_64.AppImage
