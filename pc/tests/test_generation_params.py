"""Seed and steps overrides on /v1/images/generations.

These are request-contract tests: they do not load weights. The diffusion
module is imported only when torch is available, matching test_engine.py.
"""
import pytest

pytest.importorskip("torch")

import diffusion_server as ds


def test_image_request_accepts_seed_and_steps():
    req = ds.ImageRequest(prompt="a cat", seed=42, steps=6)
    assert req.seed == 42
    assert req.steps == 6


def test_resolve_steps_explicit_override_wins_and_clamps():
    assert ds._resolve_steps("medium", 6) == 6
    assert ds._resolve_steps("low", 3) == 3
    assert ds._resolve_steps("high", 1000) == 100


def test_resolve_steps_falls_back_to_quality(monkeypatch):
    class Args:
        steps = 8

    monkeypatch.setattr(ds, "_args", Args())
    assert ds._resolve_steps("low", None) == 4
    assert ds._resolve_steps("medium", None) == 8
