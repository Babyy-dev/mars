import fcntl
import os
import shutil
import subprocess
import unittest

from fakes_store_vpn import VpnRig

ALICE = "[Interface]\nPrivateKey = a2V5\nAddress = 10.66.0.2/32\nDNS = 10.64.0.1, fd00::53\n\n[Peer]\nPublicKey = Ym9i\nAllowedIPs = 0.0.0.0/0, ::/0\nEndpoint = 203.0.113.5:51820\n"
BAD_NAMES = ["", "a/b", "../alice", "alice;nft", "a" * 16, "alice\nbob", "alice bob", "ålice", "$(id)", "*"]
LAN4 = ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16", "169.254.0.0/16", "224.0.0.0/4", "255.255.255.255/32"]
LAN6 = ["fc00::/7", "fe80::/10", "ff00::/8"]
HOSTILE_DNS = ("DNS = 10.64.0.1, fe80::1%eth0, ::ffff:1.2.3.4, 0x7f.1, 1.2.3, 010.1.1.1, 1.1.1.1;flush ruleset, "
               "{fd00::1}, $(touch {pwned}), `touch {pwned}`, 8.8.8.8} chain x {, fd00::53 # resolver\n"
               "DNS = 9.9.9.9 accept, 1.1.1.1;x\n")
MAPPED = "0000:0000:0000:0000:0000:ffff:0102:0304"
FAILING_HELPER = "#!/bin/sh\necho 'vpn-helper: broken' >&2\nexit 1\n"
ROUTES4 = ("default via 192.168.1.1 dev wlan0 proto dhcp\n"
           "192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.5\n"
           "10.9.0.0/16 via 192.168.1.1 dev wlan0\n"
           "10.66.0.0/24 dev alice scope link\n"
           "127.0.0.0/8 dev lo scope host\n"
           "0.0.0.0/1 dev wlan0 scope link\n"
           "1.2.3.0/24;flush dev wlan0 scope link\n"
           "8.8.8.8 dev wlan0 scope link\n")
ROUTES6 = ("fe80::/64 dev wlan0 proto kernel metric 1024\n"
           "2001:db8:1::/64 dev wlan0 proto ra metric 600\n"
           "::/0 via fe80::1 dev wlan0 proto ra\n"
           "fd00::/64 dev alice metric 256\n")


def dns_rule(family, server):
    return f"{family} daddr {server} {family} daddr @lan{family[2:] or 4} meta l4proto {{ tcp, udp }} th dport {{ 53, 5355 }} accept"


def chain(lines, name):
    start = lines.index(f"chain {name} {{") + 1
    return lines[start:lines.index("}", start)]


def reply_routes(rig):
    rig.reply("ip -4 -o route show table main", ROUTES4)
    rig.reply("ip -6 -o route show table main", ROUTES6)


class RigCase(unittest.TestCase):
    def setUp(self):
        self.rig = VpnRig()
        self.addCleanup(self.rig.close)

    def rule_lines(self):
        return [line.strip() for line in self.rig.nft_script().splitlines()]


class KillSwitchArguments(RigCase):
    def test_bad_interface_names_exit_2_before_any_command(self):
        self.rig.conf("alice", ALICE)
        for name in BAD_NAMES:
            for mode in ("up", "down"):
                result = self.rig.run("vpn-killswitch", mode, name)
                self.assertEqual(result.returncode, 2, (mode, name))
        self.assertEqual(self.rig.calls(), [])
        self.assertFalse(self.rig.run_dir.exists())

    def test_unknown_modes_exit_2_before_any_command(self):
        self.rig.conf("alice", ALICE)
        for mode in ("", "UP", "--up", "reload", "up ", "start"):
            self.assertEqual(self.rig.run("vpn-killswitch", mode, "alice").returncode, 2, mode)
        self.assertEqual(self.rig.calls(), [])

    def test_up_without_the_profile_exits_1_before_any_command(self):
        result = self.rig.run("vpn-killswitch", "up", "alice")
        self.assertEqual(result.returncode, 1)
        self.assertEqual(self.rig.calls(), [])


class KillSwitchUp(RigCase):
    def up(self):
        self.rig.conf("alice", self.text)
        result = self.rig.run("vpn-killswitch", "up", "alice")
        self.assertEqual(result.returncode, 0, result.stderr)
        return self.rule_lines()

    def setUp(self):
        super().setUp()
        self.text = ALICE
        self.rig.reply("ip link show dev alice", code=1)
        reply_routes(self.rig)

    def test_the_commands_run_are_exactly_these(self):
        self.up()
        self.assertEqual(self.rig.argvs(), [
            ["ip", "link", "show", "dev", "alice"],
            ["wg", "show", "alice", "fwmark"],
            ["ip", "-4", "-o", "route", "show", "table", "main"],
            ["ip", "-6", "-o", "route", "show", "table", "main"],
            ["nft", "-f", "-"]])
        self.assertEqual((self.rig.run_dir / "killswitch").read_text(), "alice\n")

    def test_the_table_is_replaced_in_one_transaction_and_owned_by_the_profile(self):
        lines = self.up()
        self.assertEqual(lines[:4], ["table inet mars_vpn", "delete table inet mars_vpn",
                                     "table inet mars_vpn {", 'comment "mars-vpn:alice"'])
        self.assertEqual(lines.count('oifname "alice" accept'), 2)
        self.assertIn('iifname "alice" accept', lines)
        self.assertIn("elements = { " + ",".join(LAN4) + " }", lines)
        self.assertIn("elements = { " + ",".join(LAN6) + " }", lines)
        self.assertEqual(lines.count("reject with icmpx admin-prohibited"), 2)

    def test_the_config_endpoint_becomes_one_canonical_handshake_rule(self):
        lines = self.up()
        self.assertEqual([l for l in lines if "dport 51820" in l], ["ip daddr 203.0.113.5 udp dport 51820 accept"])

    def test_live_endpoints_win_over_the_config(self):
        self.rig.reply("ip link show dev alice")
        self.rig.reply("wg show alice endpoints", "Ym9i\t[2001:db8::9]:4500\nY2hhcmxpZQ==\t(none)\n")
        lines = self.up()
        self.assertEqual([l for l in lines if "udp dport" in l and "daddr" in l],
                         ["ip6 daddr 2001:0db8:0000:0000:0000:0000:0000:0009 udp dport 4500 accept"])

    def test_injected_endpoints_never_reach_nft(self):
        self.text = ALICE.replace("203.0.113.5:51820", "203.0.113.5:51820 accept; flush ruleset")
        lines = self.up()
        self.assertFalse([l for l in lines if "flush" in l or "51820" in l], lines)

    def test_injected_live_endpoints_never_reach_nft(self):
        self.rig.reply("ip link show dev alice")
        self.rig.reply("wg show alice endpoints", "Ym9i\t1.2.3.4:1;meta\nY2hh\t1.2.3.4:1 } chain x {\n")
        lines = self.up()
        self.assertFalse([l for l in lines if "1.2.3.4" in l or ";meta" in l or "chain x" in l], lines)

    def test_a_numeric_fwmark_is_let_through_and_anything_else_is_not(self):
        self.rig.reply("wg show alice fwmark", "0xca6c\n")
        self.assertIn("meta mark 0xca6c accept", self.up())
        for mark in ("off\n", "0xca6c accept; flush ruleset\n", "0xCA6C\n", "-1\n", "0x\n"):
            self.rig.log.unlink()
            self.rig.reply("wg show alice fwmark", mark)
            self.assertFalse([l for l in self.up() if "meta mark" in l], mark)

    def test_dns_is_allowed_only_to_the_profiles_literal_servers(self):
        self.text = ALICE.replace("DNS = 10.64.0.1, fd00::53",
                                  "DNS = 10.64.0.1, dns.example.com, 1.1.1.1;accept, fd00::53, $(id), 9.9.9.9 x")
        lines = self.up()
        allowed = [l for l in lines if "dport { 53, 5355 } accept" in l]
        self.assertEqual(allowed, [dns_rule("ip", "10.64.0.1"), dns_rule("ip6", "fd00::53"), dns_rule("ip", "9.9.9.9")] * 2)
        self.assertFalse([l for l in lines if "1.1.1.1" in l or "$(id)" in l or "dns.example" in l or ";accept" in l
                          or " x " in l], lines)

    def test_dns_values_that_are_not_addresses_never_reach_nft(self):
        self.text = ALICE.replace("DNS = 10.64.0.1, fd00::53", "DNS = 10.64.0.1, 999.1.1.1, :::::, 1:2")
        lines = self.up()
        allowed = [l for l in lines if "dport { 53, 5355 } accept" in l]
        self.assertEqual(allowed, [dns_rule("ip", "10.64.0.1")] * 2)

    def test_the_output_chain_lets_out_loopback_the_tunnel_the_handshake_and_dhcp_then_the_policy(self):
        self.rig.reply("wg show alice fwmark", "0xca6c\n")
        output = chain(self.up(), "output")
        self.assertEqual(output[:8], [
            "type filter hook output priority filter; policy accept;",
            'oifname "lo" accept',
            'oifname "alice" accept',
            "ip daddr 203.0.113.5 udp dport 51820 accept",
            "meta mark 0xca6c accept",
            "udp sport 68 udp dport 67 accept",
            "udp sport 546 udp dport 547 accept",
            dns_rule("ip", "10.64.0.1")])
        self.assertEqual(output[-1], "reject with icmpx admin-prohibited")
        forward = chain(self.rule_lines(), "forward")
        self.assertEqual(forward[:4], ["type filter hook forward priority filter; policy accept;",
                                       'oifname "alice" accept', 'iifname "alice" accept', dns_rule("ip", "10.64.0.1")])
        self.assertEqual(output[7:], forward[3:])

    def test_comments_after_config_values_are_dropped(self):
        self.text = ALICE.replace("Endpoint = 203.0.113.5:51820", "Endpoint = 203.0.113.5:51820 # home").replace(
            "DNS = 10.64.0.1, fd00::53", "DNS = 10.64.0.1 # resolver\nDNS = fd00::53#second")
        lines = self.up()
        self.assertIn("ip daddr 203.0.113.5 udp dport 51820 accept", lines)
        self.assertEqual([l for l in lines if "dport { 53, 5355 } accept" in l],
                         [dns_rule("ip", "10.64.0.1"), dns_rule("ip6", "fd00::53")] * 2)

    def test_a_live_tunnel_whose_peers_have_no_endpoint_falls_back_to_the_config(self):
        self.rig.reply("ip link show dev alice")
        self.rig.reply("wg show alice endpoints", "Ym9i\t(none)\nY2hhcmxpZQ==\t(none)\n")
        lines = self.up()
        self.assertEqual([l for l in lines if "udp dport" in l and "daddr" in l],
                         ["ip daddr 203.0.113.5 udp dport 51820 accept"])

    def test_endpoints_with_blanks_are_dropped_whole(self):
        self.text = ALICE.replace("Endpoint = 203.0.113.5:51820",
                                  "Endpoint = 203.0.113.5:51820 accept; flush ruleset\nEndpoint = 198.51.100.4 :51820")
        self.assertFalse([l for l in self.up() if "51820" in l or "flush" in l or "198.51.100.4" in l])

    def test_hostile_dns_values_reach_nft_only_as_plain_addresses(self):
        pwned = self.rig.root.path / "pwned"
        self.text = ALICE.replace("DNS = 10.64.0.1, fd00::53\n", HOSTILE_DNS.replace("{pwned}", str(pwned)))
        lines = self.up()
        allowed = [l for l in lines if "dport { 53, 5355 } accept" in l]
        self.assertEqual(allowed, [dns_rule("ip", "10.64.0.1"), dns_rule("ip6", MAPPED), dns_rule("ip6", "fd00::53"),
                                   dns_rule("ip", "9.9.9.9")] * 2)
        self.assertFalse(pwned.exists())
        self.assertFalse([l for l in lines if "1.1.1.1" in l or "fe80::1%" in l or "chain x" in l or "flush" in l
                          or "8.8.8.8" in l or "touch" in l or "0x7f" in l or "1.2.3" in l or "010." in l], lines)

    def test_without_a_working_vpn_helper_no_dns_is_allowed_and_the_rest_still_applies(self):
        for helper in (None, FAILING_HELPER):
            self.rig.log.unlink(missing_ok=True)
            wrapper = self.rig.mars / "vpn-helper"
            wrapper.unlink(missing_ok=True)
            if helper:
                wrapper.write_text(helper)
                wrapper.chmod(0o755)
            lines = self.up()
            self.assertFalse([l for l in lines if "dport { 53, 5355 } accept" in l], helper)
            self.assertEqual(lines.count("ip daddr @lan4 meta l4proto { tcp, udp } th dport { 53, 5355 } reject with icmpx admin-prohibited"), 2)
            self.assertEqual(lines.count("ip daddr @lan4 reject with icmpx admin-prohibited"), 2)
            self.assertEqual(lines.count("reject with icmpx admin-prohibited"), 2)
            self.assertEqual(lines.count('oifname "alice" accept'), 2)

    def test_dns_to_other_local_addresses_is_rejected_before_any_local_access(self):
        lines = self.up()
        reject4 = "ip daddr @lan4 meta l4proto { tcp, udp } th dport { 53, 5355 } reject with icmpx admin-prohibited"
        self.assertEqual(lines.count(reject4), 2)
        self.assertLess(lines.index(reject4), lines.index("ip daddr 192.168.1.0/24 ip daddr @lan4 accept"))

    def test_local_network_off_allows_only_attached_private_subnets(self):
        lines = self.up()
        attached = [l for l in lines if l.endswith("@lan4 accept") or l.endswith("@lan6 accept")]
        self.assertEqual(attached, [
            "ip daddr 192.168.1.0/24 ip daddr @lan4 accept",
            "ip daddr 0.0.0.0/1 ip daddr @lan4 accept",
            "ip6 daddr fe80::/64 ip6 daddr @lan6 accept",
            "ip6 daddr 2001:db8:1::/64 ip6 daddr @lan6 accept"] * 2)
        self.assertIn("ip daddr @lan4 reject with icmpx admin-prohibited", lines)
        self.assertNotIn("ip daddr @lan4 accept", lines)
        self.assertFalse([l for l in lines if "flush" in l or "10.9.0.0" in l or "127.0.0.0" in l
                          or "10.66.0.0" in l or "8.8.8.8" in l or "fd00::/64" in l], lines)

    def test_attached_ipv6_prefixes_that_are_not_bare_cidrs_never_reach_nft(self):
        self.rig.reply("ip -6 -o route show table main",
                       "fd10::/64;flush dev wlan0 metric 256\n"
                       "fd11::/64} dev wlan0 metric 256\n"
                       "fd12::/64/1 dev wlan0 metric 256\n"
                       "fd13::/1234 dev wlan0 metric 256\n"
                       "fd14::/64 dev wlan0 metric 256\n")
        lines = self.up()
        self.assertEqual([l for l in lines if "@lan6 accept" in l], ["ip6 daddr fd14::/64 ip6 daddr @lan6 accept"] * 2)
        self.assertFalse([l for l in lines if "fd10" in l or "fd11" in l or "fd12" in l or "fd13" in l], lines)

    def test_local_network_on_allows_the_whole_private_space(self):
        self.rig.run_dir.mkdir()
        (self.rig.run_dir / "lan").write_text("")
        lines = self.up()
        self.assertEqual(lines.count("ip daddr @lan4 accept"), 2)
        self.assertEqual(lines.count("ip6 daddr @lan6 accept"), 2)
        self.assertNotIn("ip daddr @lan4 reject with icmpx admin-prohibited", lines)
        self.assertNotIn(["ip", "-4", "-o", "route", "show", "table", "main"], self.rig.argvs())


class KillSwitchDown(RigCase):
    def down(self, table):
        self.rig.run_dir.mkdir()
        (self.rig.run_dir / "killswitch").write_text("x\n")
        self.rig.reply("nft list table inet mars_vpn", table)
        result = self.rig.run("vpn-killswitch", "down", "alice")
        self.assertEqual(result.returncode, 0, result.stderr)
        return self.rig.argvs()

    def test_lifts_only_its_own_table(self):
        argvs = self.down('table inet mars_vpn {\n\tcomment "mars-vpn:alice"\n}\n')
        self.assertEqual(argvs, [["nft", "list", "table", "inet", "mars_vpn"],
                                 ["nft", "delete", "table", "inet", "mars_vpn"]])
        self.assertFalse((self.rig.run_dir / "killswitch").exists())

    def test_leaves_another_profiles_table(self):
        for owner in ("mars-vpn:bob", "mars-vpn:alice2", "mars-vpn:alic", "x-mars-vpn:alice-y"):
            self.rig.log.unlink(missing_ok=True)
            argvs = self.down(f'table inet mars_vpn {{\n\tcomment "{owner}"\n}}\n')
            self.assertEqual(argvs, [["nft", "list", "table", "inet", "mars_vpn"]], owner)
            self.assertTrue((self.rig.run_dir / "killswitch").exists())
            (self.rig.run_dir / "killswitch").unlink()
            self.rig.run_dir.rmdir()


class Lan(RigCase):
    FLUSH = [["ip", "-4", "route", "flush", "table", "all", "proto", "87", "type", "throw"],
             ["ip", "-4", "route", "flush", "table", "all", "proto", "87"],
             ["ip", "-6", "route", "flush", "table", "all", "proto", "87", "type", "throw"],
             ["ip", "-6", "route", "flush", "table", "all", "proto", "87"]]

    def lan_on(self):
        self.rig.run_dir.mkdir()
        (self.rig.run_dir / "lan").write_text("")

    def test_only_sync_is_accepted(self):
        for args in ([], ["SYNC"], ["--sync"], ["up"], [""]):
            self.assertEqual(self.rig.run("vpn-lan", *args).returncode, 2, args)
        self.assertEqual(self.rig.calls(), [])

    def test_off_takes_every_route_back_throws_first(self):
        result = self.rig.run("vpn-lan", "sync")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.rig.argvs(), self.FLUSH)

    def test_on_throws_local_ranges_out_of_full_tunnels_and_keeps_dns_in(self):
        self.lan_on()
        self.rig.conf("alice", ALICE)
        self.rig.conf("much-too-long-name", ALICE)
        self.rig.reply("wg show interfaces", "alice bob eth0;x much-too-long-name\n")
        self.rig.reply("wg show much-too-long-name fwmark", "0x2\n")
        self.rig.reply("wg show alice fwmark", "0xca6c\n")
        self.rig.reply("wg show bob fwmark", "0x1\n")
        self.rig.reply("ip -4 route show table 51820 default dev alice", "default dev alice scope link\n")
        result = self.rig.run("vpn-lan", "sync")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.rig.argvs(), self.FLUSH + [
            ["wg", "show", "interfaces"],
            ["wg", "show", "alice", "fwmark"],
            ["ip", "-4", "route", "show", "table", "51820", "default", "dev", "alice"],
            ["ip", "-4", "route", "replace", "10.64.0.1", "dev", "alice", "table", "51820", "proto", "87"],
            *[["ip", "-4", "route", "replace", "throw", r, "table", "51820", "proto", "87"] for r in LAN4],
            ["ip", "-6", "route", "show", "table", "51820", "default", "dev", "alice"]])

    def test_a_fwmark_that_is_not_a_number_is_never_evaluated(self):
        self.lan_on()
        self.rig.conf("alice", ALICE)
        pwned = self.rig.root.path / "pwned"
        self.rig.reply("wg show interfaces", "alice\n")
        for mark in (f"lan4[$(touch {pwned})]", f"x[$(touch {pwned})]", "51820;x", "0xZZ", "off"):
            self.rig.log.unlink(missing_ok=True)
            self.rig.reply("wg show alice fwmark", mark + "\n")
            self.rig.run("vpn-lan", "sync")
            self.assertFalse(pwned.exists(), mark)
            self.assertEqual(self.rig.argvs()[-1], ["wg", "show", "alice", "fwmark"], mark)

    def test_dns_values_that_are_not_addresses_get_no_route(self):
        self.lan_on()
        self.rig.conf("alice", ALICE.replace("DNS = 10.64.0.1, fd00::53", "DNS = 10.64.0.1, $(id), dns.example.com, 1.1.1.1;x"))
        self.rig.reply("wg show interfaces", "alice\n")
        self.rig.reply("wg show alice fwmark", "51820\n")
        self.rig.reply("ip -4 route show table 51820 default dev alice", "default dev alice\n")
        self.rig.run("vpn-lan", "sync")
        replaced = [a[4] for a in self.rig.argvs() if a[3:4] == ["replace"] and a[4] != "throw"]
        self.assertEqual(replaced, ["10.64.0.1"])

    def lan_tunnel(self, text):
        self.lan_on()
        self.rig.conf("alice", text)
        self.rig.reply("wg show interfaces", "alice\n")
        self.rig.reply("wg show alice fwmark", "51820\n")
        self.rig.reply("ip -4 route show table 51820 default dev alice", "default dev alice\n")
        self.rig.reply("ip -6 route show table 51820 default dev alice", "default dev alice\n")

    def test_hostile_dns_values_get_a_route_only_as_plain_addresses(self):
        pwned = self.rig.root.path / "pwned"
        self.lan_tunnel(ALICE.replace("DNS = 10.64.0.1, fd00::53\n", HOSTILE_DNS.replace("{pwned}", str(pwned))))
        result = self.rig.run("vpn-lan", "sync")
        self.assertEqual(result.returncode, 0, result.stderr)
        routed = [a for a in self.rig.argvs() if a[3:4] == ["replace"] and a[4] != "throw"]
        self.assertEqual(routed, [
            ["ip", "-4", "route", "replace", "10.64.0.1", "dev", "alice", "table", "51820", "proto", "87"],
            ["ip", "-4", "route", "replace", "9.9.9.9", "dev", "alice", "table", "51820", "proto", "87"],
            ["ip", "-6", "route", "replace", MAPPED, "dev", "alice", "table", "51820", "proto", "87"],
            ["ip", "-6", "route", "replace", "fd00::53", "dev", "alice", "table", "51820", "proto", "87"]])
        self.assertFalse(pwned.exists())

    def test_without_a_working_vpn_helper_no_local_range_is_thrown_out_of_the_tunnel(self):
        for helper in (None, FAILING_HELPER):
            self.rig.log.unlink(missing_ok=True)
            self.rig.run_dir.mkdir(exist_ok=True)
            wrapper = self.rig.mars / "vpn-helper"
            wrapper.unlink(missing_ok=True)
            if helper:
                wrapper.write_text(helper)
                wrapper.chmod(0o755)
            (self.rig.run_dir / "lan").unlink(missing_ok=True)
            self.rig.run_dir.rmdir()
            self.lan_tunnel(ALICE)
            self.rig.run("vpn-lan", "sync")
            self.assertEqual(self.rig.argvs()[:4], self.FLUSH, helper)
            self.assertFalse([a for a in self.rig.argvs() if "throw" in a and "replace" in a], helper)

    def test_a_second_run_waits_for_the_first(self):
        script = self.rig.mars / "vpn-lan"
        fd = os.open(script, os.O_RDONLY)
        self.addCleanup(os.close, fd)
        fcntl.flock(fd, fcntl.LOCK_EX)
        with self.assertRaises(subprocess.TimeoutExpired):
            self.rig.run("vpn-lan", "sync", timeout=1.5)
        self.assertEqual(self.rig.calls(), [])
        fcntl.flock(fd, fcntl.LOCK_UN)
        self.assertEqual(self.rig.run("vpn-lan", "sync").returncode, 0)
        self.assertEqual(self.rig.argvs(), self.FLUSH)


class RulesetsTheRealNftAccepts(RigCase):
    @classmethod
    def setUpClass(cls):
        cls.unshare = shutil.which("unshare", path="/usr/bin:/bin")
        cls.nft = shutil.which("nft", path="/usr/bin:/usr/sbin:/sbin")
        if not cls.unshare or not cls.nft:
            raise unittest.SkipTest("unshare or nft is not installed")
        try:
            works = subprocess.run([cls.unshare, "-rn", "/usr/bin/true"], capture_output=True, timeout=10).returncode == 0
        except (OSError, subprocess.TimeoutExpired):
            works = False
        if not works:
            raise unittest.SkipTest("unshare -rn fails here: no throwaway user+network namespace to check rulesets in")

    def setUp(self):
        super().setUp()
        reply_routes(self.rig)
        self.rig.reply("wg show alice fwmark", "0xca6c\n")

    def check(self, name, text):
        self.rig.log.unlink(missing_ok=True)
        self.rig.conf(name, text)
        self.rig.reply(f"ip link show dev {name}", code=1)
        result = self.rig.run("vpn-killswitch", "up", name)
        self.assertEqual(result.returncode, 0, result.stderr)
        ruleset = self.rig.root.path / "ruleset.nft"
        ruleset.write_text(self.rig.nft_script())
        checked = subprocess.run([self.unshare, "-rn", self.nft, "-c", "-f", str(ruleset)],
                                 stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=30)
        self.assertEqual(checked.returncode, 0, checked.stderr + ruleset.read_text())
        return self.rule_lines()

    def test_a_plain_profile_with_local_network_off(self):
        lines = self.check("alice", ALICE)
        self.assertIn("ip daddr 192.168.1.0/24 ip daddr @lan4 accept", lines)
        self.assertIn("meta mark 0xca6c accept", lines)

    def test_a_plain_profile_with_local_network_on(self):
        self.rig.run_dir.mkdir()
        (self.rig.run_dir / "lan").write_text("")
        self.assertIn("ip daddr @lan4 accept", self.check("alice", ALICE))

    def test_ipv6_and_mapped_dns_servers_and_several_endpoints(self):
        text = (ALICE.replace("DNS = 10.64.0.1, fd00::53", "DNS = fd00::53, ::ffff:1.2.3.4 10.64.0.1, 2001:db8::35")
                + "\n[Peer]\nPublicKey = Y2hhcmxpZQ==\nAllowedIPs = 10.1.0.0/16\nEndpoint = [2001:db8::9]:4500\n"
                + "\n[Peer]\nPublicKey = ZGF2ZQ==\nAllowedIPs = 10.2.0.0/16\nEndpoint = [::ffff:198.51.100.3]:443\n")
        lines = self.check("alice", text)
        self.assertIn(dns_rule("ip6", MAPPED), lines)
        self.assertEqual(len([l for l in lines if "udp dport" in l and "daddr" in l]), 3)

    def test_a_profile_without_dns_or_endpoints(self):
        self.check("alice", "[Interface]\nPrivateKey = a2V5\n[Peer]\nPublicKey = Ym9i\nAllowedIPs = 0.0.0.0/0\n")

    def test_every_kind_of_profile_name(self):
        for name in ("c=d+e.f-g", "-alice", "Bob_2", "0", "a" * 15, "1.2.3.4"):
            self.rig.reply(f"wg show {name} fwmark", "51820\n")
            lines = self.check(name, ALICE)
            self.assertEqual(lines.count(f'oifname "{name}" accept'), 2, name)


if __name__ == "__main__":
    unittest.main()
