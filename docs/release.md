# Release pipeline

One React + TypeScript + Vite bundle ships two ways (decision D1): as the web
app and as the Tauri 2 desktop shell. The desktop bundle vendors cddlib and is
therefore GPL-2.0-or-later (see `LICENSING.md`).

## What the workflows build

`.github/workflows/release.yml`:

| Job | Trigger | What it produces |
| --- | ------- | ---------------- |
| `wasm` | any trigger of the workflow (the job delegates to the reusable `wasm.yml`, which `docs.yml` also calls directly) | `wasm-pkg` artifact: the platform-independent WASM engine pkg (`app/packages/engine/pkg`), built once on Linux |
| `desktop` | `v*` tags, `workflow_dispatch` (needs `wasm`) | `causaloptim2-<os>` artifact per OS: Linux AppImage + `.deb`, Windows NSIS + MSI, macOS DMG (universal on demand, see below) |

GitHub Pages is deployed only by `.github/workflows/docs.yml`, which publishes
one site: the book at `https://<owner>.github.io/<repo>/`, the web app under
`/app/`, and the R pkgdown site under `/r/` (including the "Covariates and
bounds" vignette). `release.yml` never deploys to Pages.

The web build works under a sub-path: Vite `base` comes from `VITE_BASE`
(default `/`, `app/vite.config.ts`); the docs job sets it to
`/<repository-name>/app/`, and share links live in the URL hash (`#/p/...`), so
they are identical under any sub-path. Verify a sub-path build locally:

```sh
VITE_BASE=/causaloptim2/ pnpm -C app build
pnpm -C app preview   # open http://127.0.0.1:4173/causaloptim2/
```

The `wasm` job installs the WASM toolchain the way `scripts/build_wasm.sh`
expects (see `app/packages/engine/README.md`): cargo with the
`wasm32-unknown-unknown` target, `wasm-bindgen` 0.2.130 (installed with
`--root ~/.local` so the script finds it in `~/.local/bin`), and wasi-sdk 34
under `~/.local/opt/wasi-sdk-34.0-x86_64-linux`. The GMP sources and the
wasi-sdk are fetched on first run and cached between runs. The `desktop` job
downloads the `wasm-pkg` artifact and runs `pnpm build:web`
(engine TypeScript + Vite, no `build:wasm`), so the GNU-only WASM build never
runs on Windows or macOS. On Windows the workflow's bash steps run under
Git Bash only via the `wasm` job's Linux runner; no bash runs on Windows.

Native GMP: the shell links `co-tauri-cmds` → `co-engine` → `co-poly`
(default `gmp` feature = system libgmp). On Linux the workflow installs
`libgmp-dev`. On non-Linux, `app/src-tauri/Cargo.toml` enables co-poly's
vendored `mini-gmp` feature under `cfg(not(target_os = "linux"))`, which
takes precedence over `gmp` under feature unification — the same approach as
`bindings/python/Cargo.toml` — so the Windows and macOS builds need no system
GMP and ship with no dynamic dependency (D1).

One-time repository setting for the Pages deploy: Settings → Pages → Source:
**GitHub Actions**. Without it `actions/deploy-pages` has no Pages
environment to deploy to.

## Local desktop build

```sh
pnpm -C app install
pnpm -C app tauri build         # release bundle
pnpm -C app tauri build --debug # quick check
```

On Linux the bundle lands in `app/src-tauri/target/release/bundle/`
(`appimage/…AppImage`, `deb/…deb`). `pnpm tauri build` runs `pnpm build`
first (WASM engine + web bundle), so the WASM prerequisites above apply
locally too. To build without rebuilding the WASM engine (CI path), use
`pnpm -C app tauri build --config '{"build":{"beforeBuildCommand":"pnpm build:web"}}'`.

## Signing: user-managed, no secrets in the repo

Signing is **not** automated and nothing here stores keys. To sign a release
you build, follow the platform steps on your own machine and ship the signed
artifacts yourself. Step-by-step signing guides: Tauri signs Windows
installers via
<https://v2.tauri.app/distribute/sign/windows/> and macOS apps via
<https://v2.tauri.app/distribute/sign/macos/>.

### macOS (Apple Developer ID + notarization)

1. Install your Developer ID Application certificate in the keychain.
2. Sign every application in the bundle:

   ```sh
   codesign --deep --options runtime --timestamp \
     -s "Developer ID Application: <Team Name>" \
     app/src-tauri/target/release/bundle/macos/causaloptim2.app
   ```

3. Notarize and staple (uses an app-specific password you keep locally):

   ```sh
   ditto -c -k --sequesterRsrc --keepParent app/…/causaloptim2.app out.zip
   xcrun notarytool submit out.zip --apple-id <you@example> \
     --team-id <TEAMID> --password <app-specific-password> --wait
   xcrun stapler staple app/…/causaloptim2.app
   ```

   The DMG can be built from the stapled `.app` with
   `hdiutil create -volname causaloptim2 -srcfolder … -ov -format UDZO
   causaloptim2.dmg`; Apple's guidance is
   <https://developer.apple.com/documentation/xcode/distributing-your-app-to-registered-developers>.

### Windows (signtool)

1. Install your code-signing certificate (or an Azure Trusted Signing
   account):
2. Sign the NSIS and MSI bundles:

   ```sh
   signtool sign /fd SHA256 /a app/src-tauri/target/release/bundle/nsis/*.exe
   signtool sign /fd SHA256 /a app/src-tauri/target/release/bundle/msi/*.msi
   ```

   See Tauri's Windows signing guide:
   <https://v2.tauri.app/distribute/sign/windows/>.

### Linux

No signing step: the AppImage and `.deb` are distributed as built. If you
want checksums, the release job already uploads the artifacts; publish a
`sha256sums.txt` alongside them on the release page.

## Universal macOS builds

Tauri's `--target` flag selects the Rust target; a universal DMG needs both
macOS targets installed:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
pnpm -C app tauri build --target universal-apple-darwin
```

The workflow builds the macOS job as a single-arch (native runner) build by
default; run the command above on a macOS runner when you want a universal
DMG.
