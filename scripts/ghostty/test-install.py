"""Exercise the installer with a real v0.16.4 distribution in temporary homes."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

INSTALLER = Path(__file__).with_name("install.sh").resolve()
PATCH = INSTALLER.with_name("terminal-browser-v0.16.4.patch")
ORIGINAL = "aff539740b9854e32755ffa17275245f124889db749131d04f677222b8327bda"
PATCHED = "a7b828e34eb35b659c70877612ce2d68bdd81e7ec253cc907b38f63f9a323dde"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(args, env, cwd, success=True):
    result = subprocess.run(args, env=env, cwd=cwd, text=True, capture_output=True)
    assert (result.returncode == 0) == success, result.stdout + result.stderr
    return result.stdout + result.stderr


def main(distribution):
    with tempfile.TemporaryDirectory(prefix="hn-install-test-") as temporary:
        root = Path(temporary)
        source = root / "download"
        subprocess.run(["ditto", str(distribution), str(source)], check=True)
        bundle = source / "cli/dist/main.js"
        if digest(bundle) == PATCHED:
            with PATCH.open() as patch:
                subprocess.run(["patch", "-R", "-d", str(source), "-p1"], stdin=patch, check=True)
        assert digest(bundle) == ORIGINAL
        # Exercise shell quoting, not only the common no-spaces home path.
        home = root / "reader's $home"
        launcher = home / ".local/bin/terminal-browser"
        launcher.parent.mkdir(parents=True)
        config = home / ".config/hn/summary.json"
        config.parent.mkdir(parents=True)
        settings = dict(provider="anthropic", anthropic_api_key="local-fixture", automatic=False, profile="thorough")
        config.write_text(json.dumps(settings))
        config.chmod(0o600)
        saved = config.read_bytes()
        env = {key: value for key, value in os.environ.items() if key not in (
            "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR",
            "TERMINAL_BROWSER_CONFIG_DIR", "TERMINAL_BROWSER_DIST_ROOT", "NATIVE_SCROLL_HELPER",
            "ANTHROPIC_API_KEY", "OPENROUTER_API_KEY", "MISTRAL_API_KEY",
        )}
        env.update(HOME=str(home), PATH=str(launcher.parent) + ":/usr/bin:/bin:/usr/sbin:/sbin", DO_NOT_TRACK="1")
        command = ["sh", str(INSTALLER), str(source)]
        installed = home / ".local/share/hn/terminal-browser-v0.16.4"
        launcher.write_text("#!/bin/sh\necho unrelated\n")
        unrelated = launcher.read_bytes()
        assert "already exists" in run(command, env, root, success=False)
        assert launcher.read_bytes() == unrelated
        assert not installed.parent.exists(), "Refusal created a data directory"
        print("PASS unrelated launcher refusal", flush=True)

        old = root / "previous reader's $data" / "hn/terminal-browser-v0.13.4"
        old.mkdir(parents=True)
        (old / "VERSION").write_text("v0.13.4\n")
        old_executable = str(old / "bin/terminal-browser").replace("'", "'\\''")
        launcher.write_text(f"#!/bin/sh\nexec '{old_executable}' \"$@\"\n")
        launcher.chmod(0o755)
        print("Installing original distribution into an isolated home…", flush=True)
        assert "Expected terminal-browser v0.16.4" in run(
            ["sh", str(INSTALLER), str(old)], env, root, success=False
        )
        get_telemetry = [str(launcher), "config", "get", "telemetry.usage"]
        assert "terminal-browser config set telemetry.usage on" in run(command, env, root)
        assert "off" in run(get_telemetry, env, root).splitlines()
        assert (old / "VERSION").read_text() == "v0.13.4\n"
        assert "v0.16.4" in run([str(launcher), "--version"], env, root)
        print("PASS old-version rejection, launcher migration and old install preservation", flush=True)
        assert digest(installed / "cli/dist/main.js") == PATCHED
        assert digest(bundle) == ORIGINAL, "Installer modified its source"
        assert config.read_bytes() == saved
        assert config.stat().st_mode & 0o777 == 0o600
        marker = installed / "retained-on-rerun"
        marker.touch()
        run([str(launcher), "config", "set", "telemetry.usage", "on"], env, root)
        assert "on" in run(get_telemetry, env, root).splitlines()
        run(command, env, root)
        assert "off" in run(get_telemetry, env, root).splitlines()
        assert marker.exists(), "Rerun replaced existing installation"
        print("PASS usage telemetry disabled on install and rerun", flush=True)
        source.rename(root / "download-moved")
        assert "v0.16.4" in run(["terminal-browser", "--version"], env, root)
        assert "Usage:" in run(["terminal-browser", "open", "--help"], env, root)
        assert not launcher.is_symlink()
        assert str(source) not in launcher.read_text()
        # A future setup can use the installed, already-patched distribution itself.
        run(["sh", str(INSTALLER), str(installed)], env, root)
        assert config.read_bytes() == saved
        print("PASS independent install, original patch, rerun, source removal, quoting and settings preservation", flush=True)

        launcher.unlink()
        # Exercise fresh installation from an already patched distribution and XDG data path.
        other_data = root / "separate data"
        env["XDG_DATA_HOME"] = str(other_data)
        run(["sh", str(INSTALLER), str(installed)], env, root)
        assert digest(other_data / "hn/terminal-browser-v0.16.4/cli/dist/main.js") == PATCHED
        assert "v0.16.4" in run(["terminal-browser", "--version"], env, root)
        installed_launcher = launcher.read_bytes()
        damaged = root / "unsupported"
        (damaged / "cli/dist").mkdir(parents=True)
        (damaged / "VERSION").write_text("v0.16.4\n")
        (damaged / "cli/dist/main.js").write_text("unsupported bundle")
        assert "Unrecognized" in run(["sh", str(INSTALLER), str(damaged)], env, root, success=False)
        assert launcher.read_bytes() == installed_launcher
        assert config.read_bytes() == saved
        print("PASS patched source, XDG data path and unsupported bundle rejection", flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 scripts/ghostty/test-install.py /path/to/terminal-browser-v0.16.4")
    main(Path(sys.argv[1]).resolve())
