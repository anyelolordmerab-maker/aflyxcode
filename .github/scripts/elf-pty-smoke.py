#!/usr/bin/env python3
"""Exercise the actual Android ELF through a PTY inside Termux/Bionic under QEMU."""
import argparse
import fcntl
import os
import pty
import select
import signal
import struct
import sys
import termios
import time
import re


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--image", required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--system-root", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()

    command = [
        "docker", "run", "--rm", "--privileged", "--platform", "linux/arm64", "-it",
        "-v", f"{os.path.dirname(args.binary)}:/audit:ro",
        "-v", f"{args.system_root}:/system:ro",
        "-e", "TERM=xterm-256color",
        "-e", "LD_LIBRARY_PATH=/system/lib64:/data/data/com.termux/files/usr/lib",
        args.image, "/audit/aflyx",
    ]

    pid, fd = pty.fork()
    if pid == 0:
        os.execvp(command[0], command)

    output = bytearray()
    started = time.monotonic()
    sent_quit = False
    sent_navigation = False
    resized = False
    sent_interrupt = False
    status = None
    timed_out = False

    try:
        fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
        while time.monotonic() - started < 18:
            elapsed = time.monotonic() - started
            if elapsed >= 2 and not sent_navigation:
                os.write(fd, b"\t\x1b[B")
                sent_navigation = True
            if elapsed >= 4 and not resized:
                fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 42, 140, 0, 0))
                os.kill(pid, signal.SIGWINCH)
                resized = True
            if elapsed >= 5 and not sent_quit:
                os.write(fd, b"q")
                sent_quit = True
            if elapsed >= 10 and not sent_interrupt:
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
                _, status = os.waitpid(pid, 0)
            except ChildProcessError:
                status = 0
    finally:
        try:
            os.close(fd)
        except OSError:
            pass

    text = output.decode("utf-8", errors="replace")
    exit_code = os.waitstatus_to_exitcode(status) if status is not None else -1
    with open(args.output, "w", encoding="utf-8") as handle:
        handle.write("PTY startup transcript (ANSI escapes retained):\n")
        handle.write(text)
        handle.write("\n\n")
        handle.write(f"docker_wait_status={status}\n")
        handle.write(f"docker_exit_code={exit_code}\n")
        handle.write(f"timed_out={timed_out}\n")
        handle.write(f"pty_bytes={len(output)}\n")

    if timed_out:
        print("TUI did not exit after quit and Ctrl+C; PTY smoke timed out", file=sys.stderr)
        return 1
    if exit_code not in (0, 130, 143):
        print(f"TUI exited unexpectedly with code {exit_code}", file=sys.stderr)
        return 1
    if len(output) < 100:
        print(f"TUI produced too little PTY output ({len(output)} bytes)", file=sys.stderr)
        return 1
    if "AflyxCode" not in text and "ΔflyxCode" not in text:
        print("TUI startup did not expose the AflyxCode product identity", file=sys.stderr)
        return 1
    visible_brand = re.sub(r"OpenCode\s+(Zen|Go)", "", text, flags=re.IGNORECASE)
    if re.search(r"OpenCode|\bOC\s*\|", visible_brand, flags=re.IGNORECASE):
        print("TUI startup exposed an unexpected legacy vendor title", file=sys.stderr)
        return 1
    print(
        f"TUI_PTY_STARTUP=PASS bytes={len(output)} exit={exit_code} "
        f"resized={resized} navigation_sent={sent_navigation} quit_sent={sent_quit}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
