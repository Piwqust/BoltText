# Making a release

GitHub builds everything. A tag makes a **draft** with all files in it, and nobody sees it until you press Publish.

## Step by step

1. **Try it first.** On GitHub: Actions → Release → Run workflow. It builds and starts the same files as a release and publishes nothing.
   They hang on the page of the run for a week. Look at the pictures too: Actions → CI → the latest run → `pictures-…`.
2. **Set the version** in `Cargo.toml`, under `[workspace.package]`, and run `cargo check` once so that `Cargo.lock` follows.
3. **Write what is new.** In `CHANGELOG.md` and `CHANGELOG.ru.md` the heading `[Unreleased]` becomes `[0.4.0] - 2026-12-24`, with a new
   empty `[Unreleased]` above it. The English part becomes the text of the release.
4. **Have the notices follow** if crates have changed. CI says so if they have; the first lines of `tools/third_party.py` say how.
5. **Commit, tag, push.** The tag is the version with a `v` before it.

   ```sh
   git commit -am "BoltText 0.4.0"
   git push
   git tag v0.4.0
   git push origin v0.4.0
   ```

6. **Wait** for the run called Release, about an hour. It stops by itself if the tag, `Cargo.toml` and the changelogs speak of different
   versions, if a test fails, if a package does not start, or if the signature is not that of the key in the program.
7. **Look at the draft** under Releases: fourteen files, or sixteen with the two for Windows on ARM. Read the text once as somebody who
   does not know the program. Then press **Publish release**.

The links in the README lead to `releases/latest/download/…`, so the names of the files never change. With the button **Publish** every
BoltText that is installed learns of the version within half a day.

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

- **One job failed for no reason of ours**, a download that broke off for example: press "Re-run failed jobs".
- **A mistake in the program**: delete the draft and the tag (`git push --delete origin v0.4.0`, `git tag -d v0.4.0`), mend it, and tag again.
- **It is published already**: never change the files of a published version, people have checked their sums. Mend it and publish 0.4.1.

## What is pinned

Everything the build takes from others has a fixed version and, where it is not a crate, a checksum. Now and then somebody should raise
them:

- the actions, by commit: `.github/workflows/*.yml`
- Rust: `toolchain:` in the same files, and `RUST` in `packaging/linux/base.Containerfile`
- the old distribution for the packages of Linux, rustup and libxkbcommon: `packaging/linux/base.Containerfile`
- the first part of the AppImage: `packaging/linux/build.sh`
- the distributions the packages are tried on: `packaging/linux/check.sh`
