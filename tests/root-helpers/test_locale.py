import select
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

import support
from fakes_hotspot_power import Commands

locale = support.load("locale")

SUPPORTED_TEXT = """\
en_US.UTF-8 UTF-8
en_US ISO-8859-1
de_DE.UTF-8 UTF-8
de_DE ISO-8859-1
de_DE@euro ISO-8859-15
fr_FR.UTF-8 UTF-8
sr_RS@latin UTF-8
nl_NL ISO-8859-1
"""
GEN_TEXT = """\
# Configuration file for locale-gen
#
#de_DE ISO-8859-1
#de_DE.UTF-8 UTF-8
#en_US ISO-8859-1
en_US.UTF-8 UTF-8
#fr_FR.UTF-8 UTF-8
#sr_RS@latin UTF-8
"""
STORED = {"en_US.UTF-8": "en_US.utf8", "de_DE.UTF-8": "de_DE.utf8", "fr_FR.UTF-8": "fr_FR.utf8",
          "sr_RS@latin": "sr_RS@latin"}
REFUSED = "refused: not a UTF-8 locale this system lists"


class Archive:
    def __init__(self, have):
        self.have = set(have)
        self.made = []
        self.deleted = []
        self.fail = set()

    def locale_a(self, argv):
        return "C\nC.utf8\nPOSIX\n" + "".join(f"{name}\n" for name in sorted(self.have))

    def localedef(self, argv):
        if argv[1] == "--delete-from-archive":
            self.deleted.append(argv[2:])
            self.have -= set(argv[2:])
        else:
            self.made.append(argv)
            if argv[-1] not in self.fail:
                self.have.add(STORED[argv[-1]])
        return ""


class LocaleCase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        root = Path(self.tmp.name)
        self.paths = {
            "SUPPORTED": root / "SUPPORTED",
            "LOCALE_GEN": root / "locale.gen",
            "LOCALE_CONF": root / "locale.conf",
            "SOURCES": root / "locales",
            "OVERRIDES": root / "local-locales",
            "ALIASES": root / "locale.alias",
            "MADE_HERE": root / "mars-made",
        }
        self.paths["SUPPORTED"].write_text(SUPPORTED_TEXT)
        self.paths["LOCALE_GEN"].write_text(GEN_TEXT)
        self.paths["SOURCES"].mkdir()
        self.paths["OVERRIDES"].mkdir()
        for name, path in self.paths.items():
            patcher = mock.patch.object(locale, name, str(path))
            patcher.start()
            self.addCleanup(patcher.stop)
        self.archive = Archive({"en_US.utf8"})
        self.commands = Commands({("locale", "-a"): (0, self.archive.locale_a)})
        real_run = self.commands.run

        def run(argv, *args, **kwargs):
            if argv[0] == "localedef":
                self.archive.localedef(list(argv))
            return real_run(argv, *args, **kwargs)

        self.commands.run = run
        installed = self.commands.installed()
        installed.__enter__()
        self.addCleanup(installed.__exit__, None, None, None)

    def gen(self):
        return self.paths["LOCALE_GEN"].read_text()

    def made_here(self):
        return self.paths["MADE_HERE"].read_text()


class Refusals(LocaleCase):
    def test_anything_but_two_listed_utf8_names_is_refused_and_nothing_runs(self):
        for request in ("", "\n", "en_US.UTF-8\n", "en_US.UTF-8 de_DE.UTF-8 fr_FR.UTF-8\n",
                        "en_US de_DE.UTF-8\n", "de_DE@euro en_US.UTF-8\n", "nl_NL nl_NL\n",
                        "xx_XX.UTF-8 en_US.UTF-8\n", "../../../etc/passwd en_US.UTF-8\n",
                        "/etc/shadow en_US.UTF-8\n", "-i en_US.UTF-8\n", "--help en_US.UTF-8\n",
                        "UTF-8 en_US.UTF-8\n", "en_us.utf-8 en_US.UTF-8\n",
                        "en_US.UTF-8\x00 en_US.UTF-8\n", "en_US.UTF-8 de_DE.UTF-8\nfr_FR.UTF-8\n",
                        "en_US.UTF-8 �\n"):
            with self.subTest(request=request):
                self.assertEqual(locale.answer(request), REFUSED)
        self.assertEqual(self.commands.argvs, [])
        self.assertEqual(self.gen(), GEN_TEXT)
        self.assertFalse(self.paths["MADE_HERE"].exists())

    def test_a_name_listed_only_with_another_charset_is_refused(self):
        self.assertEqual(locale.answer("nl_NL en_US.UTF-8\n"), REFUSED)
        self.assertEqual(self.commands.argvs, [])


class Making(LocaleCase):
    def test_a_missing_locale_is_made_with_one_localedef_and_turned_on(self):
        self.assertEqual(locale.answer("en_US.UTF-8 de_DE.UTF-8\n"), "ok")
        self.assertEqual(self.archive.made, [
            ["localedef", "-i", "de_DE", "-c", "-f", "UTF-8", "-A", str(self.paths["ALIASES"]), "de_DE.UTF-8"]])
        self.assertEqual(self.gen(), GEN_TEXT.replace("#de_DE.UTF-8 UTF-8", "de_DE.UTF-8 UTF-8"))
        self.assertEqual(self.made_here(), "de_DE.UTF-8\n")
        self.assertEqual(self.archive.deleted, [])

    def test_locales_already_in_the_archive_are_not_remade(self):
        self.archive.have |= {"de_DE.utf8"}
        self.assertEqual(locale.answer("de_DE.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.archive.made, [])
        self.assertEqual(self.made_here(), "")

    def test_a_name_with_a_modifier_comes_from_its_own_source(self):
        (self.paths["SOURCES"] / "sr_RS@latin").write_text("")
        self.assertEqual(locale.answer("sr_RS@latin en_US.UTF-8\n"), "ok")
        self.assertEqual(self.archive.made[0][:3], ["localedef", "-i", "sr_RS@latin"])
        self.assertEqual(self.archive.made[0][-1], "sr_RS@latin")
        self.assertIn("\nsr_RS@latin UTF-8\n", self.gen())

    def test_an_admin_override_source_is_preferred(self):
        (self.paths["OVERRIDES"] / "de_DE").write_text("")
        self.assertEqual(locale.answer("de_DE.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.archive.made[0][:3], ["localedef", "-i", str(self.paths["OVERRIDES"] / "de_DE")])

    def test_the_examples_in_locale_gens_header_stay_comments(self):
        header = "# Each line is of the form:\n#\n#  Examples:\n#  de_DE.UTF-8 UTF-8\n# fr_FR.UTF-8 UTF-8\n"
        self.paths["LOCALE_GEN"].write_text(header + GEN_TEXT)
        self.paths["MADE_HERE"].write_text("fr_FR.UTF-8\n")
        self.assertEqual(locale.answer("de_DE.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.gen(), header + GEN_TEXT.replace("#de_DE.UTF-8 UTF-8", "de_DE.UTF-8 UTF-8"))

    def test_a_name_locale_gen_lacks_is_added_as_its_own_line(self):
        self.paths["LOCALE_GEN"].write_text("# only comments\n")
        self.assertEqual(locale.answer("fr_FR.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.gen(), "# only comments\nen_US.UTF-8 UTF-8\nfr_FR.UTF-8 UTF-8\n")

    def test_a_localedef_that_makes_nothing_is_reported_and_nothing_is_recorded(self):
        self.archive.fail.add("de_DE.UTF-8")
        answer = locale.answer("de_DE.UTF-8 en_US.UTF-8\n")
        self.assertTrue(answer.startswith("localedef couldn't make de_DE.UTF-8"), answer)
        self.assertEqual(self.gen(), GEN_TEXT)
        self.assertFalse(self.paths["MADE_HERE"].exists())


class Unmaking(LocaleCase):
    def test_a_locale_made_here_and_no_longer_wanted_is_turned_off_and_deleted(self):
        self.paths["MADE_HERE"].write_text("de_DE.UTF-8\n")
        self.paths["LOCALE_GEN"].write_text(GEN_TEXT.replace("#de_DE.UTF-8 UTF-8", "de_DE.UTF-8 UTF-8"))
        self.archive.have |= {"de_DE.utf8"}
        self.assertEqual(locale.answer("fr_FR.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.gen(), GEN_TEXT.replace("#fr_FR.UTF-8 UTF-8", "fr_FR.UTF-8 UTF-8"))
        self.assertEqual(self.made_here(), "fr_FR.UTF-8\n")
        self.assertEqual(self.archive.deleted, [["de_DE.utf8"]])

    def test_a_locale_the_system_had_before_is_never_removed(self):
        self.archive.have |= {"de_DE.utf8"}
        self.paths["LOCALE_GEN"].write_text(GEN_TEXT.replace("#de_DE.UTF-8 UTF-8", "de_DE.UTF-8 UTF-8"))
        self.assertEqual(locale.answer("fr_FR.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertIn("\nde_DE.UTF-8 UTF-8\n", self.gen())
        self.assertEqual(self.archive.deleted, [])

    def test_a_locale_made_here_but_set_in_locale_conf_stays(self):
        self.paths["MADE_HERE"].write_text("de_DE.UTF-8\n")
        self.paths["LOCALE_CONF"].write_text('LANG=en_US.UTF-8\nLC_TIME="de_DE.UTF-8"\n')
        self.archive.have |= {"de_DE.utf8"}
        self.assertEqual(locale.answer("fr_FR.UTF-8 en_US.UTF-8\n"), "ok")
        self.assertEqual(self.made_here(), "de_DE.UTF-8\nfr_FR.UTF-8\n")
        self.assertEqual(self.archive.deleted, [])


class AsService(unittest.TestCase):
    def start(self):
        return subprocess.Popen([sys.executable, "-I", "-B", str(support.HELPERS / "locale")],
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def test_a_caller_that_never_sends_a_line_is_cut_off_within_seconds(self):
        proc = self.start()
        self.addCleanup(proc.stdin.close)
        started = time.monotonic()
        try:
            proc.wait(timeout=9)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            self.fail("the helper still waited for a request after 9 s")
        self.assertLess(time.monotonic() - started, 9)
        self.assertEqual(proc.returncode, -signal.SIGALRM)
        self.assertEqual(proc.stdout.read(), b"")
        proc.stdout.close()
        proc.stderr.close()

    def test_a_request_with_no_line_end_is_answered_after_its_byte_limit(self):
        proc = self.start()
        self.addCleanup(proc.wait)
        self.addCleanup(proc.kill)
        proc.stdin.write(b"en_US.UTF-8 " * 1000)
        proc.stdin.flush()
        ready, _, _ = select.select([proc.stdout], [], [], 3)
        self.assertTrue(ready, "no answer within 3 s while the line never ended")
        self.assertEqual(proc.stdout.readline(), (REFUSED + "\n").encode())

    def test_non_ascii_bytes_are_refused(self):
        out = subprocess.run([sys.executable, "-I", "-B", str(support.HELPERS / "locale")],
                             input=b"en_US.UTF-8 de_DE.UTF-8\xff\n", capture_output=True, timeout=10)
        self.assertEqual(out.stdout, (REFUSED + "\n").encode())


if __name__ == "__main__":
    unittest.main()
