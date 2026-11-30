# USB Launcher

**A portable USB launcher and drive management tool for Windows.**

USB Launcher allows you to configure a USB drive to execute a specific action when manually launched. You can choose an executable, batch file, PowerShell script, or custom command. All configuration is stored directly on the USB drive.

No installation required. No additional runtime required.

> [!WARNING]
> **BETA SOFTWARE — USE AT YOUR OWN RISK**
>
> This project is currently in an early beta stage. It contains bugs, unfinished features, and functions that may not work as expected. Some features have not been fully tested yet.
>
> The application is currently available in **English only**. Additional language support, including **Russian and English improvements**, is planned.
>
> Updates and fixes will be released whenever I have time to work on the project. Please do not expect regular updates.

---

## Important: About AI-Assisted Development

> [!NOTE]
> **This project was developed with significant assistance from AI.**
>
> AI was used to help write, structure, debug, and implement parts of the code. To be completely honest, I also used AI because I didn't feel like spending all my time debugging and fixing every issue manually.
>
> This means that some parts of the code may contain unexpected behavior, bugs, inefficient implementations, or mistakes.
>
> Contributions, bug reports, code reviews, and suggestions for improvements are welcome!
>
> If you find something broken, feel free to open an issue or submit a pull request. Help with debugging and fixing problems is especially appreciated.

---

## Features

### USB Launcher

- Portable Windows executable (`.exe`).
- No installation required.
- No additional runtime dependencies.
- Configuration stored directly on the USB drive.
- Supports multiple execution types:
  - Windows executables (`.exe`)
  - Batch files (`.bat` / `.cmd`)
  - PowerShell scripts (`.ps1`)
  - Custom CMD commands
- Configurable command-line arguments.
- Custom working directory.
- Optional hidden execution window.
- Optional waiting for process completion.
- Optional administrator privileges (UAC prompt).
- Configurable startup delay.
- `%USB%` placeholder for the USB drive path.
- Built-in logging.
- Test configuration before deploying it to a USB drive.

### USB Drive Repair & Management

The application also includes a USB drive repair section.

Available tools include:

- Scan file systems.
- Repair file systems.
- Remove disk and partition write protection.
- Clear offline disk status.
- Repair Windows boot sectors.
- Copy folders recursively to USB drives.
- Format USB drives.
- Rebuild bootable USB drives.
- View physical disks, partitions, sizes, bus types, and disk status.

**Important:** Not all repair and management functions are fully tested or guaranteed to work in this beta version.

---

## How It Works

USB Launcher stores its configuration directly on the USB drive.

Example directory structure:

```text
USB DRIVE/
│
├── usb-launcher.exe
├── usb-launcher.json
├── Start.cmd
├── setup-autoplay.ps1
├── autorun.inf
├── usb-launcher.log
│
└── payload/
    └── tool.exe
```

The launcher reads `usb-launcher.json` and executes the configured action.

This makes it possible to move the USB drive between Windows computers without having to reinstall or reconfigure the application.

---

## Automatic Startup — Important Windows Limitation

**USB Launcher does NOT silently execute programs just by inserting a USB drive.**

Modern Windows versions intentionally restrict automatic execution from USB storage devices.

- `autorun.inf` execution is disabled for ordinary USB flash drives on modern Windows versions.
- Windows AutoPlay may display an action prompt, but user interaction is required.
- Silent execution on another computer is not supported.
- BadUSB/HID techniques and security exploits are intentionally excluded.

Available startup methods:

| Method | Description |
|---|---|
| `Start.cmd` | Manually launch the configured action |
| `setup-autoplay.ps1` | Optionally configure AutoPlay on a specific PC |
| `autorun.inf` | Compatibility with older Windows versions |
| Silent USB autorun | Not supported |

The goal is to provide a portable and transparent launcher, not to bypass Windows security restrictions.

---

## Installation & Building

### Requirements

- Windows
- Rust (stable)
- GNU Windows toolchain
- WinLibs POSIX UCRT

### Install the required toolchain

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu

winget install BrechtSanders.WinLibs.POSIX.UCRT
```

### Build the project

Run:

```powershell
.\build.ps1
```

Alternatively:

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release
```

The compiled executable will be available at:

```text
target/release/usb-launcher.exe
```

The build script may additionally copy it to:

```text
dist/usb-launcher.exe
```

---

## Usage

1. Start `usb-launcher.exe`.
2. Select your target USB drive.
3. Choose what you want to execute.
4. Configure arguments, working directory, and execution options.
5. Optionally enable copying the target file to the USB drive.
6. Click **Install to USB**.
7. Safely eject the USB drive when finished.

You can also use **Test Now** to test your current configuration before installing it.

---

## Command-Line Options

```text
usb-launcher.exe
```

Open the graphical manager.

```text
usb-launcher.exe --repair
```

Open the manager directly in the repair section.

```text
usb-launcher.exe run
```

Execute the configured action without opening the manager.

```text
usb-launcher.exe run --config <file>
```

Execute an action using a specified configuration file.

```text
usb-launcher.exe --help
```

Display help information.

---

## Configuration Example

Example `usb-launcher.json`:

```json
{
  "version": 1,
  "payload": {
    "name": "My Program",
    "kind": "exe",
    "target": "payload\\tool.exe",
    "args": "--silent",
    "cwd": "",
    "hidden": true,
    "wait": false,
    "elevated": false,
    "delay_ms": 0
  }
}
```

### Configuration Options

| Option | Description |
|---|---|
| `name` | Display name of the action |
| `kind` | Execution type |
| `target` | Target executable, script, or command |
| `args` | Command-line arguments |
| `cwd` | Working directory |
| `hidden` | Hide the execution window |
| `wait` | Wait until the process exits |
| `elevated` | Request administrator privileges |
| `delay_ms` | Startup delay in milliseconds |

Supported execution types:

- `exe`
- `bat`
- `powershell`
- `cmd`

The `%USB%` placeholder is replaced with the USB drive path.

---

## Security & Safety

USB Launcher is designed to operate transparently.

The following restrictions are intended to prevent accidental or unauthorized system changes:

- No silent execution on USB insertion.
- No BadUSB/HID functionality.
- No security exploit functionality.
- No hidden persistence mechanisms.
- Administrator privileges require a Windows UAC confirmation.
- Destructive disk operations require explicit confirmation.
- The system drive is protected from the built-in USB repair operations.
- Disk management operations are intended for USB storage devices only.

**Warning:** Disk formatting and boot drive reconstruction can permanently destroy data. Always verify the selected drive before performing these operations.

---

## Known Limitations & Bugs

This is an early beta release. Some features may be incomplete, unstable, or broken.

Known limitations:

- The application currently supports English only.
- Some UI elements or messages may not be fully translated.
- Some repair functions may fail depending on Windows version, disk configuration, or administrator permissions.
- CMD and batch execution may be blocked by Windows policies.
- AutoPlay behavior depends on individual Windows settings.
- SmartScreen may warn about unsigned executables.
- Antivirus software may flag portable launcher applications.
- Some edge cases have not been tested.

### CMD Policy Restriction

On some systems, CMD execution may be disabled through Windows Group Policy.

For example:

```text
HKCU\Software\Policies\Microsoft\Windows\System\DisableCMD
```

If CMD is disabled, batch and custom CMD actions may not work.

PowerShell scripts and standalone executables may be used as alternatives, depending on system policies.

---

## Roadmap

Planned improvements (subject to available development time):

- [ ] Fix existing bugs and improve stability.
- [ ] Improve the graphical interface.
- [ ] Complete unfinished repair functions.
- [ ] Improve error handling and logging.
- [ ] Add Russian language support.
- [ ] Improve English translations.
- [ ] Add more configuration options.
- [ ] Improve Windows compatibility.
- [ ] More testing across different USB drives and Windows versions.

**Development is currently irregular.** I will update the project whenever I have enough time.

---

## Bug Reports & Contributions

Found a bug? Have an idea? Want to improve something?

You are welcome to:

- Open a GitHub Issue.
- Report unexpected behavior.
- Suggest new features.
- Submit a Pull Request.
- Help with debugging and testing.

Since this project was developed with AI assistance, additional code reviews and real-world testing are particularly appreciated.

Please include the following when reporting a bug:

- Windows version.
- What you were trying to do.
- What actually happened.
- Any relevant error messages or log entries.

---

## Disclaimer

This software is provided **AS IS**, without any warranty.

The developer is not responsible for data loss, damaged USB drives, system issues, or other damages resulting from the use or misuse of this software.

Always back up important data before using disk repair, formatting, or boot drive reconstruction functions.

Use this software at your own risk.

---

## Project Status

<details>
<summary>Current development status</summary>

- **Release stage:** Beta
- **Platform:** Windows
- **Interface language:** English
- **Additional planned languages:** Russian
- **Development:** AI-assisted
- **Installation:** Not required
- **Stability:** Not guaranteed
- **Updates:** When development time is available

</details>

**Thanks for checking out USB Launcher!**
