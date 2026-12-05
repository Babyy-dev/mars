#!/usr/bin/env python3
import contextlib
import importlib.machinery
import importlib.util
import io
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HELPER = Path(__file__).resolve().parents[3] / "root" / "etc" / "mars" / "vpn-helper"
CONFIG = """[Interface]
PrivateKey = x
Address = {address}
[Peer]
PublicKey = y
AllowedIPs = {allowed}
Endpoint = {endpoint}
"""
GOOD = {"address": "10.64.0.2/32, fd00::2/128", "allowed": "0.0.0.0/0, ::/0", "endpoint": "192.0.2.1:51820"}

ACCEPTED = [
    {},
    {"endpoint": "[2001:db8::1]:51820"},
    {"endpoint": "[::ffff:192.0.2.1]:51820"},
    {"endpoint": "engage.cloudflareclient.com:2408"},
    {"address": "10.64.0.2"},
    {"allowed": "10.0.0.1/24"},
]
REFUSED = [
    {"endpoint": "[::/0]:51820"},
    {"endpoint": "::/0:51820"},
    {"endpoint": "[fe80::1%eth0]:51820"},
    {"endpoint": "010.0.0.1:51820"},
    {"endpoint": "1.2.3:51820"},
    {"endpoint": "192.0.2.1:0"},
    {"endpoint": "192.0.2.1:65536"},
    {"endpoint": "192.0.2.1:051820"},
    {"endpoint": "192.0.2.1"},
    {"endpoint": "a b:1"},
    {"address": "evil"},
    {"address": "fe80::2%eth0/64"},
    {"address": "10.64.0.2/255.255.255.0"},
    {"allowed": "0.0.0.0/0;x"},
    {"allowed": "10.0.0.0/255.0.0.0"},
    {"allowed": "fe80::%eth0/64"},
]
RULES = [
    (["192.0.2.1:51820"], ["ip 192.0.2.1 51820"]),
    (["[2001:db8::1]:51820"], ["ip6 2001:0db8:0000:0000:0000:0000:0000:0001 51820"]),
    (["[::ffff:192.0.2.1]:51820"], ["ip6 0000:0000:0000:0000:0000:ffff:c000:0201 51820"]),
    (["192.0.2.1:051820", "[::/0]:51820", "010.0.0.1:51820", "[fe80::1%eth0]:1"], []),
    (["192.0.2.1:51820", "192.0.2.1:51820"], ["ip 192.0.2.1 51820"]),
]


def loaded():
    loader = importlib.machinery.SourceFileLoader("vpn_helper", str(HELPER))
    module = importlib.util.module_from_spec(importlib.util.spec_from_loader("vpn_helper", loader))
    loader.exec_module(module)
    return module


def parses(helper, overrides):
    try:
        helper.parse(CONFIG.format(**{**GOOD, **overrides}))
        return True
    except ValueError:
        return False


def configs_read(helper, names, sent):
    stdin = sys.stdin
    sys.stdin = io.TextIOWrapper(io.BytesIO(sent))
    try:
        return helper.read_configs(names)
    except SystemExit:
        return None
    finally:
        sys.stdin = stdin


def failures(helper):
    for overrides in ACCEPTED:
        if not parses(helper, overrides):
            yield f"refused {overrides}"
    for overrides in REFUSED:
        if parses(helper, overrides):
            yield f"accepted {overrides}"
    for endpoints, want in RULES:
        if (got := helper.handshake_rules(endpoints)) != want:
            yield f"rules for {endpoints}: {got}, not {want}"
    if "ip 127.0.0.1 51820" not in helper.handshake_rules(["localhost:51820"]):
        yield "localhost didn't resolve to 127.0.0.1"
    if configs_read(helper, ["a", "b"], b"one\0two") != ["one", "two"]:
        yield "two configs on stdin weren't read as two"
    if configs_read(helper, ["a"], b"one\0two") is not None:
        yield "more configs than names was accepted"
    if configs_read(helper, ["a"], b"x" * (helper.CONFIG_LIMIT + 1)) is not None:
        yield "a config over the limit was accepted"


def main():
    helper = loaded()
    with contextlib.redirect_stderr(io.StringIO()):
        found = list(failures(helper))
    for failure in found:
        print(f"vpn-helper: {failure}", file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
