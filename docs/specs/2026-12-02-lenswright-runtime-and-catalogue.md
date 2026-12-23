Urob mi tierlist aktuálnych modelov na image generation, upscaling, transcription, vision language, OCR, colorization, take co spustim na pc aj Androide, alebo zvlášť na každom spraviť catalogue list na downloadable, tak aby sa pokryli všetky jazyky, všetky štýly, veľkosti a rýchlosti, na Android treba rátať veľkosti modelov tak že rátame 4-16gb ram v systéme
Rozdelil by som to na **dva samostatné katalógy – PC a Android**. Nemá zmysel hodnotiť modely iba podľa kvality. Model, ktorý je výborný na PC s 32 GB RAM a GPU, môže byť na Androide s 4 GB voľnej RAM úplne nepoužiteľný.

Cieľom bude vytvoriť katalóg, ktorý pokryje:

1. **Image generation** – fotorealizmus, anime, ilustrácie, 3D, dizajn, logá, text v obrázkoch, inpainting a outpainting.
2. **Upscaling & restoration** – zväčšovanie, odšumovanie, odstraňovanie artefaktov, obnovovanie detailov a face restoration.
3. **Transcription** – speech-to-text, viacjazyčnosť, diarizácia (rozlíšenie hovoriacich), timestamps a offline spracovanie.
4. **Vision-language (VLM)** – analýza obrázkov, screenshotov, grafov, dokumentov, fotografií a vizuálnych otázok.
5. **OCR** – tlačený text, rukopis, tabuľky, PDF, matematika, slovenčina a ďalšie jazyky.
6. **Colorization** – kolorovanie čiernobielych fotografií a videí.
7. **Image editing** – lokálne úpravy obrázkov, odstránenie objektov, segmentácia, background removal a generatívne dopĺňanie.

Pri každej kategórii budem rozlišovať:

- kvalitu výsledku,
- rýchlosť,
- spotrebu RAM a VRAM,
- veľkosť na disku,
- jazykové pokrytie,
- licenciu a dostupnosť,
- podporu PC a Androidu,
- či ide o plnohodnotný model alebo iba špecializovaný nástroj.

## **1. PC katalóg**

Ako základ budem počítať s tvojím novým AOOSTAR Maco HS s Ryzen 7 8845HS, Radeon 780M a možnosťou využiť systémovú RAM, plus starší Acer Nitro s RTX 3060 6 GB. Pri modeloch budem odlišovať GPU-only, iGPU/shared memory a CPU offload.

### **Image generation**

Predbežné poradie podľa kombinácie kvality, použiteľnosti a hardvérových nárokov.

| Tier | Model                       | Charakteristika                                     |
| ---- | --------------------------- | --------------------------------------------------- |
| S    | FLUX.2 Klein 4B             | Kvalitný univerzálny model, generovanie aj editácia |
| S    | Z-Image Turbo               | Rýchlosť, fotorealizmus, text                       |
| S    | Qwen-Image / Edit           | Komplexné obrázky, text, editácia                   |
| A    | FLUX.1 Schnell              | Rýchle generovanie, široký ekosystém                |
| A    | SDXL 1.0                    | Obrovský výber checkpointov, LoRA a štýlov          |
| A    | HiDream-I1                  | Kvalita a umelecké štýly                            |
| A    | Stable Diffusion 3.5 Medium | Kompromis kvality a veľkosti                        |
| B    | SD 1.5                      | Starší, ale extrémne široký ekosystém               |
| B    | PixArt Sigma                | Ilustrácie a alternatívne štýly                     |
| B    | Würstchen                   | Experimentovanie s efektívnym generovaním           |

Dôležité rozdiely:

- **FLUX.2 Klein 4B** má Apache 2.0 licenciu a podporuje aj úpravy referenčných obrázkov.
- **Z-Image Turbo** je zaujímavý kandidát na rýchle lokálne generovanie.
- **SDXL a SD 1.5** by som nevyhadzoval. Ich ekosystém LoRA, checkpointov, ControlNet a workflow je stále veľmi hodnotný.
- FLUX.2 Dev je skôr kandidát na výkonnejšie stroje než na tvoju 6 GB RTX 3060.

Zdroje:&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



[black-forest-labs/FLUX-2-klein-4b - Demo - DeepInfra](https://images.openai.com/static-rsc-4/fpDr6qiSpNcyI2zFM9L1ufmdsW1fMe4Vf69GD0m6WVYA455rv8CAjfgDZDPpNmMC0T3f54MAJqxfLiP003g4TChP-HxJF3dkGkiLcS8E2AwXYqeY72Hsoq5_qzG7fiQEZEPP9iXtyqW8jZjui7W98TAGsKtJ1abVwTgv0hoqQGk?purpose=inline)

[Z-Image Prompt Mastery: 10 Advanced Prompts to Unleash the Next-Generation Image Model | by Guanwei | Medium](https://images.openai.com/static-rsc-4/1lm9E4cEHttufV42A1jwh7pgFLo4wKoYkQTE8xcWaFhhuIDfppwQG0UT7PtZ7U_uUGwY45u0kBLGaWQK0W2NkcKJhph1onINTYR7YbhWJweqk-3djuE1kH48-RjyBIqO8RbqnfOZEpCl7HvPophZgBfyMltn6PjuQL0wmJzdBNs?purpose=inline)

[Qwen API – Access Latest Qwen APIs in One Place | Kie.ai](https://images.openai.com/static-rsc-4/qRjSpSzWDf-OBn6Ejn-yFEN045oAM5scSdEtGJx1maAIHLI0CN_BwPemAFCJsQoHETCk7CuHhb8JG5NpzDjCw8_DlmHdPTjdqCIlpMqGIPAgApi0-hTPVV0JePL1mwBJIM4j7w6mTgqb8OZp78MFyTBOwXivobUj0TAxQGZT8cA?purpose=inline)

14

### **Upscaling a image restoration**

| Tier | Model         | Primárne použitie             |
| ---- | ------------- | ----------------------------- |
| S    | Real-ESRGAN   | Univerzálny upscaling         |
| S    | 4x-UltraSharp | Fotografie a detailné obrázky |
| S    | HAT           | Vysoká kvalita rekonštrukcie  |
| S    | SwinIR        | Odšumovanie, super-resolution |
| A    | SUPIR         | Generatívna obnova fotografií |
| A    | SeedVR2       | Pokročilá obnova a video      |
| A    | SPAN          | Rýchly upscaling              |
| A    | DAT           | Detailná rekonštrukcia        |
| B    | ESRGAN        | Starší univerzálny základ     |
| B    | waifu2x       | Anime, ilustrácie, komiksy    |
| B    | GFPGAN        | Obnova tvárí                  |
| B    | CodeFormer    | Obnova poškodených tvárí      |

Odporúčam nemať iba jeden upscaler. Minimálne tri odlišné režimy:

- fotografie a fotorealizmus,
- anime a digitálne ilustrácie,
- generatívna obnova veľmi poškodených obrázkov.

[论文笔记——ESRGAN: Enhanced Super-Resolution Generative Adversarial Networks_esrganl论文-CSDN博客](https://images.openai.com/static-rsc-4/TG5Ku9ZUYkwnVWmF1Z5dqzKnydE3HZui88Ebg93Es-lyPyeLww6jd6AcutLkdVTzQJudW1x4vUvOMbuWo5aIIZE0qzIfPsLnueL_aDLG21GRYQiI9yXWZDuNkdNrriMNit_zr4bF15kc9vfvk8BhcJYDEmBeQSCOZMobKfXNavY?purpose=inline)

[Jinjin Gu - Research](https://images.openai.com/static-rsc-4/KAJW54hGlbl_6pdTEJlWLju-4Os44oOkEKnP9WVFfNdzFz-zfxoJuhlotnqH40vu541mDj8CpU6omvCw1Q945TJrN5BohZUm0R0mRpAwdiecSCIaNNRydO8XucRd1CvUhBl9yRjlVWncNUkFC20wLiRUZNShTFZOEoh9A9uoQQ8?purpose=inline)

[Best Anime Upscalers in 2026: AI Tools Tested & Compared](https://images.openai.com/static-rsc-4/XutBTXmIdn_xomFgwbNpT0mYr8KSdBn6RYw_KvJS-t3iTCw3swdpeFUF8vxg-mzo_NQeUR2j-CWG9Ysbruza9J7vMzUNbirKHDSXNjzvsT_LAFhstCCa2Yu3MIKdx-ulE9lY1LIXqtVUzjXzf-ogrdiic8GmMjCAObcN4eSNU4o?purpose=inline)

11

Zdroj:&#x20;

[image](https://www.google.com/s2/favicons?domain=https://localsr.com\&sz=32)

LocalSR+1



### **Transcription / Speech-to-text**

Tu je dôležitá slovenčina, čeština, angličtina a ostatné európske jazyky.

| Tier | Model                  | Výhoda                                  |
| ---- | ---------------------- | --------------------------------------- |
| S    | Whisper large-v3       | Široké jazykové pokrytie, 99 jazykov    |
| S    | Whisper large-v3-turbo | Lepšia rýchlosť                         |
| S    | Qwen3-ASR              | Multilingual, 30 jazykov                |
| S    | Parakeet TDT 0.6B v3   | Rýchlosť, 25 európskych jazykov         |
| A    | Canary 1B v2           | 25 jazykov                              |
| A    | MOSS Transcribe        | Viacjazyčnosť a diarizácia              |
| A    | Granite Speech         | Menšie varianty pre lokálne spracovanie |
| B    | Distil-Whisper         | Rýchlejšie prepisovanie                 |
| B    | Vosk                   | Ľahký offline engine                    |

**Moje preferované rozdelenie:**

- Najlepšia univerzálna voľba: Whisper large-v3.
- Rýchla alternatíva: Parakeet v3.
- Viacjazyčná alternatíva: Qwen3-ASR.
- Mobil: malé Whisper varianty alebo Parakeet podľa dostupnej implementácie.

Pozor: 99 podporovaných jazykov neznamená rovnakú presnosť vo všetkých jazykoch. Rovnako nemožno automaticky prenášať anglické benchmarky na slovenčinu.

Zdroje:&#x20;

[image](https://www.google.com/s2/favicons?domain=https://www.fermionresearch.com\&sz=32)

Fermion Research+1



### **Vision-language models (VLM)**

Toto je kategória, ktorú by som prioritizoval aj pre tvoje lokálne automatizácie. VLM dokáže nielen prečítať obrázok, ale aj interpretovať, čo sa na ňom deje.

| Tier | Model               | Veľkosť / charakter                              |
| ---- | ------------------- | ------------------------------------------------ |
| S    | Qwen3-VL 8B         | Univerzálne videnie, OCR, screenshoty, dokumenty |
| S    | Gemma 3n E4B        | Efektívny multimodálny model                     |
| S    | Gemma 3n E2B        | Mobilná optimalizácia                            |
| A    | Qwen3-VL 4B         | Kompromis kvality a pamäte                       |
| A    | InternVL 2.5 4B     | Vizuálne porozumenie                             |
| A    | MiniCPM-V 2.6       | Menší VLM, mobilné použitie                      |
| A    | SmolVLM 500M / 2.2B | Malá pamäťová stopa                              |
| A    | Moondream           | Rýchla jednoduchá analýza                        |
| B    | Florence-2          | Detekcia, captioning, grounding                  |
| B    | PaliGemma 2         | Špecializované vizuálne úlohy                    |

**Moje odporúčanie:**

- PC: Qwen3-VL 8B ako hlavný model.
- PC low-memory: Qwen3-VL 4B alebo menší SmolVLM.
- Android: Gemma 3n E2B/E4B.
- Rýchla extrakcia informácií z obrázka: špecializovaný OCR namiesto VLM.

Qwen3-VL podporuje 32 jazykov OCR a zvláda aj dokumenty, video a vizuálne lokalizovanie objektov. Gemma 3n bola navrhnutá pre mobilné zariadenia a má režim s efektívnou pamäťovou stopou 2B/4B.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



[\[September 2025\] AI & Machine Learning Monthly Newsletter 💻🤖 | Zero To Mastery](https://images.openai.com/static-rsc-4/sPzGzCoo0Zlp4BY5MmeCjSj0WNj385Eoyi5u39TAyvEFaAIEq6kQFJgOfFl-Ndc7rk4ovPFK2UyDCT1iUeAhvEJiqJ5iks9cDJKR9qtL-O8Z9HCTx-R4GM0LG-OROU8CVlIqdq3JkoTRSoci2X42JwF1xa6_xR_Iz5qVSwfoFI0?purpose=inline)

[Innovative “mobile-first” AI model run efficiently on an Android phone! 🚀📱: Gemma-3n | by Minyang Chen | Medium](https://images.openai.com/static-rsc-4/1JZXvCjC3WNJYC0cAqdF6B4XfYtnPr2bC0P6S9TA0MMF5B-wGa3dgjN6RugHeZ5T21RJ1C1SOhS59ZZ9H-hu88LiTaiS7VdRaC_xw9PC7t3owMYMTqDayG5_b3mtDTIRMQMvoo9iTa6CiEhmX_7yGN_VdLkUz1aXFtIee9Wv6fM?purpose=inline)

[Florence-2: Revolutionizing AI with Multi-Task Vision Models | Encord](https://images.openai.com/static-rsc-4/7urglUotwrnSn2t8rW9vDamSwayEjSN4PI9BDHTsCs89yesLQKWlK9-T2UwRDMkZu98yDAuoBxWy_h2Mn8YJjb_JJz-mXHDnMJGQBn7YvBsla7ZcYt88L2HtC5mLcXh65alxU_itp6EheJt_OMCtaZR8y1rzaQeIldSRgP4OS5M?purpose=inline)

8

### **OCR a document understanding**

Túto kategóriu by som oddelil od VLM. Pri OCR často vyhráva špecializovaný model.

| Tier | Model                 | Použitie                                        |
| ---- | --------------------- | ----------------------------------------------- |
| S    | PaddleOCR-VL 0.9B     | Multijazyčné dokumenty, tabuľky, layout         |
| S    | PP-OCRv6              | Rýchly mobilný OCR, 50 jazykov v hlavnom modeli |
| S    | PP-OCRv5 multilingual | Ďalšie písma a jazyky                           |
| S    | DeepSeek-OCR          | Dokumenty, štruktúrovaný text                   |
| A    | dots.ocr              | Layout, dokumenty, Markdown                     |
| A    | Nanonets-OCR2-3B      | Tabuľky, rukopis, dokumenty                     |
| A    | Granite-Docling-258M  | Ľahké spracovanie dokumentov                    |
| A    | Tesseract 5           | Klasický offline OCR                            |
| B    | EasyOCR               | Univerzálny OCR                                 |
| B    | RapidOCR              | ONNX, ľahšie nasadenie                          |

**Osobitne zaujímavé:**

- PaddleOCR-VL 0.9B pokrýva 109 jazykov.
- PP-OCRv5 má samostatné mobilné modely pre slovenčinu, češtinu, cyriliku, arabské písmo a mnoho ďalších.
- PP-OCRv6 má tiny, small a medium varianty.
- Granite-Docling-258M je zaujímavý pre zariadenia s obmedzenou pamäťou.

Zdroje:&#x20;

[image](https://www.google.com/s2/favicons?domain=https://huggingface.co\&sz=32)

Hugging Face+3



Dôležité: pri PaddleOCRv6 treba kombinovať hlavný model s príslušnými v5 recognizermi pre písma, ktoré v6 nepokrýva.

### **Colorization**

| Tier       | Model               | Vhodné na                           |
| ---------- | ------------------- | ----------------------------------- |
| S          | DDColor Large       | Historické fotografie               |
| S          | DDColor Artistic    | Umelecké kolorovanie                |
| A          | DDColor Tiny        | Rýchlejšie a menšie zariadenia      |
| A          | DeOldify Artistic   | Výraznejšie farby, staré fotografie |
| A          | DeOldify Stable     | Konzervatívnejšie kolorovanie       |
| B          | Zhang ECCV16        | Jednoduché kolorovanie              |
| B          | Zhang SIGGRAPH17    | Kolorovanie s farebnými nápovedami  |
| Experiment | SD 1.5 + ControlNet | Kreatívna rekonštrukcia             |

[DDColor - 黑白老照片一键AI上色工具，找回“失色“的记忆，老照片一键“回春” 本地一键整合包下载-CSDN博客](https://images.openai.com/static-rsc-4/t1xWEzz0Z2ziKdV30mga4yWXzANdtVqP1KdGKHq6U9UMvHzpXb8l9U9s2ntMcPUfzxrf_PzY0qi1QC0M7oON2KIlS26R11jR92sBbnSMEQimWWQvglh09Ym_3OirGazegz0ZKpT3-LfCgve9XuvmzYrIeQys0Waudhi4nVm434w?purpose=inline)

[DeOldify - Automagical colorization of black-and-white photos and film](https://images.openai.com/static-rsc-4/y81g7mRp3ZNJmYLil5H6MRWDutBTACcZoQIZSnvZTpKCpjYK-K_WLbPDAFYbV6HAwkwshxxZHZkyd6fSly-__ZAMyZbL_ZCrGmkYkbOF6C_0OHJH5XzsA3VO2gwZxTzJttrrt4jodqnJeGrrlvO5urKWg37sn9Mt450Ef1zpT7I?purpose=inline)

[It becomes like this when you colorize black and white animation with deep learning - GIGAZINE](https://images.openai.com/static-rsc-4/o_IpQkBG1Sf6hDshPJu1pPC4JmIvPoAX4xmgY7dTI2-tjQyi64nzcp79XHjv34CEr4ynZKxb5b5aZDne7opjfdEM4oue6UnPDSyaQfbz5Bwpj6G0IRcLOubSu5vuhXlFOubP6J2QYQ98-lRRWBhv6cQhhOBumvBlBInF_FOb-1E?purpose=inline)

10

Na PC by som dal DDColor Large a DeOldify Artistic. Na Android DDColor Tiny, ak sa podarí nasadiť vhodnú ONNX implementáciu. Pri tejto kategórii nie je dôvod tlačiť veľký VLM na zariadenie, ktoré dokáže spracovať malý špecializovaný model.

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2

## **2. Android katalóg**

Tu treba byť oveľa prísnejší. Android s 4 GB RAM nie je to isté ako 4 GB voľnej RAM. Model musí zdieľať pamäť s OS, aplikáciou, kamerou a ostatnými procesmi.

**Praktické pamäťové triedy**

**4 GB RAM**

Veľmi obmedzené

Vhodné predovšetkým na OCR, malé ASR a jednoduché obrazové modely.

**6 GB RAM**

Obmedzené

Menšie VLM a mobilné modely, ale treba strážiť kontext a súbežné aplikácie.

**8 GB RAM**

Použiteľné

Malé VLM, OCR, ASR a experimentovanie s SD 1.5.

**12 GB RAM**

Dobré

Viac priestoru pre 2–4B modely, mobilné generovanie a spracovanie obrázkov.

**16 GB RAM**

Najlepšia mobilná trieda

Väčšie kvantizované modely a experimenty s diffusion. Stále však nejde o desktopovú GPU.

Tieto triedy označujú celkovú RAM telefónu, nie garantovanú pamäť pre model. Odporúčam počítať s rezervou aspoň 1–2 GB pre OS a ostatné procesy, podľa konkrétneho zariadenia aj viac.

### **Android – odporúčaný katalóg**

| Kategória        | Model              | Priorita                        |
| ---------------- | ------------------ | ------------------------------- |
| Image generation | SD 1.5 pruned      | 8–16 GB                         |
| Image generation | SD 1.5 Turbo / LCM | 8–16 GB                         |
| Image generation | SDXL Lightning     | 12–16 GB, experiment            |
| Image generation | FLUX.2 Klein 4B    | Podporovaný hardvér, experiment |
| Image generation | Z-Image Turbo      | Podporovaný hardvér, experiment |
| VLM              | Gemma 3n E2B       | 4–8 GB                          |
| VLM              | Gemma 3n E4B       | 8–16 GB                         |
| VLM              | SmolVLM 500M       | 4 GB+                           |
| VLM              | SmolVLM 2.2B       | 6–12 GB                         |
| VLM              | Qwen3-VL 2B / 4B   | 8–16 GB                         |
| OCR              | PP-OCRv6 Tiny      | 4 GB+                           |
| OCR              | PP-OCRv5 mobile    | 4 GB+                           |
| OCR              | Tesseract 5        | 4 GB+                           |
| OCR              | ML Kit Latin       | 4 GB+                           |
| OCR              | PaddleOCR-VL 0.9B  | 8–16 GB, podľa runtime          |
| Transcription    | Whisper Tiny       | 4 GB+                           |
| Transcription    | Whisper Base       | 4–6 GB+                         |
| Transcription    | Whisper Small      | 8–12 GB+                        |
| Transcription    | Parakeet TDT 0.6B  | 6–12 GB+                        |
| Transcription    | Qwen3-ASR 0.6B     | 8–12 GB+                        |
| Colorization     | DDColor Tiny       | 4–8 GB                          |
| Colorization     | Zhang ECCV16       | 4 GB+                           |
| Upscaling        | Real-ESRGAN x2/x4  | 4–8 GB                          |
| Upscaling        | waifu2x            | 4 GB+                           |
| Upscaling        | SwinIR             | 8–16 GB                         |

Pamäťové triedy sú orientačné kandidátske limity, nie výsledky merania na každom telefóne. Pri niektorých modeloch závisí dostupnosť od ONNX, NNAPI, Vulkan, NPU alebo konkrétnej aplikácie.

### **Android aplikácie a runtime**

[Run Stable Diffusion natively on Android with Snapdragon NPU acceleration - no cloud, no subscriptions, just your phone generating AI art offline | pulse](https://images.openai.com/static-rsc-4/wiadbCeguKEMCKhLLqwYYhbsTMwdtfAZh1K78KLtxWLGqZ_rlyvvNTz_ffvVTO1hKC8crPS8NjZCOgp0d1YxC1t4qRzvraBwi6MLo73QDoSRgE_gN4W8TPAzqylW7XXOFI4PEtsiTs30j5L7sH8qbDG5keZRuFnVibLvueWZ2uk?purpose=inline)

**Local Dream**

Image generation

- Lokálne Stable Diffusion
- Import vlastných modelov a LoRA
- Snapdragon NPU na podporovaných zariadeniach
- CPU/GPU alternatíva

[GitHub – Local Dream](https://github.com/xororz/local-dream?utm_source=chatgpt.com)

[Google AI Edge Gallery - Utilities App | MWM](https://images.openai.com/static-rsc-4/TnhEbJhVWPcPVbKxlk5HJJ-tGTtv5MIJNhy9ivEx5qditqmFaQDDHClVLE0KcekpkR6FgaaxUvRhfAfLscubzGsB3iqX-QHJVj07JyPjIFM_hYimWldqzwFCGckThMwf_RWc-U8TqQWXBYmGAwHNRj5K11RJPbSaG44qyhQ8cLU?purpose=inline)

**Google AI Edge**

On-device AI

- Lokálne multimodálne modely
- Android akcelerácia
- Vhodné na testovanie mobilných modelov

[Google AI Edge](https://ai.google.dev/edge?utm_source=chatgpt.com)

[ML Kit  |  Google for Developers](https://images.openai.com/static-rsc-4/dZKZJvjoAbxrd9df0_R0qtw5DjwSINpMHGD4r28hl0LK0530bCmutEDvgkRxICLsMd44iHmRfDmv8ntMJaO0L_kIyqAeT1LJpjDUU6i3hVh5DWWZtSCvcjhbcJweXqjsN4S2-aTLlHdsaMCSDPYmDo8LNJ-zb--xiCRW6RxB_zM?purpose=inline)

**Google ML Kit**

OCR

- Text recognition
- Offline spracovanie po dostupnosti modelu
- Mobilná integrácia

[ML Kit OCR](https://developers.google.com/ml-kit/vision/text-recognition?utm_source=chatgpt.com)

[Whisper | F-Droid - Repositorio de apps de código abierto para Android](https://images.openai.com/static-rsc-4/PGpcV34Z4NCUVPljTiMkBEKqjpEUyeJSoZn6XptVZ3OiANXhKiAFdgv9JP_MMnA1Pf7-iv0zQwP8E_76S1zmpjNOz6_i3_Nr8eIAd1xRBoi2DM-UXV94EWFqfVYO9jixysoR8JBY9pu9shgzzw8XscFyqsXw-ij4skyNAaMa3Fk?purpose=inline)

**Whisper / whisper.cpp**

Transcription

- Offline prepis
- Kvantizované modely
- CPU a podporované GPU backendy

[whisper.cpp](https://github.com/ggml-org/whisper.cpp?utm_source=chatgpt.com)

Android generovanie nie je iba teória: Local Dream už podporuje Stable Diffusion a na kompatibilnom Snapdragon hardvéri aj NPU akceleráciu. Nie všetky checkpointy však fungujú na každom telefóne.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

xororz/local-dream at taaft · GitHub+2



## **3. Čo by som reálne nainštaloval na PC**

Namiesto sťahovania všetkého by som vytvoril tri úrovne katalógu.

Core collection

**Základná zbierka – najlepší pomer užitočnosti a výkonu**

| Úloha                   | Model                   |
| ----------------------- | ----------------------- |
| Generovanie             | Z-Image Turbo           |
| Generovanie / editácia  | FLUX.2 Klein 4B         |
| Generovanie – ekosystém | SDXL                    |
| Upscaling               | Real-ESRGAN             |
| Anime upscaling         | 4x-UltraSharp / waifu2x |
| Obnova fotografií       | SUPIR                   |
| Transcription           | Whisper large-v3-turbo  |
| Rýchle transcription    | Parakeet v3             |
| VLM                     | Qwen3-VL 8B             |
| OCR                     | PaddleOCR-VL            |
| Mobilný OCR             | PP-OCRv6                |
| Colorization            | DDColor                 |
| Face restoration        | CodeFormer              |
| Background removal      | RMBG 2.0                |
| Segmentation            | SAM 2                   |

Extended collection

**Rozšírená zbierka – špecifické použitie**

- HiDream-I1, Qwen-Image-Edit, FLUX.1 Schnell
- DAT, HAT, SwinIR, SeedVR2
- Whisper large-v3, Qwen3-ASR
- InternVL, SmolVLM, Florence-2
- DeepSeek-OCR, dots.ocr, Granite-Docling
- DeOldify, Zhang Colorization
- GFPGAN, CodeFormer
- RMBG, BiRefNet, SAM 2

Experimental collection

**Experimenty – náročné a nové modely**

- FLUX.2 Klein 9B, FLUX.2 Dev
- Qwen-Image 20B
- SUPIR vo vyšších nastaveniach
- SeedVR2
- Veľké VLM a OCR modely
- SDXL a FLUX špecializované checkpointy, LoRA a ControlNet

### **Kde sťahovať modely**

Odporúčam vytvoriť jeden centrálny katalóg s odkazmi na oficiálne repozitáre a Hugging Face model cards.

| Projekt          | Oficiálny zdroj                                                                      |
| ---------------- | ------------------------------------------------------------------------------------ |
| FLUX             | [Black Forest Labs](https://huggingface.co/black-forest-labs?utm_source=chatgpt.com) |
| Z-Image          | [Tongyi-MAI](https://huggingface.co/Tongyi-MAI?utm_source=chatgpt.com)               |
| Qwen Image / VLM | [Qwen](https://huggingface.co/Qwen?utm_source=chatgpt.com)                           |
| Stable Diffusion | [Stability AI](https://huggingface.co/stabilityai?utm_source=chatgpt.com)            |
| Upscaling        | [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN?utm_source=chatgpt.com)         |
| Whisper          | [OpenAI models](https://huggingface.co/openai?utm_source=chatgpt.com)                |
| Parakeet         | [NVIDIA models](https://huggingface.co/nvidia?utm_source=chatgpt.com)                |
| PaddleOCR        | [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR?utm_source=chatgpt.com)        |
| DDColor          | [DDColor](https://github.com/piddnad/DDColor?utm_source=chatgpt.com)                 |
| DeOldify         | [DeOldify](https://github.com/jantic/DeOldify?utm_source=chatgpt.com)                |
| VLM mobile       | [Google models](https://huggingface.co/google?utm_source=chatgpt.com)                |

Pozor na licencie: napríklad FLUX.2 Klein 4B má Apache 2.0, ale 9B a Dev majú odlišné podmienky. Pri každom checkpoint-e treba evidovať licenciu konkrétneho modelu, nie iba licenciu aplikácie.

## **4. Čo ešte zaradiť do katalógu**

Aby bola zbierka skutočne univerzálna, doplnil by som tieto podkategórie:

| Kategória               | Kandidáti                      |
| ----------------------- | ------------------------------ |
| Background removal      | RMBG 2.0, BiRefNet, ISNet      |
| Segmentation            | SAM 2, MobileSAM, EfficientSAM |
| Face detection          | SCRFD, RetinaFace              |
| Face restoration        | GFPGAN, CodeFormer             |
| Denoising               | SCUNet, NAFNet                 |
| Deblurring              | NAFNet, Restormer              |
| Image captioning        | Florence-2, BLIP-2             |
| Image-to-image          | FLUX Klein, Qwen Image Edit    |
| Video frame enhancement | Real-ESRGAN, SeedVR2           |
| Video transcription     | Whisper, Parakeet              |
| Document layout         | Docling, PP-Structure          |
| Handwriting OCR         | PaddleOCR-VL, Qwen3-VL         |

## **5. Ako by som vytvoril finálny katalóg**

Navrhujem, aby výsledkom nebola len tabuľka v chate, ale **udržiavateľný model catalogue**, ktorý budeš vedieť používať aj v budúcnosti.

Každý model by mal mať:

- Názov, výrobcu, verziu, dátum vydania.
- Kategóriu a podkategóriu.
- Oficiálny download a GitHub.
- Veľkosť modelu v GB.
- Parametre, precision a kvantizácie.
- Minimálnu a odporúčanú RAM/VRAM.
- Podporované jazyky a skripty.
- Podporované štýly a typy vstupov.
- Licenciu a komerčné obmedzenia.
- PC kompatibilitu (CUDA, ROCm, Vulkan, DirectML, CPU).
- Android kompatibilitu (NNAPI, QNN, Vulkan, CPU).
- Benchmarky kvality, rýchlosti a pamäte.
- Dostupné aplikácie a inference enginy.

**Veľmi dôležité:** Pri modeloch by som evidoval aj viacero kvantizácií. Napríklad Q4, Q5, Q8 a FP16. Jeden model tak môže byť vhodný pre Android aj PC, ale s úplne odlišnou kvalitou a výkonom.

## **6. Potrebujem ešte jednu informáciu na presné rozdelenie Android modelov**

Aký telefón chceš použiť na testovanie? Zaujíma ma hlavne procesor/SoC, pretože Snapdragon s podporovaným NPU a MediaTek alebo Exynos nemusia mať rovnaké možnosti akcelerácie.

**Doplnenie katalógu**

**Android zariadenie**

Zatiaľ všeobecný katalóg pre 4–16 GB RAM

Konkrétny telefón doplním neskôr

Primárne Snapdragon / NPU

**Výsledný formát**

Markdown + CSV

Markdown + CSV + JSON

Markdown + CSV + JSON + YAML

**Rozsah**

PC a Android samostatne

Jeden spoločný katalóg s platformovými profilmi

Potvrdiť nastavenie katalógu

**Moja preferencia:** samostatný PC a Android katalóg, ale spoločná databáza modelov. Tak nebudeš mať duplicitné záznamy, keď jeden model existuje v rôznych kvantizáciách alebo runtime implementáciách pre viac platforiem.
Pre finálny katalóg vyberám: Zatiaľ všeobecný Android katalóg. Formát: Markdown + CSV + JSON + YAML. Rozsah: Oba katalógy – samostatne. Priprav kompletný overený katalóg s download linkami, veľkosťami, RAM/VRAM nárokmi, kompatibilitou a tierlistami.
Pripravím katalóg ako samostatný PC a Android dataset, so spoločným identifikátorom modelov, aby sa dali neskôr porovnávať, aktualizovať a filtrovať.

Budem používať tieto pravidlá:

- **S/A/B/C tier** podľa kvality, univerzálnosti, výkonu a praktickej dostupnosti.
- Samostatný **Compatibility tier** – či model reálne funguje na danej platforme, alebo je iba teoreticky spustiteľný.
- Veľkosť downloadu oddelím od RAM/VRAM pri inferencii.
- Neznáme alebo neoverené hodnoty označím ako `unknown`, nie ako vymyslené minimum.
- Každý záznam dostane priamy odkaz na model, zdrojový kód, licenciu a informácie o podporovaných runtime.
- Android budem posudzovať podľa celkovej RAM 4, 6, 8, 12 a 16 GB, nie podľa desktopových nárokov.

Katalóg nebude obsahovať iba najnovšie modely. Zachovám aj staršie modely, ktoré majú stále významnú výhodu v rýchlosti, kvalite, jazykoch alebo veľkosti.

Vytvorené

2\. december 2026 · 49 modelových záznamov

# **Local AI Model Catalogue**

**Najjednoduchšie je stiahnuť celý balík.**

**local_ai_model_catalogue.zip**

9 súborov · približne 42 KB

ZIP

&#x20;Stiahnuť kompletný katalóg⁠

**Samostatné katalógy**

**PC – 30 modelov**

- Markdown⁠
- CSV⁠
- JSON⁠
- YAML⁠

**Android – 19 modelov**

- Markdown⁠
- CSV⁠
- JSON⁠
- YAML⁠

README – vysvetlenie formátu a dát⁠

## **Čo katalóg pokrýva**

| Kategória                | PC | Android |
| ------------------------ | -- | ------- |
| Image generation/editing | 6  | 3       |
| Vision-language          | 3  | 4       |
| Transcription            | 3  | 3       |
| OCR/document AI          | 3  | 4       |
| Upscaling/restoration    | 4  | 2       |
| Colorization             | 2  | 1       |
| Face restoration         | 2  | –       |
| Segmentation             | 1  | –       |
| Ostatné vision nástroje  | 2  | 1       |

## **Dôležité zistenia z overovania**

- **PP-OCRv6** má tiny, small a medium varianty a podporuje 50 jazykov v small/medium verzii vrátane slovenčiny a češtiny.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

  GitHub+1

- **Parakeet TDT v3** má 25 európskych jazykov vrátane slovenčiny, češtiny a poľštiny.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://huggingface.co\&sz=32)

  Hugging Face

- **Whisper large-v3-turbo** uvádza 99 jazykov a MIT licenciu.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://huggingface.co\&sz=32)

  Hugging Face

- **Android diffusion** je reálne možný aj pri SDXL, ale publikované merania Local Diffusion ukazujú výrazne rastúcu spotrebu pamäte s náročnosťou modelu a rozlíšením.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

  GitHub+1



## **Čo by som ešte nepovažoval za uzavreté**

Toto je prvá kurátorovaná verzia katalógu, nie tvrdenie, že každý z 49 modelov bol fyzicky otestovaný. Niektoré veľkosti sú označené ako odhady a niektoré Android porty sú experimentálne. Pri komerčnom použití treba preveriť licenciu konkrétnych váh.

Najmä pri tvojom Aceri s RTX 3060 6 GB a Maco HS s Radeon 780M treba oddeliť teoretickú kompatibilitu od reálnej rýchlosti.&#x20;

**Moje odporúčanie pre ďalšiu verziu:** rozšíriť katalóg minimálne na 100–150 modelov, doplniť všetky významné kvantizácie, viac jazykových špecialistov, video restoration a mobilné ONNX/TFLite varianty. Následne pridať automatický benchmark a sledovanie nových vydaní, aby katalóg nezostal statický.
Teraz mi napíš systém ktorým by moja appka webui na Pc a Android native oddeľovali to čo rozbehas na zariadení a to čo nie, aby sa zbytočne neukazovali modely ktoré sú príliš malé na zariadenie a zároveň príliš veľké čo nerozbeha, s tým že dolezite skôr je že s tým nepadne systém nie to že to bude trvať dlhšie
Navrhol by som systém **Device-Aware Model Compatibility & Resource Guard**. Jeho úlohou nebude iba zisťovať, či model technicky podporuje daný hardvér, ale hlavne rozhodnúť, či ho zariadenie dokáže bezpečne spustiť bez rizika pádu aplikácie, operačného systému alebo ostatných procesov.

Toto je dôležitý rozdiel:

- Model sa môže technicky spustiť, ale nemusí mať dostatok pamäte na celý kontext.
- Model sa môže zmestiť do RAM, ale pri generovaní obrázka alebo spracovaní veľkého dokumentu prekročí pamäťový limit.
- Model môže fungovať na CPU, ale jeho GPU backend môže vyžadovať viac VRAM.
- Model môže fungovať pri prvom spustení, ale po otvorení ďalších aplikácií už nie.

**Preto by som optimalizoval predovšetkým na stabilitu, nie na maximálne využitie hardvéru.** Radšej skryť model, ktorý má neistú kompatibilitu, než používateľovi ponúknuť model, ktorý mu zhodí aplikáciu.

# **1. Architektúra systému**

**Device Profiler**

Zisťuje hardvér, RAM, VRAM, OS, runtime a dostupné akcelerátory

**Resource Budget Engine**

Vypočíta bezpečný pamäťový rozpočet a rezervy

**Model Compatibility Engine**

Porovnáva nároky modelov s reálnymi možnosťami zariadenia

Compatible

**Zobraziť model**

Bezpečné spustenie

Conditional

**Zobraziť s obmedzeniami**

Menší kontext, rozlíšenie alebo kvantizácia

Incompatible

**Skryť**

Nedostatočné zdroje

Blocked

**Zakázať spustenie**

Vysoké riziko nestability

Dôležité je oddeliť dve veci:

1. **Compatibility:** či model vôbec dokáže zariadenie spustiť.
2. **Runtime safety:** či ho dokáže spustiť bezpečne v aktuálnom stave zariadenia.

Model môže byť kompatibilný, ale momentálne nesmie byť spustený.

# **2. Device Profiler – zisťovanie zariadenia**

Profiler musí byť platformovo oddelený, ale vracať rovnaký štandardizovaný profil.

## **PC – Windows / Linux**

Zisťovať:

| Parameter         | Zdroj / spôsob                                           |
| ----------------- | -------------------------------------------------------- |
| CPU               | Model, jadrá, architektúra, inštrukcie                   |
| System RAM        | Celková, dostupná, aktuálne využitie                     |
| GPU               | Všetky dostupné GPU                                      |
| Dedicated VRAM    | Skutočná dedikovaná pamäť                                |
| Shared GPU memory | Oddeliť od VRAM                                          |
| GPU backend       | CUDA, ROCm, Vulkan, DirectML                             |
| Driver            | Verzia a podporované funkcie                             |
| Disk              | Voľné miesto na modeli, cache a temporary files          |
| OS                | Windows/Linux, verzia, architektúra                      |
| Runtime           | Podporované verzie PyTorch, ONNX Runtime, llama.cpp atď. |

Dôležité pre tvoje zariadenia:

- Acer RTX 3060: 6 GB dedikovanej VRAM. RAM a VRAM sa musia počítať oddelene.
- Maco HS: Radeon 780M používa zdieľanú systémovú RAM. Nesmieš mu automaticky prideliť celých 32 GB ako dostupnú GPU pamäť.

Na PC by som podporoval viac detekčných backendov a pri nedostupnosti konkrétneho API použil fallback. Neznámy GPU alebo neoverený backend nesmie automaticky dostať status Compatible.

## **Android – Native**

Zisťovať:

| Parameter         | Čo potrebujeme                       |
| ----------------- | ------------------------------------ |
| Total RAM         | Celková systémová RAM                |
| Available RAM     | Aktuálne dostupná RAM                |
| App memory class  | Limit/odporúčaný heap pre aplikáciu  |
| Low memory status | Či systém hlási nedostatok pamäte    |
| SoC               | Snapdragon, MediaTek, Exynos, Tensor |
| GPU               | Adreno, Mali, Immortalis             |
| NPU               | Dostupnosť a podporované operácie    |
| Android version   | Verzia API                           |
| ABI               | arm64-v8a a ďalšie                   |
| Storage           | Voľné miesto                         |
| Thermal state     | Teplotný stav a obmedzenie výkonu    |
| Runtime           | LiteRT, ONNX, NCNN, MNN, llama.cpp   |

Android má na toto priamo systémové API `ActivityManager.MemoryInfo`, ktoré poskytuje `availMem`, `totalMem`, `lowMemory` a `threshold`. Google zároveň upozorňuje, že `availMem` nie je celé bezpečne použiteľné pre aplikáciu.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

Android Developers+1



Ďalšia dôležitá vec: Android `getMemoryClass()` a `getLargeMemoryClass()` treba evidovať, ale nepovažovať ich za garantovanú pamäť pre inference.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

Android Developers



# **3. Resource Budget Engine – najdôležitejšia časť**

Tu sa rozhodne, ktoré modely sa môžu zobraziť.

Nepoužívaj pravidlo:

`Model RAM < Device RAM`

To je príliš jednoduché a nebezpečné.

Použi:

\\[ M\_{required} = M\_{weights}+ M\_{runtime}+ M\_{workspace}+ M\_{context}+ M\_{buffers} \\]

Kde:

- `weights` – načítané váhy po kvantizácii.
- `runtime` – framework, CUDA/Vulkan/ONNX a ďalšie alokácie.
- `workspace` – dočasná pamäť pri výpočte.
- `context` – KV cache, vision tokens, audio buffers a podobne.
- `buffers` – vstupné a výstupné tenzory, dekódovanie obrázkov a ďalšie pomocné dáta.

Pri diffusion treba navyše počítať s text encoderom, VAE, latentmi a medzivýsledkami. Pri OCR s veľkosťou obrázka a batch size.

**Kľúčové pravidlo:** Model musí mať samostatný pamäťový profil pre každú kombináciu runtime, precision, kvantizácie a konfigurácie úlohy.

Napríklad Qwen3-VL 4B Q4 s kontextom 4K a Qwen3-VL 4B Q4 s kontextom 32K nie sú z pohľadu pamäte rovnaké modely.

## **Navrhované bezpečnostné rezervy**

Toto sú počiatočné konzervatívne hodnoty pre tvoju aplikáciu, nie univerzálne limity operačných systémov.

**PC – RAM**

Maximálny plánovaný podiel aktuálne dostupnej RAM

**60 %**

**PC – VRAM**

Maximálny plánovaný podiel aktuálne voľnej VRAM

**75 %**

VRAM rezervu treba zvýšiť pri nestabilných ovládačoch alebo neznámom workspace. Hodnoty sú počiatočné policy nastavenia.

**Android – RAM**

Podiel dostupnej RAM pre inference

**40 %**

Android má agresívnejšie systémové spravovanie pamäte. Rezervu uprav podľa `lowMemory`, threshold, memory class a nameraného správania.

Pre Android by som použil ešte prísnejšie pravidlo:

\\[ B\_{safe} = \min(0.4 \times M\_{available}, B\_{device-class}) \\]

Napríklad:

| Celková RAM telefónu | Počiatočný limit pre inference |
| -------------------- | ------------------------------ |
| 4 GB                 | 0.6 GB                         |
| 6 GB                 | 0.9 GB                         |
| 8 GB                 | 1.3 GB                         |
| 12 GB                | 2.0 GB                         |
| 16 GB                | 2.5 GB                         |

Sú to konzervatívne počiatočné limity, nie garantovaná kapacita Androidu. Dynamický limit podľa aktuálne dostupnej pamäte môže byť aj výrazne nižší.

**Prečo?** Pretože nechcem, aby aplikácia využila 4 GB RAM na telefóne so 4 GB len preto, že model sa teoreticky zmestí.

# **4. Model Compatibility Engine**

Každý model musí mať viacero profilov spustenia.

Príklad:

**Qwen3-VL 4B**

Model podporovaný

| Variant           | Pamäťový profil |
| ----------------- | --------------- |
| Q4 / 4K context   | Low             |
| Q4 / 8K context   | Medium          |
| Q4 / 16K context  | High            |
| Q8 / 8K context   | High            |
| FP16 / 8K context | Very High       |

Ilustračné profily, nie namerané pamäťové požiadavky Qwen3-VL.

Model môže byť v katalógu iba raz, ale v aplikácii ponúkať iba tie varianty, ktoré prejdú bezpečnostným filtrom.

### **Výsledné stavy**

| Stav                 | Význam                                             | UI                           |
| -------------------- | -------------------------------------------------- | ---------------------------- |
| SAFE                 | Bezpečný s rezervou                                | Zobraziť                     |
| SAFE_REDUCED         | Bezpečný s obmedzenou konfiguráciou                | Zobraziť                     |
| UNSAFE_MEMORY        | Nedostatok RAM/VRAM                                | Skryť                        |
| UNSUPPORTED_BACKEND  | Nepodporovaný runtime                              | Skryť                        |
| UNKNOWN_REQUIREMENTS | Chýbajúce údaje                                    | Skryť z predvoleného zoznamu |
| TEMPORARILY_BLOCKED  | Zariadenie momentálne preťažené                    | Dočasne deaktivovať          |
| TOO_SMALL            | Model je neefektívny alebo pod požadovaným minimom | Skryť z odporúčaní           |

Posledný stav je dôležitý: môžeš mať napríklad výkonný PC, na ktorom nemá zmysel ponúkať 100M-parametrový model ako hlavný image generation model, ak existuje vhodnejší model využívajúci dostupné zdroje.

To však nesmie znamenať, že používateľ stratí prístup k malým modelom. Preto by som zaviedol samostatný filter *Recommended range* a *Show all compatible*.

# **5. Dynamické bezpečnostné riadenie**

Toto je podľa mňa najdôležitejšia funkcia celého systému.

Nestačí skontrolovať pamäť pri otvorení aplikácie. Stav zariadenia sa mení.

Navrhujem štyri fázy:

1. **Before download**

   Skontrolovať kompatibilitu modelu, dostupné miesto na disku, požiadavky runtime a dostupné varianty.

   Ak model neprejde minimálnymi podmienkami, nezobraziť tlačidlo Download.
2. **Before load**

   Znova zmerať RAM, VRAM, teplotu a aktuálne využitie. Rezervovať zdroje pre daný model.
3. **During inference**

   Monitorovať spotrebu pamäte, rast cache, výpočtové workspace, teplotu a chyby alokácie.

   Pri prekročení bezpečného limitu znížiť nároky alebo zastaviť generovanie.
4. **After inference**

   Uvoľniť nepotrebné buffery, cache a runtime zdroje. Aktualizovať reálne namerané nároky modelu.

## **Automatické ochranné mechanizmy**

| Situácia                      | Reakcia                                     |
| ----------------------------- | ------------------------------------------- |
| Nedostatok RAM pred spustením | Nepovoliť load                              |
| Nedostatok VRAM               | Zvoliť bezpečný offload profil, ak existuje |
| Rastúce využitie pamäte       | Zastaviť ďalšie generovanie                 |
| Android low-memory callback   | Uvoľniť cache, blokovať nový inference      |
| Prehriatie                    | Pozastaviť alebo obmedziť úlohu             |
| OOM / allocation failure      | Bezpečne ukončiť úlohu, uvoľniť runtime     |
| Nedostatok miesta na disku    | Zastaviť download                           |
| Neočakávaný rast workspace    | Znížiť rozlíšenie/batch alebo zrušiť úlohu  |

Pozor: aplikácia nedokáže garantovať, že OS nikdy neukončí jej proces. Dokáže však výrazne znížiť riziko a bezpečne obnoviť stav po ukončení.

Na Androide treba rešpektovať `onTrimMemory()` a systémové lifecycle udalosti, nie neustále agresívne pollovať pamäť. Google to priamo odporúča.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

Android Developers+2



## **Load testing – pred prvým použitím modelu**

Chcel by som aj bezpečný test pred prvým reálnym spustením.

1. Načítať model bez začatia generovania.
2. Zmerať reálnu pamäť po načítaní.
3. Vykonať malý warm-up.
4. Spustiť krátku testovaciu úlohu s minimálnym rozlíšením alebo kontextom.
5. Zmerať peak RAM/VRAM.
6. Vypočítať bezpečnostnú rezervu.
7. Uložiť výsledok do lokálneho profilu zariadenia.

Ak test zlyhá, model sa automaticky presunie do `BLOCKED`, kým používateľ nezmení konfiguráciu alebo nebude k dispozícii bezpečnejší profil.

Test by mal mať timeout a možnosť prerušenia. Nemal by byť schopný spotrebovať celú pamäť len preto, že ide o benchmark.

# **6. Oddelené správanie PC a Android**

| Funkcia                     | PC WebUI                          | Android Native                           |
| --------------------------- | --------------------------------- | ---------------------------------------- |
| RAM detekcia                | OS API                            | Android API                              |
| GPU/VRAM                    | NVIDIA/AMD/Intel API              | GPU/runtime capability                   |
| Shared memory               | Samostatne                        | Podľa SoC a runtime                      |
| Runtime detection           | CUDA, Vulkan, ROCm, ONNX          | LiteRT, NNAPI, Vulkan, NCNN              |
| Model quantization          | Q4–FP16 a ďalšie                  | Primárne optimalizované mobilné varianty |
| Dynamic resource monitoring | Áno                               | Áno                                      |
| Background inference        | Podľa OS a nastavenia             | Obmedzovať                               |
| Thermal management          | GPU/CPU senzory podľa dostupnosti | Android thermal API                      |
| Automatic fallback          | CPU/offload                       | Menší model alebo nižšia konfigurácia    |
| Model benchmark             | Plný benchmark                    | Krátky bezpečný benchmark                |

Odporúčam mať spoločné jadro kompatibility, ale dva samostatné systémové adaptéry:

```
                    MODEL CATALOGUE
                           |
                 COMPATIBILITY CORE
                           |
              RESOURCE BUDGET ENGINE
                           |
                EXECUTION PROFILES
                    /          \
                   /            \
             PC ADAPTER     ANDROID ADAPTER
                 |                 |
           Windows/Linux      Android Native
                 |                 |
          CUDA/Vulkan       LiteRT/NCNN/Vulkan
          ROCm/CPU          CPU/NPU/GPU
```

Takto nebudeš musieť implementovať celú rozhodovaciu logiku dvakrát.

# **7. Databáza modelov – čo musí obsahovať**

Navrhujem rozšíriť existujúci katalóg o tieto polia.

```

{
  "model_id": "qwen3-vl-4b",
  "variants": [
    {
      "variant_id": "q4_4k",
      "quantization": "Q4",
      "context_length": 4096,
      "supported_platforms": ["windows", "linux", "android"],
      "runtime_profiles": [
        {
          "runtime": "llama.cpp",
          "backend": "cuda",
          "weights_ram_gb": 2.8,
          "peak_ram_gb": 4.0,
          "peak_vram_gb": 3.8,
          "workspace_gb": 0.8,
          "measured": false
        }
      ]
    }
  ],
  "safety": {
    "requires_test_before_first_run": true,
    "allow_cpu_fallback": true,
    "allow_gpu_offload": true,
    "minimum_free_disk_gb": 5,
    "unknown_requirements_policy": "hide"
  }
}

```

Hodnoty v tomto príklade sú ilustračné, nie benchmark Qwen3-VL.

Ešte by som doplnil:

- `peak_ram_gb` a `peak_vram_gb` pre konkrétnu konfiguráciu.
- `measured` – či ide o reálne meranie.
- `confidence` – spoľahlivosť odhadu.
- `runtime_version` – konkrétna verzia backendu.
- `input_limits` – maximálne rozlíšenie, kontext, batch.
- `fallback_profiles` – bezpečnejšie alternatívy.
- `tested_devices` – zariadenia, na ktorých model prešiel testom.
- `last_verified` – dátum posledného overenia.

**Veľmi dôležité:** Modelový katalóg nesmie zamieňať veľkosť stiahnutého súboru s pamäťou potrebnou na inference.

# **8. Ako to bude vyzerať vo WebUI**

Používateľ nemusí vidieť komplikované technické údaje, ale musí vedieť, prečo sa mu model ponúka alebo neponúka.

Príklad:

**Model catalogue**

Device profiled

**Detected device**

CPU

**Ryzen 7 8845HS**

GPU

**Radeon 780M**

System RAM

**32 GB**

GPU memory

**Shared**

Available RAM

**Dynamically detected**

RecommendedAll compatibleAll models

**Real-ESRGAN x4plus**

Upscaling · Safe profile available

Compatible

**Qwen3-VL 4B Q4**

Vision · Suitable quantized profile

Compatible

**Whisper Small**

Transcription · Safe profile available

Compatible

Ukážka používateľského rozhrania. Zariadenie a kompatibilita sú ilustračné, nejde o výsledok skutočného merania.

Odporúčam tri predvolené filtre:

- **Recommended:** modely, ktoré majú bezpečný profil a dávajú zmysel pre zariadenie.
- **All compatible:** aj menšie alebo pomalšie kompatibilné modely.
- **All models:** celý katalóg vrátane nekompatibilných, ale s jasným dôvodom, prečo sa nedajú spustiť.

Pri nekompatibilnom modeli by som Download úplne nezakazoval, ak má používateľ dôvod ho vlastniť. Zakázal by som však nebezpečné spustenie.

# **9. Rozhodovací algoritmus**

Toto by som použil ako základnú logiku v compatibility engine:

```

type CompatibilityStatus =
  | "SAFE"
  | "SAFE_REDUCED"
  | "UNSAFE_MEMORY"
  | "UNSUPPORTED_BACKEND"
  | "UNKNOWN_REQUIREMENTS"
  | "TEMPORARILY_BLOCKED"
  | "TOO_SMALL";

interface ResourceProfile {
  availableRamGb: number;
  availableVramGb: number | null;
  safeRamBudgetGb: number;
  safeVramBudgetGb: number;
  freeDiskGb: number;
  lowMemory: boolean;
  thermalCritical: boolean;
}

interface ExecutionProfile {
  ramPeakGb: number | null;
  vramPeakGb: number | null;
  diskRequiredGb: number;
  supportedBackend: boolean;
  minimumUsefulConfiguration: boolean;
}

function evaluateModel(
  device: ResourceProfile,
  model: ExecutionProfile
): CompatibilityStatus {

  if (device.lowMemory || device.thermalCritical) {
    return "TEMPORARILY_BLOCKED";
  }

  if (!model.supportedBackend) {
    return "UNSUPPORTED_BACKEND";
  }

  if (
    model.ramPeakGb === null ||
    model.vramPeakGb === null
  ) {
    return "UNKNOWN_REQUIREMENTS";
  }

  if (device.freeDiskGb < model.diskRequiredGb) {
    return "UNSAFE_MEMORY";
  }

  if (
    model.ramPeakGb > device.safeRamBudgetGb ||
    (
      device.availableVramGb !== null &&
      model.vramPeakGb > device.safeVramBudgetGb
    )
  ) {
    return "UNSAFE_MEMORY";
  }

  if (!model.minimumUsefulConfiguration) {
    return "TOO_SMALL";
  }

  return "SAFE";
}

```

Toto je zámerne zjednodušený základ. Produkčná implementácia musí navyše podporovať CPU-only režim, shared memory, GPU offload, alternatívne profily, neistotu odhadov a platformovo špecifické limity.

Napríklad nedostupná VRAM neznamená automaticky nulovú VRAM. Znamená, že treba použiť iný spôsob vyhodnotenia alebo konzervatívny fallback.

# **10. Čo by som pridal navyše**

Tri funkcie, ktoré podľa mňa výrazne zlepšia celý systém:

**A. Learned Resource Profiles**

Aplikácia si postupne vytvára vlastnú databázu reálnych výsledkov.

Príklad:

- Qwen3-VL 4B Q4 na Radeon 780M: nameraná RAM, peak, čas načítania a stabilita.
- Whisper Small na konkrétnom Android SoC: pamäť a teplota.
- Real-ESRGAN pri 1080p a 4K: peak RAM/VRAM.

Odhadované hodnoty postupne nahrádzať reálnymi meraniami, ale iba pre rovnaký runtime a konfiguráciu.

**B. Resource Reservation Manager**

Ak aplikácia už spustila jeden veľký model, ďalší veľký model nesmie automaticky dostať rovnaký pamäťový rozpočet.

Zaviesť:

- maximálne jeden náročný inference job na zariadenie,
- evidenciu rezervovanej pamäte,
- uvoľnenie rezervácie pri ukončení,
- možnosť explicitného používateľského override s bezpečnostnými limitmi.

**C. Safe Recovery**

Ak inference zlyhá:

1. Zrušiť úlohu.
2. Uvoľniť buffery a runtime.
3. Obnoviť UI.
4. Zachovať používateľský vstup a nastavenia.
5. Označiť konfiguráciu ako nestabilnú.
6. Ponúknuť menší model alebo bezpečnejší profil.

Nikdy automaticky neskúšať opakovane tú istú konfiguráciu, ktorá spôsobila OOM.

# **11. Moje finálne odporúčanie pre architektúru**

Odporúčaná architektúra

| Modul                        | Zodpovednosť                       |
| ---------------------------- | ---------------------------------- |
| Device Profiler              | Detekcia zariadenia                |
| Runtime Detector             | Dostupné backendy a ich schopnosti |
| Resource Budget Engine       | Bezpečné pamäťové limity           |
| Model Compatibility Engine   | Výber kompatibilných modelov       |
| Execution Profile Manager    | Kvantizácie a konfigurácie         |
| Resource Reservation Manager | Správa súbežných úloh              |
| Runtime Monitor              | Monitoring počas inference         |
| Safety Controller            | Ochrana pred OOM a preťažením      |
| Benchmark Engine             | Meranie reálnych nárokov           |
| Learned Profiles DB          | História nameraných výsledkov      |

**Dôležitá architektonická zásada:** Compatibility Engine rozhoduje, čo zariadenie môže spustiť. Safety Controller rozhoduje, či to môže spustiť práve teraz.

Tieto dve zodpovednosti nesmú byť zlúčené.

## **Implementačné priority**

1. Device Profiler pre PC a Android.
2. Jednotný model resource manifest.
3. Resource Budget Engine s konzervatívnymi limitmi.
4. Compatibility Engine a filtrovanie katalógu.
5. Resource Reservation Manager.
6. Runtime monitoring a Safe Recovery.
7. Benchmarking a postupné učenie z meraní.

Takto budeš mať systém, ktorý nebude len filtrovať modely podľa papierových hardvérových požiadaviek, ale bude sa prispôsobovať konkrétnemu zariadeniu a jeho aktuálnemu stavu.

A hlavne: **radšej používateľovi ponúknuť 8 bezpečne spustiteľných modelov než 50 modelov, z ktorých polovica spôsobí OOM.**
Napíš mi kus aj architektúru a ako to bude fungovať, webui Pc potrebujem aby fungovalo Linux widnows Mac, Apple silicon amd intel Nvidia  a android Snapdragon exynos mediatek Google pixel a iné cpu GPU a ich podporu, mne engine na Androide pre mediatek napríklad zatiaľ produktu je sivé pásiky namiesto obrázkov podľa promptu. Potrebujem prepísať celé engines a všetko, Spiš mi teda architektúru, linky, zdroje a všetko čo pomôže môjmu agentovi pokračovať, aj prikladove apps alebo niečo reverse engineering je tiež možnosť
# **Návrh kompletnej architektúry AI enginov pre PC a Android**

Toto by som riešil ako **väčší refaktoring celej inference vrstvy**, nie ako pridanie ďalších podmienok do existujúceho výberu modelov. Cieľom je mať jednu aplikáciu a jednotný systém správy modelov, ale pod ním viacero špecializovaných runtime enginov podľa platformy, hardvéru a typu úlohy.

Dôležité je oddeliť tri veci:

1. **Hardvérová kompatibilita** – čo zariadenie fyzicky obsahuje a aké akcelerátory dokáže použiť.
2. **Runtime kompatibilita** – ktorý engine, backend, formát modelu a konkrétna operácia na danom hardvéri skutočne fungujú.
3. **Kvalita výsledku** – či model vytvorí správny výstup, nie iba to, či sa úspešne spustí.

Napríklad Android telefón s MediaTek čipom môže zvládnuť textový LLM, ale nemusí mať funkčný backend pre image generation. A aj keď image generation prebehne bez chyby, poškodený VAE decode alebo nesprávne spracovanie výstupného tenzora môže vytvoriť sivé pásy namiesto obrázka. To sa nedá spoľahlivo vyriešiť iba detekciou GPU.

## **1. Odporúčaná architektúra**

Odporúčam rozdeliť systém na **spoločné jadro, platformové adaptéry a samostatné inference enginy**. Neodporúčam vytvoriť jeden obrovský engine, ktorý bude obsahovať všetky platformové a hardvérové výnimky.

**Aplikácia a používateľské rozhranie**

PC WebUI · Android Native · spoločný katalóg · nastavenia · monitoring

**Unified AI Core**

Model Registry · Device Profiler · Compatibility Engine · Resource Manager · Scheduler · Telemetry · Recovery

**PC Runtime Layer**

Windows · Linux · macOS

CUDA / TensorRT

ROCm / HIP

Vulkan / SYCL

Metal / MLX

OpenVINO / CPU

**Android Runtime Layer**

ARM64 · Android

XNNPACK / CPU

Vulkan / GPU

Qualcomm QNN

MediaTek NeuroPilot

Exynos / Google Tensor

**Task-specific engines**

LLM · VLM · Image Generation · Image Editing · OCR · Embeddings · Audio · Video

### **Čo má byť spoločné a čo oddelené**

| Komponent              | PC          | Android     | Spoločný kód |
| ---------------------- | ----------- | ----------- | ------------ |
| Model Registry         | ✓           | ✓           | ✓            |
| Model metadata/formáty | ✓           | ✓           | ✓            |
| Compatibility Engine   | ✓           | ✓           | ✓            |
| Resource Budget Engine | ✓           | ✓           | ✓            |
| Device Profiler        | adaptér     | adaptér     | rozhranie    |
| Runtime adapter        | špecifický  | špecifický  | rozhranie    |
| Monitoring             | OS/GPU      | Android/SoC | rozhranie    |
| Recovery               | OS-specific | OS-specific | pravidlá     |

**Dôležitá architektonická zásada:** spoločný Core nesmie predpokladať, že všetky GPU fungujú ako NVIDIA CUDA. NPU, GPU a CPU sú odlišné zariadenia s odlišnými limitmi, operátormi a formátmi modelov.

## **2. PC: Windows, Linux a macOS**

Tu by som použil kombináciu natívnych backendov a existujúcich runtime projektov. Nesnažil by som sa všetko implementovať od nuly.

| Hardvér       | Preferované možnosti                       | Záložná možnosť |
| ------------- | ------------------------------------------ | --------------- |
| NVIDIA        | CUDA, TensorRT                             | Vulkan, CPU     |
| AMD Radeon    | ROCm/HIP, Vulkan                           | CPU             |
| Intel Arc     | oneAPI/SYCL, OpenVINO, Vulkan              | CPU             |
| Intel iGPU    | OpenVINO, Vulkan                           | CPU             |
| Apple Silicon | MLX, Metal, Core ML                        | CPU             |
| Intel Mac     | Core ML podľa podpory, CPU                 | CPU             |
| AMD na macOS  | podľa dostupného systémového backendu      | CPU             |
| Intel/AMD CPU | llama.cpp, ONNX Runtime, OpenVINO, XNNPACK | CPU             |

Nie každý backend je dostupný na každom OS. Napríklad ROCm a CUDA majú konkrétne požiadavky na GPU, ovládače a operačný systém. Preto musí byť podpora vedená ako kombinácia:

`OS + architecture + GPU + driver + runtime + model format + operators`

Nie iba „AMD podporované“.

### **Odporúčané PC enginy**

[llama-cpp-wasm](https://images.openai.com/static-rsc-4/sdKGivUDmzo7UjwxU8iH7mDpFfLfY7bFMVMNgxCb0m0jnPWX83rd6DUIpGtcigsdXv77prETPiu3Bp7c9M9_ALlYQcTl8nA5r8Lrss6zqzPo2aNCMKQKCIPxqrA0YjIp0utB9oFS5JXHKFffifisyVSDC9tRx8ph70DyHtlffRY?purpose=inline)

**llama.cpp**

Hlavný kandidát na lokálne LLM. Podľa backendu využíva CUDA, Metal, Vulkan, SYCL a ďalšie možnosti. GGUF ekosystém je vhodný na jednotnú správu kvantizovaných LLM.

[GitHub – llama.cpp](https://github.com/ggml-org/llama.cpp?utm_source=chatgpt.com) · [Build dokumentácia](https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md?utm_source=chatgpt.com)

[Apple Open Source](https://images.openai.com/static-rsc-4/yLHZBHXu3-IfgZgpRgwX_moRvFrcntVPC28erxTVvHEHB6ma2waYSRdku46KprSov3wT-7jkFLqLHYPa-shaqsahVrYHeQ1D5YGE6BtRDVHC_U5S7ndIYieiD4qiLs2LHU37-jqXDVytqTHy2DxTw6mRI6hGoLJKAUFoPpRBmXs?purpose=inline)

**MLX**

Špecializovaný engine pre Apple Silicon a unified memory. Pre Apple M-series by som ho považoval za prvotriednu cestu, nie iba za núdzový backend.

[MLX GitHub](https://github.com/ml-explore/mlx?utm_source=chatgpt.com) · [MLX-LM](https://github.com/ml-explore/mlx-lm?utm_source=chatgpt.com)

[Citing ONNX Runtime | onnxruntime](https://images.openai.com/static-rsc-4/WSZfYqptIaqp9aLV9dEjXOUJKb3c_h00fNIwtvGABQEU0xtsuXIeq6I-1yoyDOgBnaMmazepHydN8aFjMCuG_NvqJy4YesyxvSr5PZX55mfHjkLBVMrNplXVtW5QtsDAdlqm8PGxC1_cOvqGz_kQL07U-s6CrqjTrUlqfj14aK8?purpose=inline)

**ONNX Runtime**

Univerzálny runtime pre modely v ONNX formáte. Má Execution Providers pre CUDA, TensorRT, DirectML, Core ML, OpenVINO, QNN a ďalšie. Nie je náhradou za llama.cpp pri každom GGUF LLM, ale je veľmi užitočný pri vision, OCR, embeddings a ďalších modeloch.

[Execution Providers](https://onnxruntime.ai/docs/execution-providers/?utm_source=chatgpt.com) · [GitHub](https://github.com/microsoft/onnxruntime?utm_source=chatgpt.com)

[Scoping Edge Compute for AI Deployments with Intel® OpenVINO™ | by OpenVINO™ toolkit | OpenVINO-toolkit | Medium](https://images.openai.com/static-rsc-4/TJI3ztZ7ef3iAKe-B-g7QOdn9cE2NC1HJU34SXlgZfwDIx57JTbcHpyA7ZBdNejIUPSNtS459RimDHad6m9onGseSZeBzxTndqR31FzMGTiHCULZoeECDemJT6atsgOFdXq82jlWasVZahENzryUMGVBszY3_5OCOsP966OOlf0?purpose=inline)

**OpenVINO**

Dôležitý engine pre Intel CPU, iGPU a podporované NPU. Zaujímavý najmä na Windows a Linux.

[GitHub](https://github.com/openvinotoolkit/openvino?utm_source=chatgpt.com) · [Dokumentácia](https://docs.openvino.ai/?utm_source=chatgpt.com)

[Welcome to the ExecuTorch Documentation — ExecuTorch 1.0 documentation](https://images.openai.com/static-rsc-4/LCh8FVxRvGBrEcH1aXE3gmgWrx1APjkiEkQcO_wi-dd3Kjzhh6BZu7Z0dp6Ca2-8zaOts7RGDGjyHjyDFeKgrv9fr0wb5TCpcNuu5OlLU11CM26-5ESVg5gtt10Uj4ze3Rlz8DpcchMKR8CKhtGs4Ny_PlD7_4WgwixMqDThhTU?purpose=inline)

**ExecuTorch**

Cross-platform runtime, ktorý stojí za pozornosť aj pre PC, ale najmä pre Android. Má samostatné backendy a podporuje CPU fallback, keď niektoré operácie nevie vykonať akcelerátor.

[GitHub](https://github.com/pytorch/executorch?utm_source=chatgpt.com) · [Backends](https://docs.pytorch.org/executorch/stable/backends-section.html?utm_source=chatgpt.com)

Pre PC by som tiež použil ComfyUI ako referenčný systém pre image generation. Jeho inštalácia a dokumentácia pokrývajú NVIDIA, AMD, Intel a Apple Silicon, hoci konkrétne cesty sa líšia podľa OS a verzie. [GitHub](https://github.com/Comfy-Org/ComfyUI?utm_source=chatgpt.com) · [System requirements](https://docs.comfy.org/installation/system_requirements?utm_source=chatgpt.com).&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



## **3. Android: Snapdragon, MediaTek, Exynos, Google Tensor a ostatné**

Na Androide by som zvolil inú stratégiu než na PC: **CPU fallback musí fungovať na čo najväčšom počte zariadení, GPU akcelerácia má byť druhá vrstva a NPU tretia, špecializovaná vrstva**.

**Android backend priority**

1. **CPU – XNNPACK / ARM optimizations**

   Základná cesta pre ARM64. Musí existovať funkčný CPU režim pre každý model, ktorý ho podporuje.
2. **GPU – Vulkan / OpenCL**

   Využitie mobilnej GPU. Vulkan je zaujímavý naprieč výrobcami, ale dostupnosť Vulkan API ešte neznamená, že každý model a všetky jeho operácie budú fungovať.
3. **NPU / DSP – výrobca SoC**

   Qualcomm QNN, MediaTek NeuroPilot, Exynos a Google Tensor prostredníctvom podporovaných runtime a delegate riešení.
4. **Hybridné vykonávanie**

   Rozdelenie grafu medzi akcelerátor a CPU, iba ak je takýto fallback otestovaný a výkonovo aj pamäťovo dáva zmysel.

### **Mapa výrobcov a technológií**

| Výrobca / SoC         | GPU / akcelerátor              | Čo implementovať                      |
| --------------------- | ------------------------------ | ------------------------------------- |
| Qualcomm Snapdragon   | Adreno, Hexagon NPU/DSP        | Vulkan, OpenCL podľa zariadenia, QNN  |
| MediaTek Dimensity    | Mali alebo Immortalis GPU, APU | Vulkan, NeuroPilot / MediaTek backend |
| Samsung Exynos        | Xclipse alebo Mali, NPU        | Vulkan, podporovaný Exynos delegate   |
| Google Tensor / Pixel | Mali GPU, Google TPU/NPU       | Vulkan, LiteRT podporované NPU cesty  |
| ARM SoC               | Mali GPU, CPU                  | Vulkan, XNNPACK                       |
| IMG PowerVR           | PowerVR GPU                    | Vulkan, podľa ovládača a runtime      |
| Rockchip              | Mali GPU, NPU                  | Vulkan, prípadne Rockchip NPU runtime |
| Unisoc                | Mali alebo IMG GPU             | Vulkan, CPU fallback                  |

**Pozor:** toto nie je garancia, že každý uvedený výrobca má verejný SDK dostupný pre ľubovoľnú Android aplikáciu. Napríklad priamy prístup k NPU môže vyžadovať SDK, export modelu, konkrétny firmware a presne podporovanú generáciu SoC.

### **Najzaujímavejšie projekty pre Android**

[Pytorch Logo Png | Pytorch Logo Vector  - freepng](https://images.openai.com/static-rsc-4/7FZzaDAoZJ_Qon2dGPriaPNGwgU0LrvM8-z2lhsXHTvVkHVWOL2g-TgAtahf4f9ffuJm0jS0e9kfrP_v9Oh-m0e0FfM7GStEXj4z48TADwF5I-oEd8zH1KXl2H4nQ3MtGeqbvmRDYGbaAPoKzkOGl8seNCsv0bh0Rh5ex4kmHp8?purpose=inline)

**ExecuTorch – hlavný kandidát pre NPU integráciu**

Jeho Android dokumentácia uvádza XNNPACK, Vulkan, Qualcomm AI Engine, MediaTek a Samsung Exynos backendy. Podporuje aj CPU fallback pre nepodporované časti grafu. To je veľmi blízko tomu, čo potrebuješ.

[Android backends](https://docs.pytorch.org/executorch/stable/android-backends.html?utm_source=chatgpt.com) · [Android integration](https://docs.pytorch.org/executorch/stable/using-executorch-android.html?utm_source=chatgpt.com) · [Príklady](https://github.com/pytorch/executorch/tree/main/examples?utm_source=chatgpt.com)

[LiteRT - Qualcomm AI Hub](https://images.openai.com/static-rsc-4/kLZemeKuKzLNlxsIx-bYz0uN-g9RAYKfkA-rHbQKXHUFx9RgrifKQhkn1-NQ_cBaScrbGW5EQ8muHydWmNMHevM_5EG21cMtC9-Ul1-PSsCBEYRupR6_RhsAWVS-5eYh_aNEr9aFOCqEzGp3svhYFMHnFfzWB91SXm65W3uUF6Y?purpose=inline)

**LiteRT – Google AI Edge**

Dôležitý projekt pre Android aj desktop. Má CPU, GPU a NPU akceleráciu podľa platformy a podporovaného hardvéru. Google uvádza NPU cesty pre Qualcomm, MediaTek, Samsung Exynos a Google Tensor.

[LiteRT overview](https://developers.google.com/edge/litert/overview?utm_source=chatgpt.com) · [LiteRT documentation](https://ai.google.dev/edge/litert?utm_source=chatgpt.com) · [GitHub](https://github.com/google-ai-edge/LiteRT?utm_source=chatgpt.com)

[在本地部署 DeepSeek-R1 模型，包含电脑和手机，附带硬件和模型版本_人工智能_拥抱AGI-DeepSeek技术社区](https://images.openai.com/static-rsc-4/DU2ometdVSGqRkY81mZiodzXAnirHWuEQsH65nALcBZU5Q1GYjiX8A5-A3JklAxQ1v2-4x0ang6wo2EuITIEPFoTUCh0y0GvHmHbH7EKASkQaqJ_hzqMF-Yh2EbRLteF15f8TuxwZGiv2UrFsNM0VEczDaHWZtWuI7awckHwNok?purpose=inline)

**MNN**

Zaujímavý pre mobilné inference, vision a image generation. Určite by som ho zahrnul do testovania proti ExecuTorch a LiteRT, najmä na Android zariadeniach s rôznymi GPU.

[GitHub – MNN](https://github.com/alibaba/MNN?utm_source=chatgpt.com) · [Apps and examples](https://github.com/alibaba/MNN/tree/master/apps?utm_source=chatgpt.com)

[ncnn/examples/yolov8.cpp at master · Tencent/ncnn · GitHub](https://images.openai.com/static-rsc-4/rF_uWXTGe7_CiBwdpRPNrlxid0JMj16KiqexA4kDZqRYgFHPfD0nnwExkevhsj9yHW1i--63-rgMnRhqmtHiJgWqXy7fBeqt_u60x19la2zRHg3nXBP3Vezs_Ih08znFKZWQbY6Cd6WPuIp1v8mKPdMMrXRPGoKx45GRKtEg-WU?purpose=inline)

**ncnn**

Veľmi zaujímavý ľahký inference framework pre ARM a mobilné GPU. Má Vulkan backend a množstvo príkladov pre mobilné vision úlohy.

[GitHub](https://github.com/Tencent/ncnn?utm_source=chatgpt.com) · [Examples](https://github.com/Tencent/ncnn/tree/master/examples?utm_source=chatgpt.com)

[Navigating Open Source: Improving Windows Path Seperator Handling in Llama.cpp | by Aryan Tandon | Medium](https://images.openai.com/static-rsc-4/4WNn93mVg-xoINOtMjnF37cFEl541hkpgajEVn-V1QvsEf6UqoClLoqalEPb3XzTfO0YnyeAU8M_YsD_KniVrZKf2HqkhgRcEteH1pSfC7ZkI0YuZ9OR3S9OlfZSCNeVkLu-LQSYeKUEqPtvO_ieVZHC23GGwlxoiuSGgMx5p-s?purpose=inline)

**llama.cpp**

Pre Android LLM je to jeden z najdôležitejších kandidátov. Okrem CPU má OpenCL cestu zameranú predovšetkým na Qualcomm Adreno. Jeho dokumentácia uvádza konkrétne overené Snapdragon zariadenia – preto ho treba brať ako konkrétny príklad testovanej podpory, nie ako univerzálnu Android GPU podporu.

[OpenCL Android / Adreno](https://github.com/ggml-org/llama.cpp/blob/master/docs/backend/OPENCL.md?utm_source=chatgpt.com) · [GitHub](https://github.com/ggml-org/llama.cpp?utm_source=chatgpt.com)

ExecuTorch je obzvlášť zaujímavý tým, že jeho aktuálna dokumentácia má samostatné backendy pre MediaTek, Qualcomm, Vulkan, XNNPACK a Exynos. MediaTek implementácia však nie je univerzálna pre všetky Dimensity: dokumentácia uvádza ako cieľové zariadenia Dimensity 9300 a 9400 a vyžaduje NeuroPilot Express SDK. To je presne dôvod, prečo musíš evidovať podporu na úrovni konkrétneho SoC, runtime a verzie SDK, nie iba značky MediaTek.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://docs.pytorch.org\&sz=32)

ExecuTorch 1.5 documentation+3



## **4. Image generation a problém so sivými pásmi na MediaTeku**

Toto by som riešil ako samostatný projektový problém, nie ako drobnú chybu zobrazovania.

Image generation má viacero častí a zlyhanie ktorejkoľvek z nich môže vytvoriť chybný obrázok:

**Prompt**

**Tokenizer + Text Encoder**

**Denoiser / UNet / Transformer**

Iterácie, latent tensors, attention, scheduler

**VAE Decoder**

Latent → pixelový obraz

**Post-processing + Image Output**

Tensor → RGB/RGBA → bitmapa → UI

### **Čo môže spôsobovať sivé pásy**

Zatiaľ nevieme, v ktorej časti tvojho konkrétneho enginu je chyba. Možné príčiny:

1. **Nesprávny tensor layout:** engine očakáva NCHW, ale dostáva NHWC, prípadne nesprávne interpretuje strides.
2. **Chybný VAE decode:** nesprávna konfigurácia VAE, scale factor, dtype alebo nekompatibilné operácie.
3. **GPU/NPU kernel:** chybná implementácia operácie, ktorá na inom SoC funguje.
4. **Quantization:** nepodporovaný alebo nesprávne interpretovaný dátový typ, napríklad INT8, FP16 či špecifický quantized tensor.
5. **Buffer/synchronization:** nesprávna veľkosť výstupného bufferu, nesprávne zarovnanie alebo čítanie dát pred dokončením GPU operácie.
6. **CPU/GPU fallback:** časť modelu sa vykoná na inom backend-e, než s akým počíta následná časť pipeline.
7. **Image conversion:** chyba pri konverzii výstupu na bitmapu, channel order RGB/BGR, stride riadkov alebo normalizácia pixelov.

### **Ako by som to debugoval**

Na každom kroku ukladať diagnostické údaje a podľa možnosti aj medzivýstupy:

- Vstupný prompt a tokeny.
- Text embeddings – rozmery, dtype, min/max, NaN/Inf.
- Latent pred denoisingom a po vybraných iteráciách.
- Výstup denoisera a scheduler.
- Latent pred VAE decode.
- Výstup VAE pred konverziou na bitmapu.
- Finálny bitmap buffer vrátane rozmerov, pixel format a row stride.

Potom vykonať rovnaký test v troch režimoch:

- CPU-only – referenčný výsledok.
- GPU-only – izolácia GPU chyby.
- NPU alebo hybrid – izolácia NPU a fallback problémov.

**Kľúčové pravidlo:** keď CPU-only vytvorí správny obrázok, ale GPU/NPU nie, máš výrazne zúženú oblasť problému. Ak je chybný už výstup VAE, nemá zmysel opravovať UI. Ak je VAE správny a poškodený až bitmap buffer, problém je v post-processingu.

Pre každý podporovaný model vytvor *golden test*: fixný prompt, seed, model, rozlíšenie a očakávané vlastnosti výstupu. Nevyžaduj pixelovo identický výsledok naprieč rôznymi backendmi, ale kontroluj rozmery, rozsah hodnôt, NaN/Inf, farebné kanály, štruktúru a vizuálnu kvalitu.

## **5. Ako by mali vyzerať jednotlivé interné moduly**

Navrhol by som nasledujúcu štruktúru. Názvy sú pracovné, agent ich môže prispôsobiť existujúcemu repozitáru.

```
ai-platform/
│
├── core/
│   ├── device/
│   │   ├── device_profiler
│   │   ├── cpu_detector
│   │   ├── gpu_detector
│   │   ├── npu_detector
│   │   ├── memory_profiler
│   │   └── driver_detector
│   │
│   ├── models/
│   │   ├── model_registry
│   │   ├── model_manifest
│   │   ├── model_formats
│   │   ├── model_downloader
│   │   └── model_validator
│   │
│   ├── compatibility/
│   │   ├── compatibility_engine
│   │   ├── backend_capabilities
│   │   ├── operator_compatibility
│   │   ├── resource_budget
│   │   └── execution_profiles
│   │
│   ├── scheduler/
│   │   ├── runtime_selector
│   │   ├── execution_scheduler
│   │   ├── resource_reservation
│   │   └── fallback_manager
│   │
│   ├── monitoring/
│   │   ├── memory_monitor
│   │   ├── gpu_monitor
│   │   ├── thermal_monitor
│   │   ├── inference_monitor
│   │   └── benchmark_engine
│   │
│   ├── recovery/
│   │   ├── error_classifier
│   │   ├── safe_shutdown
│   │   ├── state_recovery
│   │   └── crash_reporter
│   │
│   └── api/
│       ├── runtime_interface
│       ├── model_interface
│       └── device_interface
│
├── runtimes/
│   ├── pc/
│   │   ├── llama_cpp/
│   │   ├── mlx/
│   │   ├── onnxruntime/
│   │   ├── openvino/
│   │   ├── pytorch/
│   │   └── comfyui/
│   │
│   └── android/
│       ├── executorch/
│       ├── litert/
│       ├── llama_cpp/
│       ├── mnn/
│       ├── ncnn/
│       └── vendor/
│           ├── qualcomm/
│           ├── mediatek/
│           ├── samsung/
│           └── google_tensor/
│
├── tasks/
│   ├── llm/
│   ├── vlm/
│   ├── image_generation/
│   ├── image_editing/
│   ├── ocr/
│   ├── embeddings/
│   ├── audio/
│   └── video/
│
├── apps/
│   ├── pc_host_service/
│   ├── pc_webui/
│   └── android_app/
│
└── tests/
    ├── device_detection/
    ├── backend_compatibility/
    ├── model_compatibility/
    ├── image_generation/
    ├── memory_safety/
    ├── cross_platform/
    └── regression/
```

### **Zásadné rozhranie medzi Core a runtime**

Každý engine musí implementovať rovnaký kontrakt. Core potom nemusí vedieť, či práve používa llama.cpp, ExecuTorch alebo MNN.

Príklad konceptu:

```
interface InferenceRuntime {
    id: string;
    version: string;

    detectCapabilities(): Promise<RuntimeCapabilities>;

    getSupportedModels(): Promise<ModelCapability[]>;

    evaluate(
        model: ModelManifest,
        device: DeviceProfile
    ): Promise<CompatibilityResult>;

    load(
        model: ModelManifest,
        profile: ExecutionProfile
    ): Promise<LoadResult>;

    execute(
        request: InferenceRequest
    ): Promise<InferenceResult>;

    getMetrics(): Promise<RuntimeMetrics>;

    unload(): Promise<void>;
}
```

Dôležité je, aby každý runtime vedel oznámiť:

- Aké modelové formáty podporuje.
- Aké operácie podporuje a na ktorom zariadení.
- Či používa CPU, GPU alebo NPU.
- Či je možné použiť hybridný režim.
- Aké sú požiadavky na RAM a VRAM.
- Aké sú limity kontextu, rozlíšenia a batch size.
- Či bola kombinácia skutočne otestovaná.

Ak runtime niečo nevie, nesmie predstierať, že to podporuje.

## **6. Dôležitý rozdiel medzi WebUI a natívnym PC engine**

Pre PC by som nepostavil celý inference systém priamo v prehliadači.

WebUI bude iba ovládacie rozhranie. Skutočnú prácu vykoná lokálna služba:

**PC WebUI**

Browser · model catalogue · settings · monitoring

**Local Host Service**

HTTP API · WebSocket · authentication · job management

**Native Runtime Manager**

CUDA · ROCm · Vulkan · Metal · MLX · OpenVINO · CPU

Host service by mal byť samostatný proces, ktorý sa spúšťa s aplikáciou. WebUI sa k nemu pripája cez localhost. To umožní používať rovnakú aplikáciu na Windows, Linux aj macOS, aj keď natívne runtime knižnice budú rozdielne.

Na Android by som zachoval natívnu aplikáciu v Kotlin/Java s JNI/NDK tam, kde treba C/C++ runtime. Nepokúšal by som sa nasilu zdieľať PC runtime binárky s Androidom.

## **7. Model manifest a kompatibilita**

Jeden model môže mať viacero variantov a každý variant môže mať rôzne požiadavky podľa runtime.

Príklad štruktúry:

```
{
  "model_id": "example-image-model",
  "task": "image_generation",
  "formats": ["safetensors", "onnx"],
  "components": [
    "text_encoder",
    "denoiser",
    "vae"
  ],
  "profiles": [
    {
      "profile_id": "android-cpu",
      "runtime": "mnn",
      "backend": "cpu",
      "precision": "fp16",
      "resolution": [512, 512],
      "memory": {
        "ram_peak_mb": null,
        "vram_peak_mb": 0
      },
      "tested": false
    },
    {
      "profile_id": "android-vulkan",
      "runtime": "mnn",
      "backend": "vulkan",
      "precision": "fp16",
      "resolution": [512, 512],
      "memory": {
        "ram_peak_mb": null,
        "vram_peak_mb": null
      },
      "tested": false
    }
  ]
}
```

Hodnoty `null` znamenajú, že požiadavky zatiaľ nie sú známe. Nie je to nula a engine nesmie automaticky predpokladať, že model je bezpečný.

Pre reálny systém doplň:

- Verziu modelu a hash súborov.
- Verziu runtime a backendu.
- Podporované operácie a ich dátové typy.
- Požiadavky na jednotlivé komponenty modelu.
- Maximálny kontext a rozlíšenie.
- Namerné peak RAM/VRAM.
- Confidence a zdroj odhadu.
- Zoznam otestovaných zariadení a ovládačov.
- Známe chyby a obmedzenia.

**Model compatibility musí byť kombináciou model + variant + runtime + backend + zariadenie + konfigurácia.**

Napríklad:

- Qwen 4B Q4 cez CPU: SAFE.
- Qwen 4B Q4 cez Vulkan: SAFE_REDUCED.
- Qwen 4B Q4 cez nepodporovaný NPU: UNSUPPORTED_BACKEND.
- Image model cez MediaTek NPU bez overeného exportu: UNKNOWN_REQUIREMENTS.

## **8. Reverse engineering a referenčné aplikácie**

Určite by som využil aj existujúce aplikácie. Nemusíš reverzne analyzovať celý runtime, keď už existuje open-source implementácia.

| Projekt                                                                                       | Čo skúmať                                         |
| --------------------------------------------------------------------------------------------- | ------------------------------------------------- |
| [llama.cpp](https://github.com/ggml-org/llama.cpp?utm_source=chatgpt.com)                     | GGUF, GPU offload, Vulkan, OpenCL, pamäť, Android |
| [ExecuTorch](https://github.com/pytorch/executorch?utm_source=chatgpt.com)                    | Android NPU, backendy, operátory, fallback        |
| [LiteRT](https://github.com/google-ai-edge/LiteRT?utm_source=chatgpt.com)                     | GPU/NPU delegáty, mobilný inference               |
| [MNN](https://github.com/alibaba/MNN?utm_source=chatgpt.com)                                  | mobilné vision a diffusion                        |
| [ncnn](https://github.com/Tencent/ncnn?utm_source=chatgpt.com)                                | Vulkan na mobiloch, ARM optimalizácia             |
| [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp?utm_source=chatgpt.com) | diffusion pipeline, VAE, GGUF, Vulkan, Metal      |
| [ComfyUI](https://github.com/Comfy-Org/ComfyUI?utm_source=chatgpt.com)                        | image pipeline, model loading, VRAM management    |
| [MLX](https://github.com/ml-explore/mlx?utm_source=chatgpt.com)                               | Apple Silicon                                     |
| [ONNX Runtime](https://github.com/microsoft/onnxruntime?utm_source=chatgpt.com)               | Execution Providers a modelové grafy              |

### **Android aplikácie na porovnanie**

- [Google AI Edge Gallery](https://github.com/google-ai-edge/gallery?utm_source=chatgpt.com) – referenčná aplikácia na on-device AI.
- [llama.cpp examples](https://github.com/ggml-org/llama.cpp/tree/master/examples?utm_source=chatgpt.com) – mobilné a desktopové príklady.
- [ExecuTorch demo apps](https://github.com/pytorch/executorch/tree/main/examples/demo-apps?utm_source=chatgpt.com) – Android demo implementácie.
- [MNN apps](https://github.com/alibaba/MNN/tree/master/apps?utm_source=chatgpt.com) – mobilné aplikácie a príklady.

### **Diagnostika a reverse engineering**

Odporúčam:

- Android Studio Profiler – RAM, CPU, GPU a systémové správanie.
- Android GPU Inspector – GPU profiling a Vulkan.
- Perfetto – trace systému, procesov a GPU.
- `adb shell dumpsys meminfo` – pamäť procesu.
- `adb shell dumpsys thermalservice` – thermal status.
- `adb shell getprop` – informácie o zariadení a systéme.
- `vulkaninfo` – Vulkan zariadenia, extensions a capabilities, ak je dostupné.
- `clinfo` – OpenCL platformy a zariadenia, ak je dostupné.
- RenderDoc – grafická diagnostika tam, kde je podporovaná.

Pri reverznej analýze sa sústreď na verejné API, logy, diagnostiku, správanie a merateľné výsledky. Nepotrebujete obchádzať proprietárne ochrany alebo distribuovať cudzie SDK bez licencie.

# **9. Plán implementácie pre agenta**

Toto je podľa mňa najdôležitejšia časť: agent by nemal začať tým, že prepíše všetky enginy naraz. Najprv musí zmapovať existujúci systém a zistiť, čo už funguje.

Nižšie je zadanie, ktoré môžeš poslať agentovi ako samostatný technický dokument.

# Engineering Specification: Cross-Platform AI Runtime & Device Compatibility Architecture

## 1. Project Goal

Refactor and redesign the existing AI model execution architecture into a modular, cross-platform inference platform.

The platform must support:

### Desktop

- Windows
- Linux
- macOS
- Apple Silicon
- Intel CPUs and GPUs
- AMD CPUs and GPUs
- NVIDIA GPUs

### Android

- Qualcomm Snapdragon / Adreno / Hexagon
- MediaTek Dimensity / Mali / Immortalis / APU
- Samsung Exynos / Xclipse / Mali / NPU
- Google Tensor / Pixel
- ARM CPU and GPU platforms
- IMG PowerVR
- Rockchip
- Unisoc
- Other compatible Android SoCs

The main objective is reliable inference and system stability, not simply maximum benchmark performance.

The platform must detect actual hardware capabilities, select a compatible runtime, estimate memory requirements, test execution, monitor resource consumption and recover safely from failures.

Do not assume that a GPU or NPU is supported merely because it exists in the device.

## 2. First Task: Audit Existing Repository

Before changing code:

1. Inspect the entire existing project structure.
2. Identify all current inference engines and their dependencies.
3. Map model loading, downloading, execution and output processing.
4. Identify duplicated functionality and platform-specific assumptions.
5. Inspect current compatibility checks and memory estimation.
6. Inspect image generation pipelines, including VAE decoding and image conversion.
7. Identify existing Android and PC implementations.
8. Inspect current tests, benchmarks, logging and crash handling.
9. Identify engines that are broken, incomplete, obsolete or incorrectly integrated.
10. Produce an architecture audit with:

- Current architecture
- Existing capabilities
- Known problems
- Missing capabilities
- Recommended replacements
- Migration risks
- Implementation priorities

Do not rewrite working functionality without understanding its purpose.

Preserve existing features unless there is a documented reason to remove them.

## 3. Target Architecture

Create the following logical modules:

### Unified Core

- Device Profiler
- Model Registry
- Model Manifest System
- Runtime Registry
- Compatibility Engine
- Operator Compatibility Engine
- Resource Budget Engine
- Execution Profile Manager
- Runtime Scheduler
- Resource Reservation Manager
- Runtime Monitor
- Benchmark Engine
- Error Classifier
- Safe Recovery Manager
- Telemetry and Diagnostics

### Runtime Adapters

Desktop:

- llama.cpp
- MLX / MLX-LM
- ONNX Runtime
- OpenVINO
- PyTorch
- ComfyUI or another suitable diffusion runtime

Android:

- ExecuTorch
- LiteRT
- llama.cpp
- MNN
- ncnn
- Vendor-specific NPU integrations

Vendor integrations:

- Qualcomm QNN
- MediaTek NeuroPilot
- Samsung Exynos
- Google Tensor supported runtime paths

Do not implement every runtime immediately. First define the common interface and integrate the most useful runtimes incrementally.

## 4. Runtime Interface

Every runtime adapter must expose a consistent interface:

- Detect available capabilities
- Report supported model formats
- Report supported operations and data types
- Evaluate model compatibility
- Estimate resource requirements
- Load and unload models
- Execute inference
- Report RAM, VRAM and accelerator memory usage where available
- Report temperature and performance metrics where available
- Report errors and fallback operations
- Support cancellation and safe shutdown

Runtime adapters must not silently claim hardware acceleration when execution actually falls back to CPU.

## 5. Device Detection

### Desktop

Detect:

- Operating system and version
- CPU model, architecture and instruction sets
- Total and available RAM
- Every installed GPU
- Dedicated VRAM and shared GPU memory separately
- GPU driver and runtime versions
- CUDA, ROCm, Vulkan, Metal, SYCL, OpenVINO and DirectML availability where applicable
- NPU availability
- Available storage
- Runtime dependencies

### Android

Detect:

- Android version and API level
- SoC manufacturer and model
- CPU architecture and cores
- GPU vendor, renderer and supported graphics APIs
- Vulkan capabilities and extensions
- OpenCL availability where exposed
- NPU/DSP availability through supported APIs
- Total RAM and available RAM
- Application memory class
- Storage availability
- Thermal status
- Runtime and SDK availability

Do not infer NPU support solely from SoC branding.

Use Android system APIs and public vendor SDKs. Handle unavailable information explicitly.

## 6. Model Compatibility

Compatibility must be evaluated using:

Model + Variant + Quantization + Runtime + Backend + Device + Configuration.

Possible statuses:

- SAFE
- SAFE_REDUCED
- TOO_SMALL_OR_INEFFICIENT
- UNSUPPORTED_BACKEND
- UNSUPPORTED_OPERATORS
- UNKNOWN_REQUIREMENTS
- UNSAFE_MEMORY
- INSUFFICIENT_DISK
- TEMPORARILY_BLOCKED
- UNSTABLE

Separate model download size from peak inference memory.

Memory calculations must include:

- Weights
- Runtime overhead
- Context/KV cache
- Intermediate tensors
- Workspace
- Buffers
- VAE and text encoder for diffusion
- Vision and audio buffers where applicable

Unknown requirements must not automatically be interpreted as safe.

## 7. Android Backend Strategy

Implement a reliable fallback hierarchy:

1. CPU / XNNPACK
2. Vulkan GPU
3. Qualcomm QNN
4. MediaTek NeuroPilot
5. Samsung Exynos supported backend
6. Google Tensor supported backend
7. Other vendor-specific accelerators

This is a discovery and evaluation order, not a universal performance ranking.

Backend selection must depend on actual device capabilities and model operator support.

For MediaTek specifically:

- Investigate ExecuTorch MediaTek backend.
- Inspect NeuroPilot Express SDK requirements.
- Determine supported Dimensity generations.
- Verify export, quantization and operator limitations.
- Do not claim universal support for all MediaTek devices.
- Provide CPU fallback where supported.

## 8. Desktop Backend Strategy

Implement platform-specific adapters:

- NVIDIA: CUDA and TensorRT
- AMD: ROCm/HIP and Vulkan
- Intel: OpenVINO, SYCL and Vulkan
- Apple Silicon: MLX, Metal and Core ML
- CPU: suitable portable runtime

Support Windows, Linux and macOS independently.

Do not assume that a backend supported on Linux is automatically supported on Windows or macOS.

## 9. Image Generation Reliability

Treat image generation as a complete pipeline:

1. Tokenizer
2. Text encoder
3. Latent initialization
4. Denoiser / UNet / Transformer
5. Scheduler
6. VAE decoder
7. Image normalization
8. Tensor-to-image conversion
9. Output validation

Investigate the existing Android MediaTek issue where generated images contain grey stripes instead of correct image output.

Test:

- CPU-only
- GPU-only
- NPU-only where supported
- Hybrid execution

Log intermediate tensor dimensions, dtype, strides, value ranges, NaN/Inf counts and output buffer dimensions.

Investigate:

- NCHW/NHWC mismatch
- Tensor stride handling
- RGB/BGR channel order
- FP16 and quantization errors
- VAE configuration
- Unsupported operators
- Incorrect CPU/GPU fallback
- Buffer alignment
- GPU synchronization
- Image row stride and bitmap conversion

Create golden regression tests using fixed prompts, seeds, models and resolutions.

Validate image outputs before displaying them.

## 10. PC Application Architecture

The browser-based WebUI must not directly own hardware inference.

Create a native local host service responsible for:

- Runtime management
- Device discovery
- Model loading
- Inference execution
- Resource monitoring
- Job scheduling
- Logging and recovery

Expose a local API and WebSocket interface to the WebUI.

Implement appropriate local authentication and origin restrictions.

Build separate native packages for Windows, Linux and macOS.

## 11. Android Application Architecture

Use native Android application integration.

Use Kotlin/Java for application management and JNI/NDK where native runtimes are required.

Implement:

- Runtime manager
- Device profiler
- Model manager
- Resource manager
- Thermal monitoring
- Memory pressure handling
- Inference lifecycle
- Safe cancellation
- State recovery

Handle Android low-memory callbacks and application lifecycle events.

Do not assume the OS will allow the application to use all available RAM.

## 12. Safety and Resource Management

Before loading a model:

- Re-evaluate available resources.
- Reserve a conservative memory budget.
- Check current thermal status.
- Verify model and runtime compatibility.

During execution:

- Monitor memory usage.
- Monitor thermal conditions.
- Detect allocation failures.
- Cancel or downgrade execution before critical resource exhaustion.

After failure:

- Release buffers and runtime resources.
- Preserve user input and settings.
- Restore application state.
- Mark unstable profiles.
- Do not automatically retry the same failing configuration.

Do not allow multiple heavy inference tasks to compete for memory by default.

## 13. Testing Requirements

Build a cross-platform test matrix.

Desktop:

- NVIDIA Windows
- NVIDIA Linux
- AMD Windows/Linux
- Intel GPU Windows/Linux
- Apple Silicon macOS
- Intel macOS where relevant
- CPU-only systems

Android:

- Snapdragon
- MediaTek
- Exynos
- Google Tensor
- ARM CPU-only fallback
- Different Android RAM classes

Test each runtime using:

- Model loading
- Short inference
- Long inference
- Memory peak
- Thermal stability
- Output correctness
- Cancellation
- Recovery
- Repeated execution
- Backend fallback

Distinguish:

- Detected
- Theoretically supported
- Successfully initialized
- Successfully executed
- Fully validated

Only fully validated combinations should be presented as confirmed support.

## 14. Reference Projects

Study and compare:

- [https://github.com/ggml-org/llama.cpp](https://github.com/ggml-org/llama.cpp)
- [https://github.com/pytorch/executorch](https://github.com/pytorch/executorch)
- [https://github.com/google-ai-edge/LiteRT](https://github.com/google-ai-edge/LiteRT)
- [https://github.com/alibaba/MNN](https://github.com/alibaba/MNN)
- [https://github.com/Tencent/ncnn](https://github.com/Tencent/ncnn)
- [https://github.com/leejet/stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp)
- [https://github.com/Comfy-Org/ComfyUI](https://github.com/Comfy-Org/ComfyUI)
- [https://github.com/ml-explore/mlx](https://github.com/ml-explore/mlx)
- [https://github.com/microsoft/onnxruntime](https://github.com/microsoft/onnxruntime)
- [https://github.com/google-ai-edge/gallery](https://github.com/google-ai-edge/gallery)

Use their public APIs, examples, benchmarks and architecture as references.

Do not copy third-party code or SDKs without checking licensing requirements.

## 15. Implementation Phases

Phase 1: Repository audit and architecture documentation.

Phase 2: Common runtime interface and device capability schema.

Phase 3: Device detection for desktop and Android.

Phase 4: Unified model manifest and compatibility engine.

Phase 5: Resource budget and reservation system.

Phase 6: Reliable CPU inference baseline.

Phase 7: Desktop GPU integrations.

Phase 8: Android Vulkan and vendor-specific backends.

Phase 9: Image generation pipeline refactoring and MediaTek bug investigation.

Phase 10: Monitoring, recovery and benchmark system.

Phase 11: Cross-platform regression testing.

Phase 12: UI integration, documentation and release packaging.

## 16. Delivery Requirements

For each phase:

- Explain the implementation.
- Identify modified and new files.
- Document dependencies and licenses.
- Provide test results.
- Document supported and unsupported devices.
- Report remaining limitations.
- Do not fabricate benchmark results.
- Do not claim support without actual testing.

Work incrementally in separate commits or pull requests.

The final result must be modular, maintainable, testable and extensible to new hardware vendors and runtime engines.

**Priority: reliability, correct output and safe execution first; performance optimization second.**

## **10. Zdroje, ktoré by som dal agentovi ako povinné čítanie**

Najdôležitejšie sú tieto oficiálne dokumentácie:

| Zdroj                                                                                                                               | Prečo je dôležitý             |
| ----------------------------------------------------------------------------------------------------------------------------------- | ----------------------------- |
| [ExecuTorch backends](https://docs.pytorch.org/executorch/stable/backends-section.html?utm_source=chatgpt.com)                      | Architektúra backendov        |
| [MediaTek backend](https://docs.pytorch.org/executorch/stable/android-mediatek.html?utm_source=chatgpt.com)                         | Konkrétne MediaTek požiadavky |
| [Android backends](https://docs.pytorch.org/executorch/stable/android-backends.html?utm_source=chatgpt.com)                         | Android CPU/GPU/NPU           |
| [LiteRT](https://developers.google.com/edge/litert/overview?utm_source=chatgpt.com)                                                 | Cross-platform inference      |
| [ONNX Execution Providers](https://onnxruntime.ai/docs/execution-providers/?utm_source=chatgpt.com)                                 | Hardvérové backendy           |
| [Android memory management](https://developer.android.com/topic/performance/memory?utm_source=chatgpt.com)                          | Pamäťové limity               |
| [ActivityManager.MemoryInfo](https://developer.android.com/reference/android/app/ActivityManager.MemoryInfo?utm_source=chatgpt.com) | Dostupná RAM                  |
| [Android power and thermal](https://developer.android.com/topic/performance/power/power-hardware?utm_source=chatgpt.com)            | Energetika a teploty          |
| [stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp?utm_source=chatgpt.com)                                       | Cross-platform diffusion      |
| [llama.cpp OpenCL](https://github.com/ggml-org/llama.cpp/blob/master/docs/backend/OPENCL.md?utm_source=chatgpt.com)                 | Android Adreno GPU            |

Android memory API a systémový memory management sú dôležité najmä preto, že dostupná RAM nie je totožná s pamäťou, ktorú môže aplikácia bezpečne obsadiť.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

Android Developers+3



## **11. Moje odporúčanie: čo implementovať ako prvé**



Najvyššia priorita

**Spoločný Runtime Registry + Device Profiler + Compatibility Engine.**



Bez toho budeš stále riešiť jednotlivé modely a zariadenia izolovane.

Potom by som šiel týmto poradím:

1. **llama.cpp + ExecuTorch + LiteRT** – základné runtime pokrytie.
2. **Vulkan + CPU fallback** – čo najširšie pokrytie GPU a zariadení.
3. **MLX + CUDA + ROCm + OpenVINO** – PC optimalizácia.
4. **MediaTek / Qualcomm / Exynos / Tensor NPU** – špecializované integrácie.
5. **MNN / ncnn / stable-diffusion.cpp** – samostatné porovnanie pre image generation a vision.
6. **Image pipeline debugging** – vyriešiť sivé pásy a vytvoriť automatické testy kvality výstupov.

**Jedna dôležitá vec:** neodporúčam nútiť každý model do jedného univerzálneho formátu. GGUF je výborný pre určitú časť LLM ekosystému, ONNX pre iné modely, ExecuTorch `.pte` pre exportované modely a niektoré image modely potrebujú vlastné komponenty a pipeline. Tvoj systém má zjednocovať ich správu a spúšťanie, nie zjednocovať ich za cenu straty kompatibility.

Začal by som auditom existujúceho repozitára a až následne rozhodnutím, ktoré enginy zachovať, nahradiť alebo doplniť. Takto sa vyhneš tomu, že agent prepíše fungujúcu časť systému a vytvorí ďalší súbor nekompatibilných implementácií.
Ideálne všetky veci by boli optionable vrátane engines, aby zbytočne download appka nemala hneď 5gb. Pc aj Android. Jednoduchá inštalácia tiež. Moja appka sa volá lenswright môžeš ju nájsť na githube, ešte nejaké nápady? Kus kódu, implementácie, zlepšenia, tools ďalšie a podobne?
Pripravím to ako samostatnú technickú dokumentáciu `LENSWRIGHT-ENGINEERING-GUIDE.md`, ktorú môžeš pridať priamo do repozitára. Nebude to iba zopakovanie architektúry: zahrniem návrh modulov, inštaláciu voliteľných enginov, PC a Android implementáciu, manifesty, API, ukážkový kód, testovanie, diagnostiku, bezpečnosť, zdroje a postup migrácie existujúceho Lenswright.

Budem sa držať jednej zásady: **malý Core, voliteľné runtime balíky, samostatné modely a overená kompatibilita konkrétnej kombinácie zariadenie–runtime–model**. Cieľom nie je mať čo najviac backendov, ale umožniť ich pridávať bez nafukovania základnej aplikácie a bez toho, aby zlyhanie jedného enginu položilo celý systém.

Narazil som na dočasný limit funkcie **Data Analysis**. Vytvorenie samostatného súboru `.md` preto teraz nebolo dokončené. Podľa dostupného hlásenia by mala byť funkcia opäť dostupná približne o 23 hodín a 11 minút, nie je to však garantovaný čas.

Aby si nemusel čakať, môžem ti dokumentáciu poskytnúť priamo tu v editovateľnom dokumente. Nižšie je technická špecifikácia, ktorú môžeš skopírovať do `docs/LENSWRIGHT-ENGINEERING-GUIDE.md`.

**Dôležité aktualizácie z oficiálnej dokumentácie:**

- ExecuTorch má Android backendy pre XNNPACK, Vulkan, Qualcomm, MediaTek a v aktuálnej dokumentácii aj Exynos.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://docs.pytorch.org\&sz=32)

  ExecuTorch 1.5 documentation+1

- NNAPI je deprecated od Android 15.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

  developer.android.com

- ONNX Runtime odporúča pre nový Windows vývoj WinML namiesto DirectML; AMD ROCm provider je v jeho prehľade označený ako deprecated.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://onnxruntime.ai\&sz=32)

  onnxruntime+1

- Android Play Feature Delivery umožňuje doručovať voliteľné moduly až na požiadanie.&#x20;

  [image](https://www.google.com/s2/favicons?domain=https://developer.android.com\&sz=32)

  developer.android.com



# Lenswright — Engineering Guide

## Cross-platform AI Runtime, Optional Engines & Device Compatibility

**Repository:** [https://github.com/DracieVajko/lenswright-android](https://github.com/DracieVajko/lenswright-android)

**Document purpose:** Target architecture, implementation guidance, code examples, tooling and migration strategy.

**Primary objective:** Build a lightweight, modular local AI application for Windows, Linux, macOS and Android. All non-essential runtimes, accelerator backends, task engines and model assets should be optional.

---

# 1. Architectural principles

Lenswright must not be a monolithic application containing every AI framework.

Separate the application into six layers:

| Layer         | Responsibility                                                   |
| ------------- | ---------------------------------------------------------------- |
| Core          | UI, API, model catalogue, scheduler, device detection            |
| Runtime       | ONNX Runtime, llama.cpp, ExecuTorch, LiteRT, MLX, MNN, NCNN      |
| Accelerator   | CUDA, ROCm, Vulkan, Metal, Core ML, OpenVINO, QNN, NeuroPilot    |
| Task Engine   | LLM, VLM, diffusion, OCR, audio, embeddings, video               |
| Model Package | Weights, tokenizer, VAE, encoders, adapters, configuration       |
| Extensions    | External services, workflows, integrations and community modules |

The Core must not import every ML framework during startup.

The user must be able to install only the functionality they need.

## 1.1 Main design rules

1. Runtime packages are independent of model packages.
2. Multiple models can share one installed runtime.
3. Runtime versions and dependencies must be pinned.
4. Heavy engines should not share one uncontrolled Python environment.
5. Native engine failures must not crash the main application.
6. Hardware detection is not proof of backend support.
7. Model file size is not peak inference memory.
8. Unknown memory requirements must not be treated as safe.
9. Every backend must pass a real inference test before being advertised as validated.
10. Preserve existing Lenswright APIs and features during migration.

---

# 2. Target architecture

```
PC WebUI                    Android Native UI
    │                              │
    ▼                              ▼
PC Host Service              Android Core
    │                              │
    └──────────────┬───────────────┘
                   │
              Shared Contracts
                   │
    ┌──────────────▼───────────────┐
    │        LENSWRIGHT CORE       │
    │                              │
    │ Model Manager                │
    │ Runtime Manager              │
    │ Device Profiler              │
    │ Compatibility Engine        │
    │ Resource Guardian            │
    │ Job Scheduler                │
    │ Diagnostics                  │
    │ Package Manager              │
    └──────────────┬───────────────┘
                   │
              Runtime Adapters
                   │
     ┌─────────────┼───────────────┐
     │             │               │
   ONNX         llama.cpp       ExecuTorch
   MLX          PyTorch         LiteRT
   MNN          NCNN            OpenVINO
     │             │               │
     └─────────────┼───────────────┘
                   │
             Hardware Backends
                   │
     CPU / GPU / NPU / DSP / Metal
     CUDA / ROCm / Vulkan / QNN
```

## 2.1 Shared Core versus platform-specific implementations

Share:

- Runtime manifest schemas.
- Model manifest schemas.
- Compatibility statuses.
- Device capability data structures.
- Resource budget policy.
- API contracts.
- Benchmark result format.

Keep platform-specific:

- PC hardware detection.
- Android hardware detection.
- PC package installation.
- Android module delivery.
- PC worker processes.
- Android JNI/native runtime loading.

Do not attempt to force PC and Android into one identical implementation.

---

# 3. Optional installation architecture

## 3.1 Installation profiles

### Base installation

Only:

- Lenswright Core.
- UI.
- API.
- Device discovery.
- Runtime Manager.
- Model Manager.
- Compatibility Engine.
- Job Scheduler.
- Small CPU baseline if its footprint is justified.

No mandatory:

- PyTorch.
- Diffusers.
- CUDA libraries.
- MLX.
- QNN.
- NeuroPilot SDK.
- Large native engines.
- Model weights.

### Optional packages

| Package            | Example                      |
| ------------------ | ---------------------------- |
| Runtime            | ONNX Runtime CPU             |
| Accelerator        | ONNX CUDA backend            |
| Task Engine        | Image generation             |
| Native engine      | NCNN                         |
| Vendor integration | Qualcomm QNN                 |
| Model              | Qwen, Stable Diffusion       |
| Model component    | VAE, tokenizer, text encoder |
| Extension          | OCR workflow node            |

## 3.2 Package manager functionality

Implement:

- Runtime catalogue.
- Dependency resolution.
- OS and architecture validation.
- Device compatibility checks.
- Download size reporting.
- Installed size reporting.
- Download cancellation.
- Resume downloads.
- SHA-256 verification.
- Signature verification.
- Staged installation.
- Atomic activation.
- Version pinning.
- Rollback.
- Uninstall.
- Shared dependency tracking.
- License metadata.
- Update notifications.

### Installation lifecycle

```
User selects engine
       ↓
Resolve dependencies
       ↓
Check device and OS
       ↓
Check free disk space
       ↓
Show download size
       ↓
Download to staging
       ↓
Verify signature and hash
       ↓
Install into versioned directory
       ↓
Run smoke test
       ↓
Activate engine
       ↓
Update package inventory
```

If installation fails, preserve the previous working runtime.

## 3.3 PC package isolation

Use separate environments for heavy runtime groups.

Suggested structure:

```
LenswrightData/
├── core/
├── environments/
│   ├── onnx-cpu/
│   ├── onnx-cuda/
│   ├── torch-diffusers/
│   ├── audio/
│   └── vision/
├── packages/
│   ├── runtimes/
│   ├── accelerators/
│   └── extensions/
├── models/
│   ├── blobs/
│   ├── manifests/
│   └── refs/
├── cache/
├── logs/
├── reports/
└── staging/
```

The Core must not import Torch or Diffusers just to start the API.

Use `uv` or an equivalent environment manager. Keep a separate lockfile per runtime environment.

## 3.4 Android package isolation

Investigate:

- Android App Bundle.
- Play Feature Delivery.
- ABI splits.
- Optional native feature modules.
- Separate model downloads.

Suggested base application:

- Kotlin Core.
- Device detection.
- Runtime catalogue.
- CPU fallback.
- Model Manager.

Optional modules:

- ExecuTorch.
- LiteRT.
- NCNN.
- MNN.
- llama.cpp.
- Vendor-specific integrations.

For Google Play distribution, use supported feature delivery mechanisms. Do not design an unrestricted system that downloads arbitrary native executable code. Sideload distribution can have a separate signed-package workflow.

---

# 4. Runtime manifest

Each runtime must have a machine-readable manifest.

Example:

```
{
  "schema_version": "1.0",
  "runtime_id": "onnx-cuda",
  "version": "PINNED_VERSION",
  "type": "runtime",
  "optional": true,
  "platforms": ["windows", "linux"],
  "architectures": ["x86_64"],
  "accelerators": ["nvidia_cuda"],
  "formats": ["onnx"],
  "dependencies": [],
  "conflicts": ["onnx-directml"],
  "artifact": {
    "url": "TRUSTED_RELEASE_URL",
    "sha256": "RELEASE_HASH",
    "signature": "RELEASE_SIGNATURE",
    "size_bytes": 0
  },
  "install": {
    "requires_admin": false,
    "requires_restart": true
  },
  "license": {
    "spdx": "VERIFIED_LICENSE"
  }
}
```

This is a schema example, not a working package manifest.

Never allow untrusted manifests to execute arbitrary shell commands.

Validate:

- Manifest schema.
- Download URL.
- Hash and signature.
- Platform and ABI.
- Dependency cycles.
- Conflicts.
- Archive paths.
- File sizes.
- License information.

---

# 5. Runtime adapter interface

Every runtime should implement a common interface.

Python:

```
from typing import Protocol, Any

class RuntimeAdapter(Protocol):

    @property
    def runtime_id(self) -> str:
        ...

    async def detect(self) -> dict[str, Any]:
        ...

    async def evaluate(
        self,
        model: dict,
        device: dict,
        profile: dict
    ) -> dict:
        ...

    async def load(
        self,
        model_path: str,
        profile: dict
    ) -> None:
        ...

    async def execute(
        self,
        request: dict
    ) -> dict:
        ...

    async def metrics(self) -> dict:
        ...

    async def cancel(self, job_id: str) -> None:
        ...

    async def unload(self) -> None:
        ...
```

Important:

- Detection must not load a model.
- Compatibility evaluation must not change system state.
- Load must support cancellation and timeout.
- Execution must return structured errors.
- Metrics must distinguish unavailable values from zero.
- Actual backend execution must be verified.

## 5.1 Runtime support levels

```
DETECTED
    ↓
API_AVAILABLE
    ↓
RUNTIME_INSTALLED
    ↓
INITIALIZED
    ↓
EXECUTED
    ↓
VALIDATED
```

Only `VALIDATED` should count as confirmed support.

A detected GPU does not prove that the selected model can use it.

---

# 6. Hardware support strategy

## 6.1 Windows

| Hardware | Candidate backends            |
| -------- | ----------------------------- |
| NVIDIA   | CUDA, TensorRT                |
| AMD      | WinML, Vulkan where supported |
| Intel    | OpenVINO, WinML, Vulkan       |
| CPU      | ONNX CPU, llama.cpp           |

ONNX Runtime currently describes DirectML as being in sustained engineering and recommends WinML for new Windows projects. Verify the selected framework and release before implementation.

## 6.2 Linux

| Hardware | Candidate backends                           |
| -------- | -------------------------------------------- |
| NVIDIA   | CUDA, TensorRT                               |
| AMD      | ROCm/HIP on supported configurations, Vulkan |
| Intel    | OpenVINO, Vulkan                             |
| CPU      | ONNX CPU, llama.cpp                          |

ROCm support depends on exact GPU generation, driver, distribution and release. Never infer it from the AMD brand alone.

## 6.3 macOS

Apple Silicon:

- MLX.
- Metal.
- Core ML.
- Supported ONNX paths.

Intel Mac:

- CPU and only currently supported accelerator paths.

MLX uses Apple Silicon unified memory. Do not model its GPU memory as separate dedicated VRAM.

## 6.4 Android

| Platform      | Candidate backend                                      |
| ------------- | ------------------------------------------------------ |
| Snapdragon    | QNN / Qualcomm AI Engine, Vulkan, CPU                  |
| MediaTek      | NeuroPilot through supported integrations, Vulkan, CPU |
| Exynos        | Supported Exynos backend, Vulkan, CPU                  |
| Google Tensor | Supported LiteRT/ExecuTorch paths, Vulkan, CPU         |
| ARM CPU       | XNNPACK                                                |
| Mali          | Vulkan where validated                                 |
| Adreno        | Vulkan and selected supported paths                    |
| PowerVR       | Vulkan where validated                                 |
| Rockchip      | Supported vendor/runtime integrations                  |
| Unisoc        | CPU/Vulkan where validated                             |

NNAPI is deprecated in Android 15. Do not use it as the foundation of new architecture.

Do not promise that all MediaTek, Exynos or Tensor devices support the same NPU backend. Record exact SoC and SDK compatibility.

---

# 7. Model manifest and memory requirements

Model file size is not inference memory.

Memory must include:

For LLM:

- Weights.
- KV cache.
- Runtime overhead.
- Workspace.
- Offload buffers.

For diffusion:

- Text encoders.
- Denoiser.
- VAE.
- Latents.
- Attention workspace.
- Resolution and batch size.

For VLM:

- Language model.
- Vision encoder.
- Image tokens.
- KV cache.

For audio:

- Model weights.
- Audio buffers.
- Decoder state.
- Chunking configuration.

Example:

```
{
  "model_id": "example-model",
  "task": "image_generation",
  "components": [
    "text_encoder",
    "denoiser",
    "vae"
  ],
  "profiles": [
    {
      "profile_id": "android-cpu",
      "runtime": "mnn",
      "backend": "cpu",
      "resolution": [512, 512],
      "memory": {
        "ram_peak_mb": null,
        "accelerator_peak_mb": null,
        "confidence": "unknown"
      }
    }
  ]
}
```

`null` means unknown, not zero.

Compatibility must be evaluated using:

`OS + device + runtime + backend + model + precision + configuration`.

Suggested statuses:

- SAFE
- SAFE_REDUCED
- TOO_SMALL_OR_INEFFICIENT
- UNSUPPORTED_BACKEND
- UNSUPPORTED_OPERATORS
- UNKNOWN_REQUIREMENTS
- UNSAFE_MEMORY
- INSUFFICIENT_DISK
- TEMPORARILY_BLOCKED
- UNSTABLE

---

# 8. Device profiler

## 8.1 PC

Detect:

- OS/version.
- CPU architecture and instruction sets.
- RAM.
- All GPUs.
- Dedicated VRAM and shared GPU memory separately.
- Driver versions.
- CUDA/ROCm/Vulkan/Metal/OpenVINO/WinML.
- NPU where exposed.
- Free storage.
- Installed runtimes.

## 8.2 Android

Detect:

- Android version/API.
- ABI.
- SoC.
- CPU cores and architecture.
- GPU vendor and renderer.
- Vulkan capabilities.
- OpenCL availability where exposed.
- NPU runtime availability.
- Total and available RAM.
- App memory class.
- Free storage.
- Thermal status.

Useful diagnostics:

```
adb shell getprop
adb shell dumpsys meminfo <package.name>
adb shell dumpsys thermalservice
adb shell cat /proc/meminfo
```

Android memory class is not a guaranteed inference budget. Available RAM is not the same as memory that the application can safely allocate.

Use Android lifecycle and memory-pressure callbacks. Do not rely on aggressive polling.

---

# 9. Resource Guardian

Before loading:

1. Recheck RAM and accelerator memory.
2. Check storage.
3. Check thermal status.
4. Verify runtime/model compatibility.
5. Reserve resources.
6. Prevent conflicting heavy jobs.

During execution:

- Monitor memory.
- Monitor temperature.
- Detect allocation failures.
- Support cancellation.
- Downgrade only to tested safe profiles.
- Do not retry the same OOM configuration automatically.

After execution:

- Release buffers.
- Release reservations.
- Record metrics.
- Update compatibility evidence.
- Preserve user input after failure.

Default to one heavy inference job at a time on constrained devices.

---

# 10. PC worker isolation

Use FastAPI as the Core API, but isolate heavy inference runtimes in worker processes.

```
FastAPI Core
    │
    ├── ONNX Worker
    ├── Torch/Diffusers Worker
    ├── llama.cpp Worker
    ├── MLX Worker
    └── Audio/Vision Workers
```

Communication:

- Unix sockets on Linux/macOS.
- Named pipes on Windows.
- Authenticated loopback transport if needed.

Worker messages:

```
HELLO
CAPABILITIES
LOAD
INFER
CANCEL
METRICS
UNLOAD
SHUTDOWN
```

Do not use Python pickle across a trust boundary.

If a worker crashes:

- Keep Core alive.
- Mark runtime unhealthy.
- Preserve job metadata.
- Capture logs.
- Release reservations.
- Offer a different backend.

---

# 11. Android native adapter

Kotlin interface:

```
interface RuntimeAdapter {

    val runtimeId: String
    val version: String

    suspend fun detect(): RuntimeDetection

    suspend fun evaluate(
        model: ModelDescriptor,
        device: DeviceProfile,
        profile: ExecutionProfile
    ): CompatibilityResult

    suspend fun initialize(
        model: ModelDescriptor,
        profile: ExecutionProfile
    ): RuntimeInitResult

    suspend fun execute(
        request: InferenceRequest
    ): InferenceResult

    suspend fun metrics(): RuntimeMetrics

    suspend fun cancel(jobId: String)

    suspend fun release()
}
```

Keep optional native libraries behind separate adapters/modules. The base app must still load if an optional engine is missing.

Do not block the UI thread during loading or inference.

---

# 12. MediaTek grey stripes — debugging plan

Treat this as a pipeline correctness issue.

```
Prompt
  ↓
Tokenizer
  ↓
Text Encoder
  ↓
Latent Initialization
  ↓
Denoiser / Transformer
  ↓
Scheduler
  ↓
VAE Decoder
  ↓
Tensor → RGB/RGBA
  ↓
Bitmap
  ↓
UI and saved image
```

Test separately:

1. CPU-only.
2. GPU-only.
3. NPU-only where genuinely supported.
4. Hybrid.

Record at every stage:

- Tensor shape.
- Data type.
- Layout.
- Strides.
- Min/max.
- NaN/Inf count.
- Backend placement.
- Buffer dimensions.
- Row stride.
- Channel order.

Potential causes:

- NCHW/NHWC mismatch.
- Wrong tensor strides.
- RGB/BGR mismatch.
- FP16 kernel issue.
- Quantization problem.
- Unsupported operator.
- Incorrect CPU/GPU fallback.
- VAE scaling/configuration.
- Buffer alignment.
- GPU synchronization.
- Bitmap row stride.
- Incorrect normalization.

Create golden regression tests with fixed model revision, prompt, seed, resolution and scheduler.

Do not require pixel-identical outputs across backends. Validate dimensions, finite values, value ranges and perceptual quality.

Never return success if the output image is invalid.

---

# 13. Lenswright Doctor

Create a diagnostic subsystem that checks:

- Device profile.
- Runtime installation and hashes.
- Driver/API availability.
- Runtime initialization.
- Model integrity.
- Disk space.
- Memory headroom.
- Operator compatibility.
- Worker health.
- Permissions.
- Recent crash signatures.

Results:

- PASS
- WARNING
- FAIL
- NOT_CHECKED
- NOT_APPLICABLE

Each result must include evidence, timestamp and recommended action.

Do not perform destructive repairs automatically.

---

# 14. Runtime Benchmark Lab

LLM metrics:

- Load time.
- TTFT.
- Prompt processing speed.
- Generation tokens/s.
- RAM/VRAM peak.
- Context length.
- Thermal change.
- Repeated-run stability.

Image metrics:

- Load time.
- First image latency.
- Images/minute.
- Resolution.
- Peak memory.
- Output validity.

Audio:

- Real-time factor.
- Latency.
- Memory.
- Accuracy where ground truth exists.

All benchmarks must record:

- Device.
- OS.
- Runtime/version.
- Backend.
- Model hash.
- Quantization.
- Configuration.
- Warmup.
- Temperature/power conditions.

Do not compare benchmarks with different configurations as if they were equivalent.

---

# 15. Compatibility database

Each test record should store:

```
{
  "os": "Android",
  "os_version": "RECORDED_VERSION",
  "abi": "arm64-v8a",
  "soc": "EXACT_SOC",
  "gpu_renderer": "GPU_RENDERER",
  "runtime_id": "runtime-id",
  "runtime_version": "VERSION",
  "backend": "vulkan",
  "model_hash": "MODEL_HASH",
  "result": "VALIDATED",
  "metrics": {},
  "timestamp": "ISO-8601",
  "consent": true
}
```

Privacy:

- Upload only with consent.
- Remove serial numbers, usernames, paths and identifiers.
- Never upload prompts or generated images by default.
- Show a report preview before upload.

This database can become Lenswright's source of real hardware compatibility evidence.

---

# 16. Suggested API

Preserve existing endpoints and add new routes only after mapping the current API.

```
GET    /api/v1/device/profile
GET    /api/v1/runtimes
GET    /api/v1/runtimes/catalog
GET    /api/v1/runtimes/{runtime_id}
POST   /api/v1/runtimes/{runtime_id}/install
POST   /api/v1/runtimes/{runtime_id}/uninstall
POST   /api/v1/runtimes/{runtime_id}/self-test
GET    /api/v1/models
POST   /api/v1/models/{model_id}/compatibility
POST   /api/v1/jobs
GET    /api/v1/jobs/{job_id}
POST   /api/v1/jobs/{job_id}/cancel
GET    /api/v1/diagnostics
POST   /api/v1/diagnostics/export
```

Example compatibility response:

```
{
  "model_id": "example-model",
  "status": "SAFE_REDUCED",
  "selected_profile": "cpu-small-context",
  "runtime_id": "llama-cpp",
  "backend": "cpu",
  "evidence": [
    "runtime_installed",
    "format_supported",
    "cpu_smoke_test_passed"
  ],
  "warnings": [
    "GPU backend has not been validated"
  ]
}
```

Example values are illustrative.

---

# 17. Security requirements

- HTTPS package delivery.
- SHA-256 verification.
- Signed release metadata.
- Trusted signing key rotation.
- Allowlisted package sources.
- Archive path traversal protection.
- File size limits.
- No arbitrary manifest shell execution.
- Least privilege.
- Worker process isolation.
- API authentication.
- CORS and WebSocket origin validation.
- Safe model deserialization.
- License inventory.
- Vulnerability update process.
- Opt-in diagnostic uploads.

A checksum alone does not prove publisher identity. Use signatures and trusted keys.

---

# 18. Tools and debugging utilities

## Android

- Android Studio Profiler.
- Perfetto.
- Android GPU Inspector.
- `adb dumpsys meminfo`.
- `adb dumpsys thermalservice`.
- Vulkan validation layers.
- RenderDoc where supported.

## PC

- NVIDIA `nvidia-smi`.
- NVIDIA Nsight.
- AMD ROCm SMI and profiling tools.
- Intel OpenVINO tools.
- `vulkaninfo`.
- RenderDoc.
- ONNX Runtime profiling.
- Python `tracemalloc`.
- OS-level process memory monitoring.

## Development

- `uv`.
- pytest.
- pytest-asyncio.
- Ruff.
- mypy.
- Gradle dependency verification.
- Android Lint.
- JUnit.
- CMake.
- Ninja.
- clang-tidy.
- SBOM generation tools.

Tool availability differs by device and OS. Missing diagnostic tools do not prove missing hardware capability.

---

# 19. Reference projects

Study their architecture and licensing before reusing code.

| Project                                                                                          | Main use                           |
| ------------------------------------------------------------------------------------------------ | ---------------------------------- |
| [https://github.com/pytorch/executorch](https://github.com/pytorch/executorch)                   | Mobile and cross-platform runtimes |
| [https://github.com/google-ai-edge/LiteRT](https://github.com/google-ai-edge/LiteRT)             | Google on-device inference         |
| [https://github.com/google-ai-edge/gallery](https://github.com/google-ai-edge/gallery)           | Android reference application      |
| [https://github.com/ggml-org/llama.cpp](https://github.com/ggml-org/llama.cpp)                   | LLM inference and backends         |
| [https://github.com/alibaba/MNN](https://github.com/alibaba/MNN)                                 | Mobile inference and vision        |
| [https://github.com/Tencent/ncnn](https://github.com/Tencent/ncnn)                               | Mobile GPU inference               |
| [https://github.com/microsoft/onnxruntime](https://github.com/microsoft/onnxruntime)             | Execution providers                |
| [https://github.com/leejet/stable-diffusion.cpp](https://github.com/leejet/stable-diffusion.cpp) | Diffusion inference                |
| [https://github.com/Comfy-Org/ComfyUI](https://github.com/Comfy-Org/ComfyUI)                     | Image pipeline architecture        |
| [https://github.com/ml-explore/mlx](https://github.com/ml-explore/mlx)                           | Apple Silicon inference            |

---

# 20. Official documentation

## Runtime frameworks

- ONNX Runtime install: [https://onnxruntime.ai/docs/install/](https://onnxruntime.ai/docs/install/)
- ONNX Execution Providers: [https://onnxruntime.ai/docs/execution-providers/](https://onnxruntime.ai/docs/execution-providers/)
- ExecuTorch Android: [https://docs.pytorch.org/executorch/stable/using-executorch-android.html](https://docs.pytorch.org/executorch/stable/using-executorch-android.html)
- ExecuTorch Android backends: [https://docs.pytorch.org/executorch/stable/android-backends.html](https://docs.pytorch.org/executorch/stable/android-backends.html)
- ExecuTorch backends: [https://docs.pytorch.org/executorch/stable/backends-overview.html](https://docs.pytorch.org/executorch/stable/backends-overview.html)
- LiteRT: [https://ai.google.dev/edge/litert](https://ai.google.dev/edge/litert)
- MLX: [https://ml-explore.github.io/mlx/build/html/](https://ml-explore.github.io/mlx/build/html/)
- MLX unified memory: [https://ml-explore.github.io/mlx/build/html/usage/unified_memory.html](https://ml-explore.github.io/mlx/build/html/usage/unified_memory.html)

## Android

- Play Feature Delivery: [https://developer.android.com/guide/playcore/feature-delivery/on-demand](https://developer.android.com/guide/playcore/feature-delivery/on-demand)
- Android memory: [https://developer.android.com/topic/performance/memory](https://developer.android.com/topic/performance/memory)
- ActivityManager.MemoryInfo: [https://developer.android.com/reference/android/app/ActivityManager.MemoryInfo](https://developer.android.com/reference/android/app/ActivityManager.MemoryInfo)
- Android thermal APIs: [https://developer.android.com/reference/android/os/PowerManager](https://developer.android.com/reference/android/os/PowerManager)
- NNAPI migration: [https://developer.android.com/ndk/guides/neuralnetworks/migration-guide](https://developer.android.com/ndk/guides/neuralnetworks/migration-guide)
- Android GPU Inspector: [https://developer.android.com/agi](https://developer.android.com/agi)
- Perfetto: [https://perfetto.dev/docs/](https://perfetto.dev/docs/)

## Python and NVIDIA

- uv dependencies: [https://docs.astral.sh/uv/concepts/dependencies/](https://docs.astral.sh/uv/concepts/dependencies/)
- uv projects: [https://docs.astral.sh/uv/guides/projects/](https://docs.astral.sh/uv/guides/projects/)
- CUDA compatibility: [https://docs.nvidia.com/deploy/cuda-compatibility/latest/](https://docs.nvidia.com/deploy/cuda-compatibility/latest/)

## Vendor documentation

- Qualcomm AI Engine: [https://www.qualcomm.com/developer/software/ai-engine-direct-sdk](https://www.qualcomm.com/developer/software/ai-engine-direct-sdk)
- MediaTek: [https://developer.mediatek.com/](https://developer.mediatek.com/)
- Intel OpenVINO: [https://docs.openvino.ai/](https://docs.openvino.ai/)
- AMD ROCm: [https://rocm.docs.amd.com/](https://rocm.docs.amd.com/)
- Apple Core ML: [https://developer.apple.com/documentation/coreml](https://developer.apple.com/documentation/coreml)
- Apple Metal: [https://developer.apple.com/metal/](https://developer.apple.com/metal/)

Vendor SDK availability and licensing must be verified before distribution.

---

# 21. Implementation phases

## Phase 0 — Repository audit

- Map existing engines and dependencies.
- Measure PC and Android package sizes.
- Map API endpoints.
- Map native libraries.
- Identify startup imports.
- Trace image-generation pipeline.
- Document bugs and duplicated code.

## Phase 1 — Contracts

- Runtime manifest schema.
- Model manifest schema.
- Runtime adapter interface.
- Compatibility statuses.
- Contract tests.

## Phase 2 — Lightweight Core

- Remove unnecessary mandatory heavy dependencies.
- Runtime inventory.
- Package manager foundation.
- Preserve existing APIs.

## Phase 3 — PC isolation

- Separate Python environments.
- Worker processes.
- Worker supervision.
- Structured error handling.

## Phase 4 — Android modularity

- Split optional native dependencies.
- Evaluate dynamic feature delivery.
- CPU baseline.
- Measure release APK/AAB size.

## Phase 5 — Device and compatibility engine

- Device profiler.
- Operator compatibility.
- Resource budgets.
- Evidence-based support status.

## Phase 6 — Image pipeline

- Reproduce MediaTek bug.
- Intermediate tensor diagnostics.
- CPU/GPU/NPU isolation.
- Golden tests.

## Phase 7 — Runtime expansion

- Add backends individually.
- Real hardware smoke tests.
- Compatibility records.

## Phase 8 — Doctor and benchmark

- Diagnostics UI.
- Performance and quality metrics.
- Opt-in reports.

## Phase 9 — Workflow and remote workers

- Add only after the runtime architecture is stable.

---

# 22. Immediate coding-agent task

Repository: [https://github.com/DracieVajko/lenswright-android](https://github.com/DracieVajko/lenswright-android)

Before changing code:

1. Read AGENTS.md, README and all architecture/status documentation.
2. Map all current engines, dependencies, APIs and native libraries.
3. Measure base PC install size, Android APK/AAB size and per-engine size.
4. Identify heavy dependencies imported by Core at startup.
5. Trace all ONNX provider and runtime selection logic.
6. Trace Android LCM image generation from prompt to saved image.
7. Reproduce the MediaTek grey-stripe bug if hardware is available.
8. Otherwise add instrumentation and mark reproduction as unverified.
9. Write an audit report with exact file paths and evidence.
10. Propose a migration plan preserving API compatibility.
11. Implement only the first vertical slice: manifest schema, runtime registry, inventory endpoint and tests.
12. Do not rewrite all engines at once.

Required deliverables:

- `docs/REPOSITORY-AUDIT.md`
- `docs/RUNTIME-ARCHITECTURE.md`
- `docs/RUNTIME-MANIFEST-SPEC.md`
- `docs/INSTALLATION-MATRIX.md`
- Dependency and footprint report.
- Unverified assumptions list.
- Actual test results.
- Phased PR plan.

Never claim that MediaTek, Exynos, Tensor, AMD or Intel is supported merely because an SDK exists. Distinguish documentation evidence, successful initialization, successful inference and validated output.

---

# 23. Final architectural principle

Lenswright Core orchestrates capabilities.

Runtimes execute models.

Task engines define inference pipelines.

Model packages provide assets.

The compatibility system makes evidence-based decisions.

Each layer must be replaceable without rewriting the others.

**The first milestone is not adding ten new engines. It is making one optional engine install, initialize, execute, validate, update and uninstall reliably without increasing the base installation or destabilizing the rest of Lenswright.**

**Moje odporúčanie k prvému PR:** nezačínaj kompletným prepísaním engine tried. Najprv nech agent vytvorí audit, zmeria aktuálnu veľkosť aplikácie a pridá Runtime Manifest + Registry + Inventory API. Keď bude tento základ otestovaný, ďalšie enginy sa už budú pripájať oveľa jednoduchšie.
Pre Lenswright by som to rozdelil na **kreatívne štúdiá podľa typu výsledku**, nie iba na jednu sekciu „Image Generation“. Používateľ by si vybral, či chce anime postavu, fotorealistický portrét, logo, produktový vizuál, plagát alebo napríklad herný asset – a Lenswright by podľa toho odporučil vhodný model, workflow a prípadné doplnkové nástroje.

Dôležité je rozlišovať tri veci:

- **Základný model** – generuje obraz alebo dizajn.
- **Špecializovaný model / LoRA** – upraví štýl alebo konkrétnu schopnosť.
- **Workflow a pomocné nástroje** – kontrolujú kompozíciu, pózu, text, pozadie, upscale či transparentnosť.

Jeden univerzálny model nemusí byť najlepší na všetko. Napríklad model výborný na anime nemusí zvládnuť presnú typografiu v logu a fotorealistický model nemusí byť vhodný na čisté vektorové ikony.

## **1. Anime, manga a kreslené štýly**

Samostatná kategória

[NoobAI-XL (NAI-XL) - Epsilon-pred 0.5-Ver | Tensor.Art | Tensor.Art](https://images.openai.com/static-rsc-4/bMtuPzTsHypw7kxpnwDzny2kNSmeessLgH944DDyQD1Eh623IyL2RLzbK76zBYnVQNXjaZf4yJvVMieGNB2D8me8vhuoXqstqAgR3obnbQX2bym-ciAqFyfsRfN0MgnidtPcj_L4hTNFiXjVzRX7uc-zhW6wVRcUVPXEYCHQsig?purpose=inline)

[Animagine XL v4 のQuality Tags , Score Tags の違いによる出力の違いの比較 - Stable Diffusion Tips | iPentec](https://images.openai.com/static-rsc-4/nMzqW91fKPE58qlO1DsgShAfUkhv-yK_j6i5MOJJ988wheDQ7eNdXwCyLpme_T8CuN_YVPyK9j81jySm1Us1NHqeZzIp1-2QX3x81VES7004ZzAZEg655Xp_Kipbn5nRWjAOOb2A6fsregK4DhI8pWoEyUDx5VTBWbr8mVysTBA?purpose=inline)

[Pony Diffusion V6 XL - V6 :: Pony Checkpoint :: Tungsten](https://images.openai.com/static-rsc-4/tIEfJOaKh3a0fQyU4cNDb2VOyRKZ_Rp8Os0fy3h6zmr4kQ0l6zvCGuXoEwFDoA-P1UjVsyW9LiAqV1AZrIR_xq06Ccp9udVL6hSFCY87Mwd5i_EOxlI3FkkCxQo77HTi0EzqcZe3hBpt-Bq1J5zihN8IsNoLPNkIN6OOeN3srGw?purpose=inline)

14

| Model                    | Na čo je dobrý                                             | Poznámka                                                |
| ------------------------ | ---------------------------------------------------------- | ------------------------------------------------------- |
| **NoobAI-XL**            | Anime postavy, detailné ilustrácie, známe anime charaktery | Silný Illustrious ekosystém; preveriť licenciu          |
| **Illustrious XL**       | Univerzálne anime, manga, rôzne výtvarné štýly             | Veľký výber LoRA                                        |
| **Animagine XL 4.0**     | Čistý, estetický anime vzhľad                              | Dobré výsledky aj bez komplikovaných promptov           |
| **Pony Diffusion V6 XL** | Anime, cartoon, furry, štylizované postavy                 | Obrovský ekosystém LoRA                                 |
| **Anima**                | Anime a ilustrácie s menšou architektúrou                  | Zaujímavá alternatíva, ale pozor na nekomerčnú licenciu |

Moje odporúčanie:

- NoobAI/Illustrious ako hlavná anime vetva.
- Animagine ako alternatíva pre používateľov, ktorí chcú jednoduchšie a uhladenejšie výstupy.
- Pony ako samostatný špecializovaný ekosystém.

Tieto modely nie sú vzájomne úplne kompatibilné, hlavne pri LoRA. Preto by Lenswright mal evidovať, ku ktorej rodine daná LoRA patrí.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://insiderllm.com\&sz=32)

insiderllm.com+1



## **2. Fotorealizmus a fotografia**

[Z-Image – Fast and High-Quality AI Portrait Generation](https://images.openai.com/static-rsc-4/EUw27YaFNvzPIZPgNgfhlqf5YUMMmaJnMZfBa738E6CQHVm9Nf9cY4DR8BaM-_TUGWXsJe9x1HHBccuslgT-C8kEUcLenfa-XNAfLFiqo5f8I6HUTyQaCsp_jiUjddKWvVrzn6rXOQwsMRPArzPX7N4LeUsUr5zVsMl1MLdQEuo?purpose=inline)

[Try Juggernaut XL v9 for free | Juggernaut XL](https://images.openai.com/static-rsc-4/16lHDWzMbXnkF7XlHt9Q94JbOP-bu8BtRJwCe6mRgQkk4rVBvESqJnKLQI-9FvCnjFSWw4-KNEI6ekr3DtkH3MamO-MwrpeWo9g8Ecw_554Z2izveJGNf9uufUA_hUq2BWvoVFZ80N4eFjgK-YwSTjKtfUsnqrcp70JV_Bb7kSg?purpose=inline)

[Best AI Product Photography Tools by Workflow (2026)](https://images.openai.com/static-rsc-4/Oec5SfWQlpNPUDAvbQbwZg8rXSgJbFwz5ZtEONGiDYOkFV4F5RETHsdHfMRrmNQD57d7yeTRGU-MWkiP-0hL6mtAi1jxMk0tT0t-Sh-G_pS-u8aCtgJA_iaYEIBFFLxHXrpsxaMyDTttXx3kq7gLDz3BMG2iPx3s85K7r49gitA?purpose=inline)

14

| Model                   | Použitie                                                            |
| ----------------------- | ------------------------------------------------------------------- |
| **Z-Image Turbo**       | Fotorealistické portréty, ľudia, prostredie, produktové fotografie  |
| **FLUX.2 Klein 4B**     | Rýchle generovanie a editácia obrázkov, produktové vizuály          |
| **FLUX.2 [dev]**        | Kvalitnejšie a komplexnejšie generovanie, ale náročnejší model      |
| **Juggernaut XL**       | Fotografia, portréty, lifestyle, realistické scény                  |
| **RealVisXL**           | Ľudia, portréty a realistické fotografie                            |
| **CyberRealistic XL**   | Realistické portréty a fotografie                                   |
| **Realistic Vision V6** | Staršia, ale stále použiteľná SD 1.5 alternatíva pre slabší hardvér |

**Čo by som nasadil ako prvé:** Z-Image Turbo ako kandidáta na hlavný realistický model, FLUX.2 Klein ako druhú možnosť na generovanie a editáciu a Juggernaut XL pre používateľov, ktorí chcú klasické SDXL workflow.

Pri modeloch treba oddeliť kvalitu od licencie. Napríklad FLUX.2 [dev] má iné podmienky než FLUX.2 Klein 4B.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://modeltrends.ai\&sz=32)

modeltrends.ai+2



## **3. Logá, branding a firemná identita**

[Avanto Visual Identity :: Behance](https://images.openai.com/static-rsc-4/D3z5Q64svD91aDlR7YlUokIyy_ske1NIoDnh8pihETDn0y8RDnsplkWHbSadiakOSAyUqfOjbZbaB5BdLlzPWQ4B3gaD8KEoM93X4vaszd-rm0pvNJnu0uODVy5i9ndHUmbmEuGFvaPwztro999EO0oR-YvA5qhdasVR4myQfq4?purpose=inline)

[EVOA | Brand Identity :: Behance](https://images.openai.com/static-rsc-4/oACd6QnUuE1p1G-rtEjOI6JYV7tKnmobVDVDFZo4zJOS-voKImVy10bdI52IRuTWHu-7vse9Oy12y7BtJ1CX7wzK_EwlPol6490K12B-V8kWAE4JgVBdiJu-M30YzcZ76Fn7QvW9f2Z3aD-8QjlM322StKNzE5h_c9AjmgN08gI?purpose=inline)

[Wind Energy - Eco Power Brand Guideline :: Behance](https://images.openai.com/static-rsc-4/481hjbRuIvH6ukvRdyiUxFRVZwd8JGI7z3N2OuuACNZH0prAJvX7VcSj37ruuFlQrSt3q9t6YolQvs8-IRh0O1yty-NBAqFOAfJCmT3sgfHn0fiqkXU0sQdX69yAUE4bki7EVBUcE_8JAR85zFJxLih69fPzuU0kjmkYmK_dVMw?purpose=inline)

21

Tu by som vytvoril samostatné **Logo & Branding Studio**.

| Model / nástroj           | Úloha                                                        |
| ------------------------- | ------------------------------------------------------------ |
| **Qwen-Image**            | Koncepty log, text v obrázkoch, grafické kompozície          |
| **Ming-Image-Design**     | Grafický dizajn, logá, plagáty, UI a textovo bohaté návrhy   |
| **FLUX.2 Klein**          | Vizuálne koncepty, varianty a editovanie návrhov             |
| **Inkscape / SVG editor** | Finálna vektorová podoba loga                                |
| **LLM asistent**          | Názov značky, koncept, farby, typografia, pravidlá brandingu |

Dôležitá vec: **AI by nemala byť poslednou fázou tvorby loga.**

Správny workflow:

1. Používateľ opíše značku a jej zameranie.
2. LLM pripraví 3–5 konceptov, symboliku a farebné palety.
3. Image model vytvorí vizuálne návrhy.
4. Používateľ vyberie jeden smer.
5. AI vytvorí ďalšie varianty.
6. Vektorový nástroj prevedie alebo prekreslí výsledok do SVG.
7. Lenswright exportuje SVG, PNG, PDF a prípadne monochromatickú verziu.

Výstup by mal obsahovať:

- hlavné logo,
- alternatívne logo,
- ikonku / symbol,
- monochromatickú verziu,
- farebnú paletu,
- typografiu,
- ochrannú zónu a minimálnu veľkosť,
- favicon a profilovú ikonku.

**Ming-Image-Design** je zaujímavý špecialista na grafický dizajn a textovo bohaté kompozície. Pri jeho dostupnosti a hardvérových nárokoch treba overiť konkrétnu verziu; jeho modelová karta uvádza 6B parametrov a MIT licenciu.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://huggingface.co\&sz=32)

Hugging Face+1



## **4. Plagáty, bannery, reklama a marketing**

[Tech expo poster template, editable | Premium Editable Template - rawpixel](https://images.openai.com/static-rsc-4/vsVlTq1if4zbEfsro0TEBCl-tR_yb417mV-AqZUnmLaROjfJzyfuZcJ0_TSu9pLSmuicC-gg5PsxxFRm20e5lPm208qSNfoGHAFwQywvwsU3IB2Jf8hcvQXHl6R-nwT2zNsFD7Mqi8xo7xj2M0pgyC9uuoBHPrGQw3PzvRv2Das?purpose=inline)

[Mico Parfum](https://images.openai.com/static-rsc-4/Cy4hurmbAQaORqLMILx8cNU_3VtzUi0_gTVKYfmjRIEs2WkSA-ESObtw9WYlrzMhlC3kWHPpMl2nwjm8hO0wKbvtMhqh2wiq05EUAQahJ40Y68xDLXWLzcI5YJDCeMvR3Fj_kWe3oxZzvUCbQ1oLQAxZ5BANYukEVJIRc66acU0?purpose=inline)

[FUTURE MUSIC FEST - visual identity + DTP :: Behance](https://images.openai.com/static-rsc-4/ZFwXu9I4mDR1oQS5wPyw5jlpBiGxKEOl6aNtIMkyPZnFCilzJ_tDALmHNoDymtl3SyzhfukHA7dCW740HczCGb3VTl4NAG7072jMIVG0zsbobwyvJAKkqCypwonn_h5KecC00VQ1BXGHChu-N8oqwZbxs6wqgxzmPUc5fePrT0g?purpose=inline)

14

| Model                 | Použitie                                          |
| --------------------- | ------------------------------------------------- |
| **Ming-Image-Design** | Plagáty, reklamné grafiky, infografiky, UI návrhy |
| **Qwen-Image**        | Text v obrázkoch, kompozície, bannery             |
| **Z-Image Turbo**     | Fotorealistické pozadia a reklamné vizuály        |
| **FLUX.2 Klein**      | Variácie reklám a editácia existujúcich obrázkov  |
| **SDXL + LoRA**       | Špecifické reklamné a výtvarné štýly              |

Príklady špecializovaných workflow:

- YouTube thumbnail creator
- Instagram / Facebook post creator
- reklamný banner
- produktový leták
- event poster
- hudobný cover
- podcast cover
- vizitka
- brožúra
- obal produktu

Tu by som umožnil nastaviť aj výstupný formát a rozmer, napríklad 1:1, 4:5, 16:9, A4 či A3. Pri grafike s textom je dôležité ponechať možnosť následnej editácie textu ako samostatného prvku.

## **5. Ilustrácie, maľby a umelecké štýly**

[Pixar-Style Mountain Landscape | Vibrant Animation | AI Art Generator | Easy-Peasy.AI](https://images.openai.com/static-rsc-4/TeT-qiyU2snBpjtJst7WVjJHLfEk4reCGVFyCopi1JiSWi5JFJ0emUVqXVfws62v2rLd_7ReCkpkPG4Vl0CTtncw04uC0aoFDzV0l0cTESeYd3-wE9tbMivOGoi8E6uQuOFKdnDdS1bPIC7NP0IiN11qp0JvTG71Mbj9WqV4_kU?purpose=inline)

[Do hand drawing realistic digital oil painting portrait by Steelfeather1 | Fiverr](https://images.openai.com/static-rsc-4/dEfCVO70aG8yGcVTYzjCstHYzaNYpUDFlUukjgvrIydrpo_Vc_5Rcba586GneO0xifwE-e94-KY5y3HPgGEsoWgqEC5UZPMZCbKQJRKlCSqTV12JEbzdaleXk5ImaZ2NH3mw_PlHhBWF1Ur-e75g6cw-1Xp3EfZl9jDTOWh4IYs?purpose=inline)

[Children's Book Illustration Service | Fiverr](https://images.openai.com/static-rsc-4/ALUt54Jn4EOwZpcVq2uoJq7RMZGq2iCy0_XF_1wSJQNqIc05C7inA30n2JNz3Ce8l9TSFgV80ar5xjbpS6OuO9XJ_cHzZv5v1eitvlHRDMBrfdctK0LifeH0_3gVYu4iMKZxu4dXHs7VwM_sP9xeHtzurjV-Fqe46W630__6XJk?purpose=inline)

15

Toto by som rozdelil na podkategórie:

- Digitálna maľba a concept art.
- Akvarel a vodové farby.
- Olejomaľba.
- Ceruzka, skica a uhlík.
- Atrament, lineart a komiks.
- Detské ilustrácie a rozprávkové knihy.
- Fantasy a sci-fi ilustrácie.
- Low-poly a stylizované 3D ilustrácie.
- Retro, vintage a pop-art.
- Izometrické ilustrácie.

Modely:

- SDXL + príslušné štýlové LoRA.
- Illustrious/NoobAI pre anime ilustrácie.
- Pony pre cartoon a špecifické štylizované postavy.
- Z-Image a FLUX pre širšie vizuálne štýly.
- Anima pre anime a nefotorealistické ilustrácie.

Pri tejto kategórii by som nevyberal jeden univerzálny checkpoint. Lepšie je mať niekoľko menších špecializovaných modelov a štýlových doplnkov.

## **6. Produktový dizajn, e-commerce a produktová fotografia**

[Éditeur de photos sur fond blanc : Créer des images gratuitement | Dreamina](https://images.openai.com/static-rsc-4/esGi_E7x6nulEH7NJeS8foJdnjjvMV1IKVLj8A-9SSwFEtAOgnRH4dOZ8MxS58s2ZP3NN8nBn9raTULqpLtJGC4eI2eGlU0eolfmrbVWxUet79jFgq6kY0MKTElFKxKTwL44xhkW1rj7B0trWUUQQQH2OsZYYl_VWXR2-Xxz1ms?purpose=inline)

[MODEL 416 - SMARTWATCH CONCEPT :: Behance](https://images.openai.com/static-rsc-4/W1LmPcJMvxuzw--pH62Bo60CCz7hMbOK-CO5GAUG2b_wxjfux62njFIC0CgPV0Ex_C8OIilK2_xEHdAAcoa3nAfGqxpmtDRptFzJe30PYUopa3jpcr1PVTmQBjdq-kHjBITEOB43Lutf9QjAjwg4SEk9xJ61TtN7kCvhKOzRg4I?purpose=inline)

[Cafe Brand Identity Design :: Behance](https://images.openai.com/static-rsc-4/gMlkPu-ZoadSrHdC9SPO032ZJ1BSBLDMfXp2QB3FK3TJ1gCsE5NWKM1qobN4gqgYj_HhVLKQBYwjachX-qB6fLHHHnTtmnYrGB3V42JCNxomA8dU5qURrOLyJzRxt-kaZ-DnmRh90u_AE3s880_3dQkiOKhjVfVEo3vccUOH_yY?purpose=inline)

13

Možnosti:

- Produkt na čistom pozadí.
- Produkt v realistickom prostredí.
- Produktový render.
- Obal produktu a etikety.
- Mockup obalu.
- Reklamná fotografia.
- Farebné a materiálové varianty.
- Odstránenie alebo zmena pozadia.

Modely:

- Z-Image Turbo – realistické produktové vizuály.
- FLUX.2 Klein – editácia, referenčné obrázky a variácie.
- Qwen-Image – text, etikety a grafické kompozície.
- SDXL – špecifické produktové LoRA.

Veľmi užitočná funkcia: používateľ nahrá fotku produktu a povie „zachovaj presný produkt, ale umiestni ho do luxusného štúdia“. Tu treba uprednostniť image editing a referenčné podmienkovanie, nie generovanie úplne nového produktu.

## **7. Architektúra, interiéry a exteriéry**

[Photorealistic 8k render of modern house exterior at sunset. | Splitshire](https://images.openai.com/static-rsc-4/VLIdtRGHq49rvWYJP7w8-rLCSbOGPuY1iPCgOh4wc4OYzxvz6Lv2_bUnP0PHkRuz7Bn5PGfM7Cjm4gmQTdZ_V5qg9Xx9Wk1IRyO22QS03WHy1cKRwPiY6nvch69WGxUNgNqVNA_uFj8m9T7y8Pjn4g1uYL4cBe2JZS4mkdopezc?purpose=inline)

[ArchiX | AI Architectural Rendering](https://images.openai.com/static-rsc-4/izoslAsEh9pgnWPViQWuV_WdeTu3jmMhSXvPJ8ehl_dUwWMN7a-rIxFsy_kT2E05xHo2lr-TCH5BrY_LaDICErAexAwTmSptxTlJUZ6zLAQAvKNMoG3LAzdc8p8x2xz56fT07iVTae_omLvrUsM4gW2PPC7RQrzSQ_9rbGnamaA?purpose=inline)

[AI Sketch to Image: Cutout.pro Sketch Rendering | Ultimate Productivity Tool for Architecture & Interior Design](https://images.openai.com/static-rsc-4/5w9fHgosR09eDouGSlBdKuP7jCsoxD4tCuFNt6Lr81IEFhx6VPtftDSA31aC4PnUk9wF4Iwl_KKueD1zsP1z0HTYmzfuYWPTT43jlM5KCGZXzXxfCSl5KBfOKDK0ZZuTNhzKzQgX18cWKZWJzQC2l_XJ7o0tZ9qV6atv_qPt6FE?purpose=inline)

15

Podkategórie:

- Architektonická vizualizácia.
- Interiérový dizajn.
- Návrh fasád.
- Záhrady a exteriéry.
- Nábytok a dekorácie.
- Koncepty budov.
- Rekonštrukcie miestností.
- Materiálové a farebné varianty.

Modely:

- FLUX.2 Klein a Z-Image pre vizualizácie.
- SDXL s ControlNet pre zachovanie kompozície a perspektívy.
- Qwen-Image pre editáciu a zmeny scény.

**Pozor:** Tieto modely sú vhodné na vizuálne návrhy, nie na technicky presnú CAD dokumentáciu. Rozmery, konštrukciu a geometriu musí kontrolovať CAD/BIM nástroj.

## **8. UI/UX, webdesign a aplikácie**

[SaaS Dashboard UI Design | Modern Analytics Admin Panel by Omnix Studio on Dribbble](https://images.openai.com/static-rsc-4/IxDEPgrTu4ldomzFXwx27JeCAR1BN3lWMyIvnL4Mv7AZNlwt06jUtP1YK9g3H1QwZg-g46UBVy-ka_h_iJrsmgAxpU7OVe0as1q3rnOy4CUzO7JYzjuFCRr5klrKRFoB83BiVkLpkpAC1mQrKcbIfDQebaRVVYvErkM2vR29wAw?purpose=inline)

[Mobile Banking: Mobile App Screens by Anik Deb on Dribbble](https://images.openai.com/static-rsc-4/zaI5qSR0_R3afIInik7wXf06Jn1vHSA45oj10EB-Do4wF6wSjz7BzGEQKYCVPfT14rehqe80gSulvSgRzkEN5yMimRgIaYWs0fH4RCsFCI8_nWQ0iWN3PDm_xc8t0hYRQHj5pJwgbPJHKYU0XlCeJIKPGZccKrBlh9S-Ndq-lh4?purpose=inline)

[Concevoir l'interface utilisateur et l'expérience utilisateur d'une application mobile avec figma](https://images.openai.com/static-rsc-4/xDu0hsQnjkwHASxWHQ_6gdFjYJVjOtDMQd3dYlUg1Hima_MXFlthqXwKmem2nIwUUyO-lITo1OcB3Z33RkQTEeoazL_MVtuU8gTsNcHF6rmNEibTJ6JbPMrcYJjY-VvCByBs3zv32GNPEjiMVVf19wZ3Oxd37Xp8g8OE_CkLwGQ?purpose=inline)

16

Toto je podľa mňa veľmi zaujímavá samostatná sekcia.

- Dashboardy.
- Mobilné aplikácie.
- Webové stránky.
- Landing pages.
- Admin panely.
- Design system.
- Ikony a komponenty.
- Wireframy.
- UX koncepty.
- Dark/light mode varianty.

Modely:

- Ming-Image-Design – vizuálne návrhy UI.
- Qwen-Image – textovo bohaté obrazovky.
- FLUX.2 Klein – vizuálne koncepty a úpravy.

Ale dôležitý rozdiel: **obrázok UI nie je funkčné UI**. Ak používateľ chce reálnu stránku alebo aplikáciu, Lenswright by mal vedieť prejsť od vizuálneho návrhu k HTML/CSS/React alebo Figma-kompatibilnému workflow. Na to treba LLM a programové nástroje, nie iba image model.

## **9. Ikony, piktogramy a ilustrácie pre aplikácie**

[UI Line Icon by Dika Darma on Dribbble](https://images.openai.com/static-rsc-4/go3jwJv4O7j_GCyWPPcLtJE3xP_KJbJHsN-cippTTO9ZDcI7RbaxVlyXyVgN1QHBywrflSvi1pk8TGQpqMb2TmnLucTpJqax-4VDnWc47D-5i5Byl4gCXBG3tqMkyZg6YQVT0h3ngxqugXUZcRaUDCc24OdHf5meVE9HNT9DKU0?purpose=inline)

[AI Icon Generator | App Icons, Favicons & Icon Sets | Quby](https://images.openai.com/static-rsc-4/de4Rp-a1-KtYpYiGIriiECUyVxDTGPbExRoTYtQt10TRrAooAG-vuikexp0hq-O8_FNqmKJ62eDU-rGka5WmtSvB5HHEQWeb2HhWaNIrauC1blgdoU8W2z_cvz947Ku5ISX8jgqJVqlFFh9YqfM2nAmjysFIHEhlHLCwOydTBGU?purpose=inline)

[Sustainable power sources pixel perfect RGB color icons set](https://images.openai.com/static-rsc-4/O2lC0NiyYkC2w9wFDvSPY2oWnpnfmPMzaLdxBAbV-V50SWWyUUUkU3dk3OoRloZ9mBrVH_SQgt2bLhQy87uQOhrKWAVZBDDabPEmaMtX141xgQmA7oEl1EWKpzwrB5m1AzUr9M3BzS7O2Yr38IJWwP5obm5CopIh9QMX0iSB9At4XT7dabWjVOP7TqxjMpCa?purpose=inline)

12

Tu by som sa nespoliehal iba na image generation.

Vhodné riešenie:

- SVG generovanie cez kód.
- Ikonové knižnice.
- Vektorové nástroje.
- Image model na kreatívne koncepty a štýlové referencie.
- Automatická kontrola konzistentnej hrúbky čiar a rozmerov.

Príklady výstupov:

- 16/24/32 px UI ikony.
- 3D app ikony.
- Outline ikony.
- Piktogramy.
- Ikonky pre smart home.
- Ikony pre energetiku a obnoviteľné zdroje.

## **10. Špecializované kreatívne kategórie**

[Portfolio - Art - Cheap pixels for you | GameMaker Community](https://images.openai.com/static-rsc-4/pr3Oh0GoIk3VSQTC05J4MM_Zws8DWMCxKH9x5PUK3pRxtDnXlgVHxyDEZZGD9MCQxXVb2MgHE2_C05kyXP9nvXL9tgRH8jkoC9mWvQ_rbfeJtMM5_dJBswOe8t-CgkjgdGmLfPeLR8jVHG5z1RC325zRNpO8S7ZnAUQVAn099Q0?purpose=inline)

**Pixel art**

Herné postavy, tilesety, sprite sheets, retro grafika.

[Guide to Concept Art for Games: Types and Styles Overview](https://images.openai.com/static-rsc-4/nqVxs1tEAWAcx_zo8mdvp75jHuLJK9vnUaqTyjLMz16kvZzNz80D3h9pCep9fGfan807kk7PgpfF1hWMjcT6vW7ts8Xw1uQGM_qOBTcvwghc4iRSCsHq8JK40GsEJuEqoKJ755htGT67PCMH1M4zk1xsGPmYHYFZu-kMTVo0nkE?purpose=inline)

**Game assets**

Koncepty postáv, prostredí, predmetov a rekvizít.

[Pin by Ebi Hanson on Birthday photoshoot | Fashion photography, High fashion photoshoot, Fashion photography editorial studio](https://images.openai.com/static-rsc-4/U-l8qIXqHRUMuuGLgQYyym-du_oDpU-Ii5DR49K-0Ss_qRfCW_DdI3_-8qur_Y6GXY2QjAD9cFehbZYh9j62DE3ZhOQt6tLLQ7KK659P65mQzu-pRDsss0i-FbnmiXi4ZDibzdn-KZY6AxBGEJy2ADD0c5heKHV2e3csTCzujP0?purpose=inline)

**Fashion**

Oblečenie, módne editoriály, outfity, katalógy.

[Booked for Food – Restaurant Photography Bootcamp](https://images.openai.com/static-rsc-4/HQz55CD9KbwzyrazanQaIQ_2B8cecBD9VJylcj_XN4P-5VXtxsOhfqb0nWdhu3RIyqT9oHF5O3A6UCWD-fJVGxBqi8tt_WSeZCCPhJql2BsRH1YIW72BpMyeuwg-pkHTgD9zmjferFiADfR6g0WJqgo-CqXEKU6v_lcfAyMfUFc?purpose=inline)

**Food photography**

Jedlá, recepty, menu, reklamné fotografie.

[Infographic | Marching to a new beat | TRI Advances](https://images.openai.com/static-rsc-4/KqSv45HLzLRMsUandrk4D8WH5Hgq8jJpATWXzBqBYwlz2B1ohj30taWGX7N4vmh2NyJVPJUBKxru0LSDzmiS90UN8-10O__dCdXRa-6w9ivaAn565opDJYO-KyoMh2dwfUpNgwqR-wXdHV2UTY8_SZCf809O21Jhinxt9Sj-5nA?purpose=inline)

**Edukačné ilustrácie**

Učebnice, schémy, vizuálne vysvetlenia.

[GyGinfographics | Dribbble](https://images.openai.com/static-rsc-4/YjtBTsDgU3xImc66i3FKHN-Rgmi5sHmwqI3QXgMgPi1TKDP5OvepHH3RWewFk54D2WhD2euUeZjY4HZgwyhO4wRc9zCPI9jqMWvCOoY4dAII2VdUyYmwS6cXbDf6andhOvQjPa6e-9PAKHRHamqWF7AmU5t9OTzIXhUUqh6YcMQ?purpose=inline)

**Technické ilustrácie**

Exploded views, montážne návody, vizualizácie.

Ďalšie samostatné špecializácie:

- Tetovanie a tattoo flash.
- Albumové obaly a hudobné vizuály.
- Komiksy a manga panely.
- Mapy a fantasy mapy.
- Vzory na textil a tapety.
- Návrhy tričiek a merch.
- Návrhy obalov a etikiet.
- Fotomanipulácie a surrealizmus.
- Reštaurovanie starých fotografií.
- Portréty domácich zvierat.

## **11. Špecialisti na úpravu obrázkov**

Toto je veľmi dôležité. Lenswright nemusí iba generovať obrázky. Mal by vedieť aj upravovať existujúce.

[AI Image Editor Free | Remove Objects, Change Backgrounds | Imgica AI](https://images.openai.com/static-rsc-4/HsJLVlJh21xgASbl_ck2MgOEHE7r594yZGIej1Q_bkJYO0uNlGFTk0w9JiP7-r4Y9ckGTWmSCeRBNtIDkn-69PBMpvDlaIkky_ap3t25vF5jWinzlFobMXPTou1E2MlUL0sGbDAVlUi_iT04LoS1c4f49Lap6KgyCcOKUDTnS0U?purpose=inline)

**Inpainting / Outpainting**

Odstránenie objektov, doplnenie častí obrázka, zmena oblečenia, rozšírenie fotografie.

Modely: FLUX.2 Klein, Qwen-Image Edit, SDXL Inpainting.

[8K Photo Enhancer Free – AI Image Upscaler Online](https://images.openai.com/static-rsc-4/xQxFjlGCFn2ycsASkK-FbMziKgsepM5AR4irBqRSYVTBWybYQqF_VDwFzFmwtCXKszUQ904UPxYcoRxZd0BL6bLNaOXwEv5Q7nc6dS4bA-IIjEZisKrL_hpAcoMjGmbZLH15QEkwGwKACMMGDu9rdMuFuBL62LKB9eFc7F8k32w?purpose=inline)

**Upscaling a detail restoration**

Zvýšenie rozlíšenia, doostrenie, rekonštrukcia detailov.

Modely: Real-ESRGAN, 4x-UltraSharp, SUPIR, SeedVR2.

[Free AI Background Remover – Remove Image Backgrounds Online](https://images.openai.com/static-rsc-4/owgirci6PnHciY_j_0IMo5cO6EXJTHLDe8yVd1og4c_REaGvIBX-_Bp3rvqBH8hnVnieULketR6Pg-Qts-7Gt2DjgXFGQ4ogaXcBwiwy4OVYsfLIadMiqpvuMDWXPfzokb6Ihb6usBGrzLcbfvS1MNYafsoBaSREd0bW7x92-iM?purpose=inline)

**Background Removal**

Odstránenie pozadia, transparentné PNG, výber objektov.

Modely: BiRefNet, SAM 2/3.

[Optimize Stable Diffusion 1.5: Top Techniques & Tips](https://images.openai.com/static-rsc-4/futcL_xOb8YAgvbXl8O1MrcqDGoHglsGtpX3pH3Z8ShbCy2qVPGRkeItYi9Al07dh4LFflWDQtZhWSh3v1mRgolumE9J4BxfEXLkBMP8SUFVsOGU2x_l351l6NmgMQHFNV5wKCI8oq9IzRkX4nxNzqh85Y5OhDgKZqS8j8LSX3s?purpose=inline)

**Pose / Composition Control**

Zachovanie pózy, kompozície, perspektívy alebo štruktúry.

Modely a technológie: ControlNet, OpenPose, IP-Adapter, Depth ControlNet.

[Restore Old Photos with AI Precision for Free | Adobe Firefly](https://images.openai.com/static-rsc-4/P2798nvma3V-pD3eMpPMS3J_3hzppJ6GMOElWM4OF6b7ucBf5HYiNbrJc4LpJEC_jxC6oEcA2k8Yxk3d1H76w3Fe0yBBwt18oN4dWMMql5aB1NSBAq-8MGinSZx-tKmRs3s8Clt8gTzOp8NyqG6EtEJsKRhxClsqdfb8pMyaOy0?purpose=inline)

**Photo Restoration**

Obnova starých fotografií, poškodených miest, tvárí a farieb.

Nástroje: CodeFormer, GFPGAN, SUPIR a inpainting.

Tieto nástroje sú často rovnako užitočné ako samotné generátory. ComfyUI už podporuje rôzne modelové rodiny, editáciu, maskovanie, referenčné obrázky, upscaling aj segmentáciu, takže môže slúžiť ako zdroj workflow inšpirácie pre Lenswright.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



## **12. 3D, textúry a herné assety**

Keďže Lenswright má byť aj kreatívny nástroj, zaradil by som sem:

- Text-to-Texture.
- Image-to-Texture.
- Seamless / tileable textures.
- PBR materiály: albedo, roughness, metallic, normal map.
- Skyboxy a HDRI.
- 3D objekty z obrázkov.
- Low-poly assety.
- Game-ready props.
- Character concept sheets.

[Game Texture: What It Is and How We Use It in Game Development](https://images.openai.com/static-rsc-4/oXtrMy4V4sDEURgUpfqrwdkrSsoBq5yOLaUkBtQlDsiBBgwU1CX4rXpnqqAPi9aKauzmGUr0KVtEk8r4v1W6qytmvQyB8wGpoaIVVwVFEejoIHByDXqIIKIiAwx7qtx_GnJm_6L7SHEBbNvQ7GIW86muuNNi6hDkhWU3yi88lCM?purpose=inline)

[Low Poly Game Assets AI Image Generator](https://images.openai.com/static-rsc-4/kYQrTES6Tgceg9hFXC2BQyGK_B4YM5e085EQP4R4kTzhdw4gVCNpE4x0dhhd1MMIlsOrxwgrpBVeIWRxa_kpHRK1RUGinKb8wp3wIF12UAaJZGAFJZx7a0FqR_XiaFUosK6oP-81Jw0uQ8RZ6dqYYGZ9ej8SXtMbnXIqdwQP5bQ?purpose=inline)

[6 Best Free AI 3D Model Generators for Text, Image & Video](https://images.openai.com/static-rsc-4/aUvbTKjApdzzhjTabuUXzQO_-9YY-S2Q-MB1na8Y00k3UBJ-lV87juXNFPoowi5-zqNsYyn7Uq5KHhYYsJ_BxrFyXYKK3RH1nlu1WF2RaGrUrcko3j1Imag0eNX2x0-v752xR6ptzEXkduNhjjGAxVtk_9zVszMbZX_-Bkgzcm0?purpose=inline)

15

Modely a nástroje:

- **Trellis 2** – image-to-3D a tvorba 3D objektov.
- **Hunyuan3D** – tvorba 3D assetov z obrázkov/textu podľa konkrétnej verzie.
- **TripoSplat** – 3D/3D reprezentácie podľa dostupnej implementácie.
- **SAM 3** – segmentácia objektov.
- **Depth Anything 3** – odhad hĺbky a priestorové workflow.
- **ComfyUI** – skladanie celého procesu.

Pri 3D by som oddelil kreatívne modely od CAD nástrojov. Model môže vytvoriť pekný mesh, ale to neznamená, že má presné rozmery, tolerancie alebo parametrickú geometriu.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub



## **13. Video a animácie – samostatná budúca sekcia**

[Image To Video For Fantasy Shots With Character Consistency | CinemaDrop](https://images.openai.com/static-rsc-4/HipPHIX8N7jHx1yqsTJtTCP0zEZGYE45CCIhvkBsOnGdsLZkP6SAsVJFSQyAq8jvIms5o2sx72FYYPA50lUorJpfvVd_xz1VYgZUsu8MQLOgj_ziJdFiSGNnXj8dnABjPABwRb9zuZ2PJLoQ3VJ9jPxLxwuQI1mY7quxdiZ8nl8?purpose=inline)

[Generador de videos de dibujos animados de IA | Crea historias animadas en minutos](https://images.openai.com/static-rsc-4/Mm5JIkcuHuo6W5YboB-CV7y9zuk3UVdZQwryb0I29gpTJVYzHx7AOLZUPW7EWlLpZQFApxQu0_uoaXnaaCM9CU08rPdzKIjDOtAARQbVVhYWOaeBMustBrMyvVZLlJeMkWG8H12uV26GMjNLbKWbekUVgW6sEeDNbe5vMdLqRek?purpose=inline)

[How to Turn a Product Photo into a Video Ad with AI | Sogni](https://images.openai.com/static-rsc-4/_r8sfilZehUX4jD1Z3Q6e3PcmfSvlp9QIOnXUg8_zn7IMNYbV4bl_2a13OXW2K8tI6AlWBYJMtjyAqGQm-yrGk5EjtWzlOkUSDq27dG9bnOjxBVH-0WE2Im14Y-srOayuEbCLIrfx31XtBBBJBG9X_M5OzSM0ZKlmm0ZEJbj69g?purpose=inline)

15

| Model            | Zameranie                                             |
| ---------------- | ----------------------------------------------------- |
| Wan 2.2          | Text/image-to-video                                   |
| HunyuanVideo 1.5 | Generovanie videa                                     |
| LTX-Video 2.3    | Video generovanie a práca s audiom                    |
| AnimateDiff      | Animácie zo Stable Diffusion workflow                 |
| SCAIL            | Špecializované animácie postáv podľa dostupnej verzie |

K tomu:

- Image-to-video.
- Text-to-video.
- Video-to-video.
- Animovanie statického obrázka.
- Lip sync.
- Motion transfer.
- Frame interpolation.
- Video upscaling.

Toto by som však zatiaľ držal ako samostatný voliteľný balík, pretože nároky na pamäť a úložisko môžu byť výrazne vyššie než pri obrázkoch.

# **14. Aké modely by som reálne zaradil do prvého katalógu Lenswright**

Neodporúčam hneď sťahovať desiatky modelov. Radšej vytvoriť katalóg s množstvom dostupných špecialistov a niekoľkými odporúčanými modelmi na začiatok.

Moja odporúčaná prvá zostava

| Priorita | Model / nástroj   | Kategória                        |
| -------- | ----------------- | -------------------------------- |
| 1        | Z-Image Turbo     | Realizmus, všeobecné generovanie |
| 2        | FLUX.2 Klein 4B   | Generovanie a editácia           |
| 3        | NoobAI-XL         | Anime                            |
| 4        | Animagine XL 4.0  | Anime                            |
| 5        | Juggernaut XL     | Fotorealizmus                    |
| 6        | Qwen-Image        | Text, plagáty, dizajn            |
| 7        | Ming-Image-Design | Grafický dizajn                  |
| 8        | Real-ESRGAN       | Upscaling                        |
| 9        | BiRefNet          | Odstraňovanie pozadia            |
| 10       | SAM 2/3           | Segmentácia                      |
| 11       | ControlNet        | Kontrola kompozície              |
| 12       | IP-Adapter        | Referenčné obrázky               |
| 13       | Trellis 2         | Image-to-3D                      |
| 14       | Hunyuan3D         | 3D assety                        |

Niektoré modely sú väčšie a náročnejšie, než naznačuje samotný počet parametrov. Napríklad Qwen-Image 2512 má približne 20B parametrov a jeho kompletný workflow potrebuje viac pamäte než samotný generátor. Preto by som ho neponúkal ako automaticky dostupný na každom zariadení.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+2



## **15. Ako by som to rozdelil v samotnom Lenswright UI**

Namiesto obyčajného zoznamu modelov by som vytvoril kreatívne pracovné priestory:

# **Lenswright Creative Studio**

Návrh používateľského rozhrania

[Draw anime art illustration professionally for you by Adocenzie | Fiverr](https://images.openai.com/static-rsc-4/9x83I3oVcxVIl5B7oV6qHoqHX6eU9W9kPLNrxEu64oZ8utlO-8hYQOuc5x9nhjBl4wLIV91X7hmus3jEMbuaUWEdZcd5a92rQ_Q2Q3lVf1WZh5GjxFpP-PYRz7JDr3wzO9mabiMPaZdP0OBMs1OvNo7PSAkE6SfFXR4j2aAGe_M?purpose=inline)

**Anime Studio**

Anime, manga, postavy, LoRA

[How to Get Stunning Outdoor Headshots: Simple Tips That Work](https://images.openai.com/static-rsc-4/Ba8CX_28MnMP7y9zKyLvxe7Coq198XPgmfaodcx7pHVP1S-IgY8owHQZ4YIwAUPm-HHyYoiyCKF113d4i0Fi7u4ZxVFgcLNVyTuhqhYKz4GnqEKESWsvYxk8dk0R67c8ObhD05yP_DG2eZu7O2f3povO22eZ0acPEunZV969ql4?purpose=inline)

**Realism Studio**

Portréty, fotografie, scény

[Sliqe | Modern Luxury Fashion Brand Identity :: Behance](https://images.openai.com/static-rsc-4/tMjfcD1FmTFTYb4kYmWwM_3i0l-4fNXRswL9ggtFOm0MM3gws0_q7mQE7sZqZFgw2nnHwnqZOz1dgyMgAXrWhRXliiPt9BOAIjG0qvoKrFFcJ9ZbvwJicOXIGWqvdMG-BV4mUIa14b51pnT8Pf6U8xf5D3CShJEj5WMBQSHx4zo?purpose=inline)

**Brand Studio**

Logá, branding, vizitky

[THE GRID :: Behance](https://images.openai.com/static-rsc-4/3t_jWkQdNSev20Q23rzzwgMPf70Esn13IbTpTdUC6oMSx5_V_eOVwRmtt0x9LHyLqbTiv6BgDINlKEGZhOAR0JDuEyHeza1h45jFU8Jno7Kp0JEj3AYjwYjrfrMh6Ea8DMS17W72l6YJZYWTn_iqAsJyp72altjAZwT35sHPIc0?purpose=inline)

**Graphic Studio**

Plagáty, bannery, reklamy

[Why Investing in 3D Renderings Can Transform Your Architectural Project - Knut - Agency & Portfolio Framer Template](https://images.openai.com/static-rsc-4/_9f2P_EBVY6W8BcxJBDFjFkpuLWncWcUL7XyTKmQH3xGD10uviWh02X3YNfY9dOIwKbX2RBhJ-8-AKrodNHwbsCTf-93Otcu_MF8-qWyElxdzBKBXaZIndQZuTX6l4qyQOeNYs4moV_zxyvH9Ab2EyDLjrnC-uQoi2ItSTXY6H8?purpose=inline)

**Architecture Studio**

Interiéry, fasády, záhrady

[Analytics Mobile Admin Dashboard UI by Omar Faruk on Dribbble](https://images.openai.com/static-rsc-4/x-mPp3f9M20Y6Q2wCRoFHem7EtvyezmJ4aD6LboBQzkKmAqNWrwiCM1DmKz-K0CsQ6k652hClkWASNvSShL8UM3IhTDDpyZprDQpqXez8ucjSVqCjukxp4C0MijSFGltEH8qO8t1DP2i4O-eTTlTwjaQJtRktzFd4RKyNxR487w?purpose=inline)

**UI/UX Studio**

Aplikácie, weby, dashboardy

[Digital illustration - Hire a Freelance Illustrator Services | Fiverr](https://images.openai.com/static-rsc-4/mdreLeOEAhDsabJpKx-vvtvoAMLm-Mf_OfzyAL6pOhVL3sPd9LjoaPYTlKGjwliVZtsaQXQD0cNXvIyu8lMC_KcSU3G-O_WXwldO2yJnW6BSY1GJ6O2t7On3Wly7HkAIb3Wg05CC9SeXF9QwLYru0yX2-nGAvDWb33lJpCBB0Fs?purpose=inline)

**Game Art Studio**

Postavy, assety, textúry

[Camera Object Free Stock Photo - StockSnap.io](https://images.openai.com/static-rsc-4/ELyp-xWFBgr7K4fq1L7idKbKLxCTMMlKZ3Fd2bUShuDDO3k1ZRnNQS4KTVQGvUtQ_bIh9yWnzOdr-I03TP8WOOMS2D3kidzxbEYUOzXdw_7LegjJSTq4a8Uqy2Nr2XRmjVGgw598xkKcbajkcrv1-UevEtCqi6_IRDYVZMoXuHA?purpose=inline)

**3D Studio**

Image-to-3D, objekty, materiály

## **Image Tools**

Upscale

Inpainting

Outpainting

Background Removal

Face Restore

Segmentation

ControlNet

Image Editing

### **16. Dôležité: Lenswright by mal mať aj inteligentný výber modelu**

Používateľ nemusí vedieť, čo je SDXL, FLUX, LoRA, ControlNet alebo IP-Adapter.

Namiesto toho zadá:

> Vytvor mi logo pre firmu, ktorá sa zaoberá solárnymi panelmi a batériami. Chcem minimalistický moderný dizajn, kombináciu tmavomodrej a zelenej.

Lenswright:

1. Rozpozná úlohu ako Logo & Branding.
2. Zistí, ktoré modely a nástroje sú kompatibilné s hardvérom.
3. Vyberie vhodný model na grafické koncepty.
4. Pripraví prompt a prípadne farebnú paletu.
5. Vygeneruje niekoľko návrhov.
6. Umožní iteráciu a následné vektorové spracovanie.

To isté pre anime, fotografiu, interiér alebo herné assety.

**Ešte jedna vec, ktorú by som považoval za zásadnú: modely musia mať licenčné metadáta.** Nestačí informácia, že sú open-source alebo open-weight. Niektoré povoľujú komerčné výstupy, iné obmedzujú komerčné použitie samotných váh alebo distribúciu. Napríklad pri NoobAI a Anima treba licenciu kontrolovať pred zaradením do komerčného workflow.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://insiderllm.com\&sz=32)

insiderllm.com+2



## **17. Čo by som ešte pridal do modelového katalógu**

Každý model by mal mať vlastnú kartu s týmito údajmi:

- Typ úlohy a špecializácia.
- Rodina modelu a kompatibilné LoRA.
- Minimálna a odporúčaná RAM/VRAM.
- Podporované runtimes a backendy.
- Podporované platformy.
- Veľkosť stiahnutia a diskové nároky.
- Rýchlosť – skutočné benchmarky podľa zariadenia.
- Kvalita a limity.
- Licencia a komerčné obmedzenia.
- Zdroj a verzia modelu.
- Dostupné workflow a príklady.

**Môj najdôležitejší návrh:** vytvoril by som systém *Creative Profiles*. To znamená, že používateľ si nevyberá iba model, ale celý funkčný balík:

`Anime Profile = NoobAI + kompatibilné LoRA + sampler + prompt šablóny + upscale workflow`

`Logo Profile = Qwen/Ming + LLM prompt assistant + SVG workflow + export`

`Photo Profile = Z-Image + image editing + face restoration + upscale`

Takto vieš pridať novú špecializáciu bez toho, aby si musel zakaždým prerábať hlavné aplikácie.

Ako referenciu pre katalóg a workflow by som sledoval predovšetkým [ComfyUI](https://github.com/comfy-org/comfyui?utm_source=chatgpt.com), [Hugging Face model katalóg](https://huggingface.co/models?pipeline_tag=text-to-image\&utm_source=chatgpt.com) a [Qwen-Image](https://github.com/QwenLM/Qwen-Image?utm_source=chatgpt.com).

**Ďalší krok, ktorý by mal veľký zmysel:** pripraviť kompletný `CREATIVE_MODELS_CATALOG.md` pre Lenswright – s desiatkami konkrétnych modelov, ich oficiálnymi repozitármi, licenciami, nárokmi na hardvér, kompatibilitou a prioritou implementácie.