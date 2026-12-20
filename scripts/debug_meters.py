#!/usr/bin/env python3
"""Compare two passive CueMix meter captures from remote-828 trace --raw."""

import argparse
import json
import re
import subprocess
import sys
from itertools import islice
from statistics import median
from threading import Timer

SAMPLES = 75
KNOWN = {80: "MONITOR", 90: "PHONES #1", 92: "PHONES #2"}
FRAME = re.compile(rb"[^:]+ \(132 bytes\): (17 70(?: [0-9a-f]{2}){130})", re.I)


def frames(lines):
    for line in lines:
        match = FRAME.fullmatch(line.strip())
        if match:
            yield bytes.fromhex(match[1].decode("ascii"))


def load(path):
    with open(path, "rb") as file:
        data = list(frames(file))
    if not data:
        raise ValueError(f"{path} : aucune trame 17 70 de 132 octets")
    return data


def build():
    result = subprocess.run(
        ["cargo", "build", "--bin", "remote-828", "--message-format=json-render-diagnostics"],
        check=True, stdout=subprocess.PIPE,
    )
    for line in result.stdout.splitlines():
        artifact = json.loads(line)
        if artifact.get("executable") and artifact["target"]["name"] == "remote-828":
            return artifact["executable"]
    raise ValueError("Binaire remote-828 introuvable")


def capture(binary, prompt):
    input(f"{prompt} Appuie sur Entrée pour capturer {SAMPLES} trames (~5 s). ")
    # A fresh connection keeps frames from the manual transition out of B.
    with subprocess.Popen([binary, "trace", "--raw"], stdout=subprocess.PIPE) as proc:
        timer = Timer(15, proc.kill)
        timer.start()
        try:
            data = list(islice(frames(proc.stdout), SAMPLES))
        finally:
            timer.cancel()
            proc.terminate()
    if len(data) != SAMPLES:
        raise ValueError(f"Capture interrompue : {len(data)}/{SAMPLES} trames. Vérifie CueMix et MOTU_SERIAL.")
    return data


def compare(a, b, show_all=False):
    for offset in range(0, 132, 2):
        rows = []
        changed = False
        for index in (offset, offset + 1):
            x = [frame[index] for frame in a]
            y = [frame[index] for frame in b]
            changed |= len(set(x + y)) > 1
            mx, my = median(x), median(y)
            rows.append(
                f"{index:3}   {min(x):3} {mx:5g} {max(x):3}   "
                f"{min(y):3} {my:5g} {max(y):3}   {my - mx:+6g}"
            )
        if show_all or changed or offset in KNOWN:
            label = KNOWN.get(offset, "en-tête" if offset == 0 else "?")
            yield f"{rows[0]}   {label}"
            yield rows[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", metavar="TRACE", nargs="*", help="deux traces brutes A et B")
    parser.add_argument("--all", action="store_true", help="afficher aussi les paires constantes")
    args = parser.parse_args()
    if len(args.files) == 2:
        a, b = map(load, args.files)
    elif args.files:
        parser.error("indique deux traces ou aucune pour une capture en direct")
    else:
        binary = build()
        print("Lecture seule. Utilise un signal faible et stable. Ctrl+C pour annuler.")
        a = capture(binary, "A — Prépare la référence.")
        b = capture(binary, "B — Change un seul paramètre et attends la stabilisation.")

    print(f"66 paires analysées · A : {len(a)} trames · B : {len(b)} trames")
    print("Octet    A (brut)        B (brut)      Δ méd.   Repère")
    print("      min  méd. max   min  méd. max      B−A")
    for row in compare(a, b, args.all):
        print(row)
    print("Sorties connues : plus la valeur brute est élevée, plus le signal est faible (pas des dB).")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
    except (KeyboardInterrupt, EOFError):
        sys.exit("Capture annulée.")
