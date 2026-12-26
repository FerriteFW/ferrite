# ferrite-ci: the release workflow's container with every tool already in it, so a run starts building at once
# instead of spending minutes on apt, rustup and compiling cargo-llvm-cov (ferrite issue on Forgejo #1).
# Built by tools/ci-image.sh, tagged from the hash of this file and rust-toolchain.toml; the workflow names that tag.
FROM node:20-bookworm

# python3: the tools (stdlib only); binutils-arm-none-eabi: slowcheck and the build report; the X11/Wayland
# headers: the simulator's window library (minifb) builds against them, even headless; minisign: signing.
RUN apt-get update -q \
 && apt-get install -y -q --no-install-recommends python3 binutils-arm-none-eabi pkg-config minisign \
      libx11-dev libxkbcommon-dev libwayland-dev libxcursor-dev libxrandr-dev libxi-dev \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH

# The nightly pinned in rust-toolchain.toml, with its components and targets.
COPY rust-toolchain.toml /tmp/toolchain/rust-toolchain.toml
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y -q --profile minimal --default-toolchain none \
 && cd /tmp/toolchain && rustup toolchain install \
 && rustup default "$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)" \
 && rm -rf /tmp/toolchain "$RUSTUP_HOME/toolchains/"*/share/doc

# cargo-llvm-cov and cargo-nextest as their published binaries (no compile).
ARG LLVM_COV=0.9.4
ARG NEXTEST=0.9.151
RUN curl -LsSf "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v${LLVM_COV}/cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz" \
      | tar zxf - -C "$CARGO_HOME/bin" \
 && curl -LsSf "https://get.nexte.st/${NEXTEST}/linux" | tar zxf - -C "$CARGO_HOME/bin" \
 && cargo llvm-cov --version && cargo nextest --version

# The job runs as root in the container; make the toolchain writable for cargo's registry cache.
RUN chmod -R a+rwX "$CARGO_HOME" "$RUSTUP_HOME"
