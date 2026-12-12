# Release pipeline

One React + TypeScript + Vite bundle ships two ways (decision D1): as the web
app and as the Tauri 2 desktop shell. The desktop bundle vendors cddlib and is
therefore GPL-2.0-or-later (see `LICENSING.md`).

## What the workflows build

`.github/workflows/release.yml`:

| Job | Trigger | What it produces |
| --- | ------- | ---------------- |
| `desktop` | `v*` tags, `workflow_dispatch` | `causaloptim2` artifact per OS: Linux AppImage + `.deb`, Windows NSIS + MSI, macOS DMG (universal on demand, see below) |
| `pages` | push to `master` | The web build at `https://<owner>.github.io/<repo>/` |

The web build works under a sub-path: Vite `base` comes from `VITE_BASE`
(default `/`, `app/vite.config.ts`); the Pages job sets it to
`/<repository-name>/`, and share links live in the URL hash (`#/p/...`), so
they are identical under any sub-path. Verify a sub-path build locally:

```sh
VITE_BASE=/causaloptim2/ pnpm -C app build
pnpm -C app preview   # open http://127.0.0.1:4173/causaloptim2/
```

Every job that runs `pnpm build` first installs the WASM toolchain the
same way `scripts/build_wasm.sh` expects (see `app/packages/engine/README.md`):
cargo with the `wasm32-unknown-unknown` target, `wasm-bindgen` 0.2.130, and
wasi-sdk 34 under `~/.local/opt/wasi-sdk-34.0-x86_64-linux`. The GMP sources
and the wasi-sdk are fetched on first run and cached between runs.

## Local desktop build

```sh
pnpm -C app install
pnpm -C app tauri build         # release bundle, §27 of Tauri 2
pnpm -C app tauri build --debug # quick check
```

On Linux the bundle lands in `app/src-tauri/target/release/bundle/`
(`appimage/…AppImage`, `deb/…deb`). `pnpm tauri build` runs `pnpm build`
first (WASM engine + web bundle), so the WASM prerequisites above apply
locally too.

## Signing: user-managed, no secrets in the repo

Signing is **not** automated and nothing here stores keys. To sign a release
you build, follow the platform steps on your own machine and ship the signed
artifacts yourself:

### macOS (Apple Developer ID + notarization)

1. Install your Developer ID Application certificate in the keychain.
2. Sign every application in the bundle:

   ```sh
   codesign --deep --options runtime --timestamp \
     --entitlements app/src-tauri/tauri.macos.entitlements \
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

   See <https://learn.microsoft.com/windows/msi/install/signing-a-windows-installer-package-for-install-on-a-machine-that-has-uefi-secure-boot-enabled>.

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
