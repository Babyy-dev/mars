import ctypes
import errno
import io
import json
import locale
import os
import shutil
import tempfile
import types
import unittest
from contextlib import contextmanager, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

import support
from fakes_hotspot_power import Commands

wifi = support.load("wifi-network")
mars_socket = support.shared()

REAL = "a0:b1:c2:d3:e4:f5"
SAVED = "[Security]\nPassphrase=secret\n\n[Settings]\nAutoConnect=true\n\n[IPv4]\nAddress=10.0.0.2\n"
NETWORKD = support.REPO / "root/etc/systemd/network"
ALICE = b"Alice Home".hex()
BOB = b"Bob's".hex()
REFUSED = "refused: not a wifi-network request"
LIBC = ctypes.CDLL(None)
LIBC.fnmatch.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int)


class WifiCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        top = Path(self.tmp.name)
        self.dir, self.networkd, self.state = top / "iwd", top / "network", top / "state"
        self.run_dir, self.lib_dir = top / "run-network", top / "lib-network"
        self.mark = top / "networkd-ours"
        self.mark.write_text("20-wlan.network\n")
        self.dir.mkdir()
        (self.networkd / "20-wlan.network.d").mkdir(parents=True)
        shutil.copy(NETWORKD / "20-wlan.network", self.networkd)
        shutil.copy(NETWORKD / "20-wlan.network.d/mars-private.conf",
                    self.networkd / "20-wlan.network.d")
        env = mock.patch.dict(os.environ, {"MARS_IWD_DIR": str(self.dir),
                                           "MARS_NETWORKD_DIR": str(self.networkd),
                                           "MARS_NETWORKD_OTHER_DIRS": f"{self.run_dir}:{self.lib_dir}",
                                           "MARS_NETWORKD_MARK": str(self.mark),
                                           "MARS_WIFI_STATE_DIR": str(self.state),
                                           "MARS_WIFI_REAL_ADDRESS": REAL})
        env.start()
        self.addCleanup(env.stop)
        self.authorized = True
        self.may_read = True
        self.while_asked = lambda: None
        self.commands = Commands({("pkcheck", "--action-id"): (self.polkit, "")})
        installed = self.commands.installed(answered=True)
        installed.__enter__()
        self.addCleanup(installed.__exit__, None, None, None)
        self.own_pidfd = os.pidfd_open(os.getpid())
        self.addCleanup(os.close, self.own_pidfd)

    def polkit(self, argv):
        if argv[2] == wifi.STATUS:
            return 0 if self.may_read else 1
        self.while_asked()
        return 0 if self.authorized else 3

    def main(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with redirect_stdout(out), redirect_stderr(err), self.assertRaises(SystemExit) as exited:
            wifi.main(list(argv))
            raise SystemExit(0)
        return exited.exception.code, out.getvalue(), err.getvalue()

    def ask(self, request: str) -> str:
        return wifi.answer(request + "\n", lambda: mars_socket.Caller(os.getpid(), os.getuid(), self.own_pidfd))

    def status(self, hex_ssid: str = ALICE, kind: str = "psk") -> dict:
        answer = self.ask(f"status {hex_ssid} {kind}")
        self.assertTrue(answer.startswith("ok {"), answer)
        return json.loads(answer[3:])

    def save(self, stem: str, kind: str = "psk", text: str = SAVED) -> Path:
        path = self.dir / f"{stem}.{kind}"
        path.write_text(text)
        return path

    def files(self):
        return sorted(p.name for p in self.dir.iterdir())

    def rendered(self, hex_ssid: str = ALICE) -> Path:
        """The network's networkd file, by the id its kept settings hold (none: a name never made)."""
        try:
            file_id = json.loads((self.state / f"{hex_ssid}.json").read_text())["id"]
        except (OSError, KeyError):
            file_id = "none"
        return self.networkd / f"10-mars-wifi-{file_id}.network"

    def ours(self):
        return sorted(p.name for p in self.networkd.glob("10-mars-wifi-*.network"))

    def asked_polkit(self):
        """The asks for a change or the password; reading is asked about at every status."""
        return [argv[2] for argv in self.commands.argvs if argv[0] == "pkcheck" and argv[2] != wifi.STATUS]

    def drop_in(self, folder: Path, name: str, text: str | bytes) -> Path:
        path = folder / "20-wlan.network.d" / name
        path.parent.mkdir(parents=True, exist_ok=True)
        (path.write_bytes if isinstance(text, bytes) else path.write_text)(text)
        return path

    def reloads(self):
        return [argv for argv in self.commands.argvs if argv[0] == "networkctl"]

    def snapshot(self):
        return {str(p): p.read_bytes() for root in (self.dir, self.networkd, self.state)
                if root.exists() for p in sorted(root.rglob("*")) if p.is_file()}


class NetworkFile(WifiCase):
    def file(self, ssid: bytes, kind: str = "psk") -> Path:
        return wifi.network_file(wifi.named(ssid.hex(), kind))

    def test_a_plain_name_is_its_file_name(self):
        self.assertEqual(self.file(b"Alice Home-5G_2"), self.dir / "Alice Home-5G_2.psk")

    def test_any_other_name_becomes_hex_and_never_a_path(self):
        for ssid, stem in ((b"../../etc/shadow", "=2e2e2f2e2e2f6574632f736861646f77"),
                           (b"a/b", "=612f62"), (b"x\ny", "=780a79"), (b"Bob's", "=426f622773"),
                           ("café".encode(), "=636166c3a9"), (b".", "=2e"), (b"-", "-"),
                           (b"a=b", "=613d62"), (b"Alice\xff", "=416c696365ff"), (b"\x00", "=00")):
            with self.subTest(ssid=ssid):
                path = self.file(ssid, "open")
                self.assertEqual(path, self.dir / f"{stem}.open")
                self.assertEqual(path.parent, self.dir)

    def test_only_iwds_three_types_and_1_to_32_bytes_of_lowercase_hex_are_taken(self):
        for kind in ("psk", "open", "8021x"):
            self.assertEqual(self.file(b"Alice", kind).name, f"Alice.{kind}")
        self.assertEqual(self.file(b"a" * 32).name, "a" * 32 + ".psk")
        for hex_ssid, kind in (("616c", "wep"), ("616c", "PSK"), ("616c", "psk/../../x"), ("616c", ""),
                               ("616c", "psk\n"), ("", "psk"), ("61" * 33, "psk"), ("ABCD", "psk"),
                               ("abc", "psk"), ("zz", "psk"), ("../..", "psk"), ("61/62", "psk"),
                               ("0x61", "psk"), ("61 ", "psk"), ("６１", "psk")):
            with self.subTest(hex=hex_ssid, kind=kind), self.assertRaises(wifi.Refused):
                wifi.named(hex_ssid, kind)


class Requests(WifiCase):
    def test_anything_but_a_whole_request_is_refused_and_nothing_is_asked_or_written(self):
        self.save("Alice Home")
        before = self.snapshot()
        requests = ["", "status", f"status {ALICE}", f"status {ALICE} psk x", f"status  {ALICE} psk",
                    f"status {ALICE}  psk", f"status\t{ALICE} psk", f" status {ALICE} psk",
                    f"STATUS {ALICE} psk", f"status {ALICE.upper()} psk", f"status {ALICE} psk\r",
                    "tidy", "tidy now", "tidy ", "check", "apply", f"address {ALICE} psk", f"address on {ALICE} psk",
                    f"address real {ALICE}", f"address real {ALICE} psk x", f"ip {ALICE} psk",
                    f"ip off {ALICE} psk", f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0",
                    f"ip auto {ALICE} psk x", f"dns {ALICE} psk", f"dns auto {ALICE} psk 1.1.1.1",
                    f"password {ALICE}", f"password {ALICE} psk x", "forget", "--help",
                    f"status {ALICE} psk\nstatus {ALICE} psk", f"status {ALICE} psk\x00",
                    f"status {ALICE} pské", f"status {'61' * 33} psk", f"address real {'61' * 33} psk",
                    "password ../../etc/shadow psk", f"status {ALICE} ../psk"]
        for request in requests:
            with self.subTest(request=request):
                self.assertEqual(self.ask(request), REFUSED)
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.snapshot(), before)

    def test_injection_in_every_argument_of_every_verb_is_refused_before_asking(self):
        self.save("Alice Home")
        before = self.snapshot()
        good = {"status": [ALICE, "psk"], "address": ["real", ALICE, "psk"],
                "ip": ["manual", ALICE, "psk", "192.168.1.50", "255.255.255.0", "192.168.1.1"],
                "dns": ["manual", ALICE, "psk", "1.1.1.1", "2606:4700:4700::1111"],
                "password": [ALICE, "psk"]}
        for verb, args in good.items():
            for at in range(len(args)):
                for bad in ("=", "[Match]", "x=y", "]", "\r", "\\n", "#", "%h", "*", "$(id)",
                            "\rDNS=6.6.6.6", "/24", "%wlan0", "..", "/etc/shadow"):
                    request = " ".join([verb, *args[:at], args[at] + bad, *args[at + 1:]])
                    with self.subTest(request=request):
                        answer = self.ask(request)
                        self.assertFalse(answer.startswith("ok"), answer)
                        self.assertNotEqual(answer, "denied")
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.snapshot(), before)

    def test_a_request_too_long_or_cut_short_is_answered_as_nothing(self):
        for sent in (b"status " + b"6" * 600 + b"\n", f"status {ALICE} psk".encode()):
            out = io.StringIO()
            with self.subTest(sent=sent[:20]), redirect_stdout(out), \
                    mock.patch.object(wifi.sys, "stdin", types.SimpleNamespace(buffer=io.BytesIO(sent))):
                wifi.main(["serve"])
                self.assertEqual(out.getvalue(), REFUSED + "\n")
        self.assertEqual(self.asked_polkit(), [])

    def test_a_caller_that_cant_be_named_is_denied(self):
        self.save("Alice Home")

        def unnamed():
            raise OSError("no SO_PEERPIDFD")
        self.assertEqual(wifi.answer(f"address real {ALICE} psk\n", unnamed), "denied")
        self.assertEqual(wifi.answer(f"password {ALICE} psk\n", unnamed), "denied")
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual((self.dir / "Alice Home.psk").read_text(), SAVED)

    def test_a_caller_that_is_gone_is_denied_without_asking(self):
        self.save("Alice Home")
        child = os.fork()
        if child == 0:
            os._exit(0)
        pidfd = os.pidfd_open(child)
        self.addCleanup(os.close, pidfd)
        os.waitpid(child, 0)
        answer = wifi.answer(f"address real {ALICE} psk\n", lambda: mars_socket.Caller(child, os.getuid(), pidfd))
        self.assertEqual(answer, "denied")
        self.assertEqual(self.asked_polkit(), [])


class Status(WifiCase):
    def test_a_saved_network_is_described_without_its_password(self):
        self.save("Alice Home")
        self.assertEqual(self.status(), {"saved": True, "private": True, "has_password": True, "managed": True,
                                         "ip": {"manual": False, "address": "", "mask": "", "router": ""},
                                         "dns": {"manual": False, "servers": [], "max": 4}})
        self.assertNotIn("secret", self.ask(f"status {ALICE} psk"))
        self.assertEqual(self.asked_polkit(), [])

    def test_reading_is_asked_about_without_a_prompt_and_a_no_is_denied(self):
        self.save("Alice Home")
        self.status()
        self.assertEqual([argv for argv in self.commands.argvs if argv[0] == "pkcheck"][0][:3],
                         ["pkcheck", "--action-id", wifi.STATUS])
        self.assertNotIn("--allow-user-interaction", self.commands.argvs[0])
        self.may_read = False
        self.assertEqual(self.ask(f"status {ALICE} psk"), "denied")
        self.assertEqual(self.ask(f"status {ALICE}x psk"), REFUSED)

    def test_a_reader_that_cant_be_named_is_denied(self):
        def unnamed():
            raise OSError("no SO_PEERPIDFD")
        self.assertEqual(wifi.answer(f"status {ALICE} psk\n", unnamed), "denied")

    def test_an_unsaved_network_reads_saved_false_and_private(self):
        state = self.status()
        self.assertEqual((state["saved"], state["private"], state["has_password"]), (False, True, False))

    def test_a_pinned_network_is_not_private(self):
        self.save("Alice Home", text=f"[Settings]\nAddressOverride={REAL}\n")
        self.assertFalse(self.status()["private"])

    def test_only_a_kept_passphrase_counts_as_a_password(self):
        for text, has in (("[Security]\nPreSharedKey=" + "ab" * 32 + "\n", False),
                          ("[Security]\nEncryptedSalt=x\nEncryptedSecurity=y\n", False),
                          ("[Settings]\nPassphrase=not-security\n", False),
                          ("[Security]\nPassphrase=\n", False),
                          ("[Security]\nPreSharedKey=" + "ab" * 32 + "\nPassphrase=secret\n", True)):
            with self.subTest(text=text):
                self.save("Alice Home", text=text)
                self.assertEqual(self.status()["has_password"], has)

    def test_an_open_or_8021x_network_has_no_password_to_show(self):
        self.save("Alice Home", "open")
        self.save("Alice Home", "8021x", "[Security]\nEAP-Method=PEAP\nEAP-Password=secret\nPassphrase=x\n")
        self.assertFalse(self.status(kind="open")["has_password"])
        self.assertFalse(self.status(kind="8021x")["has_password"])

    def test_without_root_apply_s_mark_it_isnt_managed(self):
        self.mark.unlink()
        self.assertFalse(self.status()["managed"])

    def test_kept_settings_that_dont_check_out_read_automatic(self):
        self.state.mkdir()
        for kept in ('{"ip": {"address": "10.0.0.5", "mask": "255.0.255.0", "router": "10.0.0.1"},'
                     ' "dns": ["1.1.1.1", "x\\nDNS=6.6.6.6"]}', "not json", '["a"]', '{"ip": 5, "dns": 7}'):
            with self.subTest(kept=kept):
                (self.state / f"{ALICE}.json").write_text(kept)
                state = self.status()
                self.assertFalse(state["ip"]["manual"])
                self.assertFalse(state["dns"]["manual"])
                self.assertEqual(wifi.wanted_file(ALICE, wifi.read_settings(ALICE), wifi.base_parts, True), None)


class Address(WifiCase):
    def test_real_adds_the_address_at_the_end_of_settings(self):
        path = self.save("Alice Home")
        self.assertEqual(self.ask(f"address real {ALICE} psk"), "ok")
        self.assertEqual(path.read_text(),
                         "[Security]\nPassphrase=secret\n\n[Settings]\nAutoConnect=true\n"
                         f"AddressOverride={REAL}\n\n[IPv4]\nAddress=10.0.0.2\n")
        self.assertEqual(self.asked_polkit(), [wifi.CONFIGURE])

    def test_real_adds_a_settings_section_when_there_is_none(self):
        path = self.save("=" + BOB, "open", "[IPv4]\nAddress=10.0.0.3\n")
        self.assertEqual(self.ask(f"address real {BOB} open"), "ok")
        self.assertEqual(path.read_text(), f"[IPv4]\nAddress=10.0.0.3\n\n[Settings]\nAddressOverride={REAL}\n")

    def test_private_removes_every_override_in_settings_and_nothing_else(self):
        path = self.save("Alice Home", text="[Settings]\nAddressOverride=11:11:11:11:11:11\n"
                         " AddressOverride = 22:22:22:22:22:22\nAutoConnect=false\n[Other]\nAddressOverride=keep\n")
        self.assertEqual(self.ask(f"address private {ALICE} psk"), "ok")
        self.assertEqual(path.read_text(), "[Settings]\nAutoConnect=false\n[Other]\nAddressOverride=keep\n")

    def test_what_is_already_so_answers_ok_without_asking(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"address private {ALICE} psk"), "ok")
        self.save("Alice Home", text=f"[Settings]\nAddressOverride={REAL}\n")
        self.assertEqual(self.ask(f"address real {ALICE} psk"), "ok")
        self.assertEqual(self.asked_polkit(), [])

    def test_denied_changes_nothing(self):
        path = self.save("Alice Home")
        self.authorized = False
        self.assertEqual(self.ask(f"address real {ALICE} psk"), "denied")
        self.assertEqual(path.read_text(), SAVED)

    def test_the_rewritten_file_keeps_its_mode_and_leaves_no_temp_file(self):
        path = self.save("Alice Home")
        os.chmod(path, 0o640)
        self.ask(f"address real {ALICE} psk")
        self.assertEqual(path.stat().st_mode & 0o777, 0o640)
        self.assertEqual(self.files(), ["Alice Home.psk"])

    def test_a_network_that_is_not_saved_is_refused_before_asking_and_nothing_is_made(self):
        self.save("Alice Home", "open")
        self.assertEqual(self.ask(f"address real {ALICE} psk"), wifi.NOT_SAVED)
        self.assertEqual(self.files(), ["Alice Home.open"])
        self.assertEqual(self.asked_polkit(), [])

    def test_a_folder_or_a_link_named_like_a_network_is_not_saved(self):
        (self.dir / "Alice Home.psk").mkdir()
        target = Path(self.tmp.name) / "elsewhere"
        target.write_text(SAVED)
        (self.dir / "Bob.psk").symlink_to(target)
        self.assertEqual(self.ask(f"address real {ALICE} psk"), wifi.NOT_SAVED)
        self.assertEqual(self.ask(f"address real {b'Bob'.hex()} psk"), wifi.NOT_SAVED)
        self.assertEqual(self.ask(f"password {b'Bob'.hex()} psk"), wifi.NOT_SAVED)
        self.assertEqual(target.read_text(), SAVED)
        self.assertEqual(self.asked_polkit(), [])


class Ip(WifiCase):
    def manual(self, address="192.168.1.50", mask="255.255.255.0", router="192.168.1.1", hex_ssid=ALICE):
        return self.ask(f"ip manual {hex_ssid} psk {address} {mask} {router}")

    def test_a_manual_address_is_kept_rendered_and_networkd_reloaded(self):
        self.save("Alice Home")
        self.assertEqual(self.manual(), "ok")
        self.assertEqual(self.status()["ip"], {"manual": True, "address": "192.168.1.50",
                                               "mask": "255.255.255.0", "router": "192.168.1.1"})
        text = self.rendered().read_text()
        ours = text[text.index("# this network"):]
        self.assertEqual(ours, '# this network\n[Match]\nSSID="Alice Home"\n\n'
                         "[Network]\nDHCP=ipv6\nAddress=\nGateway=\nDNS=192.168.1.1\n\n"
                         "[Address]\nAddress=192.168.1.50/24\nRouteMetric=600\n\n"
                         "[Route]\nGateway=192.168.1.1\nMetric=600\n")
        self.assertNotIn("UseDNS=no", text)
        self.assertEqual(self.reloads(), [["networkctl", "reload"]])
        self.assertEqual(self.asked_polkit(), [wifi.CONFIGURE])
        self.assertEqual(sorted(p.name for p in self.state.iterdir()), [f"{ALICE}.json"])

    def test_the_routes_take_the_metric_the_base_gives_dhcp_and_networkds_default_without(self):
        self.save("Alice Home")
        self.drop_in(self.networkd, "metric.conf", "[DHCPv4]\nRouteMetric=700\n")
        self.manual()
        self.assertIn("RouteMetric=700\n\n[Route]\nGateway=192.168.1.1\nMetric=700\n", self.rendered().read_text())
        (self.networkd / "20-wlan.network").write_text("[Match]\nName=wl*\n\n[Network]\nDHCP=yes\n")
        (self.networkd / "20-wlan.network.d/metric.conf").unlink()
        self.assertEqual(self.main("apply")[1], f"{self.rendered()}\n")
        self.assertIn("RouteMetric=1024\n\n[Route]\nGateway=192.168.1.1\nMetric=1024\n",
                      self.rendered().read_text())

    def test_with_manual_dns_the_router_isnt_a_dns_server(self):
        self.save("Alice Home")
        self.manual()
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 9.9.9.9"), "ok")
        ours = self.rendered().read_text().split("# this network")[1]
        self.assertIn("Gateway=\nDNS=\nDNS=9.9.9.9\n\n[Address]", ours)
        self.assertNotIn("DNS=192.168.1.1", ours)

    def test_a_network_forgotten_while_polkit_asks_is_left_alone(self):
        path = self.save("Alice Home")
        self.while_asked = path.unlink
        self.assertEqual(self.manual(), wifi.NOT_SAVED)
        self.assertEqual(self.ours(), [])
        self.assertFalse((self.state / f"{ALICE}.json").exists())
        self.assertEqual(self.reloads(), [])

    def test_the_kept_settings_are_roots_alone(self):
        self.save("Alice Home")
        self.state.mkdir(mode=0o755)
        self.manual()
        self.assertEqual(self.state.stat().st_mode & 0o777, 0o700)
        self.assertEqual((self.state / f"{ALICE}.json").stat().st_mode & 0o777, 0o600)

    def test_bad_addresses_are_refused_before_asking(self):
        self.save("Alice Home")
        cases = [
            (("192.168.1.256",), "The IP address isn't written like"),
            (("192.168.01.50",), "The IP address isn't written like"),
            (("192.168.1",), "The IP address isn't written like"),
            (("::1",), "The IP address isn't written like"),
            (("0.0.0.0", "255.255.255.0", "0.0.0.1"), "can't be used"),
            (("0.1.2.3", "255.255.255.0", "0.1.2.1"), "can't be used"),
            (("127.0.0.5", "255.0.0.0", "127.0.0.2"), "can't be used"),
            (("224.0.0.5", "255.255.255.0", "224.0.0.1"), "can't be used"),
            (("240.0.0.5", "255.255.255.0", "240.0.0.1"), "can't be used"),
            (("192.168.1.0",), "the subnet's own or its broadcast"),
            (("192.168.1.255",), "the subnet's own or its broadcast"),
            (("192.168.1.50", "255.0.255.0"), "subnet mask isn't one"),
            (("192.168.1.50", "0.0.0.255"), "subnet mask isn't one"),
            (("192.168.1.50", "255.255.255.254"), "subnet mask isn't one"),
            (("192.168.1.50", "255.255.255.255"), "subnet mask isn't one"),
            (("192.168.1.50", "0.0.0.0"), "subnet mask isn't one"),
            (("192.168.1.50", "255.255.255.0", "192.168.2.1"), "router isn't in that subnet"),
            (("192.168.1.50", "255.255.255.0", "10.0.0.1"), "router isn't in that subnet"),
            (("192.168.1.50", "255.255.255.0", "192.168.1.255"), "router's address is the subnet's"),
            (("192.168.1.50", "255.255.255.0", "192.168.1.0"), "router's address is the subnet's"),
            (("192.168.1.50", "255.255.255.0", "192.168.1.50"), "own address"),
            (("192.168.1.50", "255.255.255.0", "192.168.1.1.1"), "router's address isn't written like"),
        ]
        for args, reason in cases:
            with self.subTest(args=args):
                self.assertIn(reason, self.manual(*args))
        self.assertEqual(self.asked_polkit(), [])
        self.assertFalse(self.state.exists())
        self.assertEqual(self.ours(), [])

    def test_the_mask_is_kept_in_its_usual_form_and_wide_subnets_work(self):
        self.save("Alice Home")
        self.assertEqual(self.manual("10.20.30.40", "255.240.0.0", "10.16.0.1"), "ok")
        self.assertIn("Address=10.20.30.40/12\n", self.rendered().read_text())

    def test_auto_on_both_removes_the_file_and_the_kept_settings(self):
        self.save("Alice Home")
        self.manual()
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        path = self.rendered()
        self.assertEqual(self.ask(f"ip auto {ALICE} psk"), "ok")
        self.assertTrue(path.exists())
        self.assertNotIn("Address=192", path.read_text())
        self.assertEqual(self.ask(f"dns auto {ALICE} psk"), "ok")
        self.assertFalse(path.exists())
        self.assertEqual(list(self.state.iterdir()), [])
        self.assertEqual(len(self.reloads()), 4)

    def test_what_is_already_so_answers_ok_without_asking(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"ip auto {ALICE} psk"), "ok")
        self.manual()
        self.commands.argvs.clear()
        self.assertEqual(self.manual(), "ok")
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.reloads(), [])

    def test_denied_changes_nothing(self):
        self.save("Alice Home")
        self.authorized = False
        self.assertEqual(self.manual(), "denied")
        self.assertEqual(self.ours(), [])
        self.assertFalse((self.state / f"{ALICE}.json").exists())

    def test_a_network_that_is_not_saved_is_refused(self):
        self.assertEqual(self.manual(), wifi.NOT_SAVED)
        self.assertEqual(self.ask(f"ip auto {ALICE} psk"), wifi.NOT_SAVED)
        self.assertEqual(self.asked_polkit(), [])

    def test_without_root_apply_s_mark_ip_and_dns_are_refused(self):
        self.save("Alice Home")
        self.mark.unlink()
        self.assertEqual(self.manual(), wifi.NOT_MANAGED)
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), wifi.NOT_MANAGED)
        self.assertEqual(self.ask(f"ip auto {ALICE} psk"), wifi.NOT_MANAGED)
        self.assertEqual(self.asked_polkit(), [])

    def test_a_name_networkd_cant_match_exactly_is_refused(self):
        for ssid in (b"Alice\xff", b"a\nb", b"a\x00b", b"tab\there", b"\x7f", "a\u0085b".encode()):
            self.save("=" + ssid.hex())
            with self.subTest(ssid=ssid):
                self.assertEqual(self.manual(hex_ssid=ssid.hex()), wifi.NOT_TEXT)
                self.assertEqual(self.ask(f"dns manual {ssid.hex()} psk 1.1.1.1"), wifi.NOT_TEXT)
        self.assertEqual(self.asked_polkit(), [])


class Dns(WifiCase):
    def test_manual_servers_replace_the_networks_own(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1 2606:4700:4700:0:0:0:0:1111"), "ok")
        self.assertEqual(self.status()["dns"], {"manual": True, "servers": ["1.1.1.1", "2606:4700:4700::1111"], "max": 4})
        text = self.rendered().read_text()
        self.assertIn("DNS=\nDNS=1.1.1.1\nDNS=2606:4700:4700::1111\n", text)
        for section in ("DHCPv4", "DHCPv6", "IPv6AcceptRA"):
            self.assertIn(f"[{section}]\nUseDNS=no\n", text)
        self.assertNotIn("DHCP=ipv6", text)

    def test_bad_server_lists_are_refused_before_asking(self):
        self.save("Alice Home")
        for servers, reason in (("1.1.1.1 1.0.0.1 8.8.8.8 8.8.4.4 9.9.9.9", "Give 1 to 4"),
                                ("", "Give 1 to 4"), ("1.1.1.1 1.1.1.1", "listed twice"),
                                ("::1 0:0:0:0:0:0:0:1", "listed twice"),
                                ("fe80::1%wlan0", "isn't an IPv4 or IPv6"), ("1.1.1", "isn't an IPv4 or IPv6"),
                                ("01.1.1.1", "isn't an IPv4 or IPv6"), ("dns.google", "isn't an IPv4 or IPv6"),
                                ("[::1]:53", "isn't an IPv4 or IPv6"), ("1.1.1.1#one", "isn't an IPv4 or IPv6"),
                                ("1.1.1.1:53", "isn't an IPv4 or IPv6"),
                                ("0.0.0.0", "can't be a DNS server"), ("::", "can't be a DNS server"),
                                ("224.0.0.251", "can't be a DNS server"), ("ff02::fb", "can't be a DNS server")):
            with self.subTest(servers=servers):
                self.assertIn(reason, self.ask(f"dns manual {ALICE} psk {servers}".rstrip(" ")))
        self.assertEqual(self.asked_polkit(), [])
        self.assertFalse(self.state.exists())

    def test_four_servers_are_fine(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1 1.0.0.1 2606:4700:4700::1111 ::1"), "ok")
        self.assertEqual(len(self.status()["dns"]["servers"]), 4)


class Password(WifiCase):
    def test_an_admin_sees_the_passphrase_as_iwd_means_it(self):
        self.save("Alice Home", text="[Security]\nPassphrase=\\slead\\\\ing\\ttab trailing \n")
        answer = self.ask(f"password {ALICE} psk")
        self.assertEqual(json.loads(answer.removeprefix("ok ")), {"password": " lead\\ing\ttab trailing "})
        self.assertEqual(self.asked_polkit(), [wifi.PASSWORD])
        self.assertNotIn("\n", answer)

    def test_denied_answers_no_password(self):
        self.save("Alice Home")
        self.authorized = False
        self.assertEqual(self.ask(f"password {ALICE} psk"), "denied")

    def test_what_has_no_password_is_refused_before_asking(self):
        self.save("Alice Home", "open")
        self.save("Alice Home", "8021x", "[Security]\nPassphrase=x\n")
        self.save("=" + BOB, "psk", "[Security]\nPreSharedKey=" + "ab" * 32 + "\n")
        self.save("Charlie", "psk", "[Security]\nPassphrase=bad\\escape\n")
        self.assertIn("Only a network with a password", self.ask(f"password {ALICE} open"))
        self.assertIn("Only a network with a password", self.ask(f"password {ALICE} 8021x"))
        self.assertIn("isn't kept", self.ask(f"password {BOB} psk"))
        self.assertIn("isn't kept", self.ask(f"password {b'Charlie'.hex()} psk"))
        self.assertEqual(self.ask(f"password {ALICE} psk"), wifi.NOT_SAVED)
        self.assertEqual(self.asked_polkit(), [])


class Rendering(WifiCase):
    def test_the_file_carries_the_base_its_drop_ins_then_this_network(self):
        self.save("Alice Home")
        self.ask(f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0 192.168.1.1")
        self.ask(f"dns manual {ALICE} psk 9.9.9.9")
        text = self.rendered().read_text()
        base = (NETWORKD / "20-wlan.network").read_text()
        drop_in = (NETWORKD / "20-wlan.network.d/mars-private.conf").read_text()
        at_base, at_drop_in = text.index(base.rstrip("\n")), text.index(drop_in.rstrip("\n"))
        at_ours = text.index('[Match]\nSSID="Alice Home"\n')
        self.assertLess(at_base, at_drop_in)
        self.assertLess(at_drop_in, at_ours)
        self.assertIn("[Match]\nName=wl*\n", text)
        self.assertIn("DHCP=ipv6\n", text[at_ours:])
        self.assertIn("DNS=9.9.9.9\n", text[at_ours:])
        self.assertEqual(self.rendered().stat().st_mode & 0o777, 0o640)
        self.assertEqual(sorted(p.name for p in self.networkd.iterdir()),
                         [self.rendered().name, "20-wlan.network", "20-wlan.network.d"])

    def test_dhcp_keeps_what_the_base_sets_less_ipv4(self):
        for base, wanted in (("yes", "ipv6"), ("ipv4", "no"), ("ipv6", "ipv6"), ("no", "no"), ("true", "ipv6"),
                             ("Yes", "ipv6"), ("", "no")):
            with self.subTest(base=base):
                parts = [("20-wlan.network", "[Network]\nDHCP=yes\n"),
                         ("20-wlan.network.d/x.conf", f"[Network]\n DHCP = {base}\n[DHCPv4]\nDHCP=ipv4\n")]
                self.assertEqual(wifi.without_ipv4(wifi.base_value(parts, "Network", "DHCP", "no")), wanted)
        self.assertEqual(wifi.base_value([("20-wlan.network", "[Network]\nDHCP=yes\n#DHCP=no\n;DHCP=no\n"),
                                          ("20-wlan.network.d/x.conf", "[Link]\nDHCP=no\n")],
                                         "Network", "DHCP", "no"), "yes")
        self.assertEqual(wifi.base_value([("20-wlan.network", "[Match]\nName=wl*\n")], "Network", "DHCP", "no"), "no")

    def test_drop_ins_are_read_where_networkd_reads_them(self):
        self.save("Alice Home")
        self.drop_in(self.lib_dir, "50-lib.conf", "[Network]\nLibOnly=yes\n")
        self.drop_in(self.lib_dir, "mars-private.conf", "[Network]\nHidden=lib\n")
        self.drop_in(self.run_dir, "10-run.conf", "[Network]\nRunOnly=yes\n")
        self.drop_in(self.run_dir, "50-lib.conf", "[Network]\nRunWins=yes\n")
        self.drop_in(self.run_dir, "60-masked.conf", "[Network]\nMasked=no\n")
        (self.networkd / "20-wlan.network.d/60-masked.conf").symlink_to("/dev/null")
        self.drop_in(self.run_dir, "x.network", "[Network]\nNotADropIn=yes\n")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        text = self.rendered().read_text()
        for absent in ("LibOnly", "Hidden=lib", "Masked", "NotADropIn"):
            self.assertNotIn(absent, text)
        at = [text.index(said) for said in ("RunOnly=yes", "RunWins=yes", "MulticastDNS=resolve", "SSID=")]
        self.assertEqual(at, sorted(at))

    def test_a_drop_in_that_cant_be_copied_in_is_refused_and_nothing_changes(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        before = self.snapshot()
        self.commands.argvs.clear()
        for name, text, reason in (("50-loose.conf", "DNS=6.6.6.6\n[Network]\nLLMNR=no\n", "before its first [Section]"),
                                   ("50-latin1.conf", "[Network]\n# caf\xe9\n".encode("latin-1"), "isn't UTF-8 text")):
            with self.subTest(name=name):
                path = self.drop_in(self.run_dir, name, text)
                self.assertIn(reason, self.ask(f"dns manual {ALICE} psk 9.9.9.9"))
                self.assertIn(reason, self.ask(f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0 192.168.1.1"))
                code, out, err = self.main("apply")
                self.assertEqual((code, out), (1, ""))
                self.assertIn(reason, err)
                self.assertEqual(self.snapshot(), before)
                path.unlink()
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.reloads(), [])
        self.drop_in(self.networkd, "50-comments-first.conf", "# a comment\n; another\n\n[Network]\nLLMNR=no\n")
        self.assertEqual(self.main("apply")[:2], (0, f"{self.rendered()}\n"))

    def test_a_missing_base_is_refused(self):
        self.save("Alice Home")
        (self.networkd / "20-wlan.network").unlink()
        self.assertIn("20-wlan.network isn't there", self.ask(f"dns manual {ALICE} psk 1.1.1.1"))
        self.assertEqual(self.asked_polkit(), [])

    def test_apply_renders_again_when_the_base_changes(self):
        self.save("Alice Home")
        self.ask(f"dns manual {ALICE} psk 1.1.1.1")
        base = self.networkd / "20-wlan.network"
        base.write_text(base.read_text() + "\n[Network]\nIPv6PrivacyExtensions=yes\n")
        code, out, _ = self.main("apply")
        self.assertEqual((code, out), (0, f"{self.rendered()}\n"))
        self.assertIn("IPv6PrivacyExtensions=yes", self.rendered().read_text())
        (self.networkd / "20-wlan.network.d/mars-private.conf").write_text("[Network]\nLLMNR=no\n")
        self.assertEqual(self.main("apply")[1], f"{self.rendered()}\n")
        self.assertIn("LLMNR=no", self.rendered().read_text())
        self.assertEqual(self.main("apply")[1], "")
        self.assertEqual(self.reloads(), [["networkctl", "reload"]])

    def test_apply_drops_files_no_settings_claim_and_every_file_without_the_mark(self):
        self.save("Alice Home")
        self.ask(f"dns manual {ALICE} psk 1.1.1.1")
        orphan = self.networkd / "10-mars-wifi-0123456789abcdef.network"
        orphan.write_text("[Match]\n")
        stranger = self.networkd / "10-mars-wifi-zz.conf"
        stranger.write_text("x")
        self.assertEqual(self.main("apply")[1], f"{orphan}\n")
        self.assertFalse(orphan.exists())
        self.assertTrue(stranger.exists())
        self.mark.unlink()
        path = self.rendered()
        self.assertEqual(self.main("apply")[1], f"{path}\n")
        self.assertFalse(path.exists())
        self.assertTrue((self.state / f"{ALICE}.json").exists())

    def test_tidy_drops_what_unsaved_networks_left_and_keeps_the_rest(self):
        self.save("Alice Home")
        self.save("=" + BOB, "open")
        for hex_ssid, kind in ((ALICE, "psk"), (BOB, "open")):
            self.assertEqual(self.ask(f"dns manual {hex_ssid} {kind} 1.1.1.1"), "ok")
        alice = self.rendered()
        (self.dir / "Alice Home.psk").unlink()
        self.commands.argvs.clear()
        self.assertEqual(self.main("tidy")[:2], (0, ""))
        self.assertFalse(alice.exists())
        self.assertFalse((self.state / f"{ALICE}.json").exists())
        self.assertTrue(self.rendered(BOB).exists())
        self.assertTrue((self.state / f"{BOB}.json").exists())
        self.assertEqual(self.reloads(), [["networkctl", "reload"]])
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.main("tidy")[0], 0)
        self.assertEqual(len(self.reloads()), 1)

    def test_tidy_keeps_everything_while_iwds_folder_is_missing(self):
        self.save("Alice Home")
        self.ask(f"dns manual {ALICE} psk 1.1.1.1")
        shutil.rmtree(self.dir)
        self.assertEqual(self.main("tidy")[0], 0)
        self.assertTrue(self.rendered().exists())


class ReadingRefused(WifiCase):
    REQUESTS = ("status {} {}", "address private {} {}", "address real {} {}", "ip auto {} {}",
                "ip manual {} {} 192.168.1.50 255.255.255.0 192.168.1.1",
                "ip manual {} {} 10.0.0.5 255.255.255.0 10.0.0.1", "dns auto {} {}",
                "dns manual {} {} 1.1.1.1", "dns manual {} {} 9.9.9.9", "password {} {}")

    def test_every_verb_about_any_network_is_denied_and_nothing_else(self):
        self.save("Alice Home")
        self.save("=" + BOB, "open")
        self.assertEqual(self.ask(f"dns manual {BOB} open 1.1.1.1"), "ok")
        self.assertEqual(self.ask(f"ip manual {BOB} open 192.168.1.50 255.255.255.0 192.168.1.1"), "ok")
        self.save("Charlie", text=f"[Settings]\nAddressOverride={REAL}\n")
        before = self.snapshot()
        self.commands.argvs.clear()
        self.may_read = False
        networks = ((ALICE, "psk"), (BOB, "open"), (b"Charlie".hex(), "psk"), (b"Nope".hex(), "psk"),
                    (ALICE, "open"), (BOB, "psk"))
        for unmanaged in (False, True):
            if unmanaged:
                (self.networkd / "05-mine.network").write_text("[Match]\nName=wl*\n")
                before = self.snapshot()
            for hex_ssid, kind in networks:
                for request in self.REQUESTS:
                    request = request.format(hex_ssid, kind)
                    with self.subTest(request=request, unmanaged=unmanaged):
                        self.assertEqual(self.ask(request), "denied")
        self.assertEqual(self.asked_polkit(), [])
        self.assertEqual(self.reloads(), [])
        self.assertEqual(self.snapshot(), before)

    def test_reading_is_asked_first_and_without_a_prompt_for_every_verb(self):
        self.save("Alice Home")
        for request in self.REQUESTS:
            request = request.format(ALICE, "psk")
            self.commands.argvs.clear()
            with self.subTest(request=request):
                self.ask(request)
                self.assertEqual(self.commands.argvs[0][:3], ["pkcheck", "--action-id", wifi.STATUS])
                self.assertNotIn("--allow-user-interaction", self.commands.argvs[0])

    def test_a_reader_still_gets_already_so_without_the_change_asked_about(self):
        self.save("Alice Home")
        for request in (f"address private {ALICE} psk", f"ip auto {ALICE} psk", f"dns auto {ALICE} psk"):
            with self.subTest(request=request):
                self.assertEqual(self.ask(request), "ok")
        self.assertEqual(self.asked_polkit(), [])


class Saved(WifiCase):
    def test_a_file_that_cant_be_read_is_neither_saved_nor_unsaved(self):
        path = self.save("Alice Home")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        rendered = self.rendered()
        os.chmod(path, 0)
        self.addCleanup(os.chmod, path, 0o600)
        for request in (f"address real {ALICE} psk", f"ip auto {ALICE} psk", f"password {ALICE} psk",
                        f"status {ALICE} psk"):
            with self.subTest(request=request):
                self.assertEqual(self.ask(request), "That couldn't be done: Permission denied.")
        self.assertEqual(self.main("tidy")[:2], (0, ""))
        self.assertEqual(self.main("apply")[:2], (0, ""))
        self.assertTrue(rendered.exists())
        self.assertTrue((self.state / f"{ALICE}.json").exists())
        self.assertEqual(self.reloads(), [["networkctl", "reload"]])

    def test_a_fifo_named_like_a_network_is_not_saved_and_not_opened(self):
        os.mkfifo(self.dir / "Alice Home.psk")
        self.assertEqual(self.ask(f"address real {ALICE} psk"), wifi.NOT_SAVED)
        self.assertFalse(self.status()["saved"])

    def test_apply_drops_what_a_forgotten_network_left(self):
        self.save("Alice Home")
        self.save("=" + BOB, "open")
        for hex_ssid, kind in ((ALICE, "psk"), (BOB, "open")):
            self.assertEqual(self.ask(f"dns manual {hex_ssid} {kind} 1.1.1.1"), "ok")
        alice, bob = self.rendered(), self.rendered(BOB)
        (self.dir / "Alice Home.psk").unlink()
        self.assertEqual(self.main("apply")[:2], (0, f"{alice}\n"))
        self.assertFalse(alice.exists())
        self.assertFalse((self.state / f"{ALICE}.json").exists())
        self.assertTrue(bob.exists())
        self.assertEqual(self.main("apply")[:2], (0, ""))

    def test_the_tidy_unit_has_no_start_limit_to_stop_its_path_unit(self):
        unit = (support.REPO / "root/etc/systemd/system/mars-wifi-network-tidy.service").read_text()
        head = unit[:unit.index("[Service]")]
        self.assertIn("\nStartLimitIntervalSec=0\n", head)


class FileOrder(WifiCase):
    def failing_put(self):
        real = wifi.written_atomically

        def written(path, *args, **kwargs):
            if path.name.startswith("10-mars-wifi-"):
                raise OSError(errno.ENOSPC, "No space left on device")
            return real(path, *args, **kwargs)
        return mock.patch.object(wifi, "written_atomically", written)

    def test_a_file_that_couldnt_be_made_is_made_when_asked_again(self):
        self.save("Alice Home")
        with self.failing_put():
            self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"),
                             "That couldn't be done: No space left on device.")
        self.assertEqual(self.ours(), [])
        self.assertTrue(self.status()["dns"]["manual"])
        self.commands.argvs.clear()
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        self.assertIn("DNS=1.1.1.1\n", self.rendered().read_text())
        self.assertEqual(self.asked_polkit(), [wifi.CONFIGURE])
        self.assertEqual(self.reloads(), [["networkctl", "reload"]])
        self.commands.argvs.clear()
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        self.assertEqual(self.asked_polkit(), [])

    def test_apply_makes_a_file_that_couldnt_be_made(self):
        self.save("Alice Home")
        with self.failing_put():
            self.ask(f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0 192.168.1.1")
        self.assertEqual(self.main("apply")[:2], (0, f"{self.rendered()}\n"))
        self.assertIn("Address=192.168.1.50/24", self.rendered().read_text())

    def test_a_file_that_couldnt_be_removed_stays_claimed(self):
        self.save("Alice Home")
        self.ask(f"dns manual {ALICE} psk 1.1.1.1")
        path = self.rendered()
        with mock.patch.object(Path, "unlink", side_effect=OSError(errno.EIO, "Input/output error")):
            self.assertEqual(self.ask(f"dns auto {ALICE} psk"), "That couldn't be done: Input/output error.")
        self.assertTrue(path.exists())
        self.assertEqual(self.rendered(), path)
        self.assertEqual(self.ask(f"dns auto {ALICE} psk"), "ok")
        self.assertFalse(path.exists())
        self.assertFalse((self.state / f"{ALICE}.json").exists())


class FileNames(WifiCase):
    def test_the_files_name_says_nothing_of_the_network_and_stays_the_same(self):
        self.save("Alice Home")
        self.save("=" + BOB, "open")
        self.assertEqual(self.ask(f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0 192.168.1.1"), "ok")
        names = self.ours()
        self.assertEqual(len(names), 1)
        self.assertRegex(names[0], r"^10-mars-wifi-[0-9a-f]{16}\.network$")
        self.assertNotIn(ALICE, names[0])
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        self.assertEqual(self.ours(), names)
        self.assertEqual(self.ask(f"dns manual {BOB} open 1.1.1.1"), "ok")
        self.assertEqual(len(self.ours()), 2)
        self.assertNotEqual(self.rendered(BOB), self.rendered())
        self.assertNotIn(BOB, self.rendered(BOB).name)

    def test_apply_makes_a_file_of_the_old_naming_again_under_an_id(self):
        self.save("Alice Home")
        self.state.mkdir()
        (self.state / f"{ALICE}.json").write_text('{"ip": null, "dns": ["1.1.1.1"]}\n')
        old = self.networkd / f"10-mars-wifi-{ALICE}.network"
        old.write_text("[Match]\nSSID=\"Alice Home\"\n")
        self.assertTrue(self.status()["managed"])
        code, out, _ = self.main("apply")
        self.assertEqual((code, out), (0, f"{self.rendered()}\n{old}\n"))
        self.assertFalse(old.exists())
        self.assertIn("DNS=1.1.1.1\n", self.rendered().read_text())
        self.assertEqual(self.ours(), [self.rendered().name])
        self.assertEqual(self.main("apply")[1], "")


class Managed(WifiCase):
    def test_a_network_file_of_someone_elses_makes_it_unmanaged_at_once(self):
        self.save("Alice Home")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), "ok")
        path = self.rendered()
        mine = self.networkd / "05-mine.network"
        mine.write_text("[Match]\nName=wl*\n")
        self.assertFalse(self.status()["managed"])
        for request in (f"ip manual {ALICE} psk 192.168.1.50 255.255.255.0 192.168.1.1",
                        f"dns manual {ALICE} psk 9.9.9.9", f"dns auto {ALICE} psk", f"ip auto {ALICE} psk"):
            with self.subTest(request=request):
                self.assertEqual(self.ask(request), wifi.NOT_MANAGED)
        self.assertEqual(self.main("apply")[:2], (0, f"{path}\n"))
        self.assertFalse(path.exists())
        self.assertTrue((self.state / f"{ALICE}.json").exists())
        mine.unlink()
        self.assertEqual(self.main("apply")[:2], (0, f"{path}\n"))
        self.assertTrue(path.exists())

    def test_a_network_file_added_while_polkit_asks_is_refused_and_nothing_is_kept(self):
        self.save("Alice Home")
        self.while_asked = lambda: (self.networkd / "05-mine.network").write_text("[Match]\n")
        self.assertEqual(self.ask(f"dns manual {ALICE} psk 1.1.1.1"), wifi.NOT_MANAGED)
        self.assertFalse(self.state.joinpath(f"{ALICE}.json").exists())
        self.assertEqual(self.ours(), [])
        self.assertEqual(self.reloads(), [])

    def test_only_what_networkd_would_read_counts(self):
        (self.networkd / ".hidden.network").write_text("[Match]\n")
        (self.networkd / "notes.txt").write_text("x\n")
        (self.networkd / "gone.network").symlink_to(self.networkd / "missing")
        (self.networkd / "10-mars-wifi-0123456789abcdef.network").write_text("[Match]\n")
        self.assertTrue(self.status()["managed"])
        for name in ("10-mars-wifi-zz.network", "20-ethernet.network", "masked.network"):
            path = self.networkd / name
            (path.symlink_to("/dev/null") if name == "masked.network" else path.write_text("[Match]\n"))
            with self.subTest(name=name):
                self.assertFalse(self.status()["managed"])
            path.unlink()

    def test_a_mark_that_names_nothing_or_isnt_a_list_of_names_is_unmanaged(self):
        for kept in ("", "\n", "20-wlan.network ../x.network\n", "20-wlan.network\n.x.network\n",
                     "20-wlan.network\nfoo\n", "20-wlan.network\n/etc/x.network\n", "caf\xe9.network\n"):
            with self.subTest(kept=kept):
                self.mark.write_bytes(kept.encode("latin-1"))
                self.assertFalse(self.status()["managed"])
        self.mark.write_text("20-ethernet.network\n20-wlan.network\n20-wwan.network\n")
        self.assertTrue(self.status()["managed"])


def systemd_words(value: str, escaping: bool = False) -> list[str]:
    """extract_first_word(EXTRACT_UNQUOTE|EXTRACT_RETAIN_ESCAPE), as config_parse_match_strv
    reads SSID=: quotes open and close, and a backslash is an ordinary character (systemd 262's
    libsystemd-shared does so: SystemdWords below). With escaping, the other reading: a
    backslash is kept and the character after it taken as it is, a quote or a blank too, and
    one at the very end is an error. The helper's values must read the same either way."""
    words, word, quote, started = [], [], "", False
    chars = iter(value)
    for char in chars:
        if escaping and char == "\\":
            after = next(chars, None)
            assert after is not None, value
            word += [char, after]
            started = True
        elif quote:
            if char == quote:
                quote = ""
            else:
                word.append(char)
        elif char in "'\"":
            quote, started = char, True
        elif char in " \t\n\r":
            if started:
                words.append("".join(word))
            word, started = [], False
        else:
            word.append(char)
            started = True
    assert not quote, value
    if started:
        words.append("".join(word))
    return words


def libsystemd_words():
    """systemd's own extract_first_word with UNQUOTE|RETAIN_ESCAPE, or None without the library.
    The flags' values are systemd 262's (extract-word.h: 1 << 5, 1 << 7)."""
    found = sorted(Path("/usr/lib/systemd").glob("libsystemd-shared-*.so"))
    if not found:
        return None
    try:
        extract = ctypes.CDLL(str(found[-1])).extract_first_word
    except (OSError, AttributeError):
        return None
    extract.argtypes = (ctypes.POINTER(ctypes.c_char_p), ctypes.POINTER(ctypes.c_void_p), ctypes.c_char_p,
                        ctypes.c_int)
    extract.restype = ctypes.c_int
    libc = ctypes.CDLL(None)
    libc.free.argtypes = (ctypes.c_void_p,)

    def words(value: str) -> list[str] | None:
        kept = ctypes.create_string_buffer(value.encode())
        at = ctypes.c_char_p(ctypes.addressof(kept))
        out = []
        while True:
            word = ctypes.c_void_p()
            said = extract(ctypes.byref(at), ctypes.byref(word), None, (1 << 5) | (1 << 7))
            if said < 0:
                return None
            if said == 0:
                return out
            out.append(ctypes.string_at(word.value).decode())
            libc.free(word)
    return words


@contextmanager
def ctype_locale(name: str):
    before = locale.setlocale(locale.LC_CTYPE)
    try:
        locale.setlocale(locale.LC_CTYPE, name)
    except locale.Error:
        yield False
        return
    try:
        yield True
    finally:
        locale.setlocale(locale.LC_CTYPE, before)


class SsidMatch(unittest.TestCase):
    NAMES = ["Alice Home", "*", "?", "[abc]", "[!x]", "a\\b", "\\", "end\\", "\\\\", 'a\\"', "a\\'", "a\\ b",
             "!guest", "!", '"quoted"', "it's",
             "a\"b'c", " leading", "trailing ", "café ☕", "a*b?c[d]e\\f!g\"h'i", "#hash", ";semi",
             "x=y", "%h", "${HOME}", "'", '"', "''\"\"", "a  b", "日本語のネットワーク"]

    def matches(self, pattern: str, ssid: str) -> bool:
        return LIBC.fnmatch(pattern.encode(), ssid.encode(), 0) == 0

    def test_each_name_matches_itself_and_nothing_near_it(self):
        tried = 0
        for name in ("C", "C.UTF-8"):
            with ctype_locale(name) as switched:
                if not switched:
                    continue
                tried += 1
                for ssid in self.NAMES:
                    with self.subTest(locale=name, ssid=ssid):
                        value = wifi.ssid_match(ssid)
                        self.assertFalse(value.startswith("!"))
                        words = systemd_words(value)
                        self.assertEqual(systemd_words(value, escaping=True), words)
                        self.assertEqual(len(words), 1)
                        self.assertFalse(words[0].startswith("!"))
                        self.assertTrue(self.matches(words[0], ssid))
                        for near in (ssid + "x", "x" + ssid, ssid[:-1], "x" + ssid[1:], ssid.upper() + "Q",
                                     "a", "abc", "b", "x", "Alice  Home"):
                            if near != ssid:
                                self.assertFalse(self.matches(words[0], near), near)
        self.assertGreater(tried, 0)

    def test_the_model_reads_as_systemd_does(self):
        words = libsystemd_words()
        if words is None:
            self.skipTest("no libsystemd-shared here")
        for value in ['"a b" c\\d', '"a\\\\"', '"\\*x"', 'x\\ y', '"a\\"', "'it''s'"]:
            with self.subTest(value=value):
                self.assertEqual(words(value), systemd_words(value))
        for ssid in self.NAMES:
            value = wifi.ssid_match(ssid)
            with self.subTest(ssid=ssid):
                self.assertEqual(words(value), systemd_words(value))

    def test_the_value_stays_on_one_line_and_ends_with_its_closing_quote(self):
        for ssid in self.NAMES:
            value = wifi.ssid_match(ssid)
            self.assertNotIn("\n", value)
            self.assertIn(value[-1], "\"'")


class KeepSaved(WifiCase):
    def test_every_saved_network_without_an_override_is_pinned(self):
        self.save("Alice")
        self.save("Bob", "open", "")
        pinned = "[Settings]\nAddressOverride=11:11:11:11:11:11\n"
        self.save("Charlie", "8021x", pinned)
        (self.dir / "notes.txt").write_text("x\n")
        self.assertEqual(self.main("keep-saved")[0], 0)
        self.assertIn(f"AddressOverride={REAL}", (self.dir / "Alice.psk").read_text())
        self.assertEqual((self.dir / "Bob.open").read_text(), f"[Settings]\nAddressOverride={REAL}\n")
        self.assertEqual((self.dir / "Charlie.8021x").read_text(), pinned)
        self.assertEqual((self.dir / "notes.txt").read_text(), "x\n")

    def test_without_the_iwd_folder_nothing_happens(self):
        os.environ["MARS_IWD_DIR"] = str(self.dir / "missing")
        self.assertEqual(self.main("keep-saved")[0], 0)
        self.assertFalse((self.dir / "missing").exists())

    def test_anything_but_the_modes_prints_usage_and_changes_nothing(self):
        self.save("Alice")
        for argv in ((), ("keep-saved", "x"), ("real", "Alice", "psk"), ("private", "Alice", "psk"),
                     ("apply", "x"), ("serve", "x"), ("tidy", "x"), ("check",), ("CHECK",)):
            with self.subTest(argv=argv):
                code, _, err = self.main(*argv)
                self.assertEqual(code, 2)
                self.assertIn("wifi-network keep-saved", err)
        self.assertEqual((self.dir / "Alice.psk").read_text(), SAVED)


class AsRoot(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        top = Path(self.tmp.name)
        self.root = top / "root"
        self.iwd = self.root / "var/lib/iwd"
        self.iwd.mkdir(parents=True)
        self.networkd = self.root / "etc/systemd/network"
        self.networkd.mkdir(parents=True)
        shutil.copy(NETWORKD / "20-wlan.network", self.networkd)
        (self.root / "var/lib/mars").mkdir(parents=True)
        (self.root / "var/lib/mars/networkd-ours").write_text("20-wlan.network\n")
        self.decoy = top / "decoy"
        self.decoy.mkdir()
        self.chowned = []

        def chown(path, uid, gid):
            self.chowned.append((Path(path).parent, uid, gid))

        self.own_pidfd = os.pidfd_open(os.getpid())
        self.addCleanup(os.close, self.own_pidfd)
        installed = Commands().installed(answered=True)
        installed.__enter__()
        self.addCleanup(installed.__exit__, None, None, None)
        for patcher in (mock.patch.dict(os.environ, {"MARS_IWD_DIR": str(self.decoy),
                                                     "MARS_NETWORKD_DIR": str(self.decoy),
                                                     "MARS_NETWORKD_OTHER_DIRS": str(self.decoy),
                                                     "MARS_NETWORKD_MARK": str(self.decoy / "mark"),
                                                     "MARS_WIFI_STATE_DIR": str(self.decoy),
                                                     "MARS_WIFI_REAL_ADDRESS": "00:00:5e:00:53:01"}),
                        mock.patch.object(wifi.os, "geteuid", lambda: 0),
                        mock.patch.object(wifi.os, "chown", chown),
                        mock.patch.object(wifi.grp, "getgrnam",
                                          lambda name: types.SimpleNamespace(gr_gid=190 if name == "systemd-network" else 1)),
                        mock.patch.object(wifi, "Path",
                                          lambda p: self.root / p.lstrip("/") if p.startswith("/") else Path(p))):
            patcher.start()
            self.addCleanup(patcher.stop)

    def card(self, phy, address):
        folder = self.root / "sys/class/ieee80211" / phy
        folder.mkdir(parents=True)
        (folder / "macaddress").write_text(address)

    def ask(self, request):
        return wifi.answer(request + "\n", lambda: mars_socket.Caller(os.getpid(), os.getuid(), self.own_pidfd))

    def test_root_ignores_the_test_folders_and_address_in_its_environment(self):
        self.card("phy0", REAL.upper() + "\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        (self.decoy / "Alice.psk").write_text(SAVED)
        self.assertEqual(wifi.networks_dir(), self.iwd)
        self.assertEqual(wifi.networkd_dir(), self.networkd)
        self.assertEqual(wifi.state_dir(), self.root / "var/lib/mars/wifi-network")
        self.assertEqual(self.ask(f"address real {b'Alice'.hex()} psk"), "ok")
        self.assertEqual(self.ask(f"status {b'Alice'.hex()} psk")[:3], "ok ")
        self.assertTrue(json.loads(self.ask(f"status {b'Alice'.hex()} psk")[3:])["managed"])
        (self.root / "run/systemd/network/20-wlan.network.d").mkdir(parents=True)
        (self.root / "run/systemd/network/20-wlan.network.d/run.conf").write_text("[Network]\nFromRun=yes\n")
        self.assertEqual(self.ask(f"dns manual {b'Alice'.hex()} psk 1.1.1.1"), "ok")
        self.assertIn(f"AddressOverride={REAL}\n", (self.iwd / "Alice.psk").read_text())
        kept = self.root / f"var/lib/mars/wifi-network/{b'Alice'.hex()}.json"
        rendered = self.networkd / f"10-mars-wifi-{json.loads(kept.read_text())['id']}.network"
        self.assertIn("FromRun=yes", rendered.read_text())
        self.assertEqual(rendered.stat().st_mode & 0o777, 0o640)
        self.assertIn((self.networkd, 0, 190), self.chowned)
        self.assertEqual(sorted(p.name for p in self.decoy.iterdir()), ["Alice.psk"])
        self.assertEqual((self.decoy / "Alice.psk").read_text(), SAVED)

    def test_only_a_well_formed_card_address_is_used(self):
        self.card("phy0", "00:11:22:33:44:55\n[Security]\nPassphrase=x\n")
        self.card("phy1", "not-an-address\n")
        self.card("phy2", REAL + "\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        self.assertEqual(self.ask(f"address real {b'Alice'.hex()} psk"), "ok")
        text = (self.iwd / "Alice.psk").read_text()
        self.assertIn(f"AddressOverride={REAL}\n", text)
        self.assertEqual(text.count("AddressOverride"), 1)
        self.assertNotIn("Passphrase=x", text)

    def test_without_a_card_address_nothing_is_written(self):
        self.card("phy0", "garbage\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        self.assertEqual(self.ask(f"address real {b'Alice'.hex()} psk"), "No Wi-Fi card was found.")
        self.assertEqual((self.iwd / "Alice.psk").read_text(), SAVED)
        err = io.StringIO()
        with redirect_stderr(err), self.assertRaises(SystemExit) as exited:
            wifi.main(["keep-saved"])
        self.assertEqual((exited.exception.code, err.getvalue()), (1, "wifi-network: no Wi-Fi card\n"))

    def test_the_rewritten_file_keeps_its_owner(self):
        self.card("phy0", REAL + "\n")
        path = self.iwd / "Alice.psk"
        path.write_text(SAVED)
        before = path.stat()
        self.assertEqual(self.ask(f"address real {b'Alice'.hex()} psk"), "ok")
        self.assertEqual(self.chowned, [(self.iwd, before.st_uid, before.st_gid)])
        self.assertEqual(sorted(p.name for p in self.iwd.iterdir()), ["Alice.psk"])


if __name__ == "__main__":
    unittest.main()
