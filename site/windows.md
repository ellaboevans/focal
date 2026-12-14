# Install Focal on Windows

> Focal for Windows is a beta. The installer isn't code-signed yet, so Windows and your browser don't know who made it, and they say so before letting it run. Here is what you'll see and what to click. It takes about a minute.

- [Download Focal-Setup.exe](https://github.com/ellaboevans/focal/releases/latest/download/Focal-Setup.exe)
- Needs Windows 11, version 22H2 or later. No administrator rights needed.
- [Release page and checksum](https://github.com/ellaboevans/focal/releases/latest)

## Step 1: Keep the download (if your browser holds it back)

Your browser may hold the file back because few people have downloaded it yet. In Microsoft Edge, the downloads panel says "Focal-Setup.exe isn't commonly downloaded":

- Point at the download and click … (More actions), then **Keep**.
- Edge asks again: click **Show more**, then **Keep anyway**.

In Chrome, open the downloads list (Ctrl + J) and choose **Keep** or **Download unverified file**. If nothing was held back, go straight to step 2.

## Step 2: Open Focal-Setup.exe, then click More info

Open the file from your browser's downloads, or from your Downloads folder. Windows shows a blue box titled "Windows protected your PC".

This is Microsoft Defender SmartScreen. It appears for any program from a publisher it doesn't recognise yet; it doesn't mean it found anything wrong. Click **More info**. Don't click **Don't run**, which just closes it.

## Step 3: Click Run anyway

The box now names the file, Focal-Setup.exe, with Unknown publisher, and a new button appears: **Run anyway**. Click it.

Windows doesn't ask for an administrator password: Focal installs for your account only.

## Step 4: Install

The installer suggests a folder in your account (`AppData\Local\Programs\Focal`). Keep it and click **Install**. At the end, leave **Start Focal** ticked and click **Finish**.

The installer also adds Focal to the Start menu and the `focal` command to new terminals.

## Step 5: Find Focal by the clock

Focal blurs everything except the window you're using, straight away. It has no window of its own: its icon sits in the corner of the taskbar, by the clock. If you don't see it, click ^ to show hidden icons. Drag Focal's icon down onto the taskbar to keep it in view.

Click the icon to turn the blur on or off, and right-click it for the menu and **Settings…**. Or use the shortcuts: Ctrl + Alt + Shift + F turns the blur on or off, and Ctrl + Alt + Shift + , opens Settings.

## Why the warnings?

It's about who made the file, not what's in it.

Windows trusts a program more once it's signed with a code-signing certificate, which names who made it, and once many people have run it. Focal's installer isn't signed yet: certificates cost money every year, and Focal is free. So during the beta, Windows calls the publisher unknown.

The warnings are about not knowing who made the file, not about anything found in it. Focal is open source: the installer is built from the code on [GitHub](https://github.com/ellaboevans/focal), where anyone can read it.

### Check the file, if you like

Each [release](https://github.com/ellaboevans/focal/releases/latest) lists the installer's SHA-256 checksum. To compare, run this in PowerShell in your Downloads folder:

```powershell
Get-FileHash .\Focal-Setup.exe
```

The Hash it prints should match the release's, letter for letter.

## Updating and removing

From version 1.5.0, Focal updates itself. When a new version is out, its icon in the notification area gets a dot: choose **Update to Focal x.y.z…** in its menu, then **Install update**. Focal closes, updates and starts again, and your settings stay.

Before 1.5.0, update by downloading the newest installer and running it. You'll see the same warnings.

To remove Focal, go to Settings › Apps › Installed apps, find Focal, and choose **Uninstall**. Your settings file stays in case you come back.

## Something not right?

If your antivirus blocks the installer, or a step looks different from these instructions, please [open an issue](https://github.com/ellaboevans/focal/issues/new/choose) and say what you saw. This is a beta, and reports like that are how it gets better.
