#!/usr/bin/env python3
"""Run as root once to expose the Catstrolith CurseForge proxy through nginx."""

import os
import subprocess
import sys

CONF = "/etc/nginx/sites-available/catstrolith.kattosaur.us"
SNIPPET = "/home/kattosaurus/catstrolith-proxy/nginx-location.conf"
INCLUDE = f"    include {SNIPPET};"


def main():
    if os.geteuid() != 0:
        sys.exit("Run this script with sudo.")
    if not os.path.isfile(SNIPPET):
        sys.exit(f"Missing snippet: {SNIPPET}")
    with open(CONF, "r", encoding="utf-8") as handle:
        text = handle.read()
    if INCLUDE not in text:
        marker = "    location / {"
        index = text.find(marker)
        if index == -1:
            sys.exit(f"Could not find insertion point in {CONF}")
        backup = CONF + ".catstrolith-proxy.bak"
        if not os.path.exists(backup):
            with open(backup, "w", encoding="utf-8") as handle:
                handle.write(text)
        text = text[:index] + INCLUDE + "\n" + text[index:]
        temp = CONF + ".tmp"
        with open(temp, "w", encoding="utf-8") as handle:
            handle.write(text)
        os.replace(temp, CONF)
        print("Added nginx include.")
    subprocess.run(["nginx", "-t"], check=True)
    subprocess.run(["systemctl", "reload", "nginx"], check=True)
    subprocess.run(["loginctl", "enable-linger", "kattosaurus"], check=False)
    print("Proxy is live at https://catstrolith.kattosaur.us/api/curseforge/")


if __name__ == "__main__":
    main()
