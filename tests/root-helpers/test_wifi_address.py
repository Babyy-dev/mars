import io
import os
import tempfile
import unittest
from contextlib import redirect_stderr
from pathlib import Path
from unittest import mock

import support

wifi = support.load("wifi-address")

REAL = "a0:b1:c2:d3:e4:f5"
SAVED = "[Security]\nPassphrase=secret\n\n[Settings]\nAutoConnect=true\n\n[IPv4]\nAddress=10.0.0.2\n"


class WifiCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        env = mock.patch.dict(os.environ, {"MARS_IWD_DIR": str(self.dir), "MARS_WIFI_REAL_ADDRESS": REAL})
        env.start()
        self.addCleanup(env.stop)

    def main(self, *argv):
        err = io.StringIO()
        with redirect_stderr(err), self.assertRaises(SystemExit) as exited:
            wifi.main(list(argv))
            raise SystemExit(0)
        return exited.exception.code, err.getvalue()

    def files(self):
        return sorted(p.name for p in self.dir.iterdir())


class NetworkFile(WifiCase):
    def test_a_plain_name_is_its_file_name(self):
        self.assertEqual(wifi.network_file("Alice Home-5G_2", "psk"), self.dir / "Alice Home-5G_2.psk")

    def test_any_other_name_becomes_hex_and_never_a_path(self):
        for ssid, stem in (("../../etc/shadow", "=2e2e2f2e2e2f6574632f736861646f77"),
                           ("a/b", "=612f62"), ("x\ny", "=780a79"), ("Bob's", "=426f622773"),
                           ("café", "=636166c3a9"), (".", "=2e"), ("-", "-"), ("a=b", "=613d62")):
            with self.subTest(ssid=ssid):
                path = wifi.network_file(ssid, "open")
                self.assertEqual(path, self.dir / f"{stem}.open")
                self.assertEqual(path.parent, self.dir)

    def test_a_name_of_raw_bytes_from_the_command_line_becomes_hex(self):
        self.assertEqual(wifi.network_file(os.fsdecode(b"Alice\xff"), "psk"), self.dir / "=416c696365ff.psk")

    def test_only_iwds_three_types_are_taken(self):
        for kind in ("psk", "open", "8021x"):
            self.assertEqual(wifi.network_file("Alice", kind).name, f"Alice.{kind}")
        for kind in ("wep", "PSK", "psk/../../x", "", "psk\n"):
            with self.subTest(kind=kind), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as exited:
                wifi.network_file("Alice", kind)
            self.assertEqual(exited.exception.code, 1)

    def test_names_are_1_to_32_bytes(self):
        self.assertEqual(wifi.network_file("a" * 32, "psk").name, "a" * 32 + ".psk")
        for ssid in ("", "a" * 33, "é" * 17):
            with self.subTest(ssid=ssid), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as exited:
                wifi.network_file(ssid, "psk")
            self.assertEqual(exited.exception.code, 1)


class Override(WifiCase):
    def test_real_adds_the_address_at_the_end_of_settings(self):
        (self.dir / "Alice.psk").write_text(SAVED)
        self.assertEqual(self.main("real", "Alice", "psk")[0], 0)
        self.assertEqual((self.dir / "Alice.psk").read_text(),
                         "[Security]\nPassphrase=secret\n\n[Settings]\nAutoConnect=true\n"
                         f"AddressOverride={REAL}\n\n[IPv4]\nAddress=10.0.0.2\n")

    def test_real_adds_a_settings_section_when_there_is_none(self):
        (self.dir / "Bob.open").write_text("[IPv4]\nAddress=10.0.0.3\n")
        self.assertEqual(self.main("real", "Bob", "open")[0], 0)
        self.assertEqual((self.dir / "Bob.open").read_text(),
                         f"[IPv4]\nAddress=10.0.0.3\n\n[Settings]\nAddressOverride={REAL}\n")

    def test_private_removes_every_override_in_settings_and_nothing_else(self):
        (self.dir / "Alice.psk").write_text(
            "[Settings]\nAddressOverride=11:11:11:11:11:11\n AddressOverride = 22:22:22:22:22:22\n"
            "AutoConnect=false\n[Other]\nAddressOverride=keep\n")
        self.assertEqual(self.main("private", "Alice", "psk")[0], 0)
        self.assertEqual((self.dir / "Alice.psk").read_text(),
                         "[Settings]\nAutoConnect=false\n[Other]\nAddressOverride=keep\n")

    def test_real_replaces_an_older_override_with_one_line(self):
        (self.dir / "Alice.psk").write_text("[Settings]\nAddressOverride=11:11:11:11:11:11\n")
        self.main("real", "Alice", "psk")
        self.assertEqual((self.dir / "Alice.psk").read_text(), f"[Settings]\nAddressOverride={REAL}\n")

    def test_the_rewritten_file_keeps_its_mode_and_leaves_no_temp_file(self):
        path = self.dir / "Alice.psk"
        path.write_text(SAVED)
        os.chmod(path, 0o640)
        self.main("real", "Alice", "psk")
        self.assertEqual(path.stat().st_mode & 0o777, 0o640)
        self.assertEqual(self.files(), ["Alice.psk"])

    def test_a_network_that_is_not_saved_is_refused_and_nothing_is_made(self):
        code, err = self.main("real", "Charlie", "psk")
        self.assertEqual(code, 1)
        self.assertIn("isn't a saved network", err)
        self.assertEqual(self.files(), [])

    def test_a_hex_named_network_is_found_by_its_hex_file(self):
        (self.dir / "=426f622773.psk").write_text(SAVED)
        self.assertEqual(self.main("real", "Bob's", "psk")[0], 0)
        self.assertIn(f"AddressOverride={REAL}", (self.dir / "=426f622773.psk").read_text())

    def test_a_folder_named_like_a_network_is_refused(self):
        (self.dir / "Alice.psk").mkdir()
        self.assertEqual(self.main("real", "Alice", "psk")[0], 1)


class Arguments(WifiCase):
    def test_anything_but_the_three_forms_prints_usage_and_changes_nothing(self):
        (self.dir / "Alice.psk").write_text(SAVED)
        for argv in ((), ("keep-saved", "x"), ("real", "Alice"), ("real", "Alice", "psk", "x"),
                     ("forget", "Alice", "psk"), ("--real", "Alice", "psk"), ("REAL", "Alice", "psk")):
            with self.subTest(argv=argv):
                code, err = self.main(*argv)
                self.assertEqual(code, 2)
                self.assertIn("wifi-address keep-saved", err)
        self.assertEqual((self.dir / "Alice.psk").read_text(), SAVED)


class KeepSaved(WifiCase):
    def test_every_saved_network_without_an_override_is_pinned(self):
        (self.dir / "Alice.psk").write_text(SAVED)
        (self.dir / "Bob.open").write_text("")
        pinned = "[Settings]\nAddressOverride=11:11:11:11:11:11\n"
        (self.dir / "Charlie.8021x").write_text(pinned)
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


class AsRoot(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        top = Path(self.tmp.name)
        self.root = top / "root"
        self.iwd = self.root / "var/lib/iwd"
        self.iwd.mkdir(parents=True)
        self.decoy = top / "decoy"
        self.decoy.mkdir()
        self.chowned = []
        real_chown = os.chown

        def chown(path, uid, gid):
            self.chowned.append((Path(path).parent, uid, gid))
            real_chown(path, uid, gid)

        for patcher in (mock.patch.dict(os.environ, {"MARS_IWD_DIR": str(self.decoy),
                                                     "MARS_WIFI_REAL_ADDRESS": "00:00:5e:00:53:01"}),
                        mock.patch.object(wifi.os, "geteuid", lambda: 0),
                        mock.patch.object(wifi.os, "chown", chown),
                        mock.patch.object(wifi, "Path",
                                          lambda p: self.root / p.lstrip("/") if p.startswith("/") else Path(p))):
            patcher.start()
            self.addCleanup(patcher.stop)

    def card(self, phy, address):
        folder = self.root / "sys/class/ieee80211" / phy
        folder.mkdir(parents=True)
        (folder / "macaddress").write_text(address)

    def main(self, *argv):
        err = io.StringIO()
        with redirect_stderr(err), self.assertRaises(SystemExit) as exited:
            wifi.main(list(argv))
            raise SystemExit(0)
        return exited.exception.code, err.getvalue()

    def test_root_ignores_the_test_folder_and_address_in_its_environment(self):
        self.card("phy0", REAL.upper() + "\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        (self.decoy / "Alice.psk").write_text(SAVED)
        self.assertEqual(wifi.networks_dir(), self.iwd)
        self.assertEqual(self.main("real", "Alice", "psk")[0], 0)
        self.assertIn(f"AddressOverride={REAL}\n", (self.iwd / "Alice.psk").read_text())
        self.assertEqual((self.decoy / "Alice.psk").read_text(), SAVED)

    def test_only_a_well_formed_card_address_is_used(self):
        self.card("phy0", "00:11:22:33:44:55\n[Security]\nPassphrase=x\n")
        self.card("phy1", "not-an-address\n")
        self.card("phy2", REAL + "\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        self.assertEqual(self.main("real", "Alice", "psk")[0], 0)
        text = (self.iwd / "Alice.psk").read_text()
        self.assertIn(f"AddressOverride={REAL}\n", text)
        self.assertEqual(text.count("AddressOverride"), 1)
        self.assertNotIn("Passphrase=x", text)

    def test_without_a_card_address_nothing_is_written(self):
        self.card("phy0", "garbage\n")
        (self.iwd / "Alice.psk").write_text(SAVED)
        code, err = self.main("real", "Alice", "psk")
        self.assertEqual((code, err), (1, "wifi-address: no Wi-Fi card\n"))
        self.assertEqual((self.iwd / "Alice.psk").read_text(), SAVED)

    def test_the_rewritten_file_keeps_its_owner(self):
        self.card("phy0", REAL + "\n")
        path = self.iwd / "Alice.psk"
        path.write_text(SAVED)
        before = path.stat()
        self.assertEqual(self.main("real", "Alice", "psk")[0], 0)
        self.assertEqual(self.chowned, [(self.iwd, before.st_uid, before.st_gid)])
        self.assertEqual(sorted(p.name for p in self.iwd.iterdir()), ["Alice.psk"])


if __name__ == "__main__":
    unittest.main()
