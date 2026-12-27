# Releasing Brother Pdfly

A release is a tag `v<version>` on `main`. Pushing the tag, or publishing a release with a new tag on GitHub, starts two workflows that build the
installers and put them on that release. Diar Fazliu publishes.

## Cutting a release

1. **Set the version** on a branch. It lives only in `[workspace.package] version` in the root `Cargo.toml`:

   ```sh
   cargo xtask version                 # prints the current version
   cargo xtask version set 0.25.0      # updates Cargo.toml and Cargo.lock
   ```

2. **Date the changes:** `## Unreleased` in `CHANGELOG.md` becomes `## Brother Pdfly 0.25.0 (2026-12-27)`.
3. **Build and check it** before anyone sees it, from that branch:

   ```sh
   gh workflow run ci.yml --ref <branch>
   gh workflow run windows.yml --ref <branch>
   gh workflow run windows-check.yml --ref main -f run_id=<the Windows build's id>
   ```

   The last one installs, starts, prints with and removes the app on Windows Server.
4. **Merge** the branch into `main`.
5. **Publish** on GitHub: *Releases ▸ Draft a new release*, tag `v0.25.0` (created on publish, from `main`), title `Brother Pdfly v0.25.0`,
   and what is new in a few lines. No files: the two workflows add them, in about an hour and a half.
6. **Check what was published:** `windows-check.yml` again, with the tag.
7. **The website** offers a version of its own choosing (`config.js` in whatsthatbrother/workly). Change it once the files are there.

The app looks for the newest published release by itself, and offers it only when the file for its system is there.

## What gets built

| Workflow | Files |
|---|---|
| `windows.yml` (Windows 10+ x64) | `brother-pdfly-<v>-windows-x64.msi`, `brother-pdfly-<v>-windows-x64-portable.zip`, `brother-workly-office-setup-<v>-online.exe`, `brother-workly-office-setup-<v>-offline.exe` |
| `packages.yml` (Linux x86_64 and aarch64, glibc 2.35+) | `brother-pdfly-<v>-linux-<arch>.{AppImage,AppImage.zsync,deb,rpm,tar.gz}`, `brother-pdfly-cli-<v>-linux-<arch>.tar.gz` |
| `packages.yml` (macOS 11+, Apple silicon and Intel) | `brother-pdfly-<v>-macos-universal.dmg`, `brother-pdfly-cli-<v>-macos-universal.zip` |
| `store-package.yml`, by hand | the Microsoft Store package from a finished build ([microsoft-store.md](microsoft-store.md)) |

**Signing:** nothing is signed yet, so Windows and macOS warn at the first start. `packaging/windows/sign.ps1` and
`packaging/macos/import-cert.sh` sign once there is a certificate.

**Translations and fonts** come from storytold/craft-i18n at the commit in `craft-i18n.rev` and from storytold/craft-fonts at the commit the
workflows name. The build fails without them rather than shipping without them.

**OCR models:** the packaging scripts fetch every `kind = "model"` file in `ATTRIBUTION.toml` with `cargo xtask models`, which checks its
SHA-256, and put them beside the program. The app also looks in the folder `$PDFCRAFT_MODELS` names, first.

## Packages on your own computer

- **Windows:** `dotnet tool install -g wix --version 5.0.2`, then `pwsh packaging/windows/package.ps1 -Arch x64`. How the installer behaves is in
  [`packaging/windows/INSTALLATION.md`](../packaging/windows/INSTALLATION.md).
- **Linux:** `packaging/linux/package.sh`, or a part of it with `--formats "deb tar"`; it needs [nfpm](https://nfpm.goreleaser.com).
- **macOS:** `packaging/macos/package.sh --arch aarch64`, or `--arch universal` for both.

## Scanner detections

Antivirus and reputation scanners sometimes flag a released file. Check the facts before you change
code or answer publicly. The best known case is a match of the
`CobaltStrikeBeacon` family rule.

1. **Confirm the file is the release.** GitHub shows the SHA-256 of every file on the
   release page; compare them. Only a file whose hash matches the release says anything about that release.
2. **Record the signature.** `packaging/windows/security-audit.ps1` prints the Authenticode status:
   - `Valid`: the signature verifies.
   - `NotSigned`: no signature, as in developer and test builds. Not evidence of compromise by itself.
   - `HashMismatch`: the file changed after it was signed. Investigate.
   - `NotTrusted` or `UnknownError`: a signature exists but did not validate on this machine. Compare
     the signer and the hash with the release.
3. **Extract the payloads without running them.** Scan the executables inside the MSI and the
   portable zip, not only the outer installer. `7z x -oDIR brother-pdfly-<version>-windows-x64.msi`
   extracts them. The payload names are WiX-internal, so tell the executables apart by their file
   type. Don't install or run the MSI or the extracted files.
4. **Scan with YARA and keep every match.** Use your own copies of YARA and the rule. Brother Pdfly
   bundles neither, and the helper never runs in the app, the installer or CI:

   ```powershell
   pwsh packaging/windows/security-audit.ps1 -Path .\brother-pdfly.exe, .\brother-pdfly-cli.exe -YaraExe C:\tools\yara64.exe -YaraRule C:\rules\CobaltStrikeBeacon.yar
   ```

   The output lists each matched identifier with its offset, and the SHA-256 of the rule file.
   Record where the rule came from and its revision. For CAPEv2's `CobaltStrikeBeacon` rule, that is
   the commit that last changed `data/yara/CAPE/CobaltStrikeBeacon.yar`.
5. **Find the condition branch.** Family rules usually have alternative branches, such as
   `all of ($x*) or 2 of ($a*) or ...`. Copy the rule, make one rule per branch with only the strings
   it uses, and scan again to see which branch fired.
6. **Interpret with care.** A match on generic repeated-byte patterns says much less than a match on
   distinctive code or strings, and it does not show that the software belongs to the family. Rules
   change too: CAPEv2 commit `9b599185` (2024-12-05) lengthened this rule's two repeated-byte patterns
   from 4 to 16 bytes to reduce false positives, so an older rule revision can match files that the
   current one does not. Don't alter Brother Pdfly's binaries to change a scanner's result. That changes
   nothing about the software.
7. **Report.** To the scanner, send the file's SHA-256, the release URL, the rule name and revision,
   and the matched identifiers and offsets. Report Brother Pdfly problems at
   <https://github.com/whatsthatbrother/brother-pdfly/issues> with the same facts.
