# Onboarding assets

- `macbook-pro-13-2020.glb`: the 3D master of the 13-inch MacBook Pro (2020 enclosure) from the devices repository, `assets/macbook_pro13_2020/model.glb`, unchanged (SHA-256 `30d6b764019efa389a671eabd604d528f9b15a410a169b0551908120a2a2369e`). The window turns it on the way in.
- `macs/*.glb`: the 3D masters of the other Mac enclosures, from the devices repository at 65e685e (`assets/apple/<enclosure>/model.glb`, the file named for its enclosure with hyphens), unchanged. The window shows the one the person's Mac is; which Mac is which enclosure is `crates/shell/src/onboarding/machines.rs`, made from the same repository's `assets/index.json`.
- `isonomic-logo-sound.wav`: the mark's sound from the brand folder, unchanged: two channels, 48 kHz, 16-bit, 4.2 s. The window plays it with the mark's intro and fades it out before the mark moves.
- `clipboard-white.glb`: the white clipboard's 3D master from the devices repository, `assets/onboarding/clipboards/clipboard_white/model.glb` on its `repo/asset-groups` branch at 1282a50, unchanged (SHA-256 `bea06b0cd68c2de357e758b782b6229be0a15c8fbde68ffdfc5344bd97e51e1f`). The third screen turns it on the way in and rests on it.
- `anud-pen.glb`: the Anud pen's 3D master from the devices repository, `assets/anud_pen/model.glb` at 10a7efc, unchanged (SHA-256 `479901d44b639a49322009eff40544a7bd9a8b34f833a2497faa1b6bed3a5ca5`). Likewise.
- `face-id-seal.glb`: the Face ID tile's 3D master from the devices repository, `assets/onboarding/tiles/tile_faceid/model.glb` on its `repo/asset-groups` branch at 5e3c044, unchanged (SHA-256 `9f9d1ccc83cef656b59f14ca70e56f8c7947bde4a44de9a7abc0e63de00e5466`). The fourth screen turns it on the way in and rests on it; its rings of light are drawn by the window.
- `drive-*.glb` (gemma, hugging-face, microsoft, mistral, qwen): the drives' 3D masters with their engraved marks, from the devices repository's `drives/marks` branch at 3c37fb3 (`assets/drive_<name>/model.glb`), unchanged. "Local AI models" draws them once, tilted as the design has them.
- `pill-*.glb` (asana, dropbox, figma, github, linear): the pills' 3D masters with their embossed marks, from the devices repository's `pills/marks` branch at 3835be7 (`assets/onboarding/pills/pill_<name>/model.glb`), unchanged. "Add integrations" draws them once, from above.
- `wallet-cream.glb` and `id-card-black.glb`: the card wallet's and the ID card's 3D masters from the devices repository's `repo/asset-groups` branch at 30aef43 (`assets/onboarding/badges/wallet_cream/model.glb` and `badges/idcard_black/model.glb`), unchanged. "Your account exists." draws them once, from above.
- `recovery-kit-holder.glb` and `recovery-kit-padlock.glb`: the recovery kit's titanium holder and its padlock, 3D masters from the devices repository's `repo/asset-groups` branch at 03f0ae4 (`assets/onboarding/vault/holder_titanium/model.glb`, SHA-256 `0691772552c1e38cd2d730c904f8033d9caf8d89886ae8fe5dd5748e690b0884`, and `vault/padlock_black/model.glb`, SHA-256 `90a40b7151bc1f81b0f8a0d1373ffe00520ef81a2269bb3230e1a869cf1f3df9`), unchanged. "Save your recovery kit" and "Confirm your recovery kit" draw them as they move.
- `menu-bar.png`: the design's flat picture for the one step that has no 3D model yet, exported at three pixels to a point, with the white ground cleared so it sits on the sidebar. To be replaced by a 3D model.
- `logos/*.png`: the marks beside the rows of "Local AI models" and "Add integrations", the design's own pictures (Isonomic Desktop, "09 · Local AI models" and "10 · Add integrations"), each in its 40-point box, exported at three pixels to a point, unchanged.

- `logos/*.png` for the connector catalogue, added for "Add integrations": rasterised from the Simple Icons package (npm `simple-icons` 16.37.0, CC0-1.0; the marks remain their owners' trademarks) in each mark's own colour, very light colours drawn dark, at 100 pixels inside a clear 120-pixel square. One file per icon:

| File | Simple Icons slug |
| --- | --- |
| `airtable.png` | airtable |
| `asana.png` | asana |
| `box.png` | box |
| `cloudflare.png` | cloudflare |
| `confluence.png` | confluence |
| `gmail.png` | gmail |
| `google-calendar.png` | googlecalendar |
| `google-docs.png` | googledocs |
| `google-drive.png` | googledrive |
| `hubspot.png` | hubspot |
| `intercom.png` | intercom |
| `jira.png` | jira |
| `paypal.png` | paypal |
| `sentry.png` | sentry |
| `square.png` | square |
| `stripe.png` | stripe |
| `supabase.png` | supabase |
| `vercel.png` | vercel |
| `webflow.png` | webflow |
| `zoom.png` | zoom |

  GitHub, Linear, Notion, Figma, Dropbox, Hugging Face and Zapier use the design's own pictures above; the three Microsoft connectors use `microsoft.png`. Simple Icons has no icon for Slack, Canva, Salesforce or monday.com: their rows show the name's first letter on a chip, drawn by the window.

All are replaced, never edited: the models from the devices repository, the sound from the brand folder.

`models.sha256` pins every model here: its SHA-256, whether a computer has its logo, and the devices repository commit it came from. Replacing a model replaces its line there too; `crates/device3d/tests/bundled_models.rs` checks the two agree.
