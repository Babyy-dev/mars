import contextlib
import errno
import os
import pwd
import subprocess
from unittest import mock


def passwd(name: str, uid: int, home: str, gid: int | None = None) -> pwd.struct_passwd:
    return pwd.struct_passwd((name, "x", uid, uid if gid is None else gid, "", home, "/bin/zsh"))


class Ids:
    """The process's ids as the helper's setres* calls leave them, with root's rights alone
    reaching root_only: real and saved ids stay root's, as they do in the helper."""

    def __init__(self):
        self.euid, self.egid, self.groups = 0, 0, [0]
        self.calls = []
        self.opened = []
        self.root_only = []

    def refused(self, error, path=None):
        raise PermissionError(error, os.strerror(error), path)

    def setgroups(self, groups):
        self.calls.append(("setgroups", list(groups)))
        if self.euid != 0:
            self.refused(errno.EPERM)
        self.groups = list(groups)

    def setresgid(self, r, e, s):
        self.calls.append(("setresgid", r, e, s))
        if e != -1:
            if self.euid != 0 and e not in (0, self.egid):
                self.refused(errno.EPERM)
            self.egid = e

    def setresuid(self, r, e, s):
        self.calls.append(("setresuid", r, e, s))
        if e != -1:
            if self.euid != 0 and e not in (0, self.euid):
                self.refused(errno.EPERM)
            self.euid = e

    def getgroups(self):
        return list(self.groups)

    def getgrouplist(self, name, gid):
        return [gid, 998]

    def reachable(self, path):
        if self.euid == 0:
            return True
        path = os.path.abspath(os.fspath(path))
        where = os.path.join(os.path.realpath(os.path.dirname(path)), os.path.basename(path))
        for folder in map(os.path.realpath, self.root_only):
            if where == folder or where.startswith(folder + "/"):
                return False
        return True

    @contextlib.contextmanager
    def installed(self):
        real_open = os.open

        def recording_open(path, flags, mode=0o777, **kwargs):
            self.opened.append((os.fspath(path), self.euid, self.egid, flags))
            if not self.reachable(path):
                self.refused(errno.EACCES, os.fspath(path))
            return real_open(path, flags, mode, **kwargs)

        with contextlib.ExitStack() as stack:
            for name in ("setgroups", "setresgid", "setresuid", "getgroups", "getgrouplist"):
                stack.enter_context(mock.patch.object(os, name, getattr(self, name)))
            stack.enter_context(mock.patch.object(os, "open", recording_open))
            yield self


class Process:
    """A started child that never exits by itself."""

    def __init__(self, argv):
        self.argv = argv
        self.returncode = None

    def poll(self):
        return self.returncode

    def terminate(self):
        self.returncode = -15

    kill = terminate

    def wait(self, timeout=None):
        return self.returncode


REAL_POPEN = subprocess.Popen


class Commands:
    """subprocess.run, recorded: each argv and its stdin, answered from a table (a code or
    an output may be a function of the argv); with popen, the children started, never run."""

    def __init__(self, answers=None):
        self.argvs = []
        self.inputs = []
        self.started = []
        self.answers = answers or {}

    def run(self, argv, *args, input=None, check=False, **kwargs):
        argv = [os.fspath(a) for a in argv]
        self.argvs.append(argv)
        self.inputs.append(input)
        code, out = self.answers.get(tuple(argv[:2]), (0, ""))
        if callable(code):
            code = code(argv)
        if callable(out):
            out = out(argv)
        if check and code:
            raise subprocess.CalledProcessError(code, argv)
        return subprocess.CompletedProcess(argv, code, out, "")

    def popen(self, argv, *args, **kwargs):
        argv = [os.fspath(a) for a in argv]
        self.started.append(argv)
        return Process(argv)

    def answered(self, argv, *args, **kwargs):
        """subprocess.Popen, recorded as run records it: a real child that exits at once with
        the table's code, so a caller can wait on it as on the real command."""
        code = self.run(argv).returncode
        return REAL_POPEN(["/bin/sh", "-c", f"exit {code}"], *args, **kwargs)

    def given(self, *head):
        return [stdin for argv, stdin in zip(self.argvs, self.inputs) if tuple(argv[:len(head)]) == head]

    @contextlib.contextmanager
    def installed(self, popen=False, answered=False):
        """popen: children started and never run; answered: children that exit as run says."""
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch.object(subprocess, "run", self.run))
            if popen:
                stack.enter_context(mock.patch.object(subprocess, "Popen", self.popen))
            elif answered:
                stack.enter_context(mock.patch.object(subprocess, "Popen", self.answered))
            yield self


class _RootedPath:
    def __init__(self, rooted):
        self._rooted = rooted

    def exists(self, path):
        return os.path.exists(self._rooted.at(path))

    def __getattr__(self, name):
        return getattr(os.path, name)


class RootedOs:
    """os for a helper, with every absolute path it opens or checks taken under root."""

    def __init__(self, root: str):
        self.root = root
        self.path = _RootedPath(self)
        self.fds = {}
        self.writes = []

    def at(self, path):
        path = os.fspath(path)
        if path.startswith("/"):
            return os.path.join(self.root, os.path.normpath(path).lstrip("/"))
        return path

    def open(self, path, flags, mode=0o777):
        fd = os.open(self.at(path), flags, mode)
        self.fds[fd] = os.fspath(path)
        return fd

    def write(self, fd, data):
        self.writes.append((self.fds.get(fd), bytes(data)))
        return os.write(fd, data)

    def rooted_open(self, path, *args, **kwargs):
        return open(self.at(path), *args, **kwargs)

    def __getattr__(self, name):
        return getattr(os, name)

    def put(self, path: str, text: str) -> str:
        real = self.at(path)
        os.makedirs(os.path.dirname(real), exist_ok=True)
        with open(real, "w", encoding="ascii") as f:
            f.write(text)
        return real

    def read(self, path: str) -> str:
        with open(self.at(path), encoding="ascii") as f:
            return f.read()

    @contextlib.contextmanager
    def installed(self, module):
        with mock.patch.object(module, "os", self), \
                mock.patch.object(module, "open", self.rooted_open, create=True):
            yield self
