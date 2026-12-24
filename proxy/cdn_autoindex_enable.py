#!/usr/bin/env python3
"""Run as root once to let older Catstrolith updaters see the newest dated exe."""

import os
import subprocess
import sys

SNIPPET = "/etc/nginx/snippets/cdn-files.conf"
MARKER = "# catstrolith-binaries-autoindex"
BLOCK = """
""" + MARKER + """
    location ~ ^/catstrolith/binaries/$ {
        try_files $uri $uri/ =404;
        autoindex on;
        autoindex_format html;
        autoindex_exact_size off;
        add_header X-Robots-Tag "noindex, nofollow, noarchive" always;
    }
"""


def main():
    if os.geteuid() != 0:
        sys.exit("Run this script with sudo.")
    with open(SNIPPET, "r", encoding="utf-8") as handle:
        text = handle.read()
    if MARKER not in text:
        backup = SNIPPET + ".catstrolith-autoindex.bak"
        if not os.path.exists(backup):
            with open(backup, "w", encoding="utf-8") as handle:
                handle.write(text)
        with open(SNIPPET, "a", encoding="utf-8") as handle:
            handle.write(BLOCK)
        print("Added binaries directory listing to nginx.")
    subprocess.run(["nginx", "-t"], check=True)
    subprocess.run(["systemctl", "reload", "nginx"], check=True)
    print("Old launcher versions can now find the newest dated release on any date.")


if __name__ == "__main__":
    main()
