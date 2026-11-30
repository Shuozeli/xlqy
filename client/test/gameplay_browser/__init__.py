import os

from .driver import GameBrowser


def static_asset_base(fallback: str) -> str:
    """Static `assets/` origin of the page under test.

    The game server serves no art (db643371b), so browser harnesses take the
    asset origin from `XLQY_STATIC_ASSET_BASE` (set by the Rust E2E support
    module, tests/support/browser_env.rs) and use `fallback` only when unset.
    """
    return (os.environ.get("XLQY_STATIC_ASSET_BASE") or fallback).rstrip("/")


__all__ = ['GameBrowser', 'static_asset_base']
