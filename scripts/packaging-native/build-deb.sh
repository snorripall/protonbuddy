#!/usr/bin/env bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends dpkg
mkdir -p /tmp/package/DEBIAN
cp -a /stage/. /tmp/package/
sed "s/@VERSION@/$NATIVE_VERSION/g" /packaging/deb-control > /tmp/package/DEBIAN/control
chmod 644 /tmp/package/DEBIAN/control
printf 'Installed-Size: %s\n' "$(du -sk /tmp/package/usr | cut -f1)" >> /tmp/package/DEBIAN/control
dpkg-deb --root-owner-group --build /tmp/package "/out/$PACKAGE_NAME"
dpkg-deb --info "/out/$PACKAGE_NAME"
dpkg-deb --contents "/out/$PACKAGE_NAME"
chown "$HOST_UID:$HOST_GID" "/out/$PACKAGE_NAME"
