# Roadmap: ideas and decisions

Ideas from users for the pages NitroSense for Linux hasn't built yet, and what was decided about each. Words follow
[GLOSSARY.md](../GLOSSARY.md). Source: [#49](https://github.com/abduvaliy-engineer/Nitro-Sense/issues/49).

## Rule for new pages

Pages that need extra tools (Checkup, App Center) start their work only when their tab opens: no scans, `smartctl`
calls or app lists at startup. The background part stays as light as it is now.

## Decided

| Area | Idea (#49) | Decision |
| --- | --- | --- |
| Live Update | Also check for linuwu-sense and other driver updates | Already done for the driver the installer built: the installer pins a linuwu-sense commit, and Update All rebuilds the driver when a release moves that pin. A driver installed another way is left alone. No change. |
| Personal Settings | Bluelight Shield through wlsunset or wlr-gamma-control | Stays an unavailable control. Most desktops have their own night light. Low priority. |
| Checkup | SSD, battery and RAM diagnostics | Copy NitroSense's Checkup. Linux sources: battery health from `/sys/class/power_supply` (no UPower needed); SSD health from `smartctl` / `nvme-cli` (needs root: one password prompt). Memtest86+ is cut: it runs only after a reboot into the bootloader. |
| App Center | Launch installed apps, open the package manager | Copy NitroSense's layout and list the installed apps from their desktop entries (the reader App Sync already uses). No package manager. |
| Support | Open this repository | The Support button opens the repository's Issues page. Small: planned with the next patch. |
| Settings | Update checker, 2D logo, temperature unit, tweaking the default modes | Copy NitroSense's Settings page. The update checker already exists as Live Update. The other extras are own designs (below) unless NitroSense's Settings has them. |

## Own designs, later

Not part of copying NitroSense. Built only when the owner asks for them; until then the Windows-only features they
would replace stay as described in [ADR 0004](adr/0004-windows-only-features-not-required.md).

- **Experience Zone, microphone**: presets on top of PipeWire / PulseAudio.
- **Experience Zone, camera**: brightness and contrast through GStreamer; background blur and removal with an ONNX
  model.
- **Settings**: a 2D logo instead of the 3D one on Home, a °C / °F switch, editing the default modes.
