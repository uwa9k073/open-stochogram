#!/usr/bin/env bash
# Runs the GUI smoke test on Linux against a disposable X11 or Wayland server
# and records the screen to an MP4 artifact when ffmpeg is available.
set -euo pipefail

mode="${1:-}"
case "$mode" in
    x11) expected_compositor=X11 ;;
    wayland) expected_compositor=Wayland ;;
    *)
        echo "usage: $0 x11|wayland" >&2
        exit 2
        ;;
esac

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
video_path="$artifacts_dir/smoke-linux-$mode.mp4"

unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
export LIBGL_ALWAYS_SOFTWARE=1
export STOCHOGRAM_SMOKE_COMPOSITOR="$expected_compositor"

xdg_runtime_dir="$(mktemp -d)"
chmod 700 "$xdg_runtime_dir"
export XDG_RUNTIME_DIR="$xdg_runtime_dir"

compositor_pid=""
recorder_pid=""
recorder_fifo=""
recorder_fd_open=0
frames_dir=""

stop_recording() {
    if [[ -z "$recorder_pid" ]]; then
        return 0
    fi
    if [[ "$mode" == x11 ]]; then
        if ((recorder_fd_open)); then
            printf 'q\n' >&3 2>/dev/null || true
        fi
        for _ in $(seq 1 50); do
            if ! kill -0 "$recorder_pid" 2>/dev/null; then
                break
            fi
            sleep 0.2
        done
        if kill -0 "$recorder_pid" 2>/dev/null; then
            kill "$recorder_pid" 2>/dev/null || true
        fi
        wait "$recorder_pid" 2>/dev/null || true
        if ((recorder_fd_open)); then
            exec 3>&-
            recorder_fd_open=0
        fi
    else
        touch "$xdg_runtime_dir/stop-recording"
        wait "$recorder_pid" 2>/dev/null || true
        if [[ -n "$frames_dir" ]] && compgen -G "$frames_dir/frame_*.png" >/dev/null; then
            ffmpeg -y -loglevel warning -framerate 8 \
                -i "$frames_dir/frame_%04d.png" \
                -c:v libx264 -pix_fmt yuv420p -movflags +faststart "$video_path" \
                >"$xdg_runtime_dir/ffmpeg.log" 2>&1 || true
        else
            echo "warning: no Wayland frames captured for $video_path" >&2
        fi
    fi
    recorder_pid=""
}

cleanup() {
    local status=$?
    stop_recording
    if [[ -n "$compositor_pid" ]]; then
        if ((status != 0)); then
            for log in "$xdg_runtime_dir"/*.log; do
                if [[ -f "$log" ]]; then
                    echo "=== $log ===" >&2
                    cat "$log" >&2
                fi
            done
        fi
        kill "$compositor_pid" 2>/dev/null || true
        wait "$compositor_pid" 2>/dev/null || true
    fi
    rm -rf "$xdg_runtime_dir"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

start_x11_recording() {
    if ! command -v ffmpeg >/dev/null 2>&1; then
        echo "warning: ffmpeg not found; skipping X11 recording" >&2
        return 0
    fi
    recorder_fifo="$xdg_runtime_dir/ffmpeg.fifo"
    mkfifo "$recorder_fifo"
    ffmpeg -y -loglevel warning -f x11grab -draw_mouse 0 -framerate 15 \
        -video_size 1600x1000 -i "${DISPLAY}.0" \
        -c:v libx264 -pix_fmt yuv420p -movflags +faststart "$video_path" \
        <"$recorder_fifo" >"$xdg_runtime_dir/ffmpeg.log" 2>&1 &
    recorder_pid=$!
    exec 3<>"$recorder_fifo"
    recorder_fd_open=1
    sleep 1
}

start_wayland_recording() {
    if ! command -v grim >/dev/null 2>&1 || ! command -v ffmpeg >/dev/null 2>&1; then
        echo "warning: grim or ffmpeg not found; skipping Wayland recording" >&2
        return 0
    fi
    frames_dir="$xdg_runtime_dir/frames"
    mkdir -p "$frames_dir"
    (
        index=1
        while [[ ! -e "$xdg_runtime_dir/stop-recording" ]]; do
            tmp="$frames_dir/current.png"
            if timeout 5s grim -o HEADLESS-1 "$tmp" 2>/dev/null; then
                mv "$tmp" "$frames_dir/frame_$(printf '%04d' "$index").png"
                index=$((index + 1))
            fi
            sleep 0.1
        done
    ) &
    recorder_pid=$!
    sleep 1
}

run_smoke() {
    echo "Running GUI smoke on $expected_compositor"
    timeout --kill-after=10s 120s "$binary" smoke "$fixture"
}

if [[ "$mode" == x11 ]]; then
    Xvfb -displayfd 3 -screen 0 1600x1000x24 -nolisten tcp -noreset \
        3>"$xdg_runtime_dir/xvfb.display" >"$xdg_runtime_dir/xvfb.log" 2>&1 &
    compositor_pid=$!
    display=""
    for _ in $(seq 1 150); do
        if [[ -s "$xdg_runtime_dir/xvfb.display" ]]; then
            display="$(tr -d '[:space:]' <"$xdg_runtime_dir/xvfb.display")"
            if [[ -n "$display" ]]; then
                break
            fi
        fi
        if ! kill -0 "$compositor_pid" 2>/dev/null; then
            echo "Xvfb exited before reporting a display number" >&2
            exit 1
        fi
        sleep 0.1
    done
    if [[ -z "$display" ]]; then
        echo "Xvfb did not report a display number within 15 seconds" >&2
        exit 1
    fi
    export DISPLAY=":$display"
    setxkbmap -layout us
    start_x11_recording
    run_smoke
    exit 0
fi

cat >"$xdg_runtime_dir/sway.conf" <<'EOF'
xwayland disable
output HEADLESS-1 resolution 1600x1000
for_window [app_id="^stochogram$"] floating enable
EOF

WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_RENDERER=pixman \
    sway -c "$xdg_runtime_dir/sway.conf" >"$xdg_runtime_dir/sway.log" 2>&1 &
compositor_pid=$!

for _ in $(seq 1 100); do
    for socket in "$xdg_runtime_dir"/wayland-*; do
        if [[ -S "$socket" ]]; then
            export WAYLAND_DISPLAY="${socket##*/}"
            start_wayland_recording
            run_smoke
            exit 0
        fi
    done
    if ! kill -0 "$compositor_pid" 2>/dev/null; then
        echo "Sway exited before creating a Wayland socket" >&2
        exit 1
    fi
    sleep 0.1
done

echo "Sway did not create a Wayland socket within 10 seconds" >&2
exit 1
