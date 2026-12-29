#!/usr/bin/env bash
# Packages the Linux build as Blink-<version>-linux-x64.tar.xz, .AppImage, .deb and .rpm, all from
# the same files.
#   packaging/linux/package.sh <version> <binary> <folder for the results>
# Needs curl, xz, desktop-file-utils, appstream, dpkg-dev and rpm. Only for x86-64.
set -euo pipefail
umask 022
version=$1 binary=$(realpath "$2") out=$(realpath -m "$3")
root=$(cd "$(dirname "$0")/../.." && pwd)
id=in.wedevit.blink name=Blink-$version-linux-x64
temp=$(mktemp -d); trap 'rm -r "$temp"' EXIT; mkdir -p "$out"
# Everybody may read and start it, whatever the build machine's folders say.
open() { chmod -R u=rwX,go=rX "$@"; }

# What an installed Blink is made of.
tree=$temp/tree
install -Dm755 "$binary" "$tree/usr/bin/blink"
install -Dm644 "$root/packaging/linux/$id.desktop" "$tree/usr/share/applications/$id.desktop"
install -Dm644 "$root/packaging/linux/$id.metainfo.xml" "$tree/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 "$root/packaging/linux/$id.svg" "$tree/usr/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "$root/LICENSE" "$tree/usr/share/doc/blink-screenshot/copyright"
desktop-file-validate "$tree/usr/share/applications/$id.desktop"
appstreamcli validate --no-net "$tree/usr/share/metainfo/$id.metainfo.xml"

# A folder to unpack anywhere.
mkdir "$temp/$name"; cp "$tree/usr/bin/blink" "$root/LICENSE" "$temp/$name/"; cp -r "$tree/usr/share" "$temp/$name/"
open "$temp/$name"; tar -cJf "$out/$name.tar.xz" -C "$temp" "$name"

# Debian and Ubuntu. "blink" is another program there, so the package has a longer name.
deb=$temp/deb; mkdir -p "$deb/debian" "$deb/root/DEBIAN"; cp -r "$tree/." "$deb/root/"
printf 'Source: blink-screenshot\n\nPackage: blink-screenshot\nArchitecture: amd64\n' > "$deb/debian/control"
needs=$(cd "$deb" && dpkg-shlibdeps -O root/usr/bin/blink 2>/dev/null | sed 's/^shlibs:Depends=//')
cat > "$deb/root/DEBIAN/control" <<C
Package: blink-screenshot
Version: $version
Architecture: amd64
Maintainer: WEDEVIT <workwithdevit@gmail.com>
Depends: $needs, libvulkan1
Recommends: mesa-vulkan-drivers, libnotify-bin, xclip, tesseract-ocr
Conflicts: blink
Section: graphics
Priority: optional
Homepage: https://blink.wedevit.in
Description: Capture, mark up and share screenshots
 A light screenshot app that lives in the tray. Built on enquadre, by Microck.
C
open "$deb/root"
dpkg-deb --root-owner-group -Zxz --build "$deb/root" "$out/$name.deb" > /dev/null

# Fedora and openSUSE. rpmbuild finds the libraries it needs by itself.
cat > "$temp/blink.spec" <<R
Name: blink-screenshot
Version: $version
Release: 1
Summary: Capture, mark up and share screenshots
License: AGPL-3.0-only
URL: https://blink.wedevit.in
AutoReqProv: yes
Requires: vulkan-loader
Recommends: mesa-vulkan-drivers, xclip, libnotify, tesseract
%global __strip /bin/true
%global debug_package %{nil}
%description
A light screenshot app that lives in the tray. Built on enquadre, by Microck.
%install
cp -r $tree/. %{buildroot}/
chmod -R u=rwX,go=rX %{buildroot}
%files
/usr/bin/blink
/usr/share/applications/$id.desktop
/usr/share/metainfo/$id.metainfo.xml
/usr/share/icons/hicolor/scalable/apps/$id.svg
%doc /usr/share/doc/blink-screenshot
R
rpmbuild -bb --target x86_64 --define "_topdir $temp/rpm" --define "_build_id_links none" "$temp/blink.spec" > "$temp/rpm.log" 2>&1 || { cat "$temp/rpm.log"; exit 1; }
cp "$temp"/rpm/RPMS/x86_64/*.rpm "$out/$name.rpm"

# One file that runs without installing. Both tools are pinned and checked, as enquadre does it.
download() { curl --fail --location --silent --show-error "$1" --output "$2"; printf '%s  %s\n' "$3" "$2" | sha256sum --check; }
cd "$temp"
download https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage appimagetool ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
download https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64 runtime 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x appimagetool
app=Blink.AppDir; cp -r tree "$app"; ln -s usr/bin/blink "$app/AppRun"; cp "$root/LICENSE" "$app/"
ln -s "usr/share/applications/$id.desktop" "$app/$id.desktop"; ln -s "usr/share/icons/hicolor/scalable/apps/$id.svg" "$app/$id.svg"; ln -s "$id.svg" "$app/.DirIcon"
open "$app"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 ./appimagetool --no-appstream --comp zstd --runtime-file runtime "$app" "$out/$name.AppImage" > appimage.log 2>&1 || { cat appimage.log; exit 1; }
chmod 644 "$out/$name".*; chmod 755 "$out/$name.AppImage"
cd "$out"; sha256sum "$name".*; ls -l
