FROM rust:1.100.0-bookworm
ARG TARGETARCH

RUN apt-get update \
    && apt-get install -y --no-install-recommends cmake gawk pkg-config python3 \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add armv7-unknown-linux-gnueabi
RUN set -eu; \
    case "$TARGETARCH" in \
        arm64) sdk_arch=aarch64; sdk_sha=fc7cee86b37bb10b0ba649e6d755ed36480fdc24b148c9be4823bb7203eef43a ;; \
        amd64) sdk_arch=x86_64; sdk_sha=6037927d651a0ee7721337af5ee23f015cde5cfac298cd457db9d5f3df6c56f6 ;; \
        *) echo "Unsupported SDK host architecture: $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    curl --fail --location --retry 2 \
        "https://github.com/openlgtv/buildroot-nc4/releases/download/2026.11-webos/arm-webos-linux-gnueabi_sdk-buildroot-$sdk_arch.tar.gz" \
        --output /tmp/webos-sdk.tar.gz; \
    echo "$sdk_sha  /tmp/webos-sdk.tar.gz" | sha256sum -c -; \
    mkdir /opt/webos-sdk; \
    tar -xzf /tmp/webos-sdk.tar.gz --strip-components=1 -C /opt/webos-sdk; \
    rm /tmp/webos-sdk.tar.gz; \
    /opt/webos-sdk/relocate-sdk.sh

ENV WEBOS_SDK=/opt/webos-sdk
ENV CARGO_TARGET_ARMV7_UNKNOWN_LINUX_GNUEABI_LINKER=/opt/webos-sdk/bin/arm-webos-linux-gnueabi-gcc
ENV CC_armv7_unknown_linux_gnueabi=/opt/webos-sdk/bin/arm-webos-linux-gnueabi-gcc
ENV AR_armv7_unknown_linux_gnueabi=/opt/webos-sdk/bin/arm-webos-linux-gnueabi-ar
WORKDIR /work
CMD ["cargo", "build", "--locked", "--release", "--target", "armv7-unknown-linux-gnueabi", "--example", "counter"]
