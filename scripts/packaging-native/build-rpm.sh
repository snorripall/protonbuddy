#!/usr/bin/env bash
set -euo pipefail
dnf -y --setopt=install_weak_deps=False install rpm-build
rpmbuild -bb --define '_topdir /tmp/rpmbuild' \
    --define "package_version $NATIVE_VERSION" /packaging/protonbuddy.spec
install -m 644 "/tmp/rpmbuild/RPMS/x86_64/$PACKAGE_NAME" "/out/$PACKAGE_NAME"
rpm -qip "/out/$PACKAGE_NAME"
rpm -qlp "/out/$PACKAGE_NAME"
rpm -qp --requires "/out/$PACKAGE_NAME"
chown "$HOST_UID:$HOST_GID" "/out/$PACKAGE_NAME"
