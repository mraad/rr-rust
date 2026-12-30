"""Exercise the packaged dashboard in a Unix pseudo-terminal with fake SSH."""

import fcntl
import os
from pathlib import Path
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time


def expect(fd, marker):
    deadline = time.monotonic() + 3
    output = bytearray()
    while marker not in output:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([fd], [], [], remaining)[0]:
            raise AssertionError(f"missing {marker!r} in {output!r}")
        output.extend(os.read(fd, 65536))


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    (root / "ssh").symlink_to(Path(__file__).resolve().with_name("fake-ssh.sh"))
    for command in ("cat", "sleep"):
        (root / command).symlink_to(Path("/bin") / command)
    env = dict(os.environ, HOME=directory, XDG_CONFIG_HOME=directory,
               PATH=directory, EXPECTED_INTERVAL="5", TERM="xterm-256color")
    if sys.platform.startswith("linux"):
        del env["HOME"]  # An absolute XDG_CONFIG_HOME is sufficient.
    master, slave = pty.openpty()
    try:
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 24, 80, 0, 0))
        original = termios.tcgetattr(slave)
        app = subprocess.Popen([Path(sys.argv[1]).resolve(), "--interval", "5s", "attempts"], cwd=root,
                               env=env, stdin=slave, stdout=slave)
        try:
            expect(master, b"Permission denied")
            os.write(master, b"r")
            expect(master, b"CPU")
            os.write(master, b"?")
            expect(master, b"ASCII")
            os.write(master, b"q")
            expect(master, b"\x1b[?1049l")
            assert app.wait(timeout=3) == 0
            assert termios.tcgetattr(slave) == original
        finally:
            if app.poll() is None:
                app.kill()
                app.wait()
    finally:
        os.close(master)
        os.close(slave)
