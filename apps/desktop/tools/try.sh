#!/bin/sh
# Installs a package on this system, runs what it brought and removes it again.
# For a system that is thrown away afterwards, as root: try.sh PACKAGE VERSION
set -ex
case $1 in
    *.deb)
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends "$1"
        remove="apt-get remove -y -qq zeph"
        ;;
    *.rpm)
        rpm -K --nosignature "$1"
        if command -v dnf; then
            dnf install -y -q --setopt=install_weak_deps=False "$1"
            remove="dnf remove -y -q zeph"
        else
            zypper --non-interactive install --allow-unsigned-rpm --no-recommends "$1"
            remove="zypper --non-interactive remove zeph"
        fi
        rpm -V zeph
        ;;
esac
test "$(zeph version)" = "zeph $2"
grep -qx "Exec=/usr/bin/zeph toggle" /usr/share/applications/zeph.desktop
grep -qx "Exec=/usr/bin/zeph settings" /usr/share/applications/zeph-settings.desktop
test -s /usr/share/icons/hicolor/scalable/apps/zeph.svg
$remove
test ! -e /usr/bin/zeph
test ! -e /usr/share/applications/zeph.desktop
