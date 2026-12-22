<h1 align="center"><img src="docs/screenshots/banner-en.png" alt="Wrap: your items, your style"></h1>

<p align="center"><b><a href="https://github.com/dxwyy/wrap/releases/latest">Download for Windows</a></b> · <b><a href="https://discord.gg/7ytyB7h2Td">Discord</a></b> · <a href="README.md">Français</a></p>

Wrap changes how your Rocket League cosmetic items look, **on your PC only**. You keep the item you own, and the game shows the one you picked in its place. Other players still see your real item, and your inventory does not change.

Wrap is open source, updates itself from this repository (its **only network connection**), and backs up every file before changing it.

> [!WARNING]
> Not affiliated with Psyonix or Epic Games. Modifying game files breaks the Epic Games terms of service and can get your account sanctioned. Use at your own risk. See [Disclaimer](#disclaimer).

![Catalogue with a swap ready: OEM wheels replaced by pink Draco](docs/screenshots/catalogue-en.png)

## What Wrap does

- **Cosmetic swaps**: wheels, boosts, goal explosions, trails, antennas, toppers, decals, banners and avatar borders. Cars can be painted, but not replaced by another car.
- **Painted versions**: each item's official painted version is in the list as an item of its own (the Classic trail in Black, a wheel in Titanium White…). Wrap applies the rules and colours the game sets for that item. Any custom colour works too, and items without a painted version, such as Gold Rush ("Alpha Boost"), are recoloured directly. The inventory paint of your own item no longer bleeds onto the item shown in its place.
- **Ball texture**: put your own picture on the standard ball, as a PNG or from the `item.json` of a texture pack made for BakkesMod. The picture is stored whole in the ball's package; the game's shared texture cache is never changed.
- **3D ball preview**: your texture on the ball's own shape, read from your game, before you apply it.
- **Custom decal**: import a decal in the AlphaConsole / BakkesMod format (a `.json` file and its pictures), see it in 3D on the car, then show it in place of a decal you own. Only the `Body` part is used.
- **Redo my swaps**: after a game update, one click applies all your swaps again on the new files.
- **Favourites**, and **presets shared as a code** to paste in a message.
- **Boost gauge**: put your picture (PNG, JPG or WebP) behind the boost number, and the bar in the colour of your choice. Only pictures change in the HUD's file.
- **Custom title** (experimental): shows the text of your choice, with a neon glow in the colour of your choice, in place of one of your titles. Only you see it. Unlike swaps, it changes the game's interface (13 files, `Startup.upk` included), which is riskier.
- **Typo-tolerant search** across 8,259 items, with category and rarity filters. Decals can be limited to their car.
- **Item pictures** read from your own game install, never downloaded.
- **Automatic updates**: on start, Wrap installs the latest version published here, after checking its signature.
- **Active swaps list**, remove one by one or "Restore all".
- **Presets**: save a set of swaps, apply it again in one click, export or import it as JSON.
- **7 languages**, picked from the language of Windows: English, French, Spanish, Portuguese, German, Italian and Dutch. Any other language gets English.
- **Automatic detection** of the game (Epic Games and Steam), or pick the folder yourself.
- **Safety**: SHA-256 backup before any change, writes limited to the `CookedPCConsole` folder, detection of files replaced by a game update.

![Active swaps, with a game update detected](docs/screenshots/swaps-en.png)

![Custom page: ball, decal, boost gauge and title](docs/screenshots/custom-en.png)

## Install

Windows 10 or 11, 64-bit.

1. Open the [Releases](../../releases) page and download one of the two files:
   - `Wrap_x.y.z_x64-setup.exe`: installer, for your account only (no administrator rights);
   - `Wrap_x.y.z_x64_portable.exe`: portable version, no install.
2. Check the file (see [Check a download](#check-a-download)).
3. Run it. Windows SmartScreen may say "Windows protected your PC" because the executable is not signed with a paid certificate. Click "More info", then "Run anyway".

Wrap uses WebView2, already present on up-to-date Windows 10 and 11. The installer downloads nothing.

## Use

1. The game can stay open. A change shows once the game reloads the item: in the next match, or after a restart. If the game holds a file open, Wrap asks you to go back to the main menu.
2. On first launch, Wrap looks for the game in Epic Games and Steam. If it can't find it, click **Choose…** and select the game folder (for example `C:\Program Files\Epic Games\rocketleague`).
3. Pick a category, then click **an item you own**.
4. Click **the item you want to see instead**. Only items of the same category are offered.
5. Pick a colour if you like. Click **Apply**, then start the game.

## A question, a bug

- **[Discord](https://discord.gg/7ytyB7h2Td)**: help, news, and ideas from others.
- **A bug**: in Wrap, **Settings** → **Report…** copies a report, without your name or folders, and opens the bug channel. You only have to paste it.

## Restore everything

- **In Wrap**: open **Active swaps**, then click **Remove** for one swap or **Restore all** for all. Each original file is put back after its SHA-256 is checked.
- **Without Wrap**: in Epic Games, open the library, then the game's three dots → **Manage** → **Verify**. In Steam: right-click the game → **Properties** → **Installed Files** → **Verify integrity of game files**. The launcher downloads the changed files again.
- **By hand**: the originals are in `%APPDATA%\app.wrap.local\backups\`, with their hashes in `manifest.json`. Copy them back into the game's `CookedPCConsole` folder.

### After a game update

An update often replaces changed files with new versions. Wrap detects this on start and shows a banner. Those swaps are no longer active: **Redo my swaps** applies them all again on the new files, and **Forget these swaps** removes them from the list without touching the game. Wrap never writes an old backup over a newer file, since that would downgrade it and could crash the game.

## Why it is safe

- **Open source.** All the code is here, under GPL-3.0. No binary, obfuscated or minified file is committed: CI checks it on every push (`tools/check-repo.sh`).
- **One network connection only: updates.** On start, Wrap reads a small file from this repository's releases. If a newer version exists, it downloads the installer from GitHub, checks its signature against the public key built into the app, then installs it. An unsigned version is refused. Nothing about you or the game is sent, and there are no analytics or online pictures. The Discord buttons only open an invitation in your browser: the bug report is copied, and you paste it yourself. CI fails if any other connection shows up in the code (`tools/check-network.sh`).
- **Writes only inside the game folder.** One module alone may write to the game. It accepts only a bare `.upk` file name inside `CookedPCConsole` and refuses absolute paths, `..` and symbolic links. Tests check this on Windows and Linux.
- **Nothing else is touched.** Wrap does not ask for administrator rights. It installs no service, scheduled task or certificate. It does not change the `hosts` file or the system proxy. It reads no login token and no cookie. Outside the game and its own folder, it only reads the Epic and Steam install lists (to find the game) and the presets and textures you choose to import.
- **Verified backups.** Each original is copied with its SHA-256 before the first change. A tampered backup is refused at restore time.
- **Public, traceable builds.** The `.exe` files are built by GitHub Actions from this repository, after the tests, on each version tag. Each release lists the SHA-256 of every file, with a signed provenance attestation that ties the file to the commit and run that built it.
- **Reproducible builds.** The Rust compiler version is pinned (`rust-toolchain.toml`) and dependencies are locked (`Cargo.lock`, `package-lock.json`). You can rebuild the same version yourself (see below). On Windows, two builds are not always byte-identical: the provenance attestation is what proves a release comes from this code.

### Check a download

In PowerShell, compare the result with the release's SHA-256 list:

```powershell
Get-FileHash .\Wrap_x.y.z_x64-setup.exe -Algorithm SHA256
```

To check the file was built by this repository (needs the [GitHub CLI](https://cli.github.com)):

```bash
gh attestation verify Wrap_x.y.z_x64-setup.exe -R dxwyy/wrap
```

## Build it yourself

Requirements: [Rust](https://rustup.rs) (the right version installs itself) and [Node.js](https://nodejs.org) LTS.

```bash
npm ci
npx tauri icon ui/logo.svg -o src-tauri/icons
npx tauri build --bundles nsis -- --locked
```

Tests:

```bash
cargo test -p wrap-core
```

One more test paints a real game package when it finds one. The file is never in the repository: put `Boost_AlphaReward_SF.upk` (copied from your install) in a folder, then run `WRAP_SAMPLE_DIR=<folder> cargo test -p wrap-core --test paint_real`.

The interface can also be worked on in a browser, without the game or Windows: serve the repository folder (for example `python3 -m http.server`) and open `ui/index.html`. Demo data then stands in for the backend.

## Known limits

- Swaps are visible only to you.
- A decal can only replace a decal for the same car.
- The ball texture applies to the ball of the standard modes. It must follow the layout of the original texture (2048×2048), or it shows distorted.
- A custom title replaces one text with another: if another player wears the same title, you will see your text on them too. Titles that hold a stat counter change their text and are not recognized.
- Paint follows the game's own data, but some items have settings Wrap does not reproduce exactly yet. If a painted version does not look like the game's, say so on [Discord](https://discord.gg/7ytyB7h2Td) with the item's name.
- The portable version tells you about an update but cannot replace itself. Versions 0.1.x have no automatic updates: install 0.2.0 by hand once.
- Picture reading was tested on files rebuilt to the game's format. When a picture can't be read, the category icon is shown instead.
- A game update can make the item list or keys outdated; a new Wrap version is then needed.

## Disclaimer

Wrap is an independent project, **not affiliated with, nor endorsed by, Psyonix LLC or Epic Games, Inc.** Rocket League is a trademark of Psyonix LLC.

Modifying game files **breaks the Epic Games terms of service** and carries a **risk of sanctions on your account**, up to a ban. Wrap only changes what your own game displays, but nothing guarantees an anti-cheat tool won't detect it.

To work, Wrap contains the keys that decrypt the game's package headers, taken from the VelocityRL project. The publisher may object to their redistribution.

You use Wrap **at your own risk**. The software comes with no warranty (see the licence).

## Credits

- **[VelocityRL](https://github.com/bitsfdb/VelocityRL)** (formerly RLItemMod), by bits ([@bitsfdb](https://github.com/bitsfdb)) and contributors, GPL-3.0: item list, decryption keys, and package reading and renaming code, adapted in `crates/wrap-core/src/upk/`. Details and licence in [`third_party/velocityrl/`](third_party/velocityrl/). VelocityRL's item list itself comes from [RLUPKTools](https://github.com/CrunchyRL/RLUPKTools).
- **Dependencies**: [Tauri](https://tauri.app) and `tauri-plugin-dialog`, `tauri-plugin-updater` and `tauri-plugin-single-instance` (window, dialogs, updates, one window at a time), [RustCrypto](https://github.com/RustCrypto) `aes` and `sha2`, `base64`, `serde` and `serde_json`, `flate2` (zlib), `png` (pictures), `sysinfo` (detecting the running game), and `tempfile` for tests. The full list and their licences are in `Cargo.lock` and `package-lock.json`.

## Licence

[GNU GPL v3.0](LICENSE). To report a security issue, see [SECURITY.md](SECURITY.md).
