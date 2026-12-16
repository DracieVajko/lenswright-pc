"""Lenswright unified server library (formerly Prism).

The Prism -> Lenswright environment alias is an explicit startup helper:
``apply_env_alias()`` copies ``PRISM_*`` variables to ``LENSWRIGHT_*`` when the
new name is unset. Call it once at process startup (unified_server does);
importing the package no longer mutates the process environment.

The literal ``PRISM_`` prefix below is the whole point of this module: it is the
one place in the codebase that must keep the old name, otherwise existing
``settings.local.json`` files, launchers and systemd units lose their settings.
"""
from __future__ import annotations

import os

_OLD_PREFIX = "PRISM_"
_NEW_PREFIX = "LENSWRIGHT_"


def apply_env_alias() -> None:
    """Copy PRISM_* env vars to LENSWRIGHT_* where the new name is unset."""
    for old_key, old_value in list(os.environ.items()):
        if old_key.startswith(_OLD_PREFIX):
            new_key = _NEW_PREFIX + old_key[len(_OLD_PREFIX):]
            if new_key not in os.environ:
                os.environ[new_key] = old_value
