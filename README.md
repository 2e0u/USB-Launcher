# USB Launcher

Portables Startprogramm für USB-Sticks: Du legst **auf dem Stick** fest, was beim Start
ausgeführt werden soll (Programm, Batch, PowerShell oder ein freier Befehl) – und der Stick
führt das auf jedem Windows-PC aus, **ohne dass etwas auf dem PC installiert wird**.

Das Programm selbst ist eine einzige `.exe` (keine Installation, keine Runtime nötig).

---

## Ganz ehrlich vorweg: „USB einstecken → startet automatisch"

Das geht unter Windows **nicht** – jedenfalls nicht still und nicht ohne Zustimmung:

* `autorun.inf` mit `open=...` wird bei USB-Sticks seit Windows 7 **ignoriert** (nur noch bei
  CD/DVD). Das ist Absicht von Microsoft, kein Fehler.
* AutoPlay kann eine Aktion anbieten, aber Windows zeigt dabei einen Hinweis und der Benutzer
  muss zustimmen (einmal „immer diese Aktion" wählen).
* Echtes, unsichtbares Auto-Start auf einem *fremden* PC geht heute nur über
  BadUSB-/HID-Hardware (Stick meldet sich als Tastatur an) oder über Sicherheitslücken.
  **Beides ist hier bewusst nicht enthalten** – es ist Malware-Technik.

Was dieses Tool stattdessen liefert (funktioniert überall, ohne Installation):

| Weg | Aufwand | Startet automatisch? |
|---|---|---|
| `Start.cmd` auf dem Stick doppelklicken | 1 Doppelklick | nein, aber überall |
| `setup-autoplay.ps1` einmal pro PC ausführen | 1× pro PC | Windows fragt beim Einstecken (einmal „immer") |
| `autorun.inf` | automatisch mitgeschrieben | nur alte Windows-Versionen |
| BadUSB / HID | – | ja, aber nicht enthalten |

---

## Bauen

Voraussetzung: Rust (stable). Auf diesem Rechner fehlt der MSVC-Linker, deshalb ist das
Projekt auf die GNU-Toolchain vorbereitet:

```powershell
# einmalig (falls noch nicht vorhanden)
rustup toolchain install stable-x86_64-pc-windows-gnu
winget install BrechtSanders.WinLibs.POSIX.UCRT

# bauen
.\build.ps1
```

Ergebnis: `dist\usb-launcher.exe` (eine Datei, ~9 MB, keine Runtime-Abhängigkeiten).

Alternativ direkt:

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release
```

---

## Benutzung (Manager-UI)

1. `usb-launcher.exe` starten (vom PC oder direkt vom Stick).
2. **1 – Ziel-USB-Stick**: Laufwerk aus der Liste wählen (USB-Sticks stehen oben, mit
   Größe/Freiplatz und Hinweis „eingerichtet", wenn schon konfiguriert). „Aktualisieren"
   liest die Laufwerke neu ein.
3. **2 – Was soll gestartet werden?**
   * Typ: `Programm (.exe)`, `Batch (.bat/.cmd)`, `PowerShell (.ps1)` oder `Eigener Befehl (cmd)`
   * Datei wählen (oder relativ eintragen, z. B. `payload\tool.exe`)
   * Argumente, Arbeitsordner
   * Optionen: Fenster verstecken, auf Beenden warten, als Administrator (UAC), Verzögerung
   * Platzhalter `%USB%` wird durch den Stick-Pfad ersetzt
4. **3 – Auf den Stick schreiben**: Häkchen setzen und **„Auf USB installieren"** klicken.

Auf den Stick geschrieben wird:

```
usb-launcher.exe        das Programm
usb-launcher.json       deine Konfiguration
payload\...             deine Datei (falls "kopieren" aktiv)
Start.cmd               Doppelklick = Aktion ausführen
setup-autoplay.ps1      optional: AutoPlay-Eintrag für diesen PC
autorun.inf             optional: nur für alte Windows-Versionen
usb-launcher.log        Protokoll der letzten Starts
```

„Jetzt testen" führt die aktuelle Einstellung sofort aus (auch ohne Stick).

---

## Kommandozeile

```text
usb-launcher.exe                 Manager-UI
usb-launcher.exe --repair        Manager-UI, direkt im Reparatur-Reiter
usb-launcher.exe run             konfigurierte Aktion still ausführen
usb-launcher.exe run --config <datei>
usb-launcher.exe --help
```

`run` ist der Modus, den `Start.cmd` und der AutoPlay-Eintrag verwenden. Er zeigt kein Fenster,
schreibt aber alles in `usb-launcher.log` neben der `.exe`.

---

## Konfiguration (`usb-launcher.json`)

```json
{
  "version": 1,
  "payload": {
    "name": "Mein Programm",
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

* `kind`: `exe` | `bat` | `powershell` | `cmd`
* `target`: Dateipfad **relativ zur `.exe`** (empfohlen, Laufwerksbuchstabe kann sich ändern)
  oder bei `kind = cmd` der komplette Befehl, z. B. `ipconfig /all > %USB%\netz.txt`
* `cwd`: leer = Ordner der Zieldatei
* `elevated`: startet über `ShellExecute("runas")` → Windows zeigt die UAC-Abfrage

---

## Reiter „Stick-Reparatur"

Zweiter Tab im Manager: listet **physische Datenträger** (nicht nur Laufwerksbuchstaben),
mit Name, Größe, Bus, Partitionstabelle, Schreibschutz/Offline-Status und allen Partitionen.

| Aktion | Was passiert | Datenverlust |
|---|---|---|
| Dateisystem prüfen | `Repair-Volume -Scan` (chkdsk-Äquivalent) | nein |
| Dateisystem reparieren | `Repair-Volume -SpotFix` | nein |
| Schreibschutz entfernen | `Set-Disk/Set-Partition -IsReadOnly $false` + offline aufheben | nein |
| Bootsektor erneuern | `bootsect /nt60 <Lw>: /force /mbr` | nein |
| Ordner kopieren | Ordner rekursiv auf den Stick kopieren (z. B. entpackter ISO-Inhalt) | überschreibt Dateien |
| Volume formatieren | FAT32 / exFAT / NTFS, schnell oder vollständig | **ja** |
| Bootstick neu aufbauen | Partitionen löschen, MBR + aktive Partition anlegen, formatieren | **ja** |

Sicherheitsregeln, fest eingebaut:

* Nur **USB-Datenträger** werden verändert – der Systemdatenträger (auch C:) ist gesperrt.
* Destruktive Aktionen (Formatieren, Neuaufbau) müssen mit Eingabe von `FORMAT` bestätigt werden.
* Alle Aktionen brauchen Adminrechte; ohne Adminrechte sind die Buttons deaktiviert und es gibt
  einen Knopf „Als Administrator neu starten" (UAC).

Typischer Ablauf „Bootstick wieder hinbekommen":

1. `--repair` starten (oder Reiter „Stick-Reparatur"), Stick auswählen, „Als Administrator neu starten".
2. Erst `Dateisystem reparieren` und `Bootsektor erneuern` probieren (zerstört nichts).
3. Wenn der Stick gar nicht mehr will: `Bootstick neu aufbauen` (FAT32, Label `BOOT`).
4. ISO entpacken und den Inhalt über `Ordner kopieren` auf den Stick spielen.

> FAT32 kann Windows nur bis 32 GB formatieren. Größere Sticks mit exFAT/NTFS funktionieren als
> Datenträger, für UEFI-Boot braucht es aber FAT32.

---

## Hinweise für diesen PC

* **cmd.exe ist hier per Richtlinie gesperrt** (`HKCU\...\Policies\...\DisableCMD = 1`).
  Batch- und CMD-Aktionen können deshalb nicht laufen; das Tool erkennt das und meldet es
  sofort, statt zu hängen. Nutze `.exe` oder `.ps1`.
* Ungetestete, unsignierte `.exe` von einem USB-Stick lösen evtl. SmartScreen aus
  („Weitere Informationen" → „Trotzdem ausführen"). Das lässt sich nur mit einem
  Codesignatur-Zertifikat vermeiden.
* Manche Virenscanner mögen „Stick startet Programm"-Tools nicht. Der Quellcode ist offen,
  es gibt keine Verschleierung, keine Persistenz und keine Rechteausweitung ohne UAC-Abfrage.
