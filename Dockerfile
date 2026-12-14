# syntax=docker/dockerfile:1
# Self-hosting the web version: builds the same bundle as GitHub Pages and serves it with Caddy.
#
#   docker compose up -d --build     then open http://localhost:8080 (PORT=9000 to change)

FROM rust:1-trixie AS build
RUN rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY mise.toml ./
RUN version=$(sed -n 's/^"github:trunk-rs\/trunk" = "\(.*\)"$/\1/p' mise.toml) \
    && test -n "$version" \
    && curl -fsSL "https://github.com/trunk-rs/trunk/releases/download/v${version}/trunk-$(uname -m)-unknown-linux-gnu.tar.gz" \
    | tar -xz -C /usr/local/bin trunk
COPY . .
ENV CARGO_PROFILE_RELEASE_LTO=fat \
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
RUN make site

FROM caddy:2-alpine
COPY <<'EOF' /etc/caddy/Caddyfile
:80 {
	root * /srv
	encode zstd gzip
	file_server
}
EOF
COPY --from=build /src/build/site /srv
