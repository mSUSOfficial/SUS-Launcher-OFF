# SUS Client

Minimalny klient Minecraft Java Edition dla Windows.

## Zakres
- Logowanie na oficjalne konto Microsoft z licencją Minecraft: Java Edition.
- Pobranie najnowszej wersji release Minecraft Java.
- Uruchomienie gry na zalogowanym koncie.
- Token odświeżania Microsoft przechowywany w Windows Credential Manager.

Interfejs nie zawiera menedżera modów, shaderów, paczek tekstur ani wielu profili.

## Budowanie
Projekt używa Tauri 2, React, TypeScript i Rust. Workflow GitHub Actions buduje instalator NSIS dla Windows i publikuje go jako artefakt `SUS-Client-Windows`.

## Wymagania uruchomienia
Na tym etapie backend wykrywa zainstalowaną Javę w systemie. Automatyczna instalacja środowiska Java oraz test rzeczywistego uruchomienia gry na Windows wymagają jeszcze osobnej weryfikacji.
