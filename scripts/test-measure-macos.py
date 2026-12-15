#!/usr/bin/env python3
"""Verify the process accounting without starting a browser."""

from pathlib import Path
import runpy
import tempfile
import unittest

runner = runpy.run_path(str(Path(__file__).with_name("measure-macos.py")))
summarize = runner["summarize"]
Counters = runner["Counters"]
role = runner["cef_role"]
MIB = runner["MIB"]


def samples():
    return [(i * 0.5, {
        (1, 100): Counters("host", i * 10**7, i * 10**6, 20 * MIB, 40 * MIB),
        (2, 101): Counters("renderer", i * 10**8, i * 10**7, (20 + i) * MIB, 60 * MIB),
        (3, 102): Counters("renderer", i * 10**8, i * 10**7, 30 * MIB, 70 * MIB),
        (4, 103): Counters("gpu", i * 10**7, 0, 40 * MIB, 80 * MIB),
    }) for i in range(3)]


class ProcessTests(unittest.TestCase):
    def test_shared_helper_executable(self):
        prefix = "/path/Fde2e Browser Helper --type="
        self.assertEqual(role(prefix + "renderer"), "renderer")
        self.assertEqual(role(prefix + "gpu-process --other-flag"), "gpu")
        for name, expected in [("network.mojom.NetworkService", "network"),
                               ("storage.mojom.StorageService", "storage"), ("another", "utility")]:
            self.assertEqual(role(prefix + "utility --utility-sub-type=" + name), expected)
        with self.assertRaises(RuntimeError):
            role("/path/Helper --non-type=renderer")

    def test_accounting(self):
        totals = summarize(samples())
        self.assertEqual(totals["processes"], 4)
        self.assertEqual(totals["footprint_mib"], 111)
        self.assertEqual(totals["peak_footprint_mib"], 112)
        self.assertEqual(totals["rss_mib"], 250)
        self.assertEqual(totals["cpu_ms"], 482)
        self.assertEqual(totals["cpu_pct_one_core"], 48.2)
        render = totals["by_role"]["renderer"]
        self.assertEqual(render["processes"], 2)
        self.assertEqual(render["cpu_ms"], 440)
        self.assertEqual(render["system_ms"], 40)
        self.assertEqual(render["footprint_mib"], 51)

    def test_invalid_phase(self):
        for change in ("missing", "reused", "changed", "decrease"):
            batch = samples()
            final = batch[-1][1]
            row = final.pop((4, 103))
            if change == "reused":
                final[(4, 105)] = row
            elif change == "changed":
                final[(4, 103)] = row._replace(role="other")
            elif change == "decrease":
                final[(4, 103)] = row._replace(user=0)
            with self.subTest(change=change), self.assertRaises(RuntimeError):
                summarize(batch)

    def test_desktop_requires_exact_states_and_shutdown(self):
        desk = runpy.run_path(str(Path(__file__).with_name("measure-windows-macos.py")))
        markers = desk["STATES"]
        validate = desk["validate"]
        evidence = "\n".join(["Five distinct live native windows confirmed", "Native minimize confirmed",
                              "Live document and unsaved draft retained", "Taskbar restored the app",
                              "Desk reopened and reused the existing browser tab", "CEF shutdown completed"])
        validate(markers, evidence, 0)
        for states, output, code in [(markers[:-1], evidence, 0), (markers[::-1], evidence, 0),
                                     (markers, evidence, 1), (markers, evidence.splitlines()[0], 0),
                                     (markers[:-1] + (("closed", 2),), evidence, 0)]:
            with self.subTest(states=states, output=output, code=code), self.assertRaises(RuntimeError):
                validate(states, output, code)

    def test_distribution_excludes_symlinks(self):
        with tempfile.TemporaryDirectory() as folder:
            app = Path(folder)
            host, framework = app / "MacOS/host", app / "Frameworks/CEF.framework"
            files = {host: 70, framework / "lib": 350, app / "Frameworks/Help.app/bin": 30,
                     app / "Resources/notes": 5}
            for path, size in files.items():
                path.parent.mkdir(parents=True)
                path.write_bytes(bytes(size))
            (app / "shortcut").symlink_to(host)
            data = runner["distribution"](app, host, framework)
            self.assertEqual(data, {"app_bytes": 455, "embedded_cef_bytes": 350, "executable_bytes": 70,
                                    "helpers_bytes": {"Help.app": 30}, "other_bytes": 5})


if __name__ == "__main__":
    unittest.main()
