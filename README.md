# buds-tray

System tray icon + KDE Plasmoid for Nothing and CMF earbuds on Linux. It talks to your buds over RFCOMM via BlueZ, no phone necessary.

## Screenshots

![Home](images/home.png) ![Devices](images/devices.png)
![Gestures](images/gestures.png) ![Settings](images/settings.png)

## Support

Tested on CMF Buds 2 Plus, but all [supported](src/models.in) models *should* work, but are untested (and not all features are supported). To regenerate `models.in`, run `tools/gen-models.py base.apk > src/models.in` with a [Nothing X APK](https://play.google.com/store/apps/details?id=com.nothing.smartcenter).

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

Earbuds must be paired and connected through BlueZ.