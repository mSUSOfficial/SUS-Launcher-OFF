# SUS Launcher — build package

To repozytorium projektu SUS Launcher. Projekt używa Tauri 2, Rust, React i TypeScript.

## Jak uzyskać instalator Windows bez instalowania narzędzi na swoim komputerze

1. Zaloguj się na GitHub i utwórz **publiczne** repozytorium o nazwie `sus-launcher`.
2. Rozpakuj ZIP i wgraj całą jego zawartość do repozytorium (łącznie z ukrytym folderem `.github`).
3. Otwórz zakładkę **Actions**. Jeśli GitHub poprosi o włączenie workflow, zaakceptuj.
4. Uruchom workflow **Build SUS Launcher for Windows** przyciskiem **Run workflow** albo wypchnij commit na gałąź `main`.
5. Po zakończeniu otwórz wykonany workflow i pobierz artefakt `SUS-Launcher-Windows-Installer`.
6. W środku znajdziesz instalator `.exe` (NSIS), o ile kompilacja zakończy się poprawnie.

## Ważne — aktualny zakres

To nadal jest **wersja developerska interfejsu**, a nie gotowy launcher Minecraft. Zawiera:
- interfejs SUS Launcher;
- widoki Start, Instalacje, Mody i dodatki, Wygląd i Ustawienia;
- zmianę koloru motywu;
- podstawową komendę Rust zwracającą informacje o aplikacji i katalog danych.

Nie zawiera jeszcze:
- logowania Microsoft/Xbox/Minecraft;
- pobierania i uruchamiania Minecraft Java;
- instalowania wersji Vanilla, Forge, Fabric, NeoForge ani Quilt;
- instalowania i aktualizowania modów, shaderów i resource packów;
- trwałego zapisu profili i ich pełnej izolacji.

Workflow buduje instalator z aktualnego kodu. **Nie dodaje automatycznie brakujących funkcji Minecrafta.** Nie publikuj tego jako gotowej wersji launchera.

## Stos technologiczny
- Tauri 2 + Rust
- React + TypeScript + Vite
- GitHub Actions (`windows-latest`) do budowania instalatora Windows
