# Building and installing Vesper

## Linux (Ubuntu / Kubuntu)

One-time setup:
```bash
sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # if Rust is missing
```

Run while developing:
```bash
cargo run
```

Install for your user (menu entry, icon, `vesper` command; no root):
```bash
packaging/linux/install.sh
```
Uninstall with `packaging/linux/install.sh --remove`. `PREFIX=/other/dir` installs elsewhere. The program lives in `~/.local/lib/vesper/`, with its `data/` folder next to it.

**A .deb package** (for releases): `packaging/linux/build-deb.sh` builds `dist/vesper_<version>_amd64.deb`, installed with `sudo apt install ./dist/vesper_<version>_amd64.deb`. Its dependencies come from the libraries the program uses, so it installs on the Ubuntu it was built on and newer. Released packages are on https://github.com/yuhari278/Vesper/releases.

## Windows 10 / 11

1. Install MSYS2 from https://www.msys2.org and open the **MSYS2 UCRT64** terminal.
2. Get the project folder onto the PC (copy it, or `git clone`), then `cd` into it. For example, `cd /c/Users/you/Documents/Note`.
3. Run:
   ```bash
   packaging/windows/build.sh
   ```
   The script installs Rust, GTK 4 and libadwaita (MSYS2 packages), builds Vesper, and collects everything into `dist/vesper/`. Start `dist\vesper\bin\vesper.exe`. The folder can be copied to any Windows PC.
4. Optional installer: install Inno Setup 6, open `packaging/windows/vesper.iss`, press **Compile**. You get `dist/vesper-0.4.1-setup.exe`. It installs for your user only, adds a Start-menu entry, and opens `.vspr` notes with Vesper (opening `.rnote` files too is an option).

Releases get these files without a Windows PC: publishing a release on GitHub starts the **Windows build** workflow (`.github/workflows/windows.yml`), which does the steps above on GitHub's Windows computers and attaches `vesper-<version>-setup.exe` and a portable zip to the release.

Text looks the same as on Linux: on Windows Vesper also uses fontconfig and the fonts in `data/fonts` (see `src/fonts.rs`).

## Where Vesper keeps your settings
- Linux: `~/.config/vesper/settings.json`
- Windows: `%LOCALAPPDATA%\vesper\settings.json`

Your notes are `.vspr` files (a zip, described in [vspr-format.md](vspr-format.md)), wherever you save them. Rnote notes can be brought in with **Menu → Import Rnote Note…**.
