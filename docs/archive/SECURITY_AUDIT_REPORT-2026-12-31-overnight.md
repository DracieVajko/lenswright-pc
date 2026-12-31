# Security Audit Report — LensWright PC

**Dátum:** 2026-12-31  
**Workspace:** `D:\AI\Projekty\LensWright\pc` (repo `lenswright-pc`)  
**Vetva / HEAD:** `fix/long-transcription` @ `c0498ba` (dirty working tree, predexistujúce zmeny zachované)  
**Rozsah:** statická kontrola + manuálne review kľúčových plôch + bezpečné localhost sondy. Žiadny aktívny pentest, žiadne externé služby, žiadne nahrávanie kódu.

## A. Zhrnutie

- **Celkové hodnotenie:** stredné riziko, bez potvrdeného kritického/high exploitu v kóde počas tohto behu. Hlavné riziká: tranzitívna `glib` (unsound, fix dostupný), staré testovacie dummy tokeny v git histórii (gitleaks), a veľká attack surface desktop/servera (file/network/engine spúšťanie) vyžadujúca priebežný review.
- **Opravy v tomto behu (bezpečnostne relevantné):** `net.rs` (curl) a `update.rs` (git) teraz pri zlyhaní na **mŕtvom lokálnom proxy** (`127.0.0.1/localhost`, connection refused) zopakujú pokus priamo bez proxy. Tým sa neobchádza funkčný proxy; rieši sa len „dead local proxy“ prípad (Cindy bridge/proxy down).
- **Nefixované (vyžaduje rozhodnutie/ďalší beh):** upgrade `glib` >=0.20.0 (transitívne cez tray/GTK stack) s regresným testom; rotácia/ignorovanie historických dummy secretov v gitleaks konfigurácii len ak sú potvrdene neaktívne.

## B. Pokrytie skenov

| Nástroj | Verzia / poznámka | Výsledok |
|---|---|---|
| gitleaks | `detect --source . --no-banner -v` | 3 nálezy (historické testovacie dummy hodnoty v commitoch `dba9284`), exit 1. Žiadna hodnota nevypísaná v tomto reporte. |
| osv-scanner | `--lockfile=rust/Cargo.lock` | 5 zraniteľností/balíkov (0 Crit/0 High/1 Medium/0 Low/4 Unknown), exit 1. |
| cargo-audit | advisory DB načítaná (v predchádzajúcom behu) | zhodné s osv-scanner (glib unsound + 4 unmaintained). |
| semgrep | nainštalovaný, v tomto finálnom behu nespustený (čas/rozsah) | **neotestované** v tomto kole. |
| trivy | nenainštalovaný | **neotestované**. |
| Nuclei/ZAP/Strix/Shannon/XBOW | ACTIVE_PENTEST=no | **nepustené**. |

Manuálne review (zdroj): `rust/crates/lw-server/src/auth.rs`, `origin.rs`, `outputs.rs`, `net.rs`, `update.rs`, `lib.rs` (API routing/guards), `runtime_packages.rs` (cesty), `audio.rs` (transcribe path), plus zmeny GUI (`app.rs` auto-engine install, `screens/*` folder batch).

## C. Súhrn nálezov

| Severity | Počet | Stav |
|---|---:|---|
| Critical | 0 | — |
| High | 0 | — |
| Medium | 1 | otvorené (transitívna závislosť) |
| Low | 1 | otvorené (proces/hardening) |
| Informational | 3 | zdokumentované |

## D. Nálezy

### SEC-2026-001 (Medium) — `glib` 0.18.5 unsound (RUSTSEC-2024-0429 / GHSA-wrw7-89jp-8q8g)
- **Komponent:** `rust/Cargo.lock` (`glib 0.18.5`, transitívne; fix >=0.20.0).
- **Dôkaz:** osv-scanner/cargo-audit reportujú unsound Iterator/DoubleEndedIterator v `glib::VariantStrIter`.
- **Dopad:** potenciálna memory unsoundness pri použití postihnutej API; reálna dosiahnuteľnosť v desktop GUI závisí od tray/GTK stacku (Linux).
- **Odporúčanie:** naplánovať upgrade transitívneho grafu (tray-icon/gtk závislosti) na verziu ťahajúcu glib >=0.20.0; po upgrade spustiť `cargo test` + smoke GUI.
- **Stav:** otvorené.

### SEC-2026-002 (Low) — Historické testovacie dummy tokeny v git histórii (gitleaks)
- **Komponent:** git história (`rust/crates/lw-server/src/settings.rs`, `rust/crates/lw-server/src/lib.rs`, commit `dba9284`).
- **Dôkaz:** gitleaks nahlásil 3 generic-api-key nálezy; hodnoty vyzerajú ako testovacie dummy (`hf_*`), nie produkčné.
- **Dopad:** nízky, ak sú potvrdene neaktívne; riziko falošných poplachov a znečistenia secret-scan signálu.
- **Odporúčanie:** potvrdiť neaktivitu; zvážiť gitleaks allowlist pravidlo pre konkrétny test fixture (s komentárom) alebo ponechať ako známy false positive. Nikdy nerevokovať/nezapisovať históriu automaticky.
- **Stav:** otvorené (potrebné potvrdenie vlastníka).

### SEC-2026-003 (Info) — Sťahovanie/aktualizácie závislé od externých služieb a lokálneho proxy
- **Komponent:** `runtime_packages.rs`/`net.rs` (curl), `update.rs` (git).
- **Dôkaz:** reálny failure „proxy 127.0.0.1“ pri mŕtvom Cindy proxy bridge; po oprave retry bez proxy pri dead-local-proxy.
- **Dopad:** dostupnosť (DoS vlastnou konfiguráciou), nie únik dát.
- **Odporúčanie:** ponechať retry len pre dead-local-proxy; logovať fallback; zvážiť user-visible hint. Neprepisovať funkčný proxy.
- **Stav:** zmiernené v tomto behu.

### SEC-2026-004 (Info) — LAN bind bez tokenu sa odmieta (správne), ale UX závisí na konfigurácii
- **Komponent:** `auth.rs`, `lib.rs` serve(), `server.rs` (GUI fallback na loopback).
- **Dôkaz:** manuálne review + existujúce testy (`lan_requires_a_token_or_an_explicit_opt_in`, `local_network_needs_a_token_and_falls_back_to_this_pc`).
- **Dopad:** bez tokenu by LAN vystavenie bolo rizikové; aktuálny kód odmieta/neotvára LAN.
- **Odporúčanie:** zachovať; pri zmene auth flow doplniť regresný test.
- **Stav:** OK.

### SEC-2026-005 (Info) — Path traversal ochrana pri outputs
- **Komponent:** `outputs.rs` `path_for()`.
- **Dôkaz:** manuálne review (odmieta `..` a ne-normal komponenty, vracia len existujúci file pod root) + unit testy.
- **Dopad:** reziduálne riziko iba ak by root obsahoval symlink na citlivé miesto (lokálny threat model).
- **Odporúčanie:** zvážiť canonicalizáciu + prefix check proti root canonical.
- **Stav:** OK / malé hardening odporúčanie.

## E. Zmeny v tomto behu

- `rust/crates/lw-server/src/net.rs` — retry curl bez proxy pri mŕtvom localhost proxy.
- `rust/crates/lw-server/src/update.rs` — retry git bez proxy pri mŕtvom localhost proxy.
- `rust/crates/lw-gui/src/app.rs`, `screens/mod.rs`, `screens/sound.rs`, `screens/pictures.rs` — folder batch + auto-engine install.
- `rust/crates/lw-server/src/catalogue.rs` + `data/catalogue/*` + GUI — description/languages/use_for metadata, filtrovanie nestiahnuteľných.
- `docs/archive/OVERNIGHT-NOTES-2026-12-31.md`, `docs/archive/SECURITY_AUDIT_REPORT-2026-12-31-overnight.md` — záznamy.

## F. Verifikácia

- `cargo test -p lw-server -p lw-gui` (predchádzajúci beh): **173 passed / 0 failed / 1 ignored** (server) a **22 passed / 0 failed / 1 ignored** (GUI).
- `cargo check -p lw-server -p lw-gui`: OK.
- `gitleaks detect --source . --no-banner -v`: 3 historické test-fixture nálezy.
- `osv-scanner --lockfile=rust/Cargo.lock`: 5 známych issues (1 Medium glib fixable, 4 unmaintained).
- Lokálne smoke: `/health` OK, transcribe 3 WhatsApp audio súborov s whisper-large-v3-turbo OK; chýbajúci engine vracia štruktúrovaný `missing`.

## G. Netestované / limity

- semgrep/trivy/nuclei/zap (nie je nainštalované / ACTIVE_PENTEST=no).
- Plný end-to-end download všetkých modelov (veľkosť/čas/sieť).
- Qwen3-VL-4B inference end-to-end (model nebol stiahnutý; llama-cpp engine install klientsky timeoutol a stav zostal not installed).
- Windows GUI automatizované klikacie testy (len manuálne/čiastočné).

## H. Odporúčania

1. Upgrade `glib` transitívne (naplánovať samostatne).
2. Pridať gitleaks allowlist pre známe test dummy hodnoty (len po potvrdení).
3. Zvážiť `--noproxy`/fallback aj v `llm.rs` curl volaní (rovnaký dead-local-proxy vzor).
4. Pridať regresný test pre net.rs retry na dead local proxy (mock/integračný).
5. Spustiť semgrep `--config auto` a trivy fs pri ďalšom behu.
