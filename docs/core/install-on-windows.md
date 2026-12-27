---
type: Procedure
title: "Installing the Windows app MSI"
description: "How does an operator install, repair or remove an app release?"
---

<a id="checking-and-installing-the-windows-app-msi"></a>

# Installing the Windows app MSI

## Installing, Updating and Rolling Back

Marshal is installed from a release, never built on the host. You open the
release's MSI, and it places the app, its licence notices and a Start menu entry,
and handles updates and removal. It adds nothing to `PATH`: Marshal ships no command
line today; a [new one](./command-line.md) is being built and no release holds it. The MSI is not code-signed ([Releases](./release-artifacts.md#releases)), so Windows warns about it,
and the steps below say which prompts to expect and how to pass them. The Mac's
signed disk image shipped with 0.3.0, the first release after M2's pull request 3, and
[Installing the Mac app](../app/mac-installation.md) describes it; macOS has no
earlier release of the app.

Nothing checks the downloaded MSI before you open it, as
[Checking the Download](#checking-the-download) says.

The last command-line release is the CLI recovery release, and every release after
it carries the app. The maintainer decided to keep releases on `0.x`, as
[Version Rules](../releases/versions.md#version-rules) describes, so no major
version marks the change. The first release of the app is 0.3.0. A host that runs
the command line moves to the app according to [The Last Command-Line Release](./release-artifacts.md#the-last-command-line-release).

CI runs the uninstall block against stand-ins and against the dry run's real MSI in
the `Install Blocks` job ([What the Install Tests Cover](#what-the-install-tests-cover)).
No run of the block on axpc is recorded. Every prompt below is described as
expected, from the platform's documentation, not as observed. The maintainer's first
install of a release of the app has not been recorded yet; it will record what the
prompts showed, and this document will then state it.

[Windows Runner Host](../runner-hosts/index.md#windows-with-docker-desktop) is axpc's operator procedure, which
adds the configuration and the image around this one.

| What                   | Where                                                      |
| ---------------------- | ---------------------------------------------------------- |
| Marshal                | `%LOCALAPPDATA%\Programs\marshal\marshal-app.exe`          |
| Licence notices        | `%LOCALAPPDATA%\Programs\marshal\THIRD-PARTY-NOTICES.txt`  |
| Start menu entry       | Marshal, starting the app                                  |
| Logs and configuration | `%LOCALAPPDATA%\marshal\`, kept by an uninstall            |
| Tokens                 | Credential Manager, kept by an uninstall                   |
| Web view data          | `%LOCALAPPDATA%\app.axross.marshal\`, kept by an uninstall |

### Installing

`<version>` is the release's version without the `v`, such as `0.3.0`.

1. Download `marshal-<version>-windows-x64.msi` from the
   [release page](https://github.com/axross/crewshed/releases). If the browser warns
   that the file is uncommon or could be harmful, choose to keep it. The last
   command-line release's MSI has the same name pattern but is the command-line
   product, not the app, and it installs `marshal.exe`; install the app from a release
   after it, as [The Last Command-Line Release](./release-artifacts.md#the-last-command-line-release)
   says.
2. When updating, quit Marshal from its menu first, so that its runners stop.
3. Open the downloaded file. If SmartScreen shows "Windows protected your PC",
   choose "More info", then "Run anyway". If another security warning names the
   file, choose to run it. Smart App Control, when On, may block an unsigned
   installer; this is not verified.
4. Start Marshal from the Start menu entry Marshal.

The MSI installs for your user only and asks for no administrator rights. In CI, a
GitHub-hosted Windows Server runner ran the command line's MSI, built the same way,
as a standard local user without administrator rights, through an interactive logon
and not elevated, and the `Install Blocks` job runs the same for this MSI. For that
run the test sets the Windows Installer policy `DisableMSI` to 0, because a run
without that change exited 1625 on the runner image. Microsoft states no default for
Windows 10 or 11, so whether a Windows 11 PC with no Installer policy allows the
install is not yet measured; the follow-up to 0.3.0, which measures it on axpc, has
no recorded run. What Windows shows when you open the file was not measured.

If `msiexec` exits 1625, its verbose log says "This installation is forbidden by
system policy. Contact your system administrator." A system policy on that PC, such
as the Windows Installer policy `DisableMSI`, blocks the install for your user.
Changing that policy is for whoever manages the PC.

### Checking the Download

Nothing checks the downloaded installer before it runs. The MSI is not code-signed,
and this guide gives no check of the download. You open a file that nothing has
checked, and an MSI runs as you before anything else can catch a replaced one.
[Security](../security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main)
records that risk.

### Updating, Repairing, Uninstalling and Rolling Back

- **Update.** Install a newer version, steps 1 to 4 above. Then rebuild the image
  from the window if the release changed the runner, as
  [Updating the Runner](../runner-hosts/windows-image.md#updating-the-runner) describes.
- **Upgrading while Marshal runs.** An upgrade with no UI replaced a running program
  at the command line's install path with no reboot, after Restart Manager ended it,
  and the build leg's test measures the same for `marshal-app.exe` on every run. Quit
  Marshal first, as step 2 says; if you did not, start it again after the upgrade.
- **Repair.** Uninstall, then install.
- **Uninstall.** First remove the tokens in the window's Tokens tab, unless you will
  install Marshal again, then quit Marshal from its menu. The block below refuses
  while a `marshal-app.exe` from the install path runs. It finds the installed
  product by the MSI's fixed upgrade code and removes it with `msiexec /x`, and
  Settings, Apps removes it too. The uninstall removes the programs, the Start menu
  entry and the HKCU Run value `Marshal`. It keeps the configuration, the stored
  tokens, any old token files, the logs and the web view's data folder, and the
  command line's files when its MSI is installed too.
- **Roll back.** Complete [step 1 of the Windows host rollback procedure](../runner-hosts/windows-recovery.md#rolling-back). Keep the installed app if no compatible target is verified. Recover retained diagnostics with the installed release first if the target might handle them differently. For an older app release, uninstall and follow steps 1 to 4 to install that version. The MSI
  refuses a lower version while a newer one is installed, with the message "A newer
  version of Marshal is already installed.", and the installed version stays, so
  uninstall first.
- **Roll back to the command line.** Follow [Rolling Back](../app/rollback.md#rolling-back) to verify the target, prepare the JSON configuration and token files, and stop the agent. Use the [tagged CLI release and its installation instructions](./release-artifacts.md#the-last-command-line-release). App tokens remain in Credential Manager.

Immutable releases keep a published release's tag from moving, so a version you
install again is the file you installed before.

In PowerShell 5.1 or 7:

<!-- install-block: windows-uninstall -->

```powershell
& {
  $ErrorActionPreference = 'Stop'
  function Refuse([string]$Why) { throw "refused: $Why" }
  $upgradeCode = '{F53C5F78-BA20-4941-9091-988AFDFD656B}'
  $target = Join-Path $env:LOCALAPPDATA 'Programs\marshal\marshal-app.exe'

  try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $products = @($installer.GetType().InvokeMember('RelatedProducts', 'GetProperty', $null, $installer, @($upgradeCode)))
  } catch { Refuse "the installed products could not be listed: $_" }
  if ($products.Count -eq 0) {
    Write-Host 'Marshal is not installed; nothing to uninstall.'
    return
  }

  $running = @(Get-Process -Name 'marshal-app' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path -ieq $target })
  if ($running.Count -gt 0) { Refuse 'Marshal is running; quit it from its menu first' }
  foreach ($product in $products) {
    $removal = Start-Process -FilePath msiexec.exe -ArgumentList @('/x', $product, '/qn', '/norestart') -Wait -PassThru
    $null = $removal.Handle
    if ($removal.ExitCode -ne 0) { Refuse "msiexec could not remove $product (exit code $($removal.ExitCode))" }
  }
  Write-Host 'Uninstalled Marshal. The configuration and the logs in %LOCALAPPDATA%\marshal and the tokens in Credential Manager stay.'
}
```

### What the Install Tests Cover

The uninstall block above has a marker comment, `<!-- install-block: <id> -->`,
before its fence, and the tests extract the block from this document, so the text you
paste is the text under test.

The `Install Blocks` job in
[`merge-checks.yaml`](../../.github/workflows/merge-checks.yaml) runs on
`windows-latest`. [`test-install-blocks.ps1`](../../.github/scripts/tests/test-install-blocks.ps1)
runs the block under Windows PowerShell 5.1 and PowerShell 7 with stand-ins for
`msiexec` (through `Start-Process`), `Get-Process` and the Windows Installer COM
object, each recording its calls. Every refusal is produced, and each case asserts
what ran and what did not.

The job needs the release dry run and downloads its `marshal-release` artifact, then
[`test-install-blocks-real.ps1`](../../.github/scripts/tests/test-install-blocks-real.ps1)
runs the block against the real MSI under Windows PowerShell 5.1:

- the MSI installs, and the installed `marshal-app.exe` matches its `SHA256SUMS`
  line;
- the uninstall block removes the installation, and passes when nothing is
  installed.

A standard local user without administrator rights then installs the MSI and runs
the uninstall block through a secondary logon, which is an interactive logon, and the
outcome is a `MEASURED:` line. The test sets the Windows Installer policy
`DisableMSI` to 0 for that run, because the GitHub-hosted Windows Server image blocks
a non-elevated per-user install, and restores it at the end.
