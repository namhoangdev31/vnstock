"""Stateless wrappers around Python-only libraries (vnstock, pandas) with multi-source fallback."""

from __future__ import annotations

import json
import os
import sys
import threading
import time
from typing import Any

DEFAULT_SOURCES = ("VCI", "KBS", "MSN")
_RATE_LOCK = threading.Lock()
_LAST_CALL_TS = 0.0
_MIN_DELAY_SEC = float(os.getenv("VNSTOCK_REQUEST_MIN_DELAY", "0.25"))


def _respect_rate_limit() -> None:
    global _LAST_CALL_TS
    with _RATE_LOCK:
        now = time.monotonic()
        elapsed = now - _LAST_CALL_TS
        if elapsed < _MIN_DELAY_SEC:
            time.sleep(_MIN_DELAY_SEC - elapsed)
        _LAST_CALL_TS = time.monotonic()


def _df_to_json(df: Any) -> str:
    if df is None:
        return "[]"
    try:
        if getattr(df, "empty", False):
            return "[]"
        return str(df.to_json(orient="records", date_format="iso"))
    except Exception:
        return "[]"


def _source_order(preferred: str | None) -> tuple[str, ...]:
    if not preferred:
        return DEFAULT_SOURCES
    pref = preferred.strip().upper()
    rest = [s for s in DEFAULT_SOURCES if s != pref]
    return (pref, *rest)


def runtime_status() -> dict[str, Any]:
    """Return embedded Python runtime, vnstock, and dnse SDK availability."""
    try:
        import vnstock  # noqa: F401

        vnstock_ok = True
    except Exception:
        vnstock_ok = False

    try:
        import dnse  # noqa: F401

        dnse_ok = True
    except Exception:
        dnse_ok = False

    return {
        "available": True,
        "python_version": sys.version.splitlines()[0],
        "executable": sys.executable,
        "vnstock_installed": vnstock_ok,
        "dnse_sdk_installed": dnse_ok,
        "bridge_package": "vistocks_py_bridge",
    }


def fetch_symbols(exchange: str | None = None, source: str = "VCI") -> str:
    """Fetch listed symbols from vnstock.Listing with multi-source fallback."""
    from vnstock import Listing

    for src in _source_order(source):
        try:
            _respect_rate_limit()
            listing = Listing(source=src)
            df = listing.symbols_by_exchange()
            if df is None or getattr(df, "empty", False):
                continue
            if exchange:
                ex = exchange.strip().upper()
                if "exchange" in df.columns:
                    df = df[df["exchange"].astype(str).str.upper() == ex]
            return _df_to_json(df)
        except Exception:
            continue
    return "[]"


def fetch_quote_history(
    symbol: str,
    start: str,
    end: str,
    interval: str = "1D",
    source: str = "VCI",
) -> str:
    """Fetch historical OHLCV bars from vnstock.Quote with multi-source fallback."""
    from vnstock import Quote

    sym = symbol.strip().upper()
    for src in _source_order(source):
        try:
            _respect_rate_limit()
            quote = Quote(symbol=sym, source=src)
            df = quote.history(start=start, end=end, interval=interval)
            if df is not None and not getattr(df, "empty", False):
                return _df_to_json(df)
        except Exception:
            continue
    return "[]"


def fetch_quote_intraday(
    symbol: str,
    page_size: int = 100,
    source: str = "VCI",
) -> str:
    """Fetch intraday matched ticks from vnstock.Quote with fallback."""
    from vnstock import Quote

    sym = symbol.strip().upper()
    for src in _source_order(source):
        try:
            _respect_rate_limit()
            quote = Quote(symbol=sym, source=src)
            df = quote.intraday(page_size=page_size)
            if df is not None and not getattr(df, "empty", False):
                return _df_to_json(df)
        except Exception:
            continue
    return "[]"


def fetch_financials(
    symbol: str,
    report_type: str = "income_statement",
    period: str = "quarter",
    source: str = "VCI",
) -> str:
    """Fetch financial statements or ratios from vnstock.Finance with fallback."""
    from vnstock import Finance

    sym = symbol.strip().upper()
    for src in _source_order(source):
        try:
            _respect_rate_limit()
            fin = Finance(symbol=sym, source=src)
            if report_type == "balance_sheet":
                df = fin.balance_sheet(period=period)
            elif report_type == "cash_flow":
                df = fin.cash_flow(period=period)
            elif report_type == "ratio":
                df = fin.ratio(period=period)
            else:
                df = fin.income_statement(period=period)
            if df is not None and not getattr(df, "empty", False):
                return _df_to_json(df)
        except Exception:
            continue
    return "[]"


def fetch_company_overview(symbol: str, source: str = "VCI") -> str:
    """Fetch company overview metadata from vnstock.Company with fallback."""
    from vnstock import Company

    sym = symbol.strip().upper()
    for src in _source_order(source):
        try:
            _respect_rate_limit()
            comp = Company(symbol=sym, source=src)
            df = comp.overview()
            if df is not None and not getattr(df, "empty", False):
                return _df_to_json(df)
        except Exception:
            continue
    return "[]"


def fetch_retail_macro() -> str:
    """Fetch domestic/global gold prices and USD/VND exchange rates via vnstock.Retail."""
    from vnstock import Retail

    _respect_rate_limit()
    retail = Retail()
    payload: dict[str, Any] = {"gold": [], "exchange_rate": []}
    try:
        payload["gold"] = json.loads(_df_to_json(retail.gold()))
    except Exception:
        payload["gold"] = []
    try:
        payload["exchange_rate"] = json.loads(_df_to_json(retail.exchange_rate()))
    except Exception:
        payload["exchange_rate"] = []
    return json.dumps(payload)
