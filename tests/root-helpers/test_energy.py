import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import support

POWERCAP = "/sys/class/powercap/"


def zone(root: Path, name: str, files: dict) -> Path:
    folder = root / name
    folder.mkdir()
    for file, text in files.items():
        (folder / file).write_text(text)
    return folder


class Energy(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "powercap"
        self.root.mkdir()
        script = (support.HELPERS / "energy").read_text()
        self.assertEqual(script.count(POWERCAP), 1)
        self.script = script.replace(POWERCAP, f"{self.root}/")

    def run_helper(self):
        return subprocess.run(["/bin/sh", "-c", self.script, "energy"], input=b"",
                              capture_output=True, timeout=10, env={"PATH": "/usr/bin"})

    def test_one_line_per_rapl_zone_with_name_energy_and_range(self):
        zone(self.root, "intel-rapl:0", {"name": "package-0\n", "energy_uj": "199455303357\n",
                                          "max_energy_range_uj": "262143328850\n"})
        zone(self.root, "intel-rapl:0:0", {"name": "core\n", "energy_uj": "5\n",
                                            "max_energy_range_uj": "262143328850\n"})
        out = self.run_helper()
        self.assertEqual(out.stdout.decode(), "intel-rapl:0 package-0 199455303357 262143328850\n"
                                              "intel-rapl:0:0 core 5 262143328850\n")
        self.assertEqual(out.returncode, 0)

    def test_a_zone_without_a_range_reads_as_range_zero(self):
        zone(self.root, "intel-rapl:1", {"name": "psys\n", "energy_uj": "42\n"})
        self.assertEqual(self.run_helper().stdout.decode(), "intel-rapl:1 psys 42 0\n")

    def test_a_zone_whose_counter_cannot_be_read_is_left_out(self):
        zone(self.root, "intel-rapl:0", {"name": "package-0\n", "energy_uj": "7\n"})
        hidden = zone(self.root, "intel-rapl:1", {"name": "psys\n", "energy_uj": "9\n"})
        os.chmod(hidden / "energy_uj", 0)
        self.assertEqual(self.run_helper().stdout.decode(), "intel-rapl:0 package-0 7 0\n")

    def test_other_powercap_zones_are_not_read(self):
        zone(self.root, "dtpm:0", {"name": "soc\n", "energy_uj": "1\n"})
        zone(self.root, "intel-rapl", {"name": "control\n", "energy_uj": "1\n"})
        self.assertEqual(self.run_helper().stdout, b"")

    def test_only_the_first_line_of_each_file_is_printed(self):
        zone(self.root, "intel-rapl:0", {"name": "package-0\nintel-rapl:9 fake 1 1\n",
                                          "energy_uj": "7\n8\n", "max_energy_range_uj": "9\n10\n"})
        self.assertEqual(self.run_helper().stdout.decode(), "intel-rapl:0 package-0 7 9\n")

    def test_without_rapl_it_prints_nothing_and_succeeds(self):
        out = self.run_helper()
        self.assertEqual(out.stdout, b"")
        self.assertEqual(out.returncode, 0)


if __name__ == "__main__":
    unittest.main()
