"""Engine initialization and real inpaint delegation.

diffusion_server.py keeps model state in module globals. init_diffusion_engine()
initializes its registry in lazy mode through diffusion_server.ensure_registry()
(no weights loaded) and is called once at unified_server startup, never on
import. Without torch/diffusers it returns False and callers use the
placeholder fallback.
"""
import base64
import logging

logger = logging.getLogger(__name__)
_inited = False


def _have_torch():
    try:
        import diffusers  # noqa: F401
        import torch  # noqa: F401
        return True
    except Exception:
        return False


def init_diffusion_engine() -> bool:
    global _inited
    if _inited:
        return True
    if not _have_torch():
        return False
    try:
        import diffusion_server as ds
        # diffusion_server owns the argparse defaults for embedded use, so the
        # registry is initialised through one code path (no second Namespace
        # that can drift out of sync with the CLI).
        ds.ensure_registry()
        # NSFW safety checker is ON by default (enforced). The user can disable
        # it via the --disable-safety-checker CLI flag or the settings page if
        # they want unfiltered output for local testing.
        _inited = True
        return True
    except Exception as e:
        logger.warning(f"diffusion engine init failed: {str(e)[:160]}")
        return False


def _is_engine_ready() -> bool:
    if not _inited or not _have_torch():
        return False
    try:
        from unified.models import diffusion_engine
        return diffusion_engine.is_ready()
    except Exception:
        return False


def try_real_inpaint(image_b64, mask_b64, prompt, model_id,
                     strength=0.75, steps=0, force_engine=False):
    """Return the resulting image b64 from the real pipeline, or None (echo fallback).

    ValueError on bad base64 input — always, even without the engine (validation first)."""
    try:
        base64.b64decode(image_b64)
        base64.b64decode(mask_b64)
    except Exception as e:
        raise ValueError(f"bad base64 image/mask: {e}")
    if not _is_engine_ready():
        if force_engine:
            raise RuntimeError("diffusion engine not initialized")
        return None
    from unified.models import diffusion_engine
    out = diffusion_engine.inpaint(
        model_id, image_b64, mask_b64, prompt or "",
        strength=strength, steps=steps)
    if isinstance(out, dict) and out.get("image"):
        return out["image"]
    return None
