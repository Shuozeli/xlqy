# Headless Chromium for the browser E2E suites.
#
# Built and run by tools/e2e/headless-chrome.sh; see docs/e2e-headless-chrome.md.
# Debian's chromium is used because Google ships no Linux arm64 Chrome, and the
# suites must run natively on Apple-silicon Docker as well as on x86_64 hosts.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

# chromium: the browser (it also bundles SwiftShader, the fallback renderer).
# libegl-mesa0, libgles2, libgl1-mesa-dri: Mesa llvmpipe, the default WebGL2
# renderer (no GPU in containers; llvmpipe draws ~25% more frames than
# SwiftShader on the same CPUs). fonts-noto-cjk: Chinese UI text in
# screenshots. socat: publishes the loopback-only DevTools port to the
# container interface. tini: reaps zombies.
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      chromium \
      libegl1 \
      libegl-mesa0 \
      libgles2 \
      libgl1-mesa-dri \
      fonts-noto-cjk \
      fonts-noto-color-emoji \
      ca-certificates \
      curl \
      socat \
      tini \
      tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --uid 1000 chrome

COPY --chmod=0755 entrypoint.sh /usr/local/bin/xlqy-headless-chrome

USER chrome
WORKDIR /home/chrome
ENV LANG=en_US.UTF-8 \
    TZ=UTC \
    EGL_PLATFORM=surfaceless \
    XLQY_CHROME_WINDOW=1280,800 \
    XLQY_CHROME_LANG=en-US \
    XLQY_CHROME_RENDERER=llvmpipe \
    XLQY_CHROME_SCALE=1

# The container-side DevTools port. Publish it to the host's loopback only.
EXPOSE 9223
HEALTHCHECK --interval=10s --timeout=3s --start-period=20s \
  CMD curl -fsS http://127.0.0.1:9223/json/version >/dev/null || exit 1

ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/xlqy-headless-chrome"]
