# Preserve the already built and verified payload, including its private RUNPATHs.
%global debug_package %{nil}
%global __os_install_post %{nil}

Name:           protonbuddy
Version:        %{package_version}
Release:        1
Summary:        Native desktop utility for Linux Steam gaming
# The current source checkout declares no application license.
License:        LicenseRef-Unknown
ExclusiveArch:  x86_64
BuildArch:      x86_64
# Bundled SONAMEs are private, not system provides. Declare the host closure.
AutoReqProv:    no
Requires:       /bin/sh
Requires:       glibc%{?_isa} >= 2.35
Requires:       libgcc%{?_isa}
Requires:       libxcb%{?_isa}
Requires:       vulkan-loader%{?_isa}
Requires:       libwayland-client%{?_isa}
Requires:       fontconfig%{?_isa}
Requires:       freetype%{?_isa}
Requires:       xkeyboard-config
Requires:       ca-certificates
Recommends:     dejavu-sans-fonts

%description
Manage Steam launch options and upscalers with ProtonBuddy.
Repackages the verified Ubuntu 22.04 x86_64 AppImage application payload.
Requires GLIBC 2.35 or newer and a working host Vulkan driver and display.

%prep

%build

%install
mkdir -p %{buildroot}
cp -a /stage/. %{buildroot}/

%files
%attr(0755,root,root) /usr/bin/protonbuddy
%dir /usr/lib/protonbuddy
/usr/lib/protonbuddy/bin
/usr/lib/protonbuddy/lib
/usr/share/applications/protonbuddy.desktop
/usr/share/icons/hicolor/scalable/apps/protonbuddy.svg
/usr/share/icons/hicolor/*/apps/protonbuddy.png
/usr/share/doc/protonbuddy
