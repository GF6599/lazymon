# The machine of the demo recording: lazymon and staged processes, and nothing of the host.
# Build it from the repository root with `just demo`.
FROM rust:1.99-slim-trixie AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked && rustc -O demo/load.rs -o load

FROM debian:trixie-slim
COPY --from=build /src/target/release/lazymon /usr/local/bin/lazymon
COPY --from=build /src/load /opt/demo/web
COPY demo/start.sh /usr/local/bin/start
RUN cd /opt/demo \
    && for name in web-worker postgres checkpointer walwriter autovacuum encoder queue mailer \
        thumbnailer reports redis search cron; do cp web "$name"; done \
    && useradd --create-home demo
USER demo
WORKDIR /home/demo
CMD ["start"]
