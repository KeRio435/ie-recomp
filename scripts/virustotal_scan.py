#!/usr/bin/env python3
"""Submit release artifacts to VirusTotal (API v3) and generate verification reports.

Respects VirusTotal's free API tier limits (4 requests/minute, 500/day):
- Queries GET /api/v3/files/{sha256} first and reuses existing ``last_analysis_stats``
  without re-uploading already-analyzed files.
- Files <= 32 MiB are uploaded directly to POST /api/v3/files.
- Files > 32 MiB and <= 650 MiB use a one-time URL from GET /api/v3/files/upload_url.
- HTTP 409 Conflict ("already being submitted") queues the file for SHA-256 report
  polling via GET /api/v3/files/{sha256} instead of failing the file.
- Consecutive API requests are spaced by at least ``--interval`` seconds (default 16 s),
  and HTTP 429 responses back off automatically before retrying.
- Permanent 4xx errors during polling stop polling immediately instead of burning quota.
- Never fails a release workflow when ``VIRUSTOTAL_API_KEY`` is unset or when
  VirusTotal returns an API/network error (exits 0 with a GitHub Actions notice/warning).

Usage:
    VIRUSTOTAL_API_KEY=... python3 scripts/virustotal_scan.py \\
        --markdown vt.md --summary-file IE-Recomp-Launcher-X.Y.Z-VIRUSTOTAL.txt published/*
    python3 scripts/virustotal_scan.py --dry-run --markdown vt.md published/*
"""

from __future__ import annotations

import argparse
import dataclasses
import hashlib
import http.client
import json
import os
import ssl
import sys
import time
import urllib.parse
import uuid
from pathlib import Path
from typing import Callable, Iterable, Sequence

DEFAULT_API_BASE = "https://www.virustotal.com/api/v3"
GUI_FILE_URL = "https://www.virustotal.com/gui/file"
MARKER = "<!-- virustotal -->"
DEFAULT_POLICY_URL = "https://github.com/NassCT/ie-recomp/blob/main/CODE_SIGNING.md"

DIRECT_UPLOAD_LIMIT = 32 * 1024 * 1024  # 32 MiB
MAX_UPLOAD_LIMIT = 650 * 1024 * 1024  # 650 MiB (VirusTotal large-file limit)

DEFAULT_MIN_INTERVAL = 16.0  # seconds (<= 4 requests/min with safety margin)
DEFAULT_RETRY_429_WAIT = 60.0  # seconds
DEFAULT_POLL_TIMEOUT = 900.0  # seconds
DEFAULT_HTTP_TIMEOUT = 600.0  # seconds
STREAM_CHUNK_SIZE = 64 * 1024  # 64 KiB
USER_AGENT = "IE-Recomp-CI/1.0"


class VirusTotalError(Exception):
    """Base error raised on VirusTotal API failures."""


class VirusTotalAuthError(VirusTotalError):
    """Raised when VirusTotal rejects the API key (HTTP 401/403)."""


class VirusTotalHttpError(VirusTotalError):
    """Raised when VirusTotal returns a non-2xx HTTP status."""

    def __init__(self, status: int, message: str) -> None:
        super().__init__(f"HTTP {status}: {message}" if message else f"HTTP {status}")
        self.status = status
        self.detail = message


@dataclasses.dataclass
class ScanResult:
    """Verification outcome for a single release artifact."""

    path: Path
    filename: str
    size: int
    sha256: str
    permalink: str
    status: str  # completed | pending | dry_run | too_large | skipped | error
    summary: str
    analysis_id: str | None = None
    stats: dict[str, int] | None = None
    poll_mode: str | None = None  # "analysis" | "file"

    def to_dict(self) -> dict[str, object]:
        return {
            "filename": self.filename,
            "size": self.size,
            "sha256": self.sha256,
            "permalink": self.permalink,
            "status": self.status,
            "summary": self.summary,
            "analysis_id": self.analysis_id,
            "stats": self.stats,
        }


def compute_sha256(path: Path, chunk_size: int = 1024 * 1024) -> str:
    """Return the lowercase hexadecimal SHA-256 digest of ``path``."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while True:
            chunk = handle.read(chunk_size)
            if not chunk:
                break
            digest.update(chunk)
    return digest.hexdigest()


def file_permalink(sha256: str) -> str:
    """Return the public VirusTotal web report permalink for ``sha256``."""
    return f"{GUI_FILE_URL}/{sha256}"


def _extract_int_stats(raw_stats: object) -> dict[str, int] | None:
    if not isinstance(raw_stats, dict):
        return None
    parsed = {
        str(k): v
        for k, v in raw_stats.items()
        if isinstance(v, int) and not isinstance(v, bool)
    }
    return parsed or None


def _has_engine_results(stats: dict[str, int] | None) -> bool:
    if not stats:
        return False
    return sum(v for v in stats.values() if v >= 0) > 0


def format_stats(stats: dict[str, object] | None) -> str:
    """Format a VirusTotal analysis stats object into a concise summary line."""
    int_stats = _extract_int_stats(stats)
    if not int_stats:
        return "analysis completed"
    malicious = int_stats.get("malicious", 0)
    suspicious = int_stats.get("suspicious", 0)
    undetected = int_stats.get("undetected", 0)
    total = sum(v for v in int_stats.values() if v >= 0)
    return (
        f"{malicious} malicious, {suspicious} suspicious, "
        f"{undetected} undetected (of {total} engines)"
    )


def _extract_error_message(body: bytes) -> str:
    """Extract VirusTotal's JSON error message if present."""
    if not body:
        return ""
    try:
        payload = json.loads(body.decode("utf-8", errors="replace"))
    except ValueError:
        return body.decode("utf-8", errors="replace").strip()[:200]
    if isinstance(payload, dict):
        error = payload.get("error")
        if isinstance(error, dict):
            msg = error.get("message") or error.get("code")
            if isinstance(msg, str):
                return msg.strip()[:200]
    return ""


def _parse_retry_after(value: str | None, default: float) -> float:
    """Parse an HTTP Retry-After header in seconds, falling back to ``default``."""
    if not value:
        return default
    try:
        seconds = float(value.strip())
    except ValueError:
        return default
    if seconds < 0:
        return default
    return min(seconds, 300.0)


def _notice(message: str) -> None:
    print(f"::notice title=VirusTotal::{message}")


def _warn(message: str) -> None:
    print(f"::warning title=VirusTotal::{message}", file=sys.stderr)


class RateLimiter:
    """Enforces a minimum interval between consecutive API requests."""

    def __init__(
        self,
        min_interval: float = DEFAULT_MIN_INTERVAL,
        *,
        clock: Callable[[], float] = time.monotonic,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        self.min_interval = max(0.0, float(min_interval))
        self._clock = clock
        self._sleep = sleep
        self._last_request: float | None = None

    def wait(self) -> None:
        """Sleep if needed so at least ``min_interval`` seconds elapsed since the last call."""
        now = self._clock()
        if self._last_request is not None and self.min_interval > 0:
            elapsed = now - self._last_request
            remaining = self.min_interval - elapsed
            if remaining > 0:
                self._sleep(remaining)
                now = self._clock()
        self._last_request = now


class VirusTotalClient:
    """Minimal VirusTotal API v3 client built solely on the Python standard library."""

    def __init__(
        self,
        api_key: str,
        *,
        api_base: str = DEFAULT_API_BASE,
        rate_limiter: RateLimiter | None = None,
        retry_429_wait: float = DEFAULT_RETRY_429_WAIT,
        max_429_retries: int = 3,
        max_transient_retries: int = 2,
        http_timeout: float = DEFAULT_HTTP_TIMEOUT,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        self.api_key = api_key
        self.api_base = api_base.rstrip("/")
        self.rate_limiter = rate_limiter or RateLimiter(sleep=sleep)
        self.retry_429_wait = max(0.0, float(retry_429_wait))
        self.max_429_retries = max(0, int(max_429_retries))
        self.max_transient_retries = max(0, int(max_transient_retries))
        self.http_timeout = float(http_timeout)
        self._sleep = sleep
        self._ssl_context = ssl.create_default_context()

    def _open_connection(self, parsed: urllib.parse.SplitResult) -> http.client.HTTPConnection:
        host = parsed.hostname
        if not host:
            raise VirusTotalError(f"Invalid URL without host: {parsed.geturl()}")
        port = parsed.port
        if parsed.scheme == "https":
            return http.client.HTTPSConnection(
                host, port, timeout=self.http_timeout, context=self._ssl_context
            )
        if parsed.scheme == "http":
            return http.client.HTTPConnection(host, port, timeout=self.http_timeout)
        raise VirusTotalError(f"Unsupported URL scheme: {parsed.scheme}")

    @staticmethod
    def _request_target(parsed: urllib.parse.SplitResult) -> str:
        path = parsed.path or "/"
        if parsed.query:
            return f"{path}?{parsed.query}"
        return path

    def _send_once(
        self,
        method: str,
        url: str,
        *,
        upload_path: Path | None = None,
    ) -> tuple[int, http.client.HTTPMessage, bytes]:
        parsed = urllib.parse.urlsplit(url)
        target = self._request_target(parsed)
        conn = self._open_connection(parsed)
        try:
            if upload_path is None:
                headers = {
                    "x-apikey": self.api_key,
                    "Accept": "application/json",
                    "User-Agent": USER_AGENT,
                    "Connection": "close",
                }
                conn.request(method, target, headers=headers)
            else:
                boundary = f"----IERecompVT{uuid.uuid4().hex}"
                safe_name = (
                    upload_path.name.replace('"', "_")
                    .replace("\r", "_")
                    .replace("\n", "_")
                )
                preamble = (
                    f"--{boundary}\r\n"
                    f'Content-Disposition: form-data; name="file"; filename="{safe_name}"\r\n'
                    "Content-Type: application/octet-stream\r\n\r\n"
                ).encode("utf-8")
                epilogue = f"\r\n--{boundary}--\r\n".encode("utf-8")
                file_size = upload_path.stat().st_size
                content_length = len(preamble) + file_size + len(epilogue)

                conn.putrequest(method, target)
                conn.putheader("x-apikey", self.api_key)
                conn.putheader("Accept", "application/json")
                conn.putheader("User-Agent", USER_AGENT)
                conn.putheader("Connection", "close")
                conn.putheader("Content-Type", f"multipart/form-data; boundary={boundary}")
                conn.putheader("Content-Length", str(content_length))
                conn.endheaders()

                conn.send(preamble)
                with upload_path.open("rb") as handle:
                    while True:
                        chunk = handle.read(STREAM_CHUNK_SIZE)
                        if not chunk:
                            break
                        conn.send(chunk)
                conn.send(epilogue)

            resp = conn.getresponse()
            body = resp.read()
            return resp.status, resp.headers, body
        finally:
            conn.close()

    def _request_json(
        self,
        method: str,
        url: str,
        *,
        upload_path: Path | None = None,
    ) -> dict[str, object]:
        retries_429 = 0
        retries_transient = 0
        while True:
            self.rate_limiter.wait()
            try:
                status, headers, body = self._send_once(method, url, upload_path=upload_path)
            except (OSError, http.client.HTTPException) as exc:
                if retries_transient < self.max_transient_retries:
                    retries_transient += 1
                    self._sleep(min(5.0 * retries_transient, 30.0))
                    continue
                raise VirusTotalError(f"Network failure: {exc}") from exc

            if status == 429 and retries_429 < self.max_429_retries:
                retries_429 += 1
                wait_s = _parse_retry_after(headers.get("Retry-After"), self.retry_429_wait)
                if wait_s > 0:
                    self._sleep(wait_s)
                continue

            if status in (401, 403):
                detail = _extract_error_message(body)
                raise VirusTotalAuthError(
                    f"HTTP {status}: {detail}" if detail else f"HTTP {status}: authentication failed"
                )

            if status >= 500 and retries_transient < self.max_transient_retries:
                retries_transient += 1
                self._sleep(min(5.0 * retries_transient, 30.0))
                continue

            if not (200 <= status < 300):
                raise VirusTotalHttpError(status, _extract_error_message(body))

            try:
                parsed = json.loads(body.decode("utf-8"))
            except ValueError as exc:
                raise VirusTotalError(f"Invalid JSON response: {exc}") from exc
            if not isinstance(parsed, dict):
                raise VirusTotalError("Unexpected JSON payload (expected object)")
            return parsed

    def get_file_report(self, sha256: str) -> tuple[bool, dict[str, int] | None]:
        """Look up an existing file report by SHA-256.

        Returns ``(True, last_analysis_stats)`` when VirusTotal knows the hash, or
        ``(False, None)`` when VirusTotal returns HTTP 404.
        """
        encoded = urllib.parse.quote(sha256, safe="")
        try:
            payload = self._request_json("GET", f"{self.api_base}/files/{encoded}")
        except VirusTotalHttpError as exc:
            if exc.status == 404:
                return False, None
            raise
        data = payload.get("data")
        attrs = data.get("attributes") if isinstance(data, dict) else None
        if not isinstance(attrs, dict):
            return True, None
        return True, _extract_int_stats(attrs.get("last_analysis_stats"))

    def get_upload_url(self) -> str:
        """Request a one-time upload URL for files larger than 32 MiB."""
        payload = self._request_json("GET", f"{self.api_base}/files/upload_url")
        url = payload.get("data")
        if not isinstance(url, str) or not url:
            raise VirusTotalError("Missing upload URL in VirusTotal response")
        return url

    def upload_file(self, path: Path, *, direct_upload_limit: int = DIRECT_UPLOAD_LIMIT) -> str:
        """Upload ``path`` and return the VirusTotal analysis ID."""
        size = path.stat().st_size
        if size > direct_upload_limit:
            target_url = self.get_upload_url()
        else:
            target_url = f"{self.api_base}/files"
        payload = self._request_json("POST", target_url, upload_path=path)
        data = payload.get("data")
        analysis_id = data.get("id") if isinstance(data, dict) else None
        if not isinstance(analysis_id, str) or not analysis_id:
            raise VirusTotalError("Missing analysis ID in VirusTotal upload response")
        return analysis_id

    def get_analysis(self, analysis_id: str) -> tuple[str, dict[str, int] | None]:
        """Return ``(status, stats)`` for a submitted analysis ID."""
        encoded = urllib.parse.quote(analysis_id, safe="")
        payload = self._request_json("GET", f"{self.api_base}/analyses/{encoded}")
        data = payload.get("data")
        attrs = data.get("attributes") if isinstance(data, dict) else None
        if not isinstance(attrs, dict):
            raise VirusTotalError("Missing attributes in VirusTotal analysis response")
        status = str(attrs.get("status") or "")
        stats = _extract_int_stats(attrs.get("stats"))
        return status, stats


def scan_files(
    paths: Sequence[Path],
    *,
    api_key: str | None = None,
    dry_run: bool = False,
    api_base: str = DEFAULT_API_BASE,
    min_interval: float = DEFAULT_MIN_INTERVAL,
    retry_429_wait: float = DEFAULT_RETRY_429_WAIT,
    poll_timeout: float = DEFAULT_POLL_TIMEOUT,
    direct_upload_limit: int = DIRECT_UPLOAD_LIMIT,
    max_upload_limit: int = MAX_UPLOAD_LIMIT,
    clock: Callable[[], float] = time.monotonic,
    sleep: Callable[[float], None] = time.sleep,
) -> list[ScanResult]:
    """Scan ``paths`` via VirusTotal (or hash-only in ``dry_run`` mode)."""
    results: list[ScanResult] = []
    client: VirusTotalClient | None = None
    if not dry_run:
        if not api_key:
            return []
        limiter = RateLimiter(min_interval, clock=clock, sleep=sleep)
        client = VirusTotalClient(
            api_key,
            api_base=api_base,
            rate_limiter=limiter,
            retry_429_wait=retry_429_wait,
            sleep=sleep,
        )

    auth_aborted = False
    for raw_path in paths:
        path = Path(raw_path)
        if not path.is_file():
            _warn(f"{path}: not a regular file, skipped")
            continue

        size = path.stat().st_size
        sha256 = compute_sha256(path)
        link = file_permalink(sha256)

        if dry_run:
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="dry_run",
                    summary="not sent (dry run)",
                )
            )
            continue

        if size == 0:
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="skipped",
                    summary="empty file, skipped",
                )
            )
            continue

        if size > max_upload_limit:
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="too_large",
                    summary="too large for VirusTotal",
                )
            )
            continue

        if auth_aborted or client is None:
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="error",
                    summary="not checked",
                )
            )
            continue

        # 1. Check whether VirusTotal already has a report for this SHA-256.
        try:
            known, existing_stats = client.get_file_report(sha256)
        except VirusTotalAuthError as exc:
            _warn(f"authentication rejected by VirusTotal ({exc}); stopping lookups")
            auth_aborted = True
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="error",
                    summary="not checked",
                )
            )
            continue
        except VirusTotalError as exc:
            _warn(f"{path.name}: existing report lookup failed ({exc}); attempting upload")
            known, existing_stats = False, None

        if known:
            if _has_engine_results(existing_stats):
                summary = format_stats(existing_stats)
                print(f"{path.name}: reused existing report ({summary})")
                results.append(
                    ScanResult(
                        path=path,
                        filename=path.name,
                        size=size,
                        sha256=sha256,
                        permalink=link,
                        status="completed",
                        summary=summary,
                        stats=existing_stats,
                    )
                )
            else:
                print(f"{path.name}: already known to VirusTotal; polling report by SHA-256")
                results.append(
                    ScanResult(
                        path=path,
                        filename=path.name,
                        size=size,
                        sha256=sha256,
                        permalink=link,
                        status="pending",
                        summary="analysis pending",
                        poll_mode="file",
                    )
                )
            continue

        # 2. Not yet known (404): submit the file.
        print(f"Uploading {path.name} ({size} bytes, sha256 {sha256})")
        try:
            analysis_id = client.upload_file(path, direct_upload_limit=direct_upload_limit)
        except VirusTotalAuthError as exc:
            _warn(f"authentication rejected by VirusTotal ({exc}); stopping uploads")
            auth_aborted = True
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="error",
                    summary="not checked",
                )
            )
        except VirusTotalHttpError as exc:
            if exc.status == 409:
                # Concurrent submission: VirusTotal is already scanning this exact hash.
                print(f"{path.name}: already submitted (HTTP 409); polling report by SHA-256")
                results.append(
                    ScanResult(
                        path=path,
                        filename=path.name,
                        size=size,
                        sha256=sha256,
                        permalink=link,
                        status="pending",
                        summary="analysis pending",
                        poll_mode="file",
                    )
                )
            else:
                _warn(f"{path.name}: upload failed ({exc})")
                results.append(
                    ScanResult(
                        path=path,
                        filename=path.name,
                        size=size,
                        sha256=sha256,
                        permalink=link,
                        status="error",
                        summary="not checked",
                    )
                )
        except VirusTotalError as exc:
            _warn(f"{path.name}: upload failed ({exc})")
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="error",
                    summary="not checked",
                )
            )
        else:
            results.append(
                ScanResult(
                    path=path,
                    filename=path.name,
                    size=size,
                    sha256=sha256,
                    permalink=link,
                    status="pending",
                    summary="analysis pending",
                    analysis_id=analysis_id,
                    poll_mode="analysis",
                )
            )

    if dry_run or auth_aborted or client is None:
        return results

    deadline = clock() + max(0.0, float(poll_timeout))
    pending = [r for r in results if r.status == "pending"]
    hash_not_found_counts: dict[str, int] = {}
    while pending and clock() < deadline:
        next_pending: list[ScanResult] = []
        for item in pending:
            if clock() >= deadline:
                next_pending.append(item)
                continue
            try:
                if item.poll_mode == "file":
                    known, stats = client.get_file_report(item.sha256)
                    if known and _has_engine_results(stats):
                        item.status = "completed"
                        item.stats = stats
                        item.summary = format_stats(stats)
                        print(f"{item.filename}: {item.summary}")
                    elif not known:
                        # After a 409, allow one indexing retry before stopping on 404.
                        count = hash_not_found_counts.get(item.sha256, 0) + 1
                        hash_not_found_counts[item.sha256] = count
                        if count >= 2:
                            _warn(f"{item.filename}: report not available (HTTP 404); stopping poll")
                            item.status = "error"
                            item.summary = "not checked"
                        else:
                            next_pending.append(item)
                    else:
                        next_pending.append(item)
                else:
                    assert item.analysis_id is not None
                    status, stats = client.get_analysis(item.analysis_id)
                    if status == "completed":
                        item.status = "completed"
                        item.stats = stats
                        item.summary = format_stats(stats)
                        print(f"{item.filename}: {item.summary}")
                    else:
                        next_pending.append(item)
            except VirusTotalAuthError as exc:
                _warn(f"authentication rejected during polling ({exc}); stopping")
                return results
            except VirusTotalHttpError as exc:
                if 400 <= exc.status < 500:
                    _warn(f"{item.filename}: permanent polling error ({exc}); stopping poll")
                    item.status = "error"
                    item.summary = "not checked"
                else:
                    _warn(f"{item.filename}: analysis poll failed ({exc})")
                    next_pending.append(item)
            except VirusTotalError as exc:
                _warn(f"{item.filename}: analysis poll failed ({exc})")
                next_pending.append(item)
        pending = next_pending

    return results


def _escape_md_cell(value: str) -> str:
    return value.replace("|", "\\|").replace("\r", " ").replace("\n", " ")


def render_markdown(
    results: Iterable[ScanResult],
    *,
    policy_url: str = DEFAULT_POLICY_URL,
) -> str:
    """Render the Markdown section appended to release notes and job summaries."""
    rows = list(results)
    lines = [
        MARKER,
        "## VirusTotal",
        "",
        (
            "Every file of this release was submitted to "
            "[VirusTotal](https://www.virustotal.com) when it was published. "
            "New or recently built binaries can occasionally trigger false positives "
            "from individual engines: each report lists the full breakdown. "
            f"Windows code signing policy: [Code signing policy]({policy_url})."
        ),
        "",
        "| File | SHA-256 | Result | Report |",
        "| --- | --- | --- | --- |",
    ]
    for item in rows:
        safe_name = _escape_md_cell(item.filename).replace("`", "'")
        safe_summary = _escape_md_cell(item.summary)
        short_hash = item.sha256[:16]
        lines.append(
            f"| `{safe_name}` | `{short_hash}…` | {safe_summary} | "
            f"[VirusTotal]({item.permalink}) |"
        )
    lines.append("")
    return "\n".join(lines)


def render_summary_txt(results: Iterable[ScanResult]) -> str:
    """Render a plain-text SHA-256 + VirusTotal permalink report file."""
    lines = [
        "# VirusTotal verification summary",
        "# Format: <sha256>  <file>  <permalink>  (<result>)",
    ]
    for item in results:
        lines.append(
            f"{item.sha256}  {item.filename}  {item.permalink}  ({item.summary})"
        )
    lines.append("")
    return "\n".join(lines)


def render_json(results: Iterable[ScanResult]) -> str:
    """Render a structured JSON report."""
    payload = {"files": [item.to_dict() for item in results]}
    return json.dumps(payload, indent=2) + "\n"


def _env_float(name: str, default: float) -> float:
    raw = os.environ.get(name, "").strip()
    if not raw:
        return default
    try:
        return float(raw)
    except ValueError:
        return default


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Submit release files to VirusTotal (API v3) and write verification reports."
    )
    parser.add_argument(
        "files",
        nargs="+",
        help="One or more release artifact files to hash and scan.",
    )
    parser.add_argument(
        "--markdown",
        type=Path,
        default=None,
        help="Write the Markdown release-notes section to this path.",
    )
    parser.add_argument(
        "--summary-file",
        type=Path,
        default=None,
        help="Write a plain-text SHA-256 + VirusTotal permalink summary to this path.",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=None,
        help="Write a JSON scan report to this path.",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Compute SHA-256 checksums and permalinks only (no API key or network calls).",
    )
    parser.add_argument(
        "--api-base",
        default=os.environ.get("VT_API") or DEFAULT_API_BASE,
        help="VirusTotal API v3 base URL (default: %(default)s).",
    )
    parser.add_argument(
        "--interval",
        type=float,
        default=_env_float("VT_INTERVAL", DEFAULT_MIN_INTERVAL),
        help="Minimum seconds between consecutive API requests (default: %(default)s).",
    )
    parser.add_argument(
        "--poll-timeout",
        type=float,
        default=_env_float("VT_POLL_SECONDS", DEFAULT_POLL_TIMEOUT),
        help="Maximum seconds to wait for pending analyses (default: %(default)s).",
    )
    parser.add_argument(
        "--retry-429-wait",
        type=float,
        default=_env_float("VT_RETRY_429_WAIT", DEFAULT_RETRY_429_WAIT),
        help="Fallback backoff in seconds after HTTP 429 (default: %(default)s).",
    )
    parser.add_argument(
        "--policy-url",
        default=DEFAULT_POLICY_URL,
        help="Code signing policy URL linked in the Markdown report.",
    )
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)

    api_key = os.environ.get("VIRUSTOTAL_API_KEY", "").strip()
    if not args.dry_run and not api_key:
        _notice(
            "VIRUSTOTAL_API_KEY secret is not configured: files were not submitted "
            "to VirusTotal (see docs/signing.md)."
        )
        return 0

    file_paths = [Path(p) for p in args.files]
    results = scan_files(
        file_paths,
        api_key=api_key or None,
        dry_run=args.dry_run,
        api_base=args.api_base,
        min_interval=args.interval,
        retry_429_wait=args.retry_429_wait,
        poll_timeout=args.poll_timeout,
    )
    if not results:
        _warn("no regular files found to process")
        return 0

    markdown = render_markdown(results, policy_url=args.policy_url)
    if args.markdown is not None:
        args.markdown.parent.mkdir(parents=True, exist_ok=True)
        args.markdown.write_text(markdown, encoding="utf-8")

    if args.summary_file is not None:
        args.summary_file.parent.mkdir(parents=True, exist_ok=True)
        args.summary_file.write_text(render_summary_txt(results), encoding="utf-8")

    if args.json_out is not None:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(render_json(results), encoding="utf-8")

    sys.stdout.write(markdown)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
