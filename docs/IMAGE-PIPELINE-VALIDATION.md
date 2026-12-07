# Image pipeline validation

`pc/unified/pipeline_trace.py` is instrumentation, not a fix for the MediaTek
grey-stripe bug. The bug is still **unverified**: no affected device was
available for a reproduction run.

## What it records

For each stage (`tokenizer`, `text_encoder`, `latents`, `denoiser`, `scheduler`,
`vae_decode`, `bitmap`) it captures:

- shape, dtype, strides and inferred layout (NCHW/NHWC/CHW/HWC/HW);
- min, max, mean;
- NaN and Inf counts;
- backend and caller metadata.

`PipelineTrace.to_dict()` is JSON-serialisable. `PipelineTrace.failures()`
lists any stage with non-finite values.

## Validation

`validate_image(array, value_range)` rejects:

- NaN or Inf;
- values outside the expected range;
- a constant image;
- an image where at least 98% of rows are flat (a grey-stripe symptom).

A rejected image must never be returned as a success. The result carries
`validated: false`; validation here is a property check, not a claim that the
image is visually good.

`compare_golden(actual, golden, tolerance)` reports max/mean absolute
difference and PSNR for fixed-seed regression tests.

## Status

- Pure checks and trace serialisation: tested (9 tests).
- Wired into the PC ONNX LCM VAE decode: a NaN, Inf, constant or mostly-flat
  frame raises instead of being returned as success.
- Wired into the Torch/Diffusers pipeline and the Android engines: **not yet**.
  That needs a real model run and is the next step for the MediaTek
  investigation.
- Golden images from a fixed model revision: **not recorded**.

## Commands

```powershell
cd pc
python -m pytest -q tests/test_pipeline_trace.py
```
