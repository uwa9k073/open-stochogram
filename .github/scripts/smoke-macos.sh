#!/usr/bin/env bash
# Runs the GUI smoke test on macOS and records an MP4 artifact.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_root="$(cd "$script_dir/../.." && pwd)"
cd "$repo_root"

binary="${STOCHOGRAM_BIN:-target/debug/stochogram}"
fixture="${STOCHOGRAM_SMOKE_FIXTURE:-fixtures/smoke.stochogram}"
artifacts_dir="${STOCHOGRAM_SMOKE_ARTIFACTS:-artifacts}"
if [[ ! -x "$binary" ]]; then
    echo "binary not found or not executable: $binary" >&2
    exit 1
fi
if [[ ! -f "$fixture" ]]; then
    echo "fixture not found: $fixture" >&2
    exit 1
fi
mkdir -p "$artifacts_dir"
video_path="$artifacts_dir/smoke-macos.mp4"
tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

command -v ffmpeg >/dev/null 2>&1 || brew install ffmpeg

# Pick the avfoundation screen device; fall back to screencapture frames when
# macOS denies screen recording permission in the CI session.
ffmpeg -f avfoundation -list_devices true -i "" >"$tmp_dir/avfoundation.txt" 2>&1 || true
SCREEN_IDX=$(grep "Capture screen" "$tmp_dir/avfoundation.txt" | sed -E 's/.*\[([0-9]+)\].*/\1/' | head -n1 || true)
SCREEN_IDX=${SCREEN_IDX:-1}
echo "avfoundation screen index: $SCREEN_IDX"

# macOS /bin/bash 3.2 has no coproc, so ffmpeg reads its quit command from a FIFO.
FIFO="$tmp_dir/ffmpeg.in"
mkfifo "$FIFO"
ffmpeg -y -loglevel warning -f avfoundation -framerate 15 \
    -i "${SCREEN_IDX}:none" -c:v libx264 -pix_fmt yuv420p \
    -movflags +faststart "$video_path" <"$FIFO" &
FFMPEG_PID=$!
exec 3<>"$FIFO"
sleep 2

STATUS=0
if kill -0 "$FFMPEG_PID" 2>/dev/null; then
    echo "avfoundation recording is running"
    "$binary" smoke "$fixture" || STATUS=$?
    sleep 2
    echo q >&3
    wait "$FFMPEG_PID" || true
else
    echo "avfoundation is unavailable; falling back to screencapture frames"
    frames_dir="$artifacts_dir/macos-frames"
    rm -rf "$frames_dir"
    mkdir -p "$frames_dir"
    "$binary" smoke "$fixture" &
    APP_PID=$!
    INDEX=1
    while kill -0 "$APP_PID" 2>/dev/null; do
        screencapture -x "$frames_dir/frame_$(printf '%03d' "$INDEX").png" || true
        INDEX=$((INDEX + 1))
        sleep 0.2
    done
    wait "$APP_PID" || STATUS=$?

    if compgen -G "$frames_dir/frame_*.png" >/dev/null; then
        ffmpeg -y -loglevel warning -framerate 4 -i "$frames_dir/frame_%03d.png" \
            -c:v libx264 -pix_fmt yuv420p -movflags +faststart "$video_path" || true
    fi
    rm -rf "$frames_dir"
fi

exec 3>&-
exit "$STATUS"
