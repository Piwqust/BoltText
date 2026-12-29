# Making a release

GitHub builds everything. A push to `main` with a version in `Cargo.toml` that nobody has yet makes a **draft** with all files in it, and
nobody sees it until you press Publish. Small versions often: 0.6.1, 0.6.2 and so on.

## Step by step

1. **Set the version** in `Cargo.toml`, under `[workspace.package]`, and run `cargo check` once so that `Cargo.lock` follows.
2. **Write what is new.** In `CHANGELOG.md` and `CHANGELOG.ru.md` a heading `[0.6.1] - 2026-12-29` goes under `[Unreleased]`, which stays
   empty above it.
3. **Make its page**, `docs/releases/0.6.1.md`, with the pictures in the folder `docs/releases/0.6.1`. It stands above the text of the
   changelog. A release without a page has the changelog alone.

   ```sh
   python tools/brand/moving.py title 0.6.1 docs/releases/0.6.1      # the icon and the name, as an SVG that moves
   python tools/brand/moving.py files docs/releases/0.6.1            # the icons of files, the same way
   python tools/brand/media.py target/local/bolttext.exe selection colours docs/releases/0.6.1    # films out of the real program
   python packaging/macos/dmg/draw.py film docs/releases/0.6.2/dmg.webp    # how the disk image for the Mac is used
   python tools/release_notes.py 0.6.1 CHANGELOG.md                  # the whole text, as it will stand there
   ```

4. **Have the notices follow** if crates have changed. CI says so if they have; the first lines of `tools/third_party.py` say how.
5. **Commit and push to main.** No tag: Publish makes it, at the commit the files were built of.
6. **Wait** for the run called Release. It stops by itself if `Cargo.toml` and the changelogs speak of different versions, if a test fails,
   if a package does not start, or if the signature is not that of the key in the program. Mend it and push again: the version is still
   not out, so all of it goes on by itself.
7. **Look at the draft** under Releases: fourteen files, or sixteen with the two for Windows on ARM. Read the text once as somebody who
   does not know the program. Then press **Publish release**, or `gh release edit v0.6.1 --draft=false`.

To try everything without a release: Actions → Release → Run workflow. The files hang on the page of the run for a week, and the pictures
of the window under `pictures-…`.

The links in the README lead to `releases/latest/download/…`, so the names of the files never change. With the button **Publish** every
BoltText that is installed learns of the version within half a day.

## Why it is quick, and what happens when GitHub stumbles

- **What has not changed is not compiled again.** `tools/ci.py` remembers the content of every file a build was made of. In a fresh checkout
  a file with the same content gets an old date, so cargo takes it for what it is: unchanged. The caches are made by runs on `main`
  alone, one for each system, for the tests and for the packages (`.github/actions`).
- **Nothing is checked twice.** A push with a new version is checked by the run that releases it, and CI leaves it alone.
- **Nobody waits for a rare computer.** GitHub has few Macs with Apple's own processor. A release is tested and packed on one with an Intel
  processor, which comes within minutes and builds the same app for both. The tests on Apple silicon run beside it, in CI.
- **A computer that GitHub loses is asked for again.** The workflow Again starts such jobs once more, up to four times. A job in which a step
  of ours failed it leaves alone.
- **The network may break off.** Packages of Ubuntu, images of distributions and crates are asked for several times, and none of them for
  longer than it takes.

## What is in it

| File | Made by |
| --- | --- |
| `bolttext-setup.exe`, `bolttext-windows-x64.zip` | `packaging/windows/build.ps1` |
| `bolttext-setup-arm64.exe`, `bolttext-windows-arm64.zip`, if they build | the same with `-Arch arm64` |
| `bolttext-macos-universal.dmg` | `packaging/macos/build.sh` |
| `bolttext-linux-x86_64` and `-arm64` as `.AppImage`, `.deb`, `.rpm`, `.tar.gz` | `packaging/linux/build.sh` |
| `bolttext-update-macos.tar.xz`: what a Mac fetches for itself | `packaging/macos/build.sh` |
| `bolttext-update.json`: the signed file that installed copies read | the workflow itself |
| `SHA256SUMS.txt` | the workflow itself |

Each of them is installed or started before the draft is made: on Windows as a rehearsal beside the real registry, on a Mac out of the disk
image, on Linux in containers of Ubuntu, Debian, AlmaLinux, Fedora and Arch without a network.

## The key of the updates

`bolttext-update.json` says which version is out, and the size and the sum of each file. It is signed, and a BoltText takes nothing whose
signature does not fit the key it was built with, `crates/update/public.key`. The private half is the secret `BOLTTEXT_UPDATE_KEY` of the
repository, an Ed25519 key as PKCS#8 in base64:

```sh
openssl genpkey -algorithm ed25519 -outform DER | base64 -w0 > update-signing.key
base64 -d update-signing.key | openssl pkey -inform DER -pubout -outform DER | tail -c 32 | base64 -w0 > crates/update/public.key
gh secret set BOLTTEXT_UPDATE_KEY < update-signing.key
```

Keep a copy of it offline, and never in here. If it is **lost**, no installed copy can be updated any more, and everybody has to install a
version with a new key by hand. If it **gets out**, whoever has it and can publish here can send a program to everybody.

To change it, put the new public key beside the old one (`PUBLIC_KEYS` in `crates/update/src/manifest.rs`) and sign that release with the
old key. Later ones get the new key.

Only the job `sign` sees the key, and it runs nothing but `openssl` and `jq` of the machine itself. Keep it so.

Before a release that changes how updates work run `python tools/update_test.py`: it installs one version unseen, lets it find a newer one
on this computer and press its own button.

## Signing the programs

Without a certificate everything works, but Windows and macOS ask before the first start ([INSTALL.md](INSTALL.md) says what to press). To get
rid of the question, put these into the repository: Settings → Secrets and variables → Actions. Nothing else has to be changed.

| Secret | What it is |
| --- | --- |
| `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | a certificate for signing code as `.pfx`, in base64, and its password |
| `MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD` | a "Developer ID Application" certificate as `.p12`, in base64, and its password. It takes a paid account at Apple |
| `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, `NOTARY_PASSWORD` | the account at Apple, the number of the team, and a password for this app alone. With them Apple looks at the disk image, and macOS opens it without a question |

Base64 is made with `base64 -w0 file.pfx` on Linux, `base64 -i file.p12` on a Mac, or in PowerShell with
`[Convert]::ToBase64String([IO.File]::ReadAllBytes('file.pfx'))`.

## If something goes wrong

- **One job failed for no reason of ours**, and Again has not seen it: press "Re-run failed jobs".
- **A mistake in the program**, and nobody has it yet: mend it and push. The draft is made anew.
- **It is published already**: never change the files of a published version, people have checked their sums. Mend it and publish 0.4.1.

## What is pinned

Everything the build takes from others has a fixed version and, where it is not a crate, a checksum. Now and then somebody should raise
them:

- the actions, by commit: `.github/workflows/*.yml`
- Rust: `toolchain:` in the same files, and `RUST` in `packaging/linux/base.Containerfile`
- the old distribution for the packages of Linux, rustup and libxkbcommon: `packaging/linux/base.Containerfile`
- the first part of the AppImage: `packaging/linux/build.sh`
- the distributions the packages are tried on: `packaging/linux/check.sh`
