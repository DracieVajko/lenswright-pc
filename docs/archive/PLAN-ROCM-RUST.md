# Plán: Lenswright na AMD (ROCm) + Rust

> Stav zapísaný 2026-12-12 pri čistení prekopírovaného priečinka z druhého PC.
> Tento súbor je poznámka pre novú OpenCode session otvorenú v tomto priečinku.

## Cieľ

1. Lenswright musí fungovať **čisto na AMD** — Radeon 780M (GPU) aj CPU, **bez NVIDIA/CUDA**.
2. Vždy testovať z **čistej kópie z gitu**, nie z tejto prekopírovanej zálohy.
3. Ideálne doplniť **samoaktualizáciu** aplikácie.
4. Postupne **prepísať do Rustu všetko, čo sa dá** (vrátane engine vrstvy) a pridať
   **natívnu Rust aplikáciu** ako alternatívu k existujúcemu webui.
5. Všetko otestovať.

## Hardvér a prostredie

- TianBei MACO notebook: Ryzen 7 PRO 8845HS, Radeon 780M (iGPU), 16 GB RAM.
- Windows 11 build 26200, PowerShell 5.1.
- **Žiadna NVIDIA.** Pôvodný priečinok bol z PC s CUDA.
- adb je v `C:\ffmpeg\ADB\adb.exe` a 2026-12-12 pridané do User PATH
  (pre Android testovanie na telefóne vivo V2415).

## Čo už bolo vyčistené (2026-12-12)

- `rust/target` (2 041 MB build cache) — zmazané, znovu sa vygeneruje.
- `__pycache__`, `.pytest_cache` v `pc/`, `android/`.
- `.opencode/node_modules` (53 MB, `@opencode-ai/plugin 1.18.31` pre staré OpenCode) a `.hypothesis`.
- `.git` a `.desloppify` ostali nedotknuté.
- Pre `LenswrightPC` bol pridaný `git safe.directory` (súbory z druhého PC majú starý SID).

## Aktuálny stav repo

- `D:\AI\LensWright\LenswrightPC` — origin `https://github.com/DracieVajko/lenswright-pc.git`
  - `rust/` (Cargo workspace, crates sú malé), `android/` (zdroj + third_party),
    `pc/` (Python FastAPI server, legacy), `testdata/`.
  - **Bez `.venv`, závislosti nenainštalované, žiadne váhy modelov na disku.**
  - `pc/requirements.txt` je pinnutý na `torch 2.12.1+cu130` (CUDA) — na AMD nepoužiteľné.
- `D:\AI\LensWright\Lenswright` — origin `https://github.com/DracieVajko/lenswright-android.git`
  (Android app repo; v pracovnom strome má zmazanú `android/` časť — to je stav užívateľa, nechať tak).

## Ďalšie kroky (poradie)

1. **Čistý klon z gitu** do nového priečinka (napr. `D:\AI\LensWright\work\...`) a tam testovať.
   Najprv skontrolovať `git status` a `git log`, aby sme vedeli, čo sme zdedili.
2. **ROCm na Windows**: overiť, či je pre gfx1103 (780M) reálna podpora HIP SDK
   (`rocminfo`, `hipconfig`), a či GPU vôbec vidno. Ak nie, fallback na CPU
   (llama.cpp CPU build je okamžite funkčný).
3. Nahradiť CUDA závislosti: torch CPU/ROCm build, onnxruntime CPU/DirectML.
   Overiť, ktoré modely a ASR engine sa dajú reálne spustiť.
4. Spustiť server na 8101 a otestovať `/v1/models` + reálny chat/transkripčný request.
5. **Samoaktualizácia**: navrhnúť (git pull + rebuild, alebo updater s podpisom).
6. **Rust**: zmapovať `rust/crates`, ktoré engines sa dajú prepísať, pridať natívnu
   Rust appku (napr. egui/Tauri) ako alternatívu k webui a otestovať.

## Pravidlá pre túto prácu

- Nikdy netvrdiť, že test prešiel, keď nebežal (`cargo test`, `pytest` s reálnym výstupom).
- Nezapínať CUDA/NVIDIA vetvy; ak kód padne na `torch.cuda.is_available()`, opraviť fallback.
- Modely sa nestahujú do repa; veľké váhy patria mimo git.
- Pred zmenou vždy skontrolovať `git status`, po zmene diff.
