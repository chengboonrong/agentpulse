"""Install the maintainer's per-user Homebrew release check on macOS."""
import os
from pathlib import Path
import plistlib
import shutil
import subprocess

LABEL = "io.github.chengboonrong.agentpulse.homebrew"
DOMAIN = f"gui/{os.getuid()}"
LIBRARY = Path.home() / "Library"
DIRECTORY = LIBRARY / "Application Support" / LABEL
PLIST = LIBRARY / "LaunchAgents" / f"{LABEL}.plist"


def install():
    gh = shutil.which("gh")
    if not gh or subprocess.check_output([gh, "api", "--hostname", "github.com", "user",
                                          "--jq", ".login"], text=True).strip() != "chengboonrong":
        raise SystemExit("Sign in as chengboonrong with gh auth login first.")
    os.umask(0o077)
    DIRECTORY.mkdir(parents=True, exist_ok=True)
    PLIST.parent.mkdir(parents=True, exist_ok=True)
    source = Path(__file__).with_name("sync_homebrew.py")
    job = {
        "Label": LABEL,
        "RunAtLoad": True,
        "StartInterval": 900,
        "ProcessType": "Background",
        "WorkingDirectory": str(DIRECTORY),
        "EnvironmentVariables": {"PATH": f"{Path(gh).parent}:/usr/bin:/bin:/usr/sbin:/sbin"},
        "ProgramArguments": ["/bin/sh", "-c",
                             "exec /usr/bin/python3 -I sync_homebrew.py --apply >last-run.log 2>&1"],
    }
    if subprocess.run(["launchctl", "print", f"{DOMAIN}/{LABEL}"],
                      stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode == 0:
        subprocess.run(["launchctl", "bootout", f"{DOMAIN}/{LABEL}"], check=True)
    shutil.copyfile(source, DIRECTORY / source.name)
    PLIST.write_bytes(plistlib.dumps(job))
    subprocess.run(["launchctl", "bootstrap", DOMAIN, str(PLIST)], check=True)
    print(f"Installed {PLIST}. Last run log at {DIRECTORY / 'last-run.log'}")


if __name__ == "__main__":
    install()
