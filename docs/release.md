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
| `publish` | `v*` tags only (needs `desktop`) | a **draft** GitHub Release for the tag with every installer and `sha256sums.txt` attached |

## Cutting a release

1. Set the new version in `app/src-tauri/tauri.conf.json` (it names the
   installers; keep `app/src-tauri/Cargo.toml` and `app/package.json` in step)
   and commit.
2. Tag and push the tag:

   ```sh
   git tag v0.2.0
   git push origin v0.2.0
   ```

3. The workflow first checks that the tag equals the `tauri.conf.json` version
   (it stops otherwise), builds the three desktop apps, and creates a draft
   release with generated notes. Review it under *Releases*, edit the notes,
   and press **Publish**. Re-running the workflow for the tag replaces the
   draft's files.

Builds from a plain push to master or a manual run never create a release.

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
(default `gmp` feature = full GMP). On Linux the workflow installs
`libgmp-dev` and links the system libgmp. The macOS and Windows legs link a
**static** GMP 6.3.0 through `GMP_PREFIX`, so the bundles have no runtime
dependency (D1):

* macOS: `scripts/build_gmp_native.sh` builds the pinned tarball (the same
  sha256 as the WASM build) with `--enable-static --disable-shared --with-pic`
  (plus `--enable-fat` on x86_64, so the assembly never assumes the build
  machine's CPU) and runs GMP's `make check` before use. A final step fails the
  job if `otool -L` shows the app loading a GMP dylib.
* Windows: vcpkg's `gmp` port with an overlay triplet (x64, static library,
  dynamic CRT to match Rust's MSVC target, release only).

Both are cached (`actions/cache`, key: GMP version + script hash + a recipe
version to bump by hand). Before bundling, `cargo test` in `app/src-tauri`
runs real compile/solve/evaluate requests through the Tauri IPC against the
linked GMP (Linux and macOS). On Windows, cargo's test binary for a Tauri app
cannot start (it lacks the Common-Controls v6 manifest that tauri-build embeds
only in the app; tauri-apps/tauri#13419), so that leg runs co-poly's
exact-arithmetic suite against the linked GMP instead. The vendored mini-gmp, which these legs used before, is exact but
about 8× slower, which made the macOS and Windows apps slower than the web
app; it remains available as `--features mini-gmp` for builds without GMP.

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

GMP for local builds: Linux needs `libgmp-dev`. On macOS, `brew install gmp`
is enough for a build you run yourself (build.rs finds Homebrew's GMP and
links it dynamically); for a bundle you give to others, build the static
library first and point `GMP_PREFIX` at it:

```sh
bash scripts/build_gmp_native.sh "$HOME/.cache/gmp-static"
GMP_PREFIX="$HOME/.cache/gmp-static" pnpm -C app tauri build
```

On Windows, install the static library with vcpkg
(`vcpkg install gmp:x64-windows-static-md`) and set `GMP_PREFIX` to
`<vcpkg>\installed\x64-windows-static-md`. Without GMP at all,
`pnpm -C app tauri build --features mini-gmp` uses the vendored mini-gmp
(about 8× slower solves).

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
DMG. The static GMP from `scripts/build_gmp_native.sh` is single-arch, so a
universal build needs one GMP per architecture merged with `lipo` (or
`--features mini-gmp`).
