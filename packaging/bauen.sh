#!/bin/bash
# Baut alle Pakete nach dist/. Benötigt: Rust, cargo-zigbuild, zig, mingw-w64, nsis, rpm, dpkg-deb,
# sowie APPIMAGETOOL und APPIMAGE_RUNTIME (Pfade, für das AppImage).
set -euo pipefail
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf dist build; mkdir -p dist build
cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.31
cargo build --release --locked --target x86_64-pc-windows-gnu
R=$PWD/build/root; D=$R/usr/share
install -Dm755 target/x86_64-unknown-linux-gnu/release/natorworks-hub $R/usr/bin/natorworks-hub
install -Dm755 src/helper.sh $R/usr/lib/natorworks-hub/hub-helper
install -Dm644 packaging/natorworks-hub.desktop -t $D/applications
install -Dm644 packaging/io.github.natorworks.hub.metainfo.xml -t $D/metainfo
install -Dm644 packaging/io.github.natorworks.hub.policy -t $D/polkit-1/actions
install -Dm644 packaging/natorworks-hub.png $D/icons/hicolor/256x256/apps/natorworks-hub.png
install -Dm644 assets/icons/hub.svg $D/icons/hicolor/scalable/apps/natorworks-hub.svg
install -Dm644 LICENSE DRITTLIZENZEN.txt AENDERUNGEN.txt -t $D/doc/natorworks-hub
# DEB
cp -a $R build/deb; mkdir build/deb/DEBIAN
cat > build/deb/usr/share/doc/natorworks-hub/copyright <<C
NatorWorks Hub, Copyright 2026 Sascha Pape. License: GPL-3.0-or-later.
See LICENSE and DRITTLIZENZEN.txt in this folder.
C
cat > build/deb/DEBIAN/control <<C
Package: natorworks-hub
Version: $V
Architecture: amd64
Maintainer: Sascha Pape <NatorWorks@users.noreply.github.com>
Installed-Size: $(du -sk $R | cut -f1)
Section: admin
Priority: optional
Homepage: https://github.com/NatorWorks
Depends: libc6 (>= 2.31), libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, pkexec | policykit-1, xdg-utils
Description: Alle Nator-Programme installieren und aktualisieren
 Installiert, aktualisiert und öffnet die Nator-Programme für Astrofotografie,
 Fotobearbeitung und Werkstatt. Oberfläche auf Deutsch und Englisch.
C
for s in postinst postrm; do { echo "#!/bin/sh"; cat packaging/schreibtisch.sh; } > build/deb/DEBIAN/$s; chmod 755 build/deb/DEBIAN/$s; done  # Symbol auf dem Schreibtisch
dpkg-deb -Zxz --root-owner-group -b build/deb dist/natorworks-hub_${V}_amd64.deb
# RPM
cat > build/hub.spec <<C
Name: natorworks-hub
Version: $V
Release: 1
Summary: Alle Nator-Programme installieren und aktualisieren
License: GPL-3.0-or-later
URL: https://github.com/NatorWorks
AutoReqProv: no
Requires: glibc >= 2.31, libglvnd-glx, libglvnd-egl, libX11, libX11-xcb, libXcursor, libXi, libxkbcommon, libxkbcommon-x11, polkit, xdg-utils
%global debug_package %{nil}
%global __os_install_post %{nil}
%define _build_id_links none
%define _binary_payload w9.gzdio
%description
Installiert, aktualisiert und öffnet die Nator-Programme für Astrofotografie, Fotobearbeitung und Werkstatt.
%install
cp -a $R/. %{buildroot}/
%files
/usr/bin/natorworks-hub
/usr/lib/natorworks-hub
/usr/share/applications/natorworks-hub.desktop
/usr/share/metainfo/io.github.natorworks.hub.metainfo.xml
/usr/share/polkit-1/actions/io.github.natorworks.hub.policy
/usr/share/icons/hicolor/256x256/apps/natorworks-hub.png
/usr/share/icons/hicolor/scalable/apps/natorworks-hub.svg
/usr/share/doc/natorworks-hub
C
{ echo %post; cat packaging/schreibtisch.sh; echo %postun; cat packaging/schreibtisch.sh; } >> build/hub.spec
rpmbuild -bb --quiet --target x86_64 --define "_topdir $PWD/build/rpm" --define "_rpmfilename %%{NAME}-%%{VERSION}.%%{ARCH}.rpm" build/hub.spec
cp build/rpm/RPMS/*.rpm dist/
# AppImage
if [ -n "${APPIMAGETOOL:-}" ]; then
  cp -a $R build/AppDir; rm -r build/AppDir/usr/lib build/AppDir/usr/share/polkit-1
  ln -s usr/bin/natorworks-hub build/AppDir/AppRun
  cp packaging/natorworks-hub.desktop packaging/natorworks-hub.png build/AppDir/
  mv build/AppDir/usr/share/metainfo/io.github.natorworks.hub.metainfo.xml build/AppDir/usr/share/metainfo/natorworks-hub.appdata.xml
  ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream --runtime-file "$APPIMAGE_RUNTIME" build/AppDir dist/NatorWorks-Hub-$V-x86_64.AppImage
fi
# Windows
mkdir build/win; cp target/x86_64-pc-windows-gnu/release/natorworks-hub.exe packaging/setup.nsi packaging/hub.ico build/win/
for f in LICENSE DRITTLIZENZEN.txt AENDERUNGEN.txt; do sed 's/$/\r/' $f > build/win/${f%.txt}.txt; done
(cd build/win && makensis -V2 -DVERSION=$V -DAUSGABE=../../dist/NatorWorks-Hub-$V-Setup.exe setup.nsi)
# Windows ohne Installation: das Programm ist eine einzelne Datei. Der Name bleibt bei Updates gleich.
cp target/x86_64-pc-windows-gnu/release/natorworks-hub.exe dist/NatorWorks-Hub-portable.exe
cd dist && sha256sum * > SHA256SUMS && ls -l
