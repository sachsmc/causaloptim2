# A1: app scaffold, acceptance evidence

Screenshots of the shell (regenerate with `pnpm -C app e2e:screenshots`):

| File              | Shows                                                                                           |
| ----------------- | ----------------------------------------------------------------------------------------------- |
| `shell-light.png` | Balke–Pearl example opened and solved through the mock engine; explain drawer open; light theme |
| `shell-dark.png`  | The same, dark theme                                                                            |
| `shell-empty.png` | The shell before a project is open: all panes show placeholders                                 |

The bounds shown are the canned Balke–Pearl result of `spec/examples/balke-pearl.bound.json` (8 lower and 8 upper terms), served by the mock engine in `app/src/engine/mock/`. Nothing in the screenshots comes from the real engine (card B2).

Commands used for acceptance (Node 24, `~/bin` on `PATH` for Cargo): `pnpm -C app install`, `build`, `lint`, `typecheck`, `test`, `e2e`, and `pnpm -C app tauri build --debug`. See `app/README.md`.
