"""The one public way into the diffusion engine.

unified code used to read diffusion_server's private globals (``_pipe``,
``_REGISTRY``, ``_model_id``) and call ``_generate_locked`` /
``_inpaint_locked`` / ``_run_edit`` directly. That coupled the unified layer
to the legacy server's internal state layout. Everything that needs those
internals now goes through this facade; diffusion_server keeps owning them.

Every operation takes the tracked model lock, because the underlying bodies
document that the caller must hold it in lazy mode.
"""
from __future__ import annotations

import uuid


def _ds():
    """Import the legacy server lazily: it pulls torch and the registry."""
    import diffusion_server
    return diffusion_server


def is_ready() -> bool:
    """True when a pipeline or a registry entry is available."""
    ds = _ds()
    return getattr(ds, "_pipe", None) is not None or bool(getattr(ds, "_REGISTRY", {}))


def loaded_model_id() -> str:
    """Id of the resident diffusion model, or '' when none is loaded."""
    return getattr(_ds(), "_model_id", "") if is_ready() else ""


def unload() -> None:
    """Free the resident pipeline, if any (idle unload / engine switch)."""
    ds = _ds()
    if getattr(ds, "_pipe", None) is not None:
        ds.unload_current_model()


def registry() -> dict:
    return _ds().ensure_registry()


def load(model_id: str, pixels: int = 0) -> dict:
    """Profile, plan and load one model; returns the device plan."""
    ds = _ds()
    with ds._tracked_model_lock():
        ds._apply_profile(model_id)
        plan = ds._plan_device(model_id, pixels)
        ds.load_model(device=plan["device"], dtype=plan["dtype"])
    return plan


def generate(model_id: str, prompt: str, size: str, quality: str,
             pixels: int = 0, request_id: str = "") -> dict:
    """Text-to-image with the resident diffusion model."""
    ds = _ds()
    rid = request_id or f"unified-{uuid.uuid4().hex[:8]}"
    req = ds.ImageRequest(model=model_id, prompt=prompt, size=size,
                          quality=quality, n=1, request_id=rid)
    with ds._tracked_model_lock():
        ds.ensure_model_loaded(model_id, pixels)
        return ds._generate_locked(req)


async def edit(model_id: str, prompt: str, image: bytes, size: str,
               quality: str, strength: float, pixels: int = 0,
               request_id: str = "") -> dict:
    """Image-to-image edit of raw image bytes."""
    ds = _ds()
    rid = request_id or f"unified-{uuid.uuid4().hex[:8]}"
    with ds._tracked_model_lock():
        ds.ensure_model_loaded(model_id, pixels)
        return await ds._run_edit(prompt, image, 1, size, quality,
                                  strength, "b64_json", rid)


def inpaint(model_id: str, image_b64: str, mask_b64: str, prompt: str,
            strength: float = 0.75, steps: int = 0) -> dict:
    """Inpaint a base64 image with a base64 mask."""
    ds = _ds()
    req = ds.InpaintRequest(
        image=image_b64, mask=mask_b64, prompt=prompt or "",
        strength=float(strength or 0.75), steps=int(steps or 0),
        model=model_id or "", request_id=f"unified-{uuid.uuid4().hex[:8]}",
    )
    with ds._tracked_model_lock():
        ds.ensure_model_loaded(model_id)
        return ds._inpaint_locked(req)
