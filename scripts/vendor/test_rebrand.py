import pathlib
import subprocess
import sys
import tempfile
import unittest

SCRIPT = pathlib.Path(__file__).with_name("rebrand.py")


class VendorRebrandRegressionTests(unittest.TestCase):
    def test_dynamic_localhost_url_keeps_format_argument(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "crates/ocd/src/release").mkdir(parents=True)
            (root / "Cargo.toml").write_text(
                """[workspace]
members = ["crates/ocd"]
[workspace.package]
version = "2.6.7"
[workspace.dependencies]
html2md = "0.2"
""",
                encoding="utf-8",
            )
            (root / "Cargo.lock").write_text(
                """[[package]]
name = "ocd"
version = "2.6.7"
""",
                encoding="utf-8",
            )
            (root / "crates/ocd/Cargo.toml").write_text(
                """[package]
name = "ocd"
version = "2.6.7"
[[bin]]
name = "ocd"
""",
                encoding="utf-8",
            )
            source = root / "crates/ocd/src/release/tests.rs"
            source.write_text(
                'let closed = format!("http://{}/repos/sphinxid/ocd", l.local_addr().unwrap());' + chr(10) + 'let binary = env!("CARGO_BIN_EXE_ocd");' + chr(10) + 'let provider = "@opencode/ai/providers/openai/chat";' + chr(10),
                encoding="utf-8",
            )
            (root / "crates/oc-core").mkdir(parents=True)
            (root / "crates/oc-core/Cargo.toml").write_text(
                '[dependencies]\\nhtml2md.workspace = true\\n',
                encoding="utf-8",
            )
            (root / "LICENSE").write_text("MIT" + chr(10), encoding="utf-8")
            (root / "LICENSE-opencode").write_text("Upstream license" + chr(10), encoding="utf-8")
            subprocess.run([sys.executable, str(SCRIPT), str(root)], check=True)
            transformed = (root / "crates/aflyx-cli/src/release/tests.rs").read_text(encoding="utf-8")
            self.assertIn(
                'format!("http://{}/repos/anyelolordmerab-maker/aflyxcode", l.local_addr().unwrap())',
                transformed,
            )
            self.assertIn('env!("CARGO_BIN_EXE_aflyx")', transformed)
            self.assertIn('@opencode/ai/providers/openai/chat', transformed)
            self.assertIn(
                'name = "aflyx-cli"',
                (root / "crates/aflyx-cli/Cargo.toml").read_text(encoding="utf-8"),
            )
            self.assertTrue((root / "LICENSE-third-party-vendor").is_file())
            self.assertTrue((root / "VENDOR_REBRAND_REPORT.md").is_file())
            self.assertNotIn("html2md", (root / "Cargo.toml").read_text(encoding="utf-8"))
            self.assertNotIn(
                "html2md",
                (root / "crates/aflyx-core/Cargo.toml").read_text(encoding="utf-8"),
            )


if __name__ == "__main__":
    unittest.main()
