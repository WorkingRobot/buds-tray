# buds-tray

System tray icon for Nothing and CMF earbuds on Linux. It talks to the buds over the same
RFCOMM protocol the Nothing X app uses, so it needs no phone.

- Icon shows left, right and case battery as bars; the tooltip gives exact levels.
- Menu: noise control, EQ presets and custom bass/mid/treble, ultra bass, spatial audio,
  low latency, in-ear detection, dual connection, gesture bindings, find my buds.
- Settings changed on the buds or from a phone show up live.

Tested on CMF Buds 2 Plus. The model table (`src/models.in`) covers the other Nothing and
CMF models the app knows, but they are untested; features the buds don't answer for stay
hidden. Regenerate it from a Nothing X APK with `tools/gen-models.py base.apk > src/models.in`.

## Install

Nix, with home-manager:

```nix
inputs.buds-tray.url = "git+https://git.collar.sh/asriel/buds-tray";

# home-manager config
imports = [ inputs.buds-tray.homeManagerModules.default ];
services.buds-tray.enable = true;
```

Elsewhere: `cargo install --path .` (needs `pkg-config` and dbus headers), then
`cp contrib/buds-tray.service ~/.config/systemd/user/ && systemctl --user enable --now buds-tray`.

The buds must be paired and connected through BlueZ.
