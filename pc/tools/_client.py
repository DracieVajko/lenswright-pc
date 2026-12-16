"""Shared HTTP helpers for the manual test scripts.

The server protects /v1 with LENSWRIGHT_API_TOKEN when it is set. These
scripts must forward it like the app does, otherwise every request fails
with 401 on a secured server.
"""
import os


def auth_headers() -> dict[str, str]:
    token = os.environ.get("LENSWRIGHT_API_TOKEN", "").strip()
    return {"Authorization": f"Bearer {token}"} if token else {}
