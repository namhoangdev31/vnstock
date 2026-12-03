"""DNSE OpenAPI gateway wrapper (dnse-sdk-openapi) invoked via PyO3."""

from __future__ import annotations

import json
import os
from datetime import datetime, timedelta
from typing import Any
from zoneinfo import ZoneInfo

VN_TZ = ZoneInfo("Asia/Ho_Chi_Minh")

INDEX_CODE_MAP: dict[str, str] = {
    "vnindex": "VNINDEX",
    "hose": "VNINDEX",
    "vni": "VNINDEX",
    "vn30": "VN30",
    "hnx": "HNX",
    "hnxindex": "HNX",
    "hnx-index": "HNX",
    "hnx30": "HNX30",
    "upcom": "UPCOM",
    "upcomindex": "UPCOM",
}


def fetch_dnse_market_breadth(index_code: str = "VNINDEX") -> str:
    """Fetch latest market index snapshot via dnse-sdk-openapi as JSON string."""
    api_key = os.getenv("DNSE_API_KEY", "").strip()
    api_secret = os.getenv("DNSE_API_SECRET", "").strip()
    if not api_key or not api_secret:
        return json.dumps({"available": False, "reason": "DNSE credentials not configured"})

    from dnse import DNSEClient

    norm_code = INDEX_CODE_MAP.get((index_code or "").strip().lower(), index_code.strip().upper())
    client = DNSEClient(api_key=api_key, api_secret=api_secret)
    now = datetime.now(VN_TZ)
    for delta in range(5):
        target_d = now.date() - timedelta(days=delta)
        if target_d.weekday() >= 5:
            continue
        t1 = int(datetime(target_d.year, target_d.month, target_d.day, 8, 30, tzinfo=VN_TZ).timestamp())
        t2 = int(datetime(target_d.year, target_d.month, target_d.day, 15, 30, tzinfo=VN_TZ).timestamp())
        try:
            code, body = client.get_market_index(
                norm_code, from_date=t1, to_date=t2, limit=200, order="DESC"
            )
            if code == 200 and body:
                items: list[Any] = body if isinstance(body, list) else body.get("data", [])
                if items:
                    return json.dumps({"available": True, "index_code": norm_code, "items": items})
        except Exception:
            continue

    return json.dumps({"available": False, "index_code": norm_code, "items": []})
