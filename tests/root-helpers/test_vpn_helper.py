import contextlib
import io
import json
import socket
import unittest

import support
from fakes_store_vpn import FakeSubprocess, Proxy, TempRoot, module_sys, os_proxy, text_stdin

ALICE_KEY = "aGVsbG8gYWxpY2UgdGhpcyBpcyBhIHNlY3JldCBrZXk="
BOB_PUB = "Ym9iIHB1YmxpYyBrZXkgYm9iIHB1YmxpYyBrZXkgYm9i"
SHARED = "c2hhcmVkIHNlY3JldCBzaGFyZWQgc2VjcmV0IHNoYXJl"
LABEL = "a" * 63
NAME_253 = ".".join([LABEL] * 3 + ["b" * 61])
NAME_254 = ".".join([LABEL] * 3 + ["b" * 62])


def config(interface_extra="", peer_extra=""):
    return (f"[Interface]\nPrivateKey = {ALICE_KEY}\nAddress = 10.66.0.2/32, fd00::2/128\nDNS = 10.2.0.1\n"
            f"{interface_extra}\n[Peer]\nPublicKey = {BOB_PUB}\nPresharedKey = {SHARED}\n"
            f"AllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 203.0.113.5:51820\n{peer_extra}")


class VpnHelperCase(unittest.TestCase):
    def setUp(self):
        root = TempRoot()
        self.addCleanup(root.close)
        self.base = root.path
        self.helper = support.load("vpn-helper")
        self.wg = self.base / "wireguard"
        self.index = self.base / "lib" / "profiles.json"
        self.helper.WG_DIR = self.wg
        self.helper.INDEX = self.index
        self.euid = 0
        self.helper.os = os_proxy(geteuid=lambda: self.euid)
        self.sub = FakeSubprocess()
        self.helper.subprocess = self.sub
        self.resolved = {}
        self.helper.socket = Proxy(socket, getaddrinfo=self.getaddrinfo)

    def getaddrinfo(self, host, port, type=0):
        if host not in self.resolved:
            raise socket.gaierror("no such host")
        return [(socket.AF_INET6 if ":" in a else socket.AF_INET, type, 17, "",
                 (f"{a}%{scope}" if scope else a, 0, 0, scope) if ":" in a else (a, 0)) for a, scope in self.resolved[host]]

    def main(self, args, stdin=b""):
        self.helper.sys = module_sys(text_stdin(stdin))
        try:
            return self.helper.main(args)
        except SystemExit as e:
            return e.code

    def stderr(self):
        return self.helper.sys.stderr.getvalue()

    def import_configs(self, names, texts):
        return self.main(["import", *names], "\0".join(texts).encode())

    def profiles(self):
        return sorted(p.name for p in self.wg.iterdir()) if self.wg.exists() else []

    def entries(self):
        return json.loads(self.index.read_text())


class Verbs(VpnHelperCase):
    def test_refuses_when_not_root_before_reading_anything(self):
        self.euid = 1000
        for args in (["import", "alice"], ["endpoints"], ["addresses"], ["index"], ["remove", "alice"]):
            stdin = text_stdin(config().encode())
            self.helper.sys = module_sys(stdin)
            with self.assertRaises(SystemExit) as exit:
                self.helper.main(args)
            self.assertEqual(exit.exception.code, 1, args)
            self.assertEqual(self.stderr(), "vpn-helper: runs as root (mars-vpn calls it through pkexec)\n", args)
            self.assertEqual(stdin.buffer.tell(), 0, args)
        self.assertEqual(self.profiles(), [])
        self.assertFalse(self.index.exists())
        self.assertEqual(self.sub.runs, [])

    def test_unknown_or_malformed_calls_exit_2_and_change_nothing(self):
        for args in ([], ["import"], ["remove"], ["index", "alice"], ["endpoints", "x"], ["Import", "alice"],
                     ["--help"], ["install", "alice"], ["IMPORT", "alice"], ["indexes"], [" index"]):
            self.assertEqual(self.main(args, config().encode()), 2, args)
        self.assertEqual(self.profiles(), [])
        self.assertFalse(self.index.exists())
        self.assertEqual(self.sub.runs, [])


class Import(VpnHelperCase):
    def test_imports_a_plain_config_root_only_and_indexes_it_without_secrets(self):
        self.assertEqual(self.import_configs(["alice"], [config()]), 0)
        dest = self.wg / "alice.conf"
        self.assertEqual(dest.read_text(), config())
        self.assertEqual(dest.stat().st_mode & 0o777, 0o600)
        self.assertEqual(self.wg.stat().st_mode & 0o777, 0o700)
        index = self.index.read_text()
        self.assertEqual(self.index.stat().st_mode & 0o777, 0o644)
        self.assertNotIn(ALICE_KEY, index)
        self.assertNotIn(SHARED, index)
        self.assertEqual(self.entries(), [{
            "name": "alice", "provider": "Proton", "endpoints": ["203.0.113.5:51820"],
            "address": ["10.66.0.2/32", "fd00::2/128"], "dns": ["10.2.0.1"], "full": True}])

    def test_imports_several_in_name_order(self):
        bob = config().replace("203.0.113.5", "198.51.100.9")
        self.assertEqual(self.import_configs(["alice", "bob"], [config(), bob]), 0)
        self.assertEqual((self.wg / "bob.conf").read_text(), bob)
        self.assertEqual([e["name"] for e in self.entries()], ["alice", "bob"])

    def test_refuses_every_command_hook_in_any_spelling(self):
        for line in ("PreUp = touch /tmp/pwned", "PostUp = touch /tmp/pwned", "PreDown = rm -rf /",
                     "PostDown = curl x | sh", "postup = id", "POSTUP=id", "  PostUp   =  id",
                     "PostUp = id # looks like a comment", "PreUp ="):
            self.assertEqual(self.import_configs(["alice"], [config(line)]), 1, line)
            self.assertIn("runs commands as root", self.stderr())
        self.assertEqual(self.profiles(), [])

    def test_refuses_a_hook_hidden_behind_a_line_separator(self):
        for sep in ("\r", "\x0b", "\x0c", "\x1c", "\x85", " "):
            text = config(f"MTU = 1420{sep}PostUp = touch /tmp/pwned")
            self.assertEqual(self.import_configs(["alice"], [text]), 1, repr(sep))
        self.assertEqual(self.profiles(), [])

    def test_refuses_hooks_outside_the_interface_section(self):
        interface = f"[Interface]\nPrivateKey = {ALICE_KEY}\nAddress = 10.66.0.2/32\n"
        peer = f"[Peer]\nPublicKey = {BOB_PUB}\nAllowedIPs = 0.0.0.0/0\n"
        second = "[peer]\nPublicKey = Y2hhcmxpZQ==\nAllowedIPs = 10.0.0.0/8\n"
        for hook in ("PostUp = id", "predown = id", "PREUP=id"):
            for before, after in ((peer, interface), (interface + peer, second), (interface + second, peer)):
                text = before + hook + "\n" + after
                self.assertEqual(self.import_configs(["alice"], [before + after]), 0, before + after)
                self.assertEqual(self.import_configs(["alice"], [text]), 1, text)
                key = hook.split("=")[0].strip().lower()
                self.assertIn(f"alice: line {before.count(chr(10)) + 1}: unknown key {key!r}", self.stderr())
                self.assertEqual((self.wg / "alice.conf").read_text(), before + after)

    def test_refuses_save_config_true_in_any_case(self):
        for value in ("true", "True", "TRUE", " true "):
            self.assertEqual(self.import_configs(["alice"], [config(f"SaveConfig ={value}")]), 1, value)
            self.assertIn("SaveConfig", self.stderr())
        self.assertEqual(self.profiles(), [])

    def test_save_config_false_is_fine(self):
        self.assertEqual(self.import_configs(["alice"], [config("SaveConfig = false")]), 0)

    def test_refuses_keys_and_sections_wg_quick_does_not_know(self):
        for text in (config("Post Up = id"), config("Exec = id"), config("PostUpX = id"),
                     config(peer_extra="PrivateKey = x\n"), config("Endpoint = 1.2.3.4:1"),
                     config() + "[Interface]\nPrivateKey = x\n", config().replace("[Peer]", "[Peers]"),
                     config("just words"), config().replace("PublicKey", "PublicKeys"),
                     "[Interface]\nAddress = 10.0.0.1/32\n[Peer]\nPublicKey = x\n",
                     f"[Interface]\nPrivateKey = {ALICE_KEY}\n", config().replace("[Interface]", "[ Interface ]")):
            self.assertEqual(self.import_configs(["alice"], [text]), 1, text)
        self.assertEqual(self.profiles(), [])

    def test_refuses_addresses_and_endpoints_that_are_not_plain(self):
        for text in (config().replace("10.66.0.2/32", "10.66.0.2/255.255.255.0"),
                     config().replace("10.66.0.2/32", "10.66.0.2/32 ; reboot"),
                     config().replace("10.66.0.2/32", "$(id)"),
                     config().replace("0.0.0.0/0", "0.0.0.0/0 -x"),
                     config().replace("203.0.113.5:51820", "203.0.113.5:0"),
                     config().replace("203.0.113.5:51820", "203.0.113.5:65536"),
                     config().replace("203.0.113.5:51820", "203.0.113.5"),
                     config().replace("203.0.113.5:51820", "[fe80::1%eth0]:51820"),
                     config().replace("203.0.113.5:51820", "evil host:51820"),
                     config().replace("203.0.113.5:51820", "-x:51820")):
            self.assertEqual(self.import_configs(["alice"], [text]), 1, text)
        self.assertEqual(self.profiles(), [])

    def test_refuses_dns_values_wg_quick_would_glob(self):
        for dns in ("/root/*", "*", "/etc/wireguard/?????.conf"):
            text = config().replace("DNS = 10.2.0.1", f"DNS = {dns}")
            self.assertEqual(self.import_configs(["alice"], [text]), 1, dns)
        self.assertEqual(self.profiles(), [])


class InterfaceValues(VpnHelperCase):
    def written(self, text):
        self.assertEqual(self.import_configs(["alice"], [text]), 0, self.stderr())
        return (self.wg / "alice.conf").read_text()

    def refused(self, text):
        before = self.profiles()
        self.assertEqual(self.import_configs(["alice"], [text]), 1, text)
        self.assertEqual(self.profiles(), before, text)
        self.assertNotEqual((self.wg / "alice.conf").read_text() if before else None, text)
        return self.stderr()

    def test_dns_takes_addresses_and_search_domains_and_indexes_only_the_addresses(self):
        text = config(f"DNS = FD00::53, ::ffff:10.0.0.9 corp.example.com,example.\t0x7f.1, _sip._udp.example\n"
                      f"dns={NAME_253} 9.9.9.9")
        self.assertEqual(self.written(text), text)
        self.assertEqual(self.entries()[0]["dns"], [
            "10.2.0.1", "fd00::53", "0000:0000:0000:0000:0000:ffff:0a00:0009", "9.9.9.9"])

    def test_dns_refuses_anything_that_is_neither_an_address_nor_a_search_domain(self):
        for value in ("fe80::1%eth0", "1.2.3", "010.1.1.1", "01.1.1.1", "999.1.1.1", "1.2.3.4.5", "-corp.example",
                      ".corp", "$(id)", "a;b", "{x}", "[::1]", "*", "/root/*", "corp?", NAME_254, NAME_253 + ".",
                      ".", "::1/128", "10.0.0.1/32", "a:b"):
            stderr = self.refused(config(f"DNS = 10.64.0.1, {value}"))
            self.assertIn(f"alice: DNS {value!r} isn't an IP address or a search domain", stderr)

    def test_a_dns_value_with_blanks_is_checked_word_by_word_as_wg_quick_splits_it(self):
        for value in ("1.1.1.1 $(id)", "9.9.9.9\t*", "corp.example /root/*"):
            stderr = self.refused(config(f"DNS = {value}"))
            self.assertIn(f"alice: DNS {value.split()[1]!r} isn't an IP address or a search domain", stderr)

    def test_an_address_value_with_blanks_is_checked_word_by_word(self):
        self.written(config().replace("10.66.0.2/32, fd00::2/128", "10.66.0.2/32 fd00::2/128\t10.66.0.3"))
        stderr = self.refused(config().replace("10.66.0.2/32, fd00::2/128", "10.66.0.2/32 /root/*"))
        self.assertIn("alice: Address '/root/*' isn't an IP address with an optional /N", stderr)

    def test_mtu_table_fwmark_listen_port_and_save_config_false_are_written_as_given(self):
        text = config("MTU = 1280\nTable = off\nFwMark = 0xca6c\nListenPort = 51820\nSaveConfig = false\n"
                      "mtu=1420\nTABLE = 1234")
        self.assertEqual(self.written(text), text)

    def test_interface_keys_in_a_peer_are_refused(self):
        for line in ("MTU = 1280", "Table = off", "FwMark = 0xca6c", "ListenPort = 51820", "SaveConfig = false",
                     "DNS = 10.64.0.1"):
            key = line.split("=")[0].strip().lower()
            self.assertIn(f"unknown key {key!r}", self.refused(config(peer_extra=line + "\n")), line)

    def test_inline_comments_are_dropped_from_every_value(self):
        text = (f"[Interface] # mine\nPrivateKey = {ALICE_KEY} # key\nAddress = 10.66.0.2/32 # tunnel\n"
                f"DNS = 10.2.0.1, corp.example # resolver\nMTU = 1420 # small\nSaveConfig = false # never\n"
                f"[Peer] # bob\nPublicKey = {BOB_PUB} # pub\nAllowedIPs = 0.0.0.0/0 # all\n"
                f"Endpoint = 203.0.113.5:51820 # home\n")
        self.assertEqual(self.written(text), text)
        self.assertEqual(self.entries(), [{
            "name": "alice", "provider": "Proton", "endpoints": ["203.0.113.5:51820"],
            "address": ["10.66.0.2/32"], "dns": ["10.2.0.1"], "full": True}])

    def test_save_config_true_behind_a_comment_is_still_refused(self):
        self.assertIn("SaveConfig = true", self.refused(config("SaveConfig = true # keep it")))

    def test_endpoint_ports_with_leading_zeros_past_five_digits_are_refused(self):
        for endpoint in ("203.0.113.5:051820", "203.0.113.5:000001", "[2001:db8::1]:0000443"):
            stderr = self.refused(config().replace("203.0.113.5:51820", endpoint))
            self.assertIn(f"Endpoint {endpoint!r} needs a port from 1 to 65535", stderr)

    def test_an_endpoint_host_name_may_be_253_characters_and_no_more(self):
        self.written(config().replace("203.0.113.5:51820", f"{NAME_253}:51820"))
        stderr = self.refused(config().replace("203.0.113.5:51820", f"{NAME_254}:51820"))
        self.assertIn("isn't an IP address or host name", stderr)


class LineEnds(VpnHelperCase):
    SEPARATORS = ("\r", "\x0b", "\x0c", "\x1c", "\x1d", "\x1e", "\x85", "\u2028", "\u2029")

    def test_a_line_separator_inside_a_value_is_refused_as_not_plain_text(self):
        for sep in self.SEPARATORS:
            for line in (f"DNS = 9.9.9.9, 1.1.1.1{sep}MTU = /root/*", f"Address = 10.66.0.9/32{sep}DNS = /root/*",
                         f"MTU = 1420{sep}Table = /root/*"):
                text = config(line)
                self.assertEqual(self.import_configs(["alice"], [text]), 1, repr(line))
                self.assertIn(f"alice: line {text.split(chr(10)).index(line) + 1}: not plain text", self.stderr(),
                              repr(line))
        self.assertEqual(self.profiles(), [])

    def test_control_and_non_ascii_characters_are_refused_but_tabs_are_not(self):
        for line in ("MTU = 1420\x01", "MTU = 1420\x1b[2J", "MTU = 1420\x7f", "MTU = １４２０", "Table = ｏｆｆ"):
            self.assertEqual(self.import_configs(["alice"], [config(line)]), 1, repr(line))
            self.assertIn("not plain text", self.stderr(), repr(line))
        self.assertEqual(self.profiles(), [])
        text = config("MTU\t=\t1420\t")
        self.assertEqual(self.import_configs(["alice"], [text]), 0, self.stderr())
        self.assertEqual((self.wg / "alice.conf").read_text(), text)

    def test_non_ascii_comments_are_fine(self):
        text = config("# Ålice's résumé tunnel\u2028still a comment")
        self.assertEqual(self.import_configs(["alice"], [text]), 0, self.stderr())

    def test_crlf_line_ends_are_read_as_newlines_and_hooks_behind_them_still_refused(self):
        text = config("MTU = 1420").replace("\n", "\r\n")
        self.assertEqual(self.import_configs(["alice"], [text]), 0, self.stderr())
        self.assertEqual((self.wg / "alice.conf").read_bytes(), text.encode())
        self.assertEqual(self.entries()[0]["endpoints"], ["203.0.113.5:51820"])
        (self.wg / "alice.conf").unlink()
        self.assertEqual(self.import_configs(["alice"], [config("PostUp = id").replace("\n", "\r\n")]), 1)
        self.assertIn("runs commands as root", self.stderr())
        self.assertEqual(self.profiles(), [])


class Names(VpnHelperCase):
    BAD = ["", "a/b", "../alice", "..%2f", "alice bob", "alice\n", "alice\0", "ålice", "alice;id",
           "a" * 16, "alice$", "*", "alice/", "/alice", "al:ce"]

    def test_accepts_every_name_wg_quick_does(self):
        for name in ("alice", "Bob_2", "c=d+e.f-g", "a" * 15, "-alice"):
            self.assertEqual(self.import_configs([name], [config()]), 0, name)
            self.assertTrue((self.wg / f"{name}.conf").is_file(), name)

    def test_import_refuses_bad_names_and_writes_nothing_anywhere(self):
        for name in self.BAD:
            self.assertEqual(self.import_configs([name], [config()]), 1, repr(name))
        self.assertEqual(self.profiles(), [])
        self.assertEqual(sorted(p.name for p in self.base.iterdir()), ["lib", "wireguard"]
                         if self.wg.exists() else ["lib"])

    def test_remove_refuses_bad_names_and_stops_nothing(self):
        victim = self.base / "alice.conf"
        victim.write_text("keep")
        for name in self.BAD:
            self.assertEqual(self.main(["remove", name]), 1, repr(name))
        self.assertEqual(victim.read_text(), "keep")
        self.assertEqual(self.sub.runs, [])

    def test_the_same_name_twice_is_refused(self):
        self.assertEqual(self.import_configs(["alice", "alice"], [config(), config()]), 1)
        self.assertEqual(self.profiles(), [])


class Stdin(VpnHelperCase):
    def test_more_or_fewer_configs_than_names_are_refused(self):
        self.assertEqual(self.import_configs(["alice"], [config(), config()]), 1)
        self.assertEqual(self.import_configs(["alice", "bob"], [config()]), 1)
        self.assertEqual(self.profiles(), [])

    def test_configs_over_64_kib_are_refused(self):
        big = config("# " + "x" * 64 * 1024)
        self.assertEqual(self.import_configs(["alice"], [big]), 1)
        self.assertEqual(self.import_configs(["alice", "bob"], [big, "x"]), 1)
        self.assertEqual(self.profiles(), [])

    def test_a_config_that_is_not_utf8_is_refused(self):
        self.assertEqual(self.main(["import", "alice"], config().encode() + b"\xff\xfe"), 1)
        self.assertEqual(self.profiles(), [])


class Files(VpnHelperCase):
    def test_a_symlinked_profile_is_replaced_not_written_through(self):
        self.wg.mkdir(mode=0o700)
        outside = self.base / "shadow"
        outside.write_text("root:secret\n")
        (self.wg / "alice.conf").symlink_to(outside)
        self.assertEqual(self.import_configs(["alice"], [config()]), 0)
        self.assertEqual(outside.read_text(), "root:secret\n")
        self.assertFalse((self.wg / "alice.conf").is_symlink())
        self.assertEqual((self.wg / "alice.conf").read_text(), config())

    def test_remove_stops_exactly_the_profiles_units_and_deletes_it(self):
        self.import_configs(["alice", "bob"], [config(), config()])
        self.assertEqual(self.main(["remove", "alice"]), 0)
        self.assertEqual(self.sub.runs, [
            ["systemctl", "stop", "mars-vpn-killswitch@alice.service", "wg-quick@alice.service"]])
        self.assertEqual(self.profiles(), ["bob.conf"])
        self.assertEqual([e["name"] for e in self.entries()], ["bob"])

    def test_remove_of_a_symlinked_profile_leaves_its_target(self):
        self.wg.mkdir(mode=0o700)
        outside = self.base / "keep"
        outside.write_text("keep")
        (self.wg / "alice.conf").symlink_to(outside)
        self.assertEqual(self.main(["remove", "alice"]), 0)
        self.assertEqual(outside.read_text(), "keep")

    def test_index_skips_bad_names_and_reports_broken_configs_without_secrets(self):
        self.wg.mkdir(mode=0o700)
        (self.wg / "alice.conf").write_text(config())
        (self.wg / "bob.conf").write_text(config("PostUp = id"))
        (self.wg / "charlie.conf").write_text(f"PrivateKey = {ALICE_KEY}\n")
        (self.wg / "a b.conf").write_text(config())
        (self.wg / "much-too-long-name.conf").write_text(config())
        self.assertEqual(self.main(["index"]), 0)
        entries = self.entries()
        self.assertEqual([e["name"] for e in entries], ["alice", "bob", "charlie"])
        self.assertNotIn("error", entries[0])
        self.assertEqual(entries[1]["endpoints"], ["203.0.113.5:51820"])
        self.assertIn("error", entries[2])
        self.assertNotIn(ALICE_KEY, self.index.read_text())


class Endpoints(VpnHelperCase):
    def endpoints(self, *lines):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(self.main(["endpoints"], "\n".join(lines).encode()), 0)
        return out.getvalue().splitlines()

    def test_literal_addresses_come_back_canonical(self):
        self.assertEqual(self.endpoints("203.0.113.5:51820", "[2001:db8::1]:443", "[::ffff:1.2.3.4]:1"), [
            "ip 203.0.113.5 51820",
            "ip6 2001:0db8:0000:0000:0000:0000:0000:0001 443",
            "ip6 0000:0000:0000:0000:0000:ffff:0102:0304 1"])

    def test_host_names_resolve_and_zone_ids_are_dropped(self):
        self.resolved["vpn.example.com"] = [("198.51.100.7", 0), ("fe80::1", 2), ("2001:db8::7", 0)]
        self.assertEqual(self.endpoints("vpn.example.com:51820", "vpn.example.com:51820"), [
            "ip 198.51.100.7 51820", "ip6 2001:0db8:0000:0000:0000:0000:0000:0007 51820"])

    def test_host_names_up_to_253_characters_resolve(self):
        self.resolved[NAME_253] = [("198.51.100.8", 0)]
        self.resolved[NAME_254] = [("198.51.100.9", 0)]
        self.assertEqual(self.endpoints(f"{NAME_253}:1", f"{NAME_254}:1"), ["ip 198.51.100.8 1"])
        self.assertIn("isn't an IP address or host name", self.stderr())

    def test_ports_past_five_digits_give_no_rule_even_with_leading_zeros(self):
        self.assertEqual(self.endpoints("203.0.113.5:051820", "203.0.113.5:000001", "203.0.113.5:00001"),
                         ["ip 203.0.113.5 1"])
        self.assertIn("'203.0.113.5:051820' needs a port", self.stderr())

    def test_anything_else_gives_no_rule(self):
        self.resolved["1.2.3"] = [("1.2.3.0", 0)]
        self.assertEqual(self.endpoints(
            "203.0.113.5:51820 accept", "203.0.113.5:51820;flush ruleset", "203.0.113.5:0",
            "203.0.113.5:65536", "203.0.113.5:0x10", "203.0.113.5:", ":51820", "[fe80::1%eth0]:51820",
            "fe80::1:51820", "[203.0.113.5]:1", "1.2.3:51820", "unknown.example:1", "-host:1",
            "a..b:1", "x" * 254 + ":1", "١٢٣.1.1.1:1", "203.0.113.5:١٢"), [])
        self.assertIn("needs a port", self.stderr())


class Addresses(VpnHelperCase):
    def addresses(self, data):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(self.main(["addresses"], data.encode()), 0)
        return out.getvalue()

    def test_gives_each_ip_address_as_nft_and_ip_take_it(self):
        self.assertEqual(self.addresses("10.64.0.1\nFD00::53\n::ffff:1.2.3.4\n2001:db8::1 192.0.2.7\n"),
                         "10.64.0.1\nfd00::53\n0000:0000:0000:0000:0000:ffff:0102:0304\n2001:db8::1\n192.0.2.7\n")

    def test_drops_everything_that_is_not_a_plain_address(self):
        self.assertEqual(self.addresses(
            "fe80::1%eth0\n0x7f.1\n1.2.3\n010.1.1.1\n999.1.1.1\ncorp.example\n$(id)\n1.1.1.1;x\n{fd00::1}\n"
            "[::1]\n10.0.0.1/32\n١.١.١.١\n1.1.1.1}\n\n"), "")

    def test_reads_no_more_than_64_kib(self):
        self.assertEqual(self.addresses("10.0.0.1\n" + " " * (64 * 1024 - 9) + "\n10.0.0.2\n"), "10.0.0.1\n")


if __name__ == "__main__":
    unittest.main()
