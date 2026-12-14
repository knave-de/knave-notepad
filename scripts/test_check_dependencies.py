import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import importlib.util

SPEC = importlib.util.spec_from_file_location(
    "check_dependencies",
    pathlib.Path(__file__).resolve().parent / "check-dependencies.py",
)
check_dependencies = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(check_dependencies)


SHA_A = "42507cb726558ba53f15036d416af41a88d9624c"
SHA_B = "73f070d61f067ce7f3dcc136b0ad7dd1975378ff"


def make_lock(ui_source: str, config_source: str) -> dict:
    return {
        "package": [
            {"name": "knave-welcome", "version": "0.0.1"},
            {"name": "knave-ui", "version": "0.0.1", "source": ui_source},
            {"name": "knave-config", "version": "0.1.0", "source": config_source},
        ]
    }


class DependencyPolicyTests(unittest.TestCase):
    def test_crates_io_ui_and_rev_config_pass_ci_and_nightly_but_fail_stable(self):
        manifest = {
            "package": {"name": "knave-welcome"},
            "dependencies": {
                "knave-ui": "0.0.1",
                "knave-config": {
                    "git": "https://github.com/knave-de/knave.git",
                    "rev": SHA_A,
                },
            },
        }
        lock = make_lock(
            "registry+https://github.com/rust-lang/crates.io-index",
            f"git+https://github.com/knave-de/knave.git?rev={SHA_A}#{SHA_A}",
        )
        self.assertEqual(check_dependencies.validate_manifest(manifest, lock, "ci", "knave-welcome"), [])
        self.assertEqual(check_dependencies.validate_manifest(manifest, lock, "nightly", "knave-welcome"), [])
        stable_errors = check_dependencies.validate_manifest(manifest, lock, "stable", "knave-welcome")
        self.assertTrue(stable_errors)

    def test_crates_io_ui_and_stable_tag_config_pass_all_channels(self):
        manifest = {
            "package": {"name": "knave-welcome"},
            "dependencies": {
                "knave-ui": "0.0.1",
                "knave-config": {
                    "git": "https://github.com/knave-de/knave.git",
                    "tag": "v0.1.0",
                },
            },
        }
        lock = make_lock(
            "registry+https://github.com/rust-lang/crates.io-index",
            f"git+https://github.com/knave-de/knave.git?tag=v0.1.0#{SHA_A}",
        )
        for channel in ("ci", "nightly", "stable"):
            self.assertEqual(
                check_dependencies.validate_manifest(manifest, lock, channel, "knave-welcome"),
                [],
            )

    def test_git_ui_passes_nightly_and_ci_but_fails_stable(self):
        manifest = {
            "package": {"name": "knave-welcome"},
            "dependencies": {
                "knave-ui": {
                    "git": "https://github.com/knave-de/knave-ui.git",
                    "rev": SHA_B,
                },
                "knave-config": {
                    "git": "https://github.com/knave-de/knave.git",
                    "tag": "v0.1.0",
                },
            },
        }
        lock = make_lock(
            f"git+https://github.com/knave-de/knave-ui.git?rev={SHA_B}#{SHA_B}",
            f"git+https://github.com/knave-de/knave.git?tag=v0.1.0#{SHA_A}",
        )
        self.assertEqual(check_dependencies.validate_manifest(manifest, lock, "ci", "knave-welcome"), [])
        self.assertEqual(check_dependencies.validate_manifest(manifest, lock, "nightly", "knave-welcome"), [])
        self.assertTrue(check_dependencies.validate_manifest(manifest, lock, "stable", "knave-welcome"))

    def test_branch_path_short_rev_and_prerelease_ui_are_rejected(self):
        lock = make_lock(
            "registry+https://github.com/rust-lang/crates.io-index",
            f"git+https://github.com/knave-de/knave.git?branch=master#{SHA_A}",
        )
        for bad_dep in (
            {"git": "https://github.com/knave-de/knave.git", "branch": "master"},
            {"path": "../knave/crates/knave-config"},
            {"git": "https://github.com/knave-de/knave.git", "rev": "42507cb7"},
            {"git": "https://github.com/knave-de/knave.git"},
        ):
            manifest = {
                "package": {"name": "knave-welcome"},
                "dependencies": {"knave-ui": "0.0.1", "knave-config": bad_dep},
            }
            for channel in ("ci", "nightly", "stable"):
                self.assertTrue(
                    check_dependencies.validate_manifest(manifest, lock, channel, "knave-welcome")
                )

        prerelease = {
            "package": {"name": "knave-welcome"},
            "dependencies": {
                "knave-ui": "0.0.1-alpha.1",
                "knave-config": {"git": "https://github.com/knave-de/knave.git", "tag": "v0.1.0"},
            },
        }
        lock_ok = make_lock(
            "registry+https://github.com/rust-lang/crates.io-index",
            f"git+https://github.com/knave-de/knave.git?tag=v0.1.0#{SHA_A}",
        )
        self.assertTrue(
            check_dependencies.validate_manifest(prerelease, lock_ok, "stable", "knave-welcome")
        )


if __name__ == "__main__":
    unittest.main()
