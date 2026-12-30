#!/usr/bin/env python3
"""Exercise the Android ELF in a native ARM64 Termux/Bionic container through a real PTY."""
import argparse
import fcntl
import os
import pty
import re
import select
import signal
import struct
import sys
import termios
import time


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()

    command = [
        "docker", "run", "--rm", "-it", "--security-opt", "seccomp:unconfined",
        "-v", f"{os.path.dirname(args.binary)}:/audit:ro",
        "-e", "TERM=xterm-256color",
        args.image, "sh", "-lc",
        (
            'export LD_LIBRARY_PATH="$PREFIX/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"; '
            'STATE_DIR="$HOME/.cache/aflyx-tui"; '
            'export XDG_CONFIG_HOME="$STATE_DIR/config" XDG_DATA_HOME="$STATE_DIR/data" XDG_CACHE_HOME="$STATE_DIR/cache"; '
            'mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"; '
            'WORKSPACE="$HOME/aflyx-termux-smoke"; mkdir -p "$WORKSPACE"; '
            'if command -v git >/dev/null 2>&1 && git -C "$WORKSPACE" init -q; then '
            'git -C "$WORKSPACE" config user.name "Aflyx TUI Smoke"; '
            'git -C "$WORKSPACE" config user.email "aflyx-tui-smoke@example.invalid"; '
            ': > "$WORKSPACE/README.md"; '
            'git -C "$WORKSPACE" add README.md; '
            'git -C "$WORKSPACE" commit -qm "Initial TUI smoke"; '
            'git -C "$WORKSPACE" branch -M main; '
            'echo AFLYX_TUI_GIT_READY=1; '
            'else echo AFLYX_TUI_GIT_READY=0; fi; '
            'cd "$WORKSPACE" && exec /audit/aflyx'
        ),
    ]

    pid, fd = pty.fork()
    if pid == 0:
        os.execvp(command[0], command)

    output = bytearray()
    started = time.monotonic()
    sent_navigation = False
    resized_tall = False
    resized_back = False
    sent_interrupt = False
    answered_cursor_position = False
    status = None
    timed_out = False

    try:
        # Termux reference viewport: 80 columns, first 29 rows; keyboard hidden gives 44 rows.
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 29, 80, 0, 0))
        while time.monotonic() - started < 15:
            elapsed = time.monotonic() - started
            if elapsed >= 4 and not resized_tall:
                fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 44, 80, 0, 0))
                os.kill(pid, signal.SIGWINCH)
                resized_tall = True
            if elapsed >= 6 and resized_tall and not resized_back:
                fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 29, 80, 0, 0))
                os.kill(pid, signal.SIGWINCH)
                resized_back = True
            if elapsed >= 5 and not sent_navigation:
                os.write(fd, b"\t\x1b[B")
                sent_navigation = True
            if elapsed >= 8 and not sent_interrupt:
                os.write(fd, b"\x03")
                sent_interrupt = True

            ready, _, _ = select.select([fd], [], [], 0.2)
            if ready:
                try:
                    chunk = os.read(fd, 65536)
                except OSError:
                    break
                if not chunk:
                    break
                output.extend(chunk)
                # PTY is not a terminal emulator: answer ANSI cursor-position requests.
                if not answered_cursor_position and b"\x1b[6n" in output:
                    os.write(fd, b"\x1b[1;1R")
                    answered_cursor_position = True

            waited, child_status = os.waitpid(pid, os.WNOHANG)
            if waited:
                status = child_status
                break

        if status is None:
            settle_deadline = time.monotonic() + 2
            while time.monotonic() < settle_deadline:
                waited, child_status = os.waitpid(pid, os.WNOHANG)
                if waited:
                    status = child_status
                    break
                time.sleep(0.1)
        if status is None:
            timed_out = True
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                _, status = os.waitpid(pid, 0)
            except ChildProcessError:
                status = 0
    finally:
        try:
            os.close(fd)
        except OSError:
            pass

    transcript = output.decode("utf-8", errors="replace")
    exit_code = os.waitstatus_to_exitcode(status) if status is not None else -1
    with open(args.output, "w", encoding="utf-8") as handle:
        handle.write("Native ARM64 Termux PTY transcript (ANSI escapes retained):\n")
        handle.write(transcript)
        handle.write("\n\n")
        handle.write(f"docker_wait_status={status}\n")
        handle.write(f"docker_exit_code={exit_code}\n")
        handle.write(f"timed_out={timed_out}\n")
        handle.write(f"pty_bytes={len(output)}\n")

    if timed_out:
        print("TUI did not exit after Ctrl+C; native PTY smoke timed out", file=sys.stderr)
        return 1
    if exit_code not in (0, 130, 143):
        print(f"TUI exited unexpectedly with code {exit_code}", file=sys.stderr)
        return 1
    if len(output) < 1000 or "\x1b[" not in transcript:
        print(f"TUI rendered too little terminal output ({len(output)} bytes)", file=sys.stderr)
        return 1
    # The animated wordmark is written cell-by-cell with cursor and SGR sequences.
    # Inspect visible glyphs rather than raw ANSI bytes, which split adjacent letters.
    # Strip CSI and OSC terminal controls. Match real ESC bytes so ANSI styling cannot
    # remain between adjacent glyphs and invalidate visible-text assertions.
    visible = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", transcript)
    visible = re.sub(r"\x1b\].*?(?:\x07|\x1b\\)", "", visible, flags=re.DOTALL)
    if "ΔFLYXCODE" not in visible:
        print("TUI did not render the complete Delta-as-A wordmark", file=sys.stderr)
        return 1
    if "AFLYXCODE" in visible or re.search(r"Δ\s+AFLYXCODE", visible, flags=re.IGNORECASE):
        print("TUI rendered a separate A after Delta instead of Delta-as-A", file=sys.stderr)
        return 1
    if "Ask anything" not in visible or "Build" not in visible:
        print("TUI did not render the interactive workspace composer and model status", file=sys.stderr)
        return 1
    if "agents" not in visible or "ctrl+p commands" not in visible:
        print("TUI did not render the agent and command shortcut hints", file=sys.stderr)
        return 1
    if "aflyx-termux-smoke" not in visible:
        print("TUI did not render the active project directory in its footer", file=sys.stderr)
        return 1
    if "Zen" not in visible:
        print("TUI did not show the Zen provider label", file=sys.stderr)
        return 1
    if "1.0.0" not in visible:
        print("TUI did not render the AflyxCode product version", file=sys.stderr)
        return 1
    git_ready = "AFLYX_TUI_GIT_READY=1" in transcript
    if git_ready and "main" not in visible:
        print("TUI did not render the active Git branch", file=sys.stderr)
        return 1
    if not resized_tall or not resized_back:
        print("TUI did not complete both Termux keyboard viewport resizes", file=sys.stderr)
        return 1
    print(
        f"TUI_PTY_RENDER=PASS bytes={len(output)} exit={exit_code} "
        f"viewport_80x44={resized_tall} viewport_80x29={resized_back} "
        f"git_branch={'PASS' if git_ready else 'SKIPPED'} navigation_sent={sent_navigation} "
        f"interrupt_sent={sent_interrupt} cursor_query_answered={answered_cursor_position}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
