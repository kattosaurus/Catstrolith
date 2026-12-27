<div align="center">
  <h1>Catstrolith Launcher</h1>
  <p>A Minecraft launcher built in Rust.</p>
  <p>Built to be private, secure and actually have a cool UI</p>
  <p>
    <a href="https://catstrolith.kattosaur.us">Website</a>
    &nbsp;·&nbsp;
    <a href="https://catstrolith.kattosaur.us/terms">Terms of Use &amp; Privacy Policy</a>
  </p>
  <img
    src="https://raw.githubusercontent.com/kattosaurus/catstrolith/main/website/assets/banner.png"
    alt="Catstrolith Launcher banner"
  />
</div>


# What is this project?
It's a launcher for Minecraft: Java Edition, written in rust without tauri or WebView engines. Meant to run fast, look decent, make mod installations easy and have a lot of customization. Inspired by projects like ATLauncher, The Modrinth App, Dawn Client, etc...

# Features
## 1. Customization
   > Pick a theme in settings! From Katto to Dawn! Or customize your settings!
## 2. Ease at installing mods
   > Press on the discover menu (Magnifying glass) and pick your instance, then download all the mods you want!
## 3. Pick your skin from the launcher!
   > Like other big launchers (Like the Modrinth App) Pick your skin (Either a file or from your latest picks!) And jump straight in!

# How do I build it from scratch?
## 1. Pull the repository to your machine
   > Download it, either as a zip or with ``git clone https://github.com/kattosaurus/catstrolith``.
## 2. CurseForge access
   > No API key is needed! CurseForge searches and downloads go through the Catstrolith proxy at ``https://catstrolith.kattosaur.us/api/curseforge``. To self-host the proxy, put ``CURSEFORGE_API_KEY=...`` in ``proxy/curseforge.env`` on your server (see ``proxy/``).
## 3. Build with rust
   > Go to ``https://rust-lang.org/tools/install/`` and download, then run ``cargo build --release --bin catstrolith``
## 4. Enjoy!
   > You've successfully built Catstrolith Launcher! Go ahead and play :D!

# How do I contribute?
Contributing is not open right now, as I have thought of a path to follow already.
I am planning on letting people translate though!

# License and Credits
This project uses the [PolyForm NonCommercial License 1.0.0](https://polyformproject.org/licenses/noncommercial/1.0.0), giving the reader permission to edit the code for personal use or between friends. But you are not allowed to sell, redistribute commercially or include in commercial products.

Artwork, icons, and branding stays All rights reserved.

What was not made by me:
- Window control icons (Pulled from chromium)
- Settings Icon (Pulled from CC google images)
- Fonts (Licenses present)

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.
