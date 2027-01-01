#!/usr/bin/env bash
set -euo pipefail
arch=$(dpkg --print-architecture)
version=$(awk -F'"' '/^version = / {print $2;exit}' app/Cargo.toml)
root=$(mktemp -d)
pkg=dist/RustGofteh-Linux-$arch.deb
mkdir -p dist "$root/DEBIAN" "$root/usr/share/doc/rustgofteh" "$root/usr/share/applications"
install -Dm755 app/src/linux.py "$root/usr/bin/rustgofteh"
sed -i "s/@VERSION@/$version/" "$root/usr/bin/rustgofteh"
install -Dm755 app/target/release/rustgofteh-engine "$root/usr/lib/rustgofteh/rustgofteh-engine"
install -Dm644 app/assets/tinyasr.png "$root/usr/share/pixmaps/rustgofteh.png"
cp -R THIRD_PARTY.md LICENSE licenses vendor/tinyasr/LICENSE-EXCEPTION.md "$root/usr/share/doc/rustgofteh/"
cat > "$root/DEBIAN/control" <<EOF
Package: rustgofteh
Version: $version
Architecture: $arch
Maintainer: RustGofteh <hamedsabzian@users.noreply.github.com>
Homepage: https://github.com/hamedsabzian/RustGofteh
Section: sound
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, python3 (>= 3.9), python3-gi, gir1.2-gtk-3.0, python3-xlib, pulseaudio-utils, xdotool, curl
Description: Offline Persian and English dictation with Shenava Rizeh
EOF
cat > "$root/usr/share/applications/rustgofteh.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=RustGofteh
Name[fa]=راست‌گفته
Comment=Offline Persian and English dictation
Comment[fa]=تایپ صوتی آفلاین فارسی و انگلیسی
Icon=rustgofteh
Exec=rustgofteh
Terminal=false
Categories=Utility;Accessibility;
EOF
dpkg-deb --root-owner-group -Zxz --build "$root" "$pkg"
