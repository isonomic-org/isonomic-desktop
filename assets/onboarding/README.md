# Onboarding assets

- 3D models (`*.glb`, `macs/*.glb`): the 3D masters from the 3D repository (`isonomic-3d`), `main` at 4d1adbf, unchanged. `models.sha256` names that commit and lists each one's SHA-256, its path there and the last commit to change it. The lines below say what the window does with each.
- `macbook-pro-13-2020.glb`: the 13-inch MacBook Pro (2020 enclosure), `assets/apple/macbook_pro13_2020/model.glb`. The window turns it on the way in.
- `macs/*.glb`: the other Mac enclosures (`assets/apple/<enclosure>/model.glb`, the file named for its enclosure with hyphens), every one with its logo: the twelve that had none are the re-rendered ones from ff2642b. The window shows the one the person's Mac is; which Mac is which enclosure is `crates/shell/src/onboarding/machines.rs`, made from the same repository's `assets/index.json`.
- `isonomic-logo-sound.wav`: the mark's sound from the brand folder, unchanged: two channels, 48 kHz, 16-bit, 4.2 s. The window plays it with the mark's intro and fades it out before the mark moves.
- `clipboard-white.glb`: the white clipboard, `assets/onboarding/clipboard_white/model.glb`. The third screen turns it on the way in and rests on it.
- `anud-pen.glb`: the Anud pen, `assets/onboarding/anud_pen/model.glb`. Likewise.
- `face-id-seal.glb`: the Face ID tile, `assets/onboarding/tile_faceid/model.glb`. The fourth screen turns it on the way in and rests on it; its rings of light are drawn by the window.
- `drive-*.glb` (gemma, hugging-face, microsoft, mistral, qwen): the drives with their engraved marks, `assets/drives/drive_<name>/model.glb`. "Local AI models" draws them once, tilted as the design has them.
- `pill-*.glb` (asana, dropbox, figma, github, linear): the pills with their embossed marks, `assets/pills/pill_<name>/model.glb`. "Add integrations" draws them once, from above.
- `wallet-cream.glb` and `id-card-black.glb`: the card wallet and the ID card, `assets/onboarding/wallet_cream/model.glb` and `idcard_black/model.glb`. "Your account exists." draws them once, from above.
- `recovery-kit-holder.glb` and `recovery-kit-padlock.glb`: the recovery kit's titanium holder and its padlock, `assets/onboarding/holder_titanium/model.glb` and `padlock_black/model.glb`. "Save your recovery kit" and "Confirm your recovery kit" draw them as they move; the padlock's body carries its key cylinder (`plug`).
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

All are replaced, never edited: the models from the 3D repository, the sound from the brand folder.

`models.sha256` pins every model here: its SHA-256, the 3D repository commit and path it came from, and `logo` for a computer. Replacing a model replaces its line there too; `crates/device3d/tests/bundled_models.rs` fails when the folder and the file disagree, a computer has no logo, or a line's source does not fit its file. With a checkout of the 3D repository the same test file checks every line against it:

```sh
ISONOMIC_3D_DIR=<checkout> cargo test -p device3d --test bundled_models -- --ignored
```
