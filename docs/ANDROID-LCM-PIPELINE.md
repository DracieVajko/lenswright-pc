# Android LCM prompt-to-image pipeline

Static trace of the working Android image path (`LcmOnnxEngine.kt`). No model
was run for this document; the grey-stripe bug remains unverified.

## Model directory

```text
<model>/
  tokenizer/            CLIP BPE vocabulary and merges
  text_encoder/model.onnx
  unet/model.onnx
  vae_decoder/model.onnx
  vae_encoder/model.onnx   optional (img2img/inpaint)
```

## Text path

1. `generate()` receives prompt, negative prompt, size, steps, guidance, seed.
2. `tokenize()` applies CLIP BPE (`bpeEncode`) and pads/truncates.
3. `encodePrompt()` runs the text encoder session and returns a float array.
4. The negative prompt is encoded the same way when guidance needs it.

## Denoise path

1. `computeTimesteps(steps)` builds the LCM schedule.
2. `denoise()` starts from seeded noise and loops over timesteps.
3. `runUnet()` feeds latents, timestep and guidance embedding to the UNet.
4. `stepScheduler()` applies the LCM update.
5. Latents stay in NCHW float arrays throughout.

## Decode path

1. `decodeLatents()` runs `vae_decoder/model.onnx`.
2. `detectVaeLayout()` determined NCHW vs NHWC once at init with a dummy run.
3. Pixels are clipped and converted to an ARGB `Bitmap`.
4. `generate()` returns the bitmap; the API encodes it as PNG base64.

## Img2img and inpaint

- `img2img()` uses `encodeLatents()` with `vae_encoder/model.onnx` plus a
  strength-scaled schedule.
- `inpaint()` builds `maskToLatent()`, denoises, decodes, then `colorize()`
  blends the unmasked region back.

## Validation gaps

- `decodeLatents()` returns null on a failed session, but does not check for
  NaN/Inf, constant frames or flat rows.
- No tensor shape/dtype/layout trace is emitted at each step.
- No golden image with a fixed model revision, prompt, seed and scheduler.
- CPU, NNAPI and QNN paths are not compared for layout or numerical drift.

These gaps are why the MediaTek grey-stripe issue cannot yet be attributed to a
specific stage. `pc/unified/pipeline_trace.py` provides the checks to add.

## Evidence

- `android/app/src/main/java/eu/dracievajko/lenswright/LcmOnnxEngine.kt`
  (`init`, `generate`, `denoise`, `runUnet`, `stepScheduler`, `decodeLatents`)
- `android/app/src/main/java/eu/dracievajko/lenswright/ApiServer.kt`
  (`/v1/images/generations`, `/v1/images/edits`, `/v1/images/inpaint`)
