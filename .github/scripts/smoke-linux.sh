#!/usr/bin/env bash
# Runs the GUI smoke test on Linux against a disposable X11 or Wayland server.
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
if [[ ! -x "$binary" ]]; then
    echo "binary not found or not executable: $binary" >&2
    exit 1
fi
if [[ ! -f "$fixture" ]]; then
    echo "fixture not found: $fixture" >&2
    exit 1
fi

unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET
export LIBGL_ALWAYS_SOFTWARE=1
export STOCHOGRAM_SMOKE_COMPOSITOR="$expected_compositor"

xdg_runtime_dir="$(mktemp -d)"
chmod 700 "$xdg_runtime_dir"
export XDG_RUNTIME_DIR="$xdg_runtime_dir"

compositor_pid=""
cleanup() {
    local status=$?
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
