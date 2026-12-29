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

# What is gravel?
I was looking at my other java projects, and I saw gradle, and I said "It's annoying to specify the binary on every ``cargo`` command I run! So I decided to make gravel! You can use it for your projects too.

I haven't made any plugins or stuff so you still need to run it from the comand line lol

## Gravel commands

So there are a few commands you can run:
```properties
# Runs your app via cargo run and runs the binary specified in gravel.properties
./gravel.ps1 run
# Does cargo test
./gravel.ps1 test
# Does cargo build lol
./gravel.ps1 build
# Deploys to your VPS!
./gravel.ps1 deploy
# Configure from your command line
./gravel.ps1 configure --setDeployHost --remoteDirectory --version 26.15.2 --useReleaseDate false
```

## gravel.properties

For gravel, you need a properties file next to the ps1 file!
```properties
################### Gravel configuration ###################
# I was like looking for something like gradle but for Rust but there was nothing, so I made this!

# Your app's binary name (To be compiled)
releaseName=Catstrolith
# The binary to run with run
binary=catstrolith

# Deploying configuration
deployHost=kattosaurus@your.ip.goes.here
# PLEASE DO NOT USE PASSSWORD! This is for people that refuse to change to publickey authentication
deployPassword=
remoteDirectory=/home/kattosaurus/your/path

# Release identifier used when useReleaseDate is false
version=26.15.2
useReleaseDate=false
```



# How do I build it from scratch?
## 1. Pull the repository to your machine
   > Download it, either as a zip or with ``git clone https://github.com/kattosaurus/catstrolith``.
## 2. CurseForge access
   > No API key is needed! CurseForge searches and downloads go through the Catstrolith proxy at ``https://catstrolith.kattosaur.us/api/curseforge``. To self-host the proxy, put ``CURSEFORGE_API_KEY=...`` in ``proxy/curseforge.env`` on your server (see ``proxy/``).
## 3. Build with rust
   > Go to ``https://rust-lang.org/tools/install/`` and download, then run 
   ```properties
   .\gravel.ps1 build
   ```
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
