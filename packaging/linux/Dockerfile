FROM scratch
COPY sandy-host /sandy-host
USER 65532:65532
ENV HOME=/state TMPDIR=/run
ENTRYPOINT ["/sandy-host", "serve", "--headless-trial", "--workspace", "/state/workspace", "--runtime-dir", "/run/sandy"]
