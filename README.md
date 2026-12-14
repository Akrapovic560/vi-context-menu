# VI Context Menu

Hold **Ctrl**, point at anything in GTA VI, **right click**, and pick an action. Vehicles, characters,
objects, yourself or the ground each get their own menu. Single player, written in Rust.

![Showcase](docs/demo.gif)

*The pictures on this page are drawn by the menu's own rendering code on a plain background. They are
not game footage.*

| Vehicle | Character | Yourself |
|---|---|---|
| ![Vehicle](docs/vehicle.png) | ![Character](docs/character.png) | ![Myself](docs/myself.png) |

## Features

- **Vehicles:** actions for the part you point at (door, hood, trunk), get in as driver or passenger,
  pick the lock, force everyone out, **kill the engine** (it cannot drive, without any damage), engine,
  lights, condition, driving
- **Characters:** search, **steal their cash and weapon**, behaviour, health, make them get out, revive
  (stealing only works on game build "Xbox Series 1.0.2.1": cash goes to your wallet, up to $20,000, and
  the HUD shows it after your next purchase)
- **Objects:** move, turn, freeze, delete; mark an object as a door or a vending machine
- **Yourself:** health, appearance, movement, police, teleport, time, weather
- **Weapons** (on yourself): every weapon by category, three saved loadouts, aimbot, rapid fire, damage x2, x5
  or x10, one shot kills, explosive rounds, firing cars (giving weapons only works on game build
  "Xbox Series 1.0.2.1")
- **Vehicle spawner** (on the ground): all the game's vehicles by category, placed where you click
- **Selection:** what has its menu open turns see-through, then gets its opacity back
- **Everything:** coordinates, model, heading, health and condition shown above the actions
- **Compact:** six buttons at a time under the information, with a scroll bar (mouse wheel, click or drag)
- **Vehicle report:** engine, body, tank, lock, tyres, tracker, and an indicative WAiNK sale value and
  registration cost ([community scan readings](https://howtovideogame.com/gta-6-car-sell-values/); the
  game does not let scripts read its real price, which changes with damage, story progress and sales)
- English / French, choice of key, cursor speed and range

## Requirements

- Your own copy of GTA VI running on a Windows 10/11 (64-bit) PC, **single player, offline**.
- **[ViceHook](https://github.com/ACDevkit/Kerosene)** already loaded by the game. It ships with Kerosene;
  follow its instructions to install it. You only need ViceHook and its loader, not the Kerosene menu.
- Developed with ViceHook 0.3.2 on game build "Xbox Series 1.0.2.1". Other builds may not work.

## Install

1. Open the [latest release](https://github.com/Akrapovic560/vi-context-menu/releases/latest) and download
   `vi-context-menu-launcher.exe`.
2. Put it in any folder you own (not inside Program Files).
3. Start the game.
4. Run it. The first time, it downloads `vi_context_menu.dll` next to itself (the **Install** button tries again
   if that fails). It then waits for the game (`vodka.exe` by default) and ViceHook, then
   injects by itself. **Inject**, **Eject** and **Update** are also buttons in its window.
   If your game process has another name, pass it as an argument: `vi-context-menu-launcher.exe mygame.exe`.

Windows SmartScreen or your antivirus may warn you: the launcher is unsigned and injects a DLL into
another process, which is what such warnings look for. The source is here and releases are built by
[GitHub Actions](.github/workflows/build.yml), so you can check or build it yourself.

## Update

The launcher shows its version and tells you when a new one exists. Click **Update**. It downloads the latest release, checks the files against
`SHA256SUMS`, replaces them, injects again and restarts itself.

## Uninstall

Click **Eject**, delete the folder, and delete `%APPDATA%\vi_context_menu` (settings and log).

## How to use

1. Hold **Ctrl**: a cursor appears and the camera stops following the mouse.
2. Move it over something: its type and distance are shown.
3. **Right click** to open its menu. Hover a line with an arrow to open the submenu. Scroll longer lists
   with the mouse wheel or the scroll bar.
4. **Click** an action. Click outside the menu to close it; release Ctrl to leave.

Inside a car, right click your car and use **Me** for actions on yourself. During noclip, **C** goes
down (Space goes up).

**Settings:** press **F2** (or right click yourself or the ground, then **Settings**) for a panel with the
language, colour, position, key, cursor speed, range, slow motion, what can be selected, 5 config slots
and eject. Arrows move, Left and Right change a value, Enter selects, Backspace goes back.

![Settings](docs/settings.png)

Map scenery that the game does not treat as an object can only be selected as ground.

## Troubleshooting

| Problem | What to try |
|---|---|
| "ViceHook.dll is not loaded" | Install ViceHook and restart the game. |
| "access to the game denied" | Run the launcher with the same rights as the game. |
| Nothing appears on screen | Play in borderless or windowed mode, with the game in front. |
| An action does nothing | Some game functions do not answer on every build. Open an issue with the action name. |
| Crash | Attach `%APPDATA%\vi_context_menu\menu.log` to an issue. |

## Build from source

Install [Rust](https://rustup.rs), then:

```
cargo build --release
```

The DLL and the launcher are in `target/release`. The pictures of this page are generated with
`SHOWCASE=docs cargo test --release --lib showcase -- --test-threads=1`.

To publish an update: raise `version` in `Cargo.toml`, commit, then push a tag `vX.Y.Z`.

## Disclaimer

For single player only. Do not use it online. Save your game first: deleting or killing mission
characters can block a mission. This project is not affiliated with or endorsed by Rockstar Games or
Take-Two Interactive. Use it at your own risk.

## License

[MIT](LICENSE). Third-party data is credited in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

See also [VI Mod Menu](https://github.com/Akrapovic560/vi-mod-menu): the classic F1 trainer. Both can be
injected at the same time.
