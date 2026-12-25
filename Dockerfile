# Dual on Ubuntu Base, for arm64 and amd64. Nothing of systemd, snap or a distribution's kernel is in it.
ARG UBUNTU=26.04
FROM --platform=$BUILDPLATFORM ubuntu:$UBUNTU AS tools
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && apt-get install -qq -y --no-install-recommends ca-certificates curl xz-utils python3-yaml locales e2fsprogs qemu-utils \
      build-essential gcc-x86-64-linux-gnu gcc-aarch64-linux-gnu bison flex libssl-dev libelf-dev bc cpio lz4 rsync kmod zstd >/dev/null

# A part of NVIDIA's source comes compiled, so it has to be the one for the processor this is for.
FROM ubuntu:$UBUNTU AS nvidia
ARG WITH= NVIDIA=620-server
RUN mkdir /n && cd /n && case $WITH in *nvidia*) apt-get update -qq && apt-get download -qq nvidia-kernel-source-$NVIDIA-open ;; esac

FROM tools AS kernel
ARG KVER=6.18.71 TARGETARCH WITH=
RUN curl -fsSL https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-$KVER.tar.xz | tar xJ && mv linux-$KVER /linux
COPY --from=nvidia /n/ /n/
RUN for d in /n/*.deb; do [ ! -e $d ] || dpkg-deb -x $d /; done
COPY kernel/ /kernel/
RUN cd /linux && sh /kernel/build.sh $TARGETARCH $WITH

FROM tools AS catalog
ARG UBUNTU TARGETARCH
COPY core/catalog.py /
RUN mkdir -p /share/icons /lang && . /etc/os-release && python3 /catalog.py $VERSION_CODENAME $TARGETARCH /share/icons > /share/catalog.tsv \
    && for l in de_DE es_ES fr_FR it_IT pt_BR en_US; do localedef -i $l -f UTF-8 $l.UTF-8 || exit; done && mkdir -p /lang/usr/lib/locale && cp /usr/lib/locale/locale-archive /lang/usr/lib/locale/ \
    && cd /tmp && for l in de es fr it pt; do apt-get download -qq language-pack-gnome-$l-base && dpkg-deb --fsys-tarfile language-pack-gnome-$l-base_*.deb \
      | tar x -C /lang --wildcards '*/gtk30.mo' '*/gtk40.mo' '*/glib20.mo' '*/gtksourceview-4.mo' '*/vte-2.91.mo' || exit; done

FROM ubuntu:$UBUNTU AS core
RUN apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -qq -y --no-install-recommends rustc-1.97 cargo-1.97 gcc libc6-dev libcrypt-dev lld-22 ca-certificates >/dev/null
# Only what is used, put together as one; slower to build, so not for `dev`.
ENV CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 PATH=/usr/lib/rust-1.97/bin:/usr/bin
WORKDIR /src
COPY core/ ./
ARG TARGETARCH
RUN --mount=type=cache,target=/root/.cargo/registry --mount=type=cache,target=/src/target,id=target-$TARGETARCH \
    cargo build --release && cp target/release/dual /dual && strip /dual

FROM ubuntu:$UBUNTU AS system
ENV DEBIAN_FRONTEND=noninteractive
COPY rootfs/etc/apt/ /etc/apt/
COPY rootfs/etc/dpkg/ /etc/dpkg/
RUN rm -f /etc/dpkg/dpkg.cfg.d/excludes && userdel -r ubuntu 2>/dev/null; . /etc/os-release && sed -i "s/^Suites: .*/Suites: $VERSION_CODENAME/" /etc/apt/sources.list.d/xtradeb.sources \
    && mv /etc/apt/sources.list.d/xtradeb.sources /x && apt-get update -qq && apt-get install -qq -y ca-certificates >/dev/null && mv /x /etc/apt/sources.list.d/xtradeb.sources && apt-get update -qq && apt-get dist-upgrade -qq -y >/dev/null && apt-get install -qq -y \
      dbus-daemon dbus-x11 at-spi2-core sudo-rs curl python3 e2fsprogs tzdata iproute2 iputils-ping procps wpasupplicant less \
      xfce4-terminal mousepad pcmanfm chromium fonts-dejavu-core fonts-inter-variable fonts-jetbrains-mono adwaita-icon-theme librsvg2-bin \
      rustc-1.97 cargo-1.97 gcc libc6-dev libcrypt-dev lld-22 >/dev/null \
    && for t in rustc cargo; do ln -s ../../lib/rust-1.97/bin/$t /usr/local/bin/$t || exit; done && ln -s ../../bin/ld.lld-22 /usr/local/bin/ld.lld \
    && cd /usr/lib/chromium/locales && ls | grep -Ev '^(en|de|es|fr|it|pt)[-_.]' | xargs rm -f
ARG WITH= NVIDIA=620-server
RUN case $WITH in *nvidia*) apt-get install -qq -y nvidia-utils-$NVIDIA nvidia-modprobe kmod >/dev/null ;; esac
COPY core/home/ /etc/skel/
RUN rm -f /etc/skel/.bash_logout && useradd -m -s /bin/bash -G sudo dual && passwd -dq dual && install -d -o dual /home/dual/skills
# What apps are made of is compiled once, here: after that an app takes seconds. Cargo wants the packed crates to be there, but reads the unpacked ones.
COPY --chown=dual core/kit/ /home/dual/apps/.kit/
RUN chown dual: /home/dual/apps && cd /home/dual/apps && setpriv --reuid dual --regid dual --init-groups env HOME=/home/dual sh -c 'mv .kit/.cargo . && cd .kit && cargo build --release -q' \
    && rm -rf .build/release/incremental && truncate -s 1 /home/dual/.cargo/registry/cache/*/*.crate
COPY --from=catalog /lang/ /
COPY rootfs/ /
COPY core/policy/dual.json /etc/chromium/policies/managed/
COPY core/policy/initial_preferences /etc/chromium/master_preferences
COPY core/policy/90_dual.gschema.override /usr/share/glib-2.0/schemas/
RUN /usr/lib/*/glib-2.0/glib-compile-schemas /usr/share/glib-2.0/schemas && chmod 440 /etc/sudoers.d/dual && ln -sf ../bin/dual /usr/sbin/init && ln -sf ../bin/dual /usr/sbin/reboot && ln -sf ../bin/dual /usr/sbin/poweroff \
    && rm -rf /var/lib/apt/lists/* /var/cache/apt/* /var/cache/debconf/*-old /var/log/* /var/lib/dpkg/*-old

FROM tools AS image
COPY --from=system / /system
COPY --from=core /dual /system/usr/bin/dual
COPY --from=kernel /modules/ /system/usr/
COPY --from=catalog /share/ /system/usr/share/dual/
COPY core/share/*.png core/share/reactor.loop /system/usr/share/dual/
COPY core/share/walls/ /system/usr/share/dual/walls/
RUN rm -f /system/.dockerenv && echo dual > /system/etc/hostname \
    && printf '127.0.0.1 localhost dual\n' > /system/etc/hosts \
    && : > /system/etc/resolv.conf && : > /system/etc/machine-id \
    && truncate -s 16G /r.img && mkfs.ext4 -q -O ^orphan_file -L dual -d /system /r.img \
    && qemu-img convert -c -O qcow2 -o compression_type=zstd /r.img /base.qcow2 && rm /r.img

FROM scratch
COPY --from=kernel /Image /kernel.config /
COPY --from=image /base.qcow2 /
