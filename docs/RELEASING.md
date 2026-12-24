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
   git commit -am "Letterpin 0.4.0"
   git push
   git tag v0.4.0
   git push origin v0.4.0
   ```

6. **Wait** for the run called Release, about an hour. It stops by itself if the tag, `Cargo.toml` and the changelogs speak of different
   versions, if a test fails, or if a package does not start.
7. **Look at the draft** under Releases: thirteen files, or fourteen with the zip for Windows on ARM. Read the text once as somebody who
   does not know the program. Then press **Publish release**.

The links in the README lead to `releases/latest/download/…`, so the names of the files never change.

## What is in it

| File | Made by |
| --- | --- |
| `letterpin-setup.exe`, `letterpin-windows-x64.zip` | `packaging/windows/build.ps1` |
| `letterpin-windows-arm64.zip`, if it builds | the same with `-Arch arm64` |
| `letterpin-macos-universal.dmg` | `packaging/macos/build.sh` |
| `letterpin-linux-x86_64` and `-arm64` as `.AppImage`, `.deb`, `.rpm`, `.tar.gz` | `packaging/linux/build.sh` |
| `SHA256SUMS.txt` | the workflow itself |

Each of them is installed or started before the draft is made: on Windows as a rehearsal beside the real registry, on a Mac out of the disk
image, on Linux in containers of Ubuntu, Debian, AlmaLinux, Fedora and Arch without a network.

## Signing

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
- Inno Setup: `.github/workflows/release.yml`
