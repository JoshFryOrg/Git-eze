#!/usr/bin/env bash
# Packs one Windows build into Git-eze's .msi with wixl, then checks the built tables:
#   bash packaging/windows/msi.sh <target> <payload-dir> <dist>
# <payload-dir> holds what packaging/package.sh staged on the Windows runner: git-eze.exe, git-eze-cli.exe,
# pdfium.dll, LICENSE-pdfium and THIRD-PARTY-LICENCES.txt. Needs wixl and msiinfo 0.106 (msitools; Ubuntu
# 26.04's `wixl msitools`), so deploy.yml runs it in an ubuntu:26.04 container. wixl is LGPL, a build tool: nothing of it ships.
set -euo pipefail

t=${1:?target}
payload=${2:?payload dir}
dist=${3:?dist}
# wixl 0.106 writes x86 or x64 packages only, so the arm64 package is labelled x64 too: Windows 11 on Arm installs
# it, and the programs inside are native arm64 (every file goes to the user's folders, so nothing depends on the
# label).
case "$t" in
  x86_64-pc-windows-msvc | aarch64-pc-windows-msvc) arch=x64 ;;
  *) echo "not a Windows target: $t" >&2; exit 1 ;;
esac

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
name="git-eze-$version-$t"
msi="$dist/$name.msi"
mkdir -p "$dist"

# --ext ui: wixl writes the Dialog, Control and event tables only with its UI extension on.
wixl --ext ui -a "$arch" -D Version="$version" \
  -D Exe="$payload/git-eze.exe" -D CliExe="$payload/git-eze-cli.exe" -D License=LICENSE \
  -D ThirdParty="$payload/THIRD-PARTY-LICENCES.txt" \
  -D Pdfium="$payload/pdfium.dll" -D PdfiumLicense="$payload/LICENSE-pdfium" \
  -D Art=packaging/windows \
  -o "$msi" packaging/windows/git-eze.wxs

# The essentials, read back from the built tables.
table() { msiinfo export "$msi" "$1"; }
need() {
  local tbl=$1 want=$2
  table "$tbl" | grep -qF -- "$want" || { echo "built MSI lacks $want in $tbl" >&2; exit 1; }
}
for d in PathOptions ProgressDlg DoneDlg CancelledDlg FailedDlg; do need Dialog "$d"; done
# An update (updates::release::msiexec_args passes GITEZE_UPDATE=1) asks nothing and shows the other screens.
need InstallUISequence $'PathOptions\tNOT Installed AND NOT GITEZE_UPDATE\t'
need InstallUISequence $'ProgressDlg\t\t'
need InstallUISequence $'DoneDlg\t\t-1'
need InstallUISequence $'FailedDlg\t\t-3'
need ControlEvent $'PathOptions\tInstall\tEndDialog\tReturn'
# "Launch Git-eze" on the finished screen: ticked, run before the screen closes, from the installed file (type 18),
# not waited for and its exit code ignored (+192), and never by a silent install.
need Property $'LAUNCH_APP\t1'
need CheckBox $'LAUNCH_APP\t1'
need CustomAction $'LaunchApp\t210\tAppExe\t'
need ControlEvent $'DoneDlg\tFinish\tDoAction\tLaunchApp\tLAUNCH_APP = 1'
launch_at=$(table ControlEvent | tr -d '\r' | awk -F'\t' '$1 == "DoneDlg" && $3 == "DoAction" { print $6 }')
close_at=$(table ControlEvent | tr -d '\r' | awk -F'\t' '$1 == "DoneDlg" && $3 == "EndDialog" { print $6 }')
[ "$launch_at" -lt "$close_at" ] || { echo "built MSI closes the finished screen before launching" >&2; exit 1; }
if table InstallExecuteSequence | grep -q LaunchApp; then echo "built MSI launches on a silent install" >&2; exit 1; fi
# Listed as streams: exporting the Binary table writes its files into the current folder.
streams=$(msiinfo streams "$msi")
for b in HeaderIconBmp HeaderBmp AccentBmp; do
  grep -qxF "Binary.$b" <<< "$streams" || { echo "built MSI lacks the picture $b" >&2; exit 1; }
done
need EventMapping $'ProgressDlg\tBar\tSetProgress\tProgress'
need Component $'CliPath\t{78873CBC-C17B-4CB1-878E-084971B745E8}\tINSTALLDIR\t260\tADD_CLI_TO_PATH = 1'
need Environment $'=PATH\t[~];[INSTALLDIR]\tCliPath'
need InstallExecuteSequence RemoveEnvironmentStrings
need InstallExecuteSequence WriteEnvironmentStrings
need InstallExecuteSequence RemoveExistingProducts
need Property $'UpgradeCode\t{6B0F2E7A-4C1D-4E8B-9A57-3D2C1B0E9F41}'
need Property $'MSIINSTALLPERUSER\t1'
need Property $'ADD_CLI_TO_PATH\t1'
need Property MsiLogging
need File pdfium.dll
need File git-eze-cli.exe
need File THIRD-PARTY-LICENCES.txt

(cd "$dist" && echo "$(sha256sum "$name.msi" | cut -d' ' -f1)  $name.msi" > "$name.msi.sha256")
ls -l "$dist"
