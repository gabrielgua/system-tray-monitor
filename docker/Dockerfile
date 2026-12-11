# Build image for system-tray-monitor. Matches the host's Ubuntu so the binary
# links against the same system libraries (WebKitGTK 4.1, GTK 3).
FROM ubuntu:26.04

ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
		build-essential curl ca-certificates pkg-config file \
		libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev \
		libssl-dev librsvg2-dev libdbus-1-dev libxdo-dev \
	&& rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable \
	&& chmod -R a+rwX /usr/local/rustup /usr/local/cargo

WORKDIR /src
