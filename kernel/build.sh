#!/bin/sh
# build.sh ARCH [MORE...]: runs in the kernel's source, in the Dockerfile. MORE are files beside this one, such as wifi.
set -e
arch=$1; shift
case $arch in
  arm64) export ARCH=arm64 CROSS_COMPILE=aarch64-linux-gnu-; image=arch/arm64/boot/Image ;;
  amd64) export ARCH=x86_64 CROSS_COMPILE=x86_64-linux-gnu-; image=arch/x86/boot/bzImage ;;
esac
cd /kernel; cat config "$arch" "$@" > /config; cd - >/dev/null
make -s allnoconfig KCONFIG_ALLCONFIG=/config
bad=0
while IFS= read -r l; do
  case $l in
    CONFIG_*=n) grep -q "^${l%=n}=" .config && { echo "still on: $l"; bad=1; } ;;
    CONFIG_*) grep -qxF "$l" .config || { echo "dropped by Kconfig: $l"; bad=1; } ;;
  esac
done < /config
[ $bad = 0 ]
make -s -j"$(nproc)" "${image##*/}"
cp $image /Image
cp .config /kernel.config
mkdir -p /modules
grep -q ^CONFIG_MODULES=y .config || exit 0
make -s -j"$(nproc)" modules_prepare modules
v=$(make -s kernelrelease) to=/modules/lib/modules/$v/nvidia
cd /usr/src/nvidia-*
make -s -j"$(nproc)" modules SYSSRC=/linux SYSOUT=/linux \
  CC="${CROSS_COMPILE}gcc" LD="${CROSS_COMPILE}ld" AR="${CROSS_COMPILE}ar" OBJCOPY="${CROSS_COMPILE}objcopy" OBJDUMP="${CROSS_COMPILE}objdump"
mkdir -p "$to"; find . -name 'nvidia*.ko' -exec cp {} "$to" \;
"${CROSS_COMPILE}strip" --strip-debug "$to"/*.ko
cp /linux/modules.builtin /linux/modules.order "$to/.."; depmod -b /modules "$v"
