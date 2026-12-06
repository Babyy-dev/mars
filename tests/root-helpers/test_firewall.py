import contextlib
import fcntl
import io
import os
import shutil
import socket
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

import support
from fakes_hotspot_power import Commands

firewall = support.load("firewall")
HOOK = support.HELPERS.parent / "pacman.d/hooks/mars-firewall-apps.hook"


def tuple_line(fields: str, comment: str = "") -> str:
    return f"### tuple ### {fields}" + (f" comment={comment.encode().hex()}" if comment else "") + "\n"


LINK = "".join(tuple_line(f"allow {proto} 41000:41255 0.0.0.0/0 any {source} Mars%20Link - in")
               for source in firewall.PRIVATE4 for proto in ("tcp", "udp"))
LINK6 = "".join(tuple_line(f"allow {proto} 41000:41255 ::/0 any {source} Mars%20Link - in")
                for source in firewall.PRIVATE6 for proto in ("tcp", "udp"))
HOTSPOT_APP = (tuple_line("allow any 53 0.0.0.0/0 any 0.0.0.0/0 Mars%20Hotspot - in_ap0")
               + tuple_line("allow udp 67 0.0.0.0/0 any 0.0.0.0/0 Mars%20Hotspot - in_ap0"))
HOTSPOT_ROUTE = tuple_line("route:allow any any 0.0.0.0/0 any 0.0.0.0/0 in_ap0", "Mars Hotspot")
HOTSPOT_ROUTE_OUT = tuple_line("route:allow any any 0.0.0.0/0 any 0.0.0.0/0 out_ap0", "Mars Hotspot")
HOTSPOT = HOTSPOT_APP + HOTSPOT_ROUTE + HOTSPOT_ROUTE_OUT
HOTSPOT6 = HOTSPOT.replace("0.0.0.0/0", "::/0")
ALLOW_HOTSPOT = ["allow", "in", "on", "ap0", "from", "any", "to", "any", "app", "Mars Hotspot"]
ROUTE_IN = ["route", "allow", "in", "on", "ap0", "from", "any", "to", "any", "comment", "Mars Hotspot"]
ROUTE_OUT = ["route", "allow", "out", "on", "ap0", "from", "any", "to", "any", "comment",
             "Mars Hotspot"]
ADD_HOTSPOT = [ALLOW_HOTSPOT, ROUTE_IN, ROUTE_OUT]
CHECK_HOTSPOT = ("firewall: allow Mars Hotspot on ap0\n"
                 "firewall: allow Mars Hotspot forwarded in on ap0\n"
                 "firewall: allow Mars Hotspot forwarded out on ap0\n")
OLD_LINK = "".join(tuple_line(f"allow {proto} 41000:41255 0.0.0.0/0 any {source} in", "mars-link")
                   for source in firewall.PRIVATE4 for proto in ("udp", "tcp"))
SSH = tuple_line("allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 SSH - in")
BLOCK = tuple_line("deny any any 0.0.0.0/0 any 0.0.0.0/0 in_+", firewall.BLOCK_COMMENT)
BLOCK6 = tuple_line("deny any any ::/0 any ::/0 in_+", firewall.BLOCK_COMMENT)
OWN_DENY = tuple_line("deny any any 0.0.0.0/0 any 0.0.0.0/0 in")
OWN_DENY_TO_ONE = tuple_line("deny any any 10.0.0.5 any 0.0.0.0/0 in_+")
OWN = (tuple_line("allow tcp 8088 0.0.0.0/0 any 0.0.0.0/0 in")
       + tuple_line("allow_log tcp 22 0.0.0.0/0 any 192.168.40.0/24 in", "ssh"))
OWN6 = tuple_line("allow tcp 8088 ::/0 any ::/0 in") + tuple_line("allow udp 8088 ::/0 any ::/0 in")
PROFILE = """\
# a comment ufw skips too
[Mars Link]
title=Mars Link
description=Phones and tablets you paired find and reach this computer
ports=41000:41255/tcp|41000:41255/udp

[Mars Hotspot]
title=Hotspot
description=Devices on this computer's hotspot get an address and look up names
ports=53|67/udp
"""
PREPEND4 = ["prepend", "deny", "in", "on", "+", "from", "0.0.0.0/0", "comment", firewall.BLOCK_COMMENT]
PREPEND6 = ["prepend", "deny", "in", "on", "+", "from", "::/0", "comment", firewall.BLOCK_COMMENT]
HEADER = "*filter\n:ufw-user-input - [0:0]\n### RULES ###\n\n"


class FirewallCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.rules, self.rules6 = root / "user.rules", root / "user6.rules"
        self.defaults = root / "default-ufw"
        self.ipv6(False)
        profiles = root / "applications.d"
        profiles.mkdir()
        (profiles / "mars").write_text(PROFILE)
        self.turned_on, self.profiles_updated = root / "state/firewall-on", root / "state/profiles"
        self.routed_denied = root / "state/firewall-routed-denied"
        self.turned_on.parent.mkdir()
        self.turned_on.touch()
        self.profiles_updated.write_text(PROFILE)
        self.own_pidfd = os.pidfd_open(os.getpid())
        self.addCleanup(os.close, self.own_pidfd)
        for name, value in (("RULES", {firewall.IPV4: str(self.rules),
                                       firewall.IPV6: str(self.rules6)}),
                            ("DEFAULTS", str(self.defaults)), ("PROFILES", str(profiles)),
                            ("MARS_PROFILES", str(profiles / "mars")),
                            ("TURNED_ON", str(self.turned_on)),
                            ("ROUTED_DENIED", str(self.routed_denied)),
                            ("PROFILES_UPDATED", str(self.profiles_updated)),
                            ("SETTINGS", str(root / "ufw.conf")),
                            ("LOCK", str(root / "lock"))):
            patcher = mock.patch.object(firewall, name, value)
            patcher.start()
            self.addCleanup(patcher.stop)
        which = mock.patch.object(shutil, "which", lambda name: f"/usr/bin/{name}")
        which.start()
        self.addCleanup(which.stop)
        self.running = True
        self.authorized = True
        self.packages = ""
        self.commands = Commands({
            ("ufw", "status"): (0, lambda argv: "Status: active\n" if self.running else "Status: inactive\n"),
            ("pkcheck", "--action-id"): (lambda argv: 0 if self.authorized else 3, ""),
            ("systemd-detect-virt", "-q"): (1, ""),
            ("pacman", "-Qq"): (0, lambda argv: "".join(
                f"{name}\n" for name in self.packages.split() if name in argv)),
        })
        installed = self.commands.installed()
        installed.__enter__()
        self.addCleanup(installed.__exit__, None, None, None)

    def ipv6(self, on: bool, forward: str = "DROP") -> None:
        self.defaults.write_text(f'IPV6={"yes" if on else "no"}\nDEFAULT_FORWARD_POLICY="{forward}"\n')

    def keep(self, rules: str, rules6: str = "") -> None:
        self.rules.write_text(HEADER + rules)
        self.rules6.write_text(HEADER + rules6)

    def ufw_runs(self):
        return [argv[1:] for argv in self.commands.argvs if argv[0] == "ufw" and argv[1] != "status"]

    def asked(self, request: str) -> str:
        return self.asked_by(request, firewall.Caller(os.getpid(), os.getuid(), self.own_pidfd))

    def asked_by(self, request: str, caller) -> str:
        return firewall.answer(request, lambda: caller)


class Reading(FirewallCase):
    def test_rules_group_by_profile_then_comment_then_port_with_ipv6_folded_in(self):
        self.keep(LINK + HOTSPOT + OWN, OWN6)
        state = firewall.state()
        self.assertEqual(state["on"], True)
        self.assertEqual(state["blocked"], False)
        self.assertEqual(state["allowed"], [
            {"id": "app:Mars Link", "name": "Mars Link",
             "about": "Phones and tablets you paired find and reach this computer",
             "ports": ["41000:41255/tcp", "41000:41255/udp"], "from": list(firewall.PRIVATE4),
             "place": ""},
            {"id": "app:Mars Hotspot", "name": "Hotspot",
             "about": "Devices on this computer's hotspot get an address and look up names",
             "ports": ["53", "67/udp"], "from": [], "place": "On the hotspot"},
            {"id": "port:8088", "name": None, "about": "", "ports": ["8088/tcp", "8088/udp"],
             "from": [], "place": ""},
            {"id": "comment:ssh", "name": "ssh", "about": "", "ports": ["22/tcp"],
             "from": ["192.168.40.0/24"], "place": ""},
        ])

    def test_block_all_is_found_by_its_shape_and_left_out_of_the_allowances(self):
        self.keep(BLOCK + OWN)
        state = firewall.state()
        self.assertTrue(state["blocked"])
        self.assertEqual([row["id"] for row in state["allowed"]], ["port:8088", "comment:ssh"])

    def test_a_deny_on_one_port_is_no_block_all(self):
        self.keep(tuple_line("deny tcp 25 0.0.0.0/0 any 0.0.0.0/0 in"))
        self.assertFalse(firewall.state()["blocked"])

    def test_a_deny_from_anywhere_of_the_persons_own_is_no_block_all(self):
        self.keep(OWN_DENY + OWN)
        self.assertFalse(firewall.state()["blocked"])

    def test_a_deny_on_every_interface_to_one_address_is_no_block_all(self):
        self.keep(OWN_DENY_TO_ONE + OWN)
        self.assertFalse(firewall.state()["blocked"])
        self.assertEqual(self.asked("unblock\n"), "ok")
        self.assertEqual(self.asked("block\n"), "ok")
        self.assertEqual(self.ufw_runs(), [PREPEND4])

    def test_a_deny_from_anywhere_below_another_rule_is_no_block_all(self):
        self.keep(OWN + BLOCK)
        self.assertFalse(firewall.state()["blocked"])

    def test_with_ipv6_block_all_is_first_in_both_files(self):
        self.ipv6(True)
        self.keep(BLOCK + OWN, OWN6)
        self.assertFalse(firewall.state()["blocked"])
        self.keep(BLOCK + OWN, BLOCK6 + OWN6)
        self.assertTrue(firewall.state()["blocked"])

    def test_a_rule_on_another_interface_says_which(self):
        self.keep(tuple_line("allow tcp 8088 0.0.0.0/0 any 0.0.0.0/0 in_wg0"))
        self.assertEqual(firewall.state()["allowed"][0]["place"], "On wg0")

    def test_a_row_on_the_hotspot_and_everywhere_says_both(self):
        self.keep(tuple_line("allow tcp 8088 0.0.0.0/0 any 0.0.0.0/0 in_ap0")
                  + tuple_line("allow udp 8088 0.0.0.0/0 any 0.0.0.0/0 in"))
        self.assertEqual(firewall.state()["allowed"][0]["place"], "On the hotspot and every network")

    def test_ipv6_private_sources_read_as_written(self):
        self.ipv6(True)
        self.keep(LINK, LINK6)
        self.assertEqual(firewall.state()["allowed"][0]["from"],
                         [*firewall.PRIVATE4, *firewall.PRIVATE6])

    def test_missing_rules_files_read_as_none(self):
        self.running = False
        self.assertEqual(firewall.state(), {"on": False, "blocked": False, "allowed": []})

    def test_status_answers_anyone_without_asking_polkit(self):
        self.keep(OWN)
        answer = self.asked("status\n")
        self.assertTrue(answer.startswith('ok {"on":true,"blocked":false,"allowed":[{"id":"port:8088"'))
        self.assertEqual(self.commands.given("pkcheck"), [])

    def test_status_waits_for_a_change_to_finish_writing_the_rules(self):
        self.keep(OWN)
        answers = []
        with open(firewall.LOCK, "w", encoding="ascii") as change:
            fcntl.flock(change, fcntl.LOCK_EX)
            reading = threading.Thread(target=lambda: answers.append(self.asked("status\n")))
            reading.start()
            reading.join(0.3)
            self.assertTrue(reading.is_alive())
        reading.join(5)
        self.assertTrue(answers[0].startswith("ok {"))

    def test_status_reads_beside_another_read(self):
        self.keep(OWN)
        with open(firewall.LOCK, "w", encoding="ascii") as other_read:
            fcntl.flock(other_read, fcntl.LOCK_SH)
            self.assertTrue(self.asked("status\n").startswith("ok {"))


class Changing(FirewallCase):
    def test_anything_but_a_verb_is_refused_and_nothing_runs(self):
        self.keep("")
        for request in ("", "\n", "enable\n", "on off\n", "on\x00\n", "--force enable\n",
                        "reset\n", "allow 22\n", "on\nblock\n", "ON\n"):
            with self.subTest(request=request):
                self.assertEqual(self.asked(request), "refused: not a firewall request")
        self.assertEqual(self.ufw_runs(), [])
        self.assertEqual(self.commands.given("pkcheck"), [])

    def test_blocking_while_its_rule_is_lower_down_moves_it_first(self):
        self.keep(OWN + BLOCK)
        self.assertEqual(self.asked("block\n"), "ok")
        self.assertEqual(self.ufw_runs(), [["delete", *PREPEND4[1:7]], PREPEND4])

    def test_blocking_with_ipv6_prepends_in_each_family_lacking_it_only(self):
        self.ipv6(True)
        self.keep(OWN, OWN6)
        self.assertEqual(self.asked("block\n"), "ok")
        self.keep(BLOCK + OWN, OWN6 + BLOCK6)
        self.assertEqual(self.asked("block\n"), "ok")
        self.assertEqual(self.ufw_runs(), [PREPEND4, PREPEND6, ["delete", *PREPEND6[1:7]], PREPEND6])

    def test_block_all_first_in_one_family_only_reads_off_and_unblocking_deletes_it(self):
        self.ipv6(True)
        self.keep(BLOCK + OWN, OWN6)
        self.assertFalse(firewall.state()["blocked"])
        self.assertEqual(self.asked("unblock\n"), "ok")
        self.assertEqual(self.ufw_runs(), [firewall.UNBLOCK])

    def test_unblocking_with_block_all_first_in_no_family_ufw_uses_runs_nothing(self):
        self.keep(OWN, BLOCK6 + OWN6)
        self.assertEqual(self.asked("unblock\n"), "ok")
        self.assertEqual(self.ufw_runs(), [])

    def test_blocking_and_unblocking_leave_the_persons_own_deny_alone(self):
        self.keep(OWN + OWN_DENY)
        self.assertEqual(self.asked("block\n"), "ok")
        self.keep(BLOCK + OWN + OWN_DENY)
        self.assertEqual(self.asked("unblock\n"), "ok")
        self.assertEqual(self.ufw_runs(), [PREPEND4, firewall.UNBLOCK])

    def test_blocking_prepends_one_deny_after_polkit_says_yes(self):
        self.keep(LINK)
        self.assertEqual(self.asked("block\n"), "ok")
        pkcheck = [argv for argv in self.commands.argvs if argv[0] == "pkcheck"]
        self.assertEqual(pkcheck[0][:3], ["pkcheck", "--action-id", firewall.PROTECT])
        self.assertTrue(pkcheck[0][4].startswith(f"{os.getpid()},"))
        self.assertTrue(pkcheck[0][4].endswith(f",{os.getuid()}"))
        self.assertEqual(self.ufw_runs(), [PREPEND4])

    def test_opening_asks_for_the_open_action_and_a_no_is_denied(self):
        self.keep(BLOCK)
        self.authorized = False
        self.assertEqual(self.asked("unblock\n"), "denied")
        pkcheck = [argv for argv in self.commands.argvs if argv[0] == "pkcheck"]
        self.assertEqual(pkcheck[0][2], firewall.OPEN)
        self.assertEqual(self.ufw_runs(), [])

    def test_turning_off_and_on(self):
        self.keep("")
        self.assertEqual(self.asked("off\n"), "ok")
        self.running = False
        self.assertEqual(self.asked("on\n"), "ok")
        self.assertEqual(self.ufw_runs(), [["disable"], ["--force", "enable"]])

    def test_the_first_turning_on_puts_the_allowances_in_place_then_sets_apply_s_defaults(self):
        self.keep(LINK)
        self.running = False
        self.turned_on.unlink()
        self.commands.answers[("systemctl", "is-enabled")] = (1, "")
        self.assertEqual(self.asked("on\n"), "ok")
        self.assertEqual(self.ufw_runs(), [
            *ADD_HOTSPOT,
            *firewall.TURN_ON_DEFAULTS, firewall.ENABLE,
        ])
        self.assertIn(["systemctl", "enable", "-q", "ufw.service"], self.commands.argvs)
        self.assertTrue(self.turned_on.exists())

    def test_in_a_container_the_first_turning_on_leaves_ufw_on_from_the_next_boot(self):
        self.keep(LINK)
        self.running = False
        self.turned_on.unlink()
        settings = Path(firewall.SETTINGS)
        settings.write_text("# ufw.conf\nENABLED=no\nLOGLEVEL=low\n")
        self.commands.answers[("systemd-detect-virt", "-q")] = (0, "")
        self.assertEqual(self.asked("on\n"), "ok")
        self.assertEqual(self.ufw_runs(), [*ADD_HOTSPOT, *firewall.TURN_ON_DEFAULTS])
        self.assertEqual(settings.read_text(), "# ufw.conf\nLOGLEVEL=low\nENABLED=yes\n")
        self.assertTrue(self.turned_on.exists())

    def test_the_first_turning_on_is_refused_while_an_allowance_fails(self):
        self.keep(LINK)
        self.running = False
        self.turned_on.unlink()
        self.commands.answers[("ufw", "allow")] = (1, "")
        self.assertEqual(self.asked("on\n"), "not turned on, an allowance failed: "
                                              "allow Mars Hotspot on ap0: ufw allow failed")
        self.assertEqual([run[0] for run in self.ufw_runs()], ["allow", "route", "route"])
        self.assertFalse(self.turned_on.exists())

    def test_a_state_folder_that_cant_be_made_is_answered(self):
        self.keep(LINK + HOTSPOT)
        self.running = False
        blocker = Path(self.tmp.name) / "not-a-folder"
        blocker.touch()
        with mock.patch.object(firewall, "TURNED_ON", str(blocker / "firewall-on")):
            answer = self.asked("on\n")
        self.assertTrue(answer.startswith(f"{blocker / 'firewall-on'} not written: "))

    def test_what_is_already_so_answers_ok_without_asking(self):
        self.keep(BLOCK)
        self.assertEqual(self.asked("on\n"), "ok")
        self.assertEqual(self.asked("block\n"), "ok")
        self.assertEqual(self.commands.given("pkcheck"), [])
        self.assertEqual(self.ufw_runs(), [])

    def test_a_caller_that_is_gone_is_denied_without_asking(self):
        self.keep("")
        child = os.fork()
        if child == 0:
            os._exit(0)
        pidfd = os.pidfd_open(child)
        self.addCleanup(os.close, pidfd)
        os.waitpid(child, 0)
        for caller in (firewall.Caller(child, os.getuid(), pidfd),
                       firewall.Caller(os.getpid(), os.getuid(), pidfd)):
            with self.subTest(caller=caller):
                self.assertEqual(self.asked_by("block\n", caller), "denied")
        self.assertEqual(self.commands.given("pkcheck"), [])
        self.assertEqual(self.ufw_runs(), [])

    def test_a_caller_is_named_by_its_real_uid_not_its_proc_entrys_owner(self):
        self.keep("")
        real_stat = os.stat
        root_owned = os.stat_result((0o40555, 0, 0, 0, 0, 0, 0, 0, 0, 0))
        with mock.patch.object(os, "stat", lambda path, *args, **kwargs: (
                root_owned if str(path).startswith("/proc/") else real_stat(path, *args, **kwargs))):
            self.assertEqual(self.asked("block\n"), "ok")

    def test_a_pid_of_another_user_is_denied(self):
        self.keep("")
        pidfd = os.pidfd_open(1)
        self.addCleanup(os.close, pidfd)
        self.assertEqual(self.asked_by("block\n", firewall.Caller(1, os.getuid(), pidfd)), "denied")
        self.assertEqual(self.commands.given("pkcheck"), [])

    def test_a_caller_that_cant_be_named_is_denied(self):
        self.keep("")

        def unnamed():
            raise OSError("no SO_PEERPIDFD")
        self.assertEqual(firewall.answer("block\n", unnamed), "denied")
        self.assertEqual(self.ufw_runs(), [])

    def test_the_peer_is_named_by_pid_uid_and_a_pidfd_of_its_own(self):
        ours, theirs = socket.socketpair()
        self.addCleanup(ours.close)
        self.addCleanup(theirs.close)
        with mock.patch.object(sys, "stdin", ours):
            caller = firewall.peer()
        self.addCleanup(os.close, caller.pidfd)
        self.assertEqual((caller.pid, caller.uid), (os.getpid(), os.getuid()))
        self.assertEqual(firewall.pid_of(caller.pidfd), os.getpid())
        self.assertTrue(firewall.alive(caller.pidfd))

    def test_without_ufw_every_request_says_so(self):
        with mock.patch.object(shutil, "which", lambda name: None):
            self.assertEqual(self.asked("status\n"), firewall.NOT_INSTALLED)
            self.assertEqual(self.asked("off\n"), firewall.NOT_INSTALLED)
        self.assertEqual(self.commands.argvs, [])


class Allowances(FirewallCase):
    def run_main(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = firewall.main(list(args))
        return code, out.getvalue(), err.getvalue()

    def test_the_old_link_rules_give_way_to_the_profile_and_the_hotspot_is_added(self):
        self.keep(OLD_LINK)
        code, _, _ = self.run_main("apply")
        self.assertEqual(code, 0)
        runs = self.ufw_runs()
        self.assertEqual(runs[:6], [["delete", "allow", "proto", proto, "from", source, "to", "any",
                                     "port", "41000:41255"]
                                    for source in firewall.PRIVATE4 for proto in ("udp", "tcp")])
        self.assertEqual(runs[6:], [
            *(["allow", "from", source, "to", "any", "app", "Mars Link"] for source in firewall.PRIVATE4),
            *ADD_HOTSPOT,
        ])

    def test_with_ipv6_mars_link_is_allowed_from_its_private_ranges_too(self):
        self.ipv6(True)
        self.keep(LINK + HOTSPOT, HOTSPOT6)
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["allow", "from", source, "to", "any", "app", "Mars Link"]
                                           for source in firewall.PRIVATE6])
        self.keep(LINK + HOTSPOT, LINK6 + HOTSPOT6)
        self.assertEqual(self.run_main("check"), (0, "", ""))

    def test_ipv6_turned_on_after_apply_adds_the_ipv6_rules_of_rules_from_anywhere(self):
        self.packages = "openssh\n"
        self.keep(LINK + HOTSPOT + SSH)
        self.assertEqual(self.run_main("check"), (0, "", ""))
        self.ipv6(True)
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [
            *(["allow", "from", source, "to", "any", "app", "Mars Link"] for source in firewall.PRIVATE6),
            *ADD_HOTSPOT,
            ["allow", "from", "any", "to", "any", "app", "SSH"],
        ])
        self.keep(LINK + HOTSPOT + SSH, LINK6 + HOTSPOT6 + SSH.replace("0.0.0.0/0", "::/0"))
        self.assertEqual(self.run_main("check"), (0, "", ""))

    def test_block_all_set_before_ipv6_was_turned_on_is_put_first_over_ipv6_too(self):
        self.ipv6(True)
        self.keep(BLOCK + LINK + HOTSPOT, LINK6 + HOTSPOT6 + BLOCK6)
        self.assertEqual(self.run_main("check")[1],
                         "firewall: block all incoming over IPv6 too (Block all is on)\n")
        self.assertEqual(self.run_main("apply")[0], 0)
        self.assertEqual(self.ufw_runs(), [["delete", *PREPEND6[1:7]], PREPEND6])
        self.keep(BLOCK + LINK + HOTSPOT, BLOCK6 + LINK6 + HOTSPOT6)
        self.assertEqual(self.run_main("check"), (0, "", ""))

    def test_block_all_in_neither_family_is_left_alone_by_apply(self):
        self.ipv6(True)
        self.keep(LINK + HOTSPOT + BLOCK, LINK6 + HOTSPOT6)
        self.assertEqual(self.run_main("check"), (0, "", ""))

    def test_an_allowance_to_one_address_only_is_not_mars_s(self):
        self.keep(LINK + HOTSPOT_APP.replace("0.0.0.0/0 any 0.0.0.0/0", "10.0.0.5 any 0.0.0.0/0")
                  + HOTSPOT_ROUTE + HOTSPOT_ROUTE_OUT)
        self.assertEqual(self.run_main("check")[1], "firewall: allow Mars Hotspot on ap0\n")

    def test_the_hotspot_s_route_rules_are_added_in_each_family_then_kept(self):
        self.ipv6(True)
        self.keep(LINK + HOTSPOT_APP + HOTSPOT_ROUTE, LINK6 + HOTSPOT_APP.replace("0.0.0.0/0", "::/0"))
        self.assertEqual(self.run_main("check")[1],
                         "firewall: allow Mars Hotspot forwarded in on ap0\n"
                         "firewall: allow Mars Hotspot forwarded out on ap0\n")
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [ROUTE_IN, ROUTE_OUT])
        self.keep(LINK + HOTSPOT, LINK6 + HOTSPOT6)
        self.commands.argvs.clear()
        self.assertEqual(self.run_main("check"), (0, "", ""))
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [])

    def test_a_route_rule_on_ap0_of_another_comment_or_way_is_not_the_hotspot_s(self):
        self.keep(LINK + HOTSPOT_APP + HOTSPOT_ROUTE.replace("in_ap0", "out_ap0")
                  + tuple_line("route:allow any any 0.0.0.0/0 any 0.0.0.0/0 in_ap0", "mine"))
        self.assertEqual(self.run_main("check")[1],
                         "firewall: allow Mars Hotspot forwarded in on ap0\n")

    def test_a_machine_on_routed_allow_is_denied_once_the_route_rules_are_held(self):
        self.ipv6(False, forward="ACCEPT")
        self.keep(LINK + HOTSPOT_APP + HOTSPOT_ROUTE)
        self.assertEqual(self.run_main("check")[1],
                         "firewall: allow Mars Hotspot forwarded out on ap0\n"
                         "firewall: forward only what a route rule allows (the hotspot's)\n")
        self.assertEqual(self.run_main("apply")[0], 0)
        self.assertEqual(self.ufw_runs(), [ROUTE_OUT, ["default", "deny", "routed"]])
        self.assertTrue(self.routed_denied.exists())
        self.keep(LINK + HOTSPOT)
        self.assertEqual(self.run_main("check"), (0, "", ""))

    def test_routed_stays_allowed_while_a_route_rule_failed(self):
        self.ipv6(False, forward="ACCEPT")
        self.keep(LINK + HOTSPOT_APP)
        self.commands.answers[("ufw", "route")] = (1, "")
        code, _, err = self.run_main("apply")
        self.assertEqual(code, 1)
        self.assertEqual([run[0] for run in self.ufw_runs()], ["route", "route"])
        self.assertIn("firewall: forward only what a route rule allows (the hotspot's): not done",
                      err)
        self.assertFalse(self.routed_denied.exists())

    def test_routed_allowed_again_after_the_migration_or_by_a_person_on_ufw_s_own_stays(self):
        self.ipv6(False, forward="ACCEPT")
        self.keep(LINK + HOTSPOT)
        self.routed_denied.touch()
        self.assertEqual(self.run_main("check"), (0, "", ""))
        self.routed_denied.unlink()
        self.turned_on.unlink()
        self.assertNotIn("forward only", self.run_main("check")[1])

    def test_the_hotspot_s_old_route_rule_is_no_longer_deleted(self):
        self.keep(LINK + HOTSPOT)
        self.run_main("apply")
        self.assertNotIn("delete", [run[0] for run in self.ufw_runs()])

    def test_nothing_runs_when_every_allowance_is_there(self):
        self.keep(LINK + HOTSPOT)
        self.assertEqual(self.run_main("check"), (0, "", ""))
        self.assertEqual(self.run_main("apply")[0], 0)
        self.assertEqual(self.ufw_runs(), [])
        self.assertEqual([argv for argv in self.commands.argvs if argv[0] == "systemctl"],
                         [["systemctl", "is-enabled", "-q", "ufw.service"]] * 2)

    def test_localsend_is_allowed_while_installed_and_dropped_after(self):
        self.keep(LINK + HOTSPOT)
        self.packages = "localsend-bin\n"
        self.run_main("apply")
        added = [["allow", "from", source, "to", "any", "app", "LocalSend"] for source in firewall.PRIVATE4]
        self.assertEqual(self.ufw_runs(), added)
        self.keep(LINK + HOTSPOT + "".join(
            tuple_line(f"allow {proto} 53317 0.0.0.0/0 any {source} LocalSend - in")
            for source in firewall.PRIVATE4 for proto in ("tcp", "udp")))
        self.packages = ""
        self.commands.argvs.clear()
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["delete", *rule] for rule in added])

    def test_ssh_is_allowed_from_anywhere_while_openssh_is_installed(self):
        self.keep(LINK + HOTSPOT)
        self.packages = "openssh\n"
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["allow", "from", "any", "to", "any", "app", "SSH"]])
        self.keep(LINK + HOTSPOT + SSH, SSH.replace("0.0.0.0/0", "::/0"))
        self.commands.argvs.clear()
        self.packages = ""
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["delete", "allow", "from", "any", "to", "any", "app", "SSH"]])

    def test_check_lists_what_apply_would_do_and_changes_nothing(self):
        self.keep(LINK)
        code, out, _ = self.run_main("check")
        self.assertEqual(code, 0)
        self.assertEqual(out, CHECK_HOTSPOT)
        self.assertEqual(self.ufw_runs(), [])

    def test_the_first_apply_turns_ufw_on_after_the_allowances_and_notes_it(self):
        self.keep(LINK)
        self.turned_on.unlink()
        self.assertEqual(self.run_main("check")[1],
                         CHECK_HOTSPOT + "firewall: turn on (nothing comes in but what Mars allows)\n")
        self.assertEqual(self.run_main("apply")[0], 0)
        self.assertEqual(self.ufw_runs(), [
            *ADD_HOTSPOT,
            ["default", "deny", "incoming"], ["default", "allow", "outgoing"],
            ["default", "deny", "routed"], ["--force", "enable"],
        ])
        self.assertTrue(self.turned_on.exists())
        self.assertTrue(self.routed_denied.exists())
        self.commands.argvs.clear()
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), ADD_HOTSPOT)

    def test_a_first_apply_in_a_container_updates_the_rules_before_ufw_is_on_from_boot(self):
        self.keep(LINK)
        self.turned_on.unlink()
        self.profiles_updated.unlink()
        settings = Path(firewall.SETTINGS)
        settings.write_text("ENABLED=no\n")
        self.commands.answers[("systemd-detect-virt", "-q")] = (0, "")
        self.assertEqual(self.run_main("apply")[0], 0)
        self.assertEqual(self.ufw_runs(), [
            *ADD_HOTSPOT, ["app", "update", "all"], *firewall.TURN_ON_DEFAULTS,
        ])
        self.assertEqual(settings.read_text(), "ENABLED=yes\n")

    def test_turning_on_that_fails_is_tried_again(self):
        self.keep(LINK + HOTSPOT)
        self.turned_on.unlink()
        self.commands.answers[("ufw", "--force")] = (1, "")
        self.assertEqual(self.run_main("apply")[0], 1)
        self.assertFalse(self.turned_on.exists())

    def test_changed_profiles_update_the_rules_that_name_them_once(self):
        self.keep(LINK + HOTSPOT)
        self.profiles_updated.write_text("[Mars Link]\nports=41000/tcp\n")
        self.assertEqual(self.run_main("check")[1],
                         "firewall: update the rules of Mars's changed app profiles\n")
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["app", "update", "all"]])
        self.assertEqual(self.profiles_updated.read_text(), PROFILE)
        self.commands.argvs.clear()
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [])

    def test_ufw_service_is_enabled_when_it_isnt(self):
        self.keep(LINK + HOTSPOT)
        self.commands.answers[("systemctl", "is-enabled")] = (1, "")
        self.assertEqual(self.run_main("check")[1],
                         "firewall: enable ufw.service (its rules at every boot)\n")
        self.run_main("apply")
        self.assertIn(["systemctl", "enable", "-q", "ufw.service"], self.commands.argvs)

    def test_ufw_isnt_turned_on_while_an_allowance_failed(self):
        self.keep(LINK)
        self.turned_on.unlink()
        self.profiles_updated.write_text("[Mars Link]\nports=41000/tcp\n")
        self.commands.answers[("ufw", "allow")] = (1, "")
        code, _, err = self.run_main("apply")
        self.assertEqual(code, 1)
        self.assertEqual([run[0] for run in self.ufw_runs()], ["allow", "route", "route"])
        self.assertIn("firewall: turn on (nothing comes in but what Mars allows): not done", err)
        self.assertFalse(self.turned_on.exists())

    def test_the_hook_keeps_the_allowances_and_profiles_but_never_turns_ufw_on(self):
        self.ipv6(True)
        self.keep(BLOCK + LINK, LINK6 + HOTSPOT6)
        self.turned_on.unlink()
        self.profiles_updated.write_text("[Mars Link]\nports=41000/tcp\n")
        self.commands.answers[("systemctl", "is-enabled")] = (1, "")
        self.assertEqual(self.run_main("apply", "--hook")[0], 0)
        self.assertEqual(self.ufw_runs(), [*ADD_HOTSPOT, ["app", "update", "all"]])
        self.assertFalse(self.turned_on.exists())
        self.assertFalse(self.routed_denied.exists())
        self.assertNotIn(["systemctl", "enable", "-q", "ufw.service"], self.commands.argvs)

    def test_the_hook_leaves_denying_routed_to_apply(self):
        self.ipv6(False, forward="ACCEPT")
        self.keep(LINK + HOTSPOT)
        self.assertEqual(self.run_main("apply", "--hook")[0], 0)
        self.assertEqual(self.ufw_runs(), [])
        self.assertFalse(self.routed_denied.exists())
        self.run_main("apply")
        self.assertEqual(self.ufw_runs(), [["default", "deny", "routed"]])

    def test_the_hook_without_ufw_is_quiet(self):
        with mock.patch.object(shutil, "which", lambda name: None):
            self.assertEqual(self.run_main("apply", "--hook"), (0, "", ""))
            self.assertEqual(self.run_main("apply")[0], 1)
        self.assertEqual(self.commands.argvs, [])

    def test_a_failing_ufw_is_reported_and_apply_fails(self):
        self.keep(LINK)
        self.commands.answers[("ufw", "allow")] = (1, "")
        code, _, err = self.run_main("apply")
        self.assertEqual(code, 1)
        self.assertIn("firewall: allow Mars Hotspot on ap0: ufw allow failed", err)


class Hook(unittest.TestCase):
    def test_the_hook_targets_the_packages_the_helper_allows_for(self):
        targets = [line.partition("=")[2].strip() for line in HOOK.read_text().splitlines()
                   if line.partition("=")[0].strip() == "Target"]
        packages = [*firewall.SSH_PACKAGES,
                    *(name for names in firewall.PRIVATE_APPS.values() for name in names)]
        self.assertEqual(sorted(targets), sorted(packages))


class Parsing(unittest.TestCase):
    def test_a_line_that_is_no_tuple_or_has_the_wrong_length_is_skipped(self):
        for line in ("-A ufw-user-input -j ACCEPT\n", "### tuple ### allow tcp 22\n",
                     "### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 x y in extra\n"):
            with self.subTest(line=line):
                self.assertIsNone(firewall.parsed(line, firewall.IPV4))

    def test_a_comment_that_is_not_hex_reads_as_none(self):
        rule = firewall.parsed("### tuple ### allow tcp 22 0.0.0.0/0 any 0.0.0.0/0 in comment=zz\n",
                               firewall.IPV4)
        self.assertEqual(rule.comment, "")

    def test_a_routed_rule_between_two_interfaces_keeps_the_one_it_comes_in_on(self):
        rule = firewall.parsed("### tuple ### route:allow any any 0.0.0.0/0 any 0.0.0.0/0 in_ap0!out_wlan0\n",
                               firewall.IPV4)
        self.assertTrue(rule.route)
        self.assertEqual(rule.interface, "ap0")


if __name__ == "__main__":
    unittest.main()
