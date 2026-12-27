#!/usr/bin/env python3
import os
import plistlib
import subprocess
import sys
from pathlib import Path

LABEL = "com.remote-828.server"
BINARY = Path.home() / ".local/bin/remote-828"
PLIST = Path.home() / "Library/LaunchAgents" / f"{LABEL}.plist"
LOG_DIR = Path.home() / "Library/Logs/remote-828"
DOMAIN = f"gui/{os.getuid()}"
TARGET = f"{DOMAIN}/{LABEL}"
ENV_KEYS = ("MOTU_HOST", "MOTU_PORT", "MOTU_SERIAL", "MOTU_WS_URL")


def launchctl(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    return subprocess.run(["/bin/launchctl", *args], check=check)


def loaded() -> bool:
    result = subprocess.run(
        ["/bin/launchctl", "print", TARGET],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return result.returncode == 0


def status() -> None:
    # `launchctl print` also dumps the environment, including MOTU_SERIAL.
    # The unqualified list only returns PID, last exit status and label.
    result = subprocess.run(
        ["/bin/launchctl", "list"], check=True, stdout=subprocess.PIPE, text=True
    )
    for line in result.stdout.splitlines():
        fields = line.split()
        if len(fields) == 3 and fields[2] == LABEL:
            pid, code, _ = fields
            state = f"en cours (PID {pid})" if pid != "-" else "chargé, sans processus"
            print(f"{TARGET} : {state} ; dernier code de sortie : {code}")
            return
    print(f"Agent arrêté : {TARGET}")


def require_plist() -> None:
    if not PLIST.is_file():
        raise SystemExit(f"Agent non installé : {PLIST}")


def start() -> None:
    require_plist()
    launchctl("enable", TARGET)
    if loaded():
        launchctl("kickstart", TARGET)
    else:
        launchctl("bootstrap", DOMAIN, str(PLIST))
    print(f"Agent démarré : {TARGET}")


def stop(disable: bool = True) -> None:
    if disable:
        launchctl("disable", TARGET)
    if loaded():
        launchctl("bootout", TARGET)
    print(f"Agent arrêté : {TARGET}")


def make_job(settings: dict[str, str]) -> dict:
    return {
        "Label": LABEL,
        "ProgramArguments": [str(BINARY), "serve"],
        "RunAtLoad": True,
        # CueMix may not be ready at login. Retry failed starts and lost
        # connections, but do not spin or restart after a successful exit.
        "KeepAlive": {"SuccessfulExit": False},
        "ThrottleInterval": 30,
        "StandardOutPath": str(LOG_DIR / "server.log"),
        "StandardErrorPath": str(LOG_DIR / "server.err.log"),
        "EnvironmentVariables": settings,
    }


def install() -> None:
    if not BINARY.is_file() or not os.access(BINARY, os.X_OK):
        raise SystemExit(f"Binaire absent ; lance d’abord `mise run release` : {BINARY}")
    settings = {key: os.environ[key] for key in ENV_KEYS if os.environ.get(key)}
    if not settings.get("MOTU_WS_URL") and settings.get("MOTU_SERIAL") in (None, "828E0000XX"):
        raise SystemExit("Définis MOTU_SERIAL ou MOTU_WS_URL avant d’installer l’agent.")

    LOG_DIR.mkdir(parents=True, exist_ok=True)
    PLIST.parent.mkdir(parents=True, exist_ok=True)
    job = make_job(settings)
    if loaded():
        launchctl("bootout", TARGET)
    temp = PLIST.with_suffix(".plist.tmp")
    fd = os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    os.fchmod(fd, 0o600)
    with os.fdopen(fd, "wb") as file:
        plistlib.dump(job, file, sort_keys=False)
    temp.replace(PLIST)
    start()
    print(f"Plist : {PLIST}")
    print(f"Journaux : {LOG_DIR}")


def main() -> None:
    if sys.platform != "darwin":
        raise SystemExit("Ces tâches launchd nécessitent macOS.")
    if len(sys.argv) != 2 or sys.argv[1] not in {"install", "start", "stop", "restart", "status", "uninstall"}:
        raise SystemExit("Usage: launchd_server.py install|start|stop|restart|status|uninstall")

    command = sys.argv[1]
    if command == "install":
        install()
    elif command == "start":
        start()
    elif command == "stop":
        stop()
    elif command == "restart":
        require_plist()
        stop(disable=False)
        start()
    elif command == "status":
        require_plist()
        status()
    else:
        stop()
        PLIST.unlink(missing_ok=True)
        print(f"Agent désinstallé : {PLIST}")


if __name__ == "__main__":
    main()
