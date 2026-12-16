#!/usr/bin/env python3
"""Unit tests for scripts/virustotal_scan.py."""

from __future__ import annotations

import contextlib
import hashlib
import http.server
import io
import json
import os
import re
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent.parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import virustotal_scan as vt  # noqa: E402


class FakeClock:
    """Deterministic monotonic clock + sleep recorder for rate-limiter tests."""

    def __init__(self, start: float = 100.0) -> None:
        self.now = start
        self.sleeps: list[float] = []

    def clock(self) -> float:
        return self.now

    def sleep(self, seconds: float) -> None:
        self.sleeps.append(seconds)
        self.now += seconds


def _extract_multipart_file(content_type: str, body: bytes) -> tuple[str | None, bytes]:
    """Extract the uploaded filename and raw file bytes from a multipart/form-data body."""
    match = re.search(r"boundary=([^\s;]+)", content_type)
    assert match, f"missing multipart boundary in {content_type!r}"
    boundary = match.group(1).strip('"').encode("utf-8")
    delimiter = b"--" + boundary
    parts = body.split(delimiter)
    for part in parts[1:]:
        if part.startswith(b"--"):
            continue
        part = part.lstrip(b"\r\n")
        header_block, sep, payload = part.partition(b"\r\n\r\n")
        if not sep:
            continue
        if payload.endswith(b"\r\n"):
            payload = payload[:-2]
        headers_text = header_block.decode("utf-8", errors="replace")
        fn_match = re.search(r'filename="([^"]*)"', headers_text)
        filename = fn_match.group(1) if fn_match else None
        return filename, payload
    raise AssertionError("No file part found in multipart body")


class MockVirusTotalServer:
    """Local HTTP server mimicking VirusTotal API v3 endpoints for tests."""

    def __init__(self) -> None:
        self.requests: list[dict[str, object]] = []
        self.uploads: list[tuple[str, str | None, bytes]] = []
        self.poll_counts: dict[str, int] = {}
        self.file_lookup_counts: dict[str, int] = {}
        self.polls_before_complete: int = 1
        self.fail_429_times: int = 0
        self.retry_after_header: str | None = None
        self.force_auth_error: bool = False
        self.fail_500_filenames: set[str] = set()
        self.conflict_409_filenames: set[str] = set()
        self.analysis_404_ids: set[str] = set()
        self.force_analysis_404: bool = False
        self.stats_by_filename: dict[str, dict[str, int]] = {}
        # Map sha256 -> list of responses to pop in sequence:
        #   None -> 404 Not Found
        #   dict -> 200 with attributes.last_analysis_stats = dict
        self.file_reports: dict[str, list[dict[str, int] | None]] = {}
        self._lock = threading.Lock()
        self._id_counter = 0
        self._analysis_to_filename: dict[str, str] = {}

        outer = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, format: str, *args: object) -> None:  # noqa: A002
                return

            def _send_json(
                self,
                status: int,
                payload: dict[str, object],
                extra_headers: dict[str, str] | None = None,
            ) -> None:
                raw = json.dumps(payload).encode("utf-8")
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(raw)))
                if extra_headers:
                    for key, value in extra_headers.items():
                        self.send_header(key, value)
                self.end_headers()
                self.wfile.write(raw)

            def _check_common_failures(self) -> bool:
                with outer._lock:
                    if outer.force_auth_error:
                        self._send_json(
                            401,
                            {"error": {"code": "WrongCredentialsError", "message": "Invalid API key"}},
                        )
                        return True
                    if outer.fail_429_times > 0:
                        outer.fail_429_times -= 1
                        headers: dict[str, str] = {}
                        if outer.retry_after_header is not None:
                            headers["Retry-After"] = outer.retry_after_header
                        self._send_json(
                            429,
                            {"error": {"code": "QuotaExceededError", "message": "Rate limit exceeded"}},
                            extra_headers=headers,
                        )
                        return True
                return False

            def do_GET(self) -> None:  # noqa: N802
                with outer._lock:
                    outer.requests.append(
                        {"method": "GET", "path": self.path, "apikey": self.headers.get("x-apikey")}
                    )
                if self._check_common_failures():
                    return

                if self.path == "/api/v3/files/upload_url":
                    self._send_json(
                        200,
                        {"data": f"{outer.base_origin}/large-upload/token-123"},
                    )
                    return

                if self.path.startswith("/api/v3/files/"):
                    sha256 = self.path.split("/api/v3/files/", 1)[1]
                    with outer._lock:
                        outer.file_lookup_counts[sha256] = outer.file_lookup_counts.get(sha256, 0) + 1
                        queue = outer.file_reports.get(sha256)
                        if not queue:
                            entry: dict[str, int] | None = None
                        elif len(queue) > 1:
                            entry = queue.pop(0)
                        else:
                            entry = queue[0]
                    if entry is None:
                        self._send_json(
                            404,
                            {"error": {"code": "NotFoundError", "message": f"File {sha256} not found"}},
                        )
                    else:
                        self._send_json(
                            200,
                            {
                                "data": {
                                    "id": sha256,
                                    "attributes": {"last_analysis_stats": entry},
                                }
                            },
                        )
                    return

                if self.path.startswith("/api/v3/analyses/"):
                    analysis_id = self.path.split("/api/v3/analyses/", 1)[1]
                    with outer._lock:
                        count = outer.poll_counts.get(analysis_id, 0) + 1
                        outer.poll_counts[analysis_id] = count
                        if outer.force_analysis_404 or analysis_id in outer.analysis_404_ids:
                            self._send_json(
                                404,
                                {"error": {"code": "NotFoundError", "message": "Analysis not found"}},
                            )
                            return
                        filename = outer._analysis_to_filename.get(analysis_id, "")
                        complete = count >= outer.polls_before_complete
                        stats = outer.stats_by_filename.get(
                            filename,
                            {"malicious": 0, "suspicious": 0, "undetected": 68, "harmless": 4},
                        )
                    if complete:
                        self._send_json(
                            200,
                            {
                                "data": {
                                    "id": analysis_id,
                                    "attributes": {"status": "completed", "stats": stats},
                                }
                            },
                        )
                    else:
                        self._send_json(
                            200,
                            {"data": {"id": analysis_id, "attributes": {"status": "queued"}}},
                        )
                    return

                self._send_json(404, {"error": {"message": "Not found"}})

            def do_POST(self) -> None:  # noqa: N802
                length = int(self.headers.get("Content-Length", "0"))
                body = self.rfile.read(length)
                with outer._lock:
                    outer.requests.append(
                        {"method": "POST", "path": self.path, "apikey": self.headers.get("x-apikey")}
                    )
                if self._check_common_failures():
                    return

                if self.path in ("/api/v3/files", "/large-upload/token-123"):
                    filename, file_bytes = _extract_multipart_file(
                        self.headers.get("Content-Type", ""), body
                    )
                    with outer._lock:
                        if filename in outer.conflict_409_filenames:
                            self._send_json(
                                409,
                                {
                                    "error": {
                                        "code": "AlreadyExistsError",
                                        "message": "Already being submitted for scanning",
                                    }
                                },
                            )
                            return
                        if filename in outer.fail_500_filenames:
                            self._send_json(500, {"error": {"message": "Transient backend issue"}})
                            return
                        outer.uploads.append((self.path, filename, file_bytes))
                        outer._id_counter += 1
                        analysis_id = f"analysis-{outer._id_counter}"
                        outer._analysis_to_filename[analysis_id] = filename or ""
                    self._send_json(200, {"data": {"type": "analysis", "id": analysis_id}})
                    return

                self._send_json(404, {"error": {"message": "Unknown upload endpoint"}})

        self._server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(
            target=self._server.serve_forever, kwargs={"poll_interval": 0.02}, daemon=True
        )

    @property
    def base_origin(self) -> str:
        host, port = self._server.server_address
        return f"http://{host}:{port}"

    @property
    def api_base(self) -> str:
        return f"{self.base_origin}/api/v3"

    def __enter__(self) -> MockVirusTotalServer:
        self._thread.start()
        return self

    def __exit__(self, *args: object) -> None:
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=5)


class TestHelpers(unittest.TestCase):
    def test_compute_sha256_streaming(self) -> None:
        data = b"IE Recomp release payload " * 1000
        expected = hashlib.sha256(data).hexdigest()
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "sample.bin"
            target.write_bytes(data)
            self.assertEqual(vt.compute_sha256(target, chunk_size=128), expected)

    def test_format_stats(self) -> None:
        stats = {"malicious": 1, "suspicious": 2, "undetected": 65, "harmless": 4, "flag": True}
        self.assertEqual(
            vt.format_stats(stats),
            "1 malicious, 2 suspicious, 65 undetected (of 72 engines)",
        )
        self.assertEqual(vt.format_stats(None), "analysis completed")
        self.assertEqual(vt.format_stats({}), "analysis completed")

    def test_rate_limiter_enforces_four_per_minute_spacing(self) -> None:
        fake = FakeClock(start=1000.0)
        limiter = vt.RateLimiter(16.0, clock=fake.clock, sleep=fake.sleep)

        limiter.wait()
        self.assertEqual(fake.sleeps, [])

        fake.now += 5.0
        limiter.wait()
        self.assertEqual(fake.sleeps, [11.0])

        fake.now += 20.0
        limiter.wait()
        self.assertEqual(fake.sleeps, [11.0])


class TestVirusTotalScan(unittest.TestCase):
    def test_dry_run_makes_no_network_calls_and_formats_reports(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "IE-Recomp-Launcher-0.1.32-Windows-x64-Setup.exe"
            payload = b"MZ-fake-installer-bytes"
            artifact.write_bytes(payload)
            digest = hashlib.sha256(payload).hexdigest()

            results = vt.scan_files([artifact], dry_run=True)
            self.assertEqual(len(results), 1)
            item = results[0]
            self.assertEqual(item.sha256, digest)
            self.assertEqual(item.permalink, f"https://www.virustotal.com/gui/file/{digest}")
            self.assertEqual(item.status, "dry_run")

            md = vt.render_markdown(results)
            self.assertTrue(md.startswith(vt.MARKER))
            self.assertIn(artifact.name, md)
            self.assertIn(digest[:16], md)
            self.assertIn(item.permalink, md)

            txt = vt.render_summary_txt(results)
            self.assertIn(f"{digest}  {artifact.name}  {item.permalink}", txt)

    def test_missing_api_key_skips_cleanly_with_exit_zero(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "setup.exe"
            artifact.write_bytes(b"hello")
            md_path = Path(tmp) / "vt.md"
            txt_path = Path(tmp) / "vt.txt"

            stdout = io.StringIO()
            env = {k: v for k, v in os.environ.items() if k != "VIRUSTOTAL_API_KEY"}
            with (
                mock.patch.dict(os.environ, env, clear=True),
                contextlib.redirect_stdout(stdout),
            ):
                rc = vt.main(
                    ["--markdown", str(md_path), "--summary-file", str(txt_path), str(artifact)]
                )

            self.assertEqual(rc, 0)
            self.assertIn("::notice title=VirusTotal::", stdout.getvalue())
            self.assertFalse(md_path.exists())
            self.assertFalse(txt_path.exists())

    def test_existing_file_report_is_reused_without_uploading(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "IE-Recomp-Launcher-0.1.32-Windows-x64-Setup.exe"
            content = b"already-analyzed-binary"
            artifact.write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()
            server.file_reports[digest] = [
                {"malicious": 0, "suspicious": 1, "undetected": 70, "harmless": 1}
            ]
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=16.0,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(len(results), 1)
            self.assertEqual(results[0].status, "completed")
            self.assertEqual(
                results[0].summary,
                "0 malicious, 1 suspicious, 70 undetected (of 72 engines)",
            )
            self.assertEqual(server.uploads, [])
            self.assertEqual([(r["method"], r["path"]) for r in server.requests], [("GET", f"/api/v3/files/{digest}")])
            self.assertEqual(fake.sleeps, [])

    def test_direct_upload_and_polling_transition(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.polls_before_complete = 2
            artifact = Path(tmp) / "IE-Recomp-Launcher-0.1.32-Windows-x64-Portable.exe"
            content = b"direct-upload-payload"
            artifact.write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-secret-key",
                api_base=server.api_base,
                min_interval=16.0,
                poll_timeout=600.0,
                direct_upload_limit=1024,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(len(results), 1)
            item = results[0]
            self.assertEqual(item.status, "completed")
            self.assertEqual(item.sha256, digest)
            self.assertEqual(
                item.summary,
                "0 malicious, 0 suspicious, 68 undetected (of 72 engines)",
            )
            self.assertEqual(len(server.uploads), 1)
            endpoint, fname, uploaded_bytes = server.uploads[0]
            self.assertEqual(endpoint, "/api/v3/files")
            self.assertEqual(fname, artifact.name)
            self.assertEqual(uploaded_bytes, content)
            # 1 GET /files/{sha256} (404) + 1 POST /files + 2 GET /analyses/{id} = 4 requests -> 3 sleeps of 16s
            self.assertEqual(fake.sleeps, [16.0, 16.0, 16.0])
            self.assertTrue(all(r["apikey"] == "test-secret-key" for r in server.requests))

    def test_http_409_conflict_queues_sha256_hash_polling(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "IE-Recomp-0.1.32-Linux-x64.AppImage"
            content = b"concurrent-upload-payload"
            artifact.write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()
            server.conflict_409_filenames.add(artifact.name)
            # 1st GET /files/{sha256}: 404 (not known yet -> triggers upload -> 409)
            # 2nd GET /files/{sha256}: 200 with empty stats (still scanning)
            # 3rd GET /files/{sha256}: 200 with completed stats
            server.file_reports[digest] = [
                None,
                {"malicious": 0, "suspicious": 0, "undetected": 0},
                {"malicious": 0, "suspicious": 0, "undetected": 64, "harmless": 2},
            ]
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=0.0,
                poll_timeout=600.0,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(len(results), 1)
            self.assertEqual(results[0].status, "completed")
            self.assertEqual(
                results[0].summary,
                "0 malicious, 0 suspicious, 64 undetected (of 66 engines)",
            )
            self.assertEqual(
                [(r["method"], r["path"]) for r in server.requests],
                [
                    ("GET", f"/api/v3/files/{digest}"),
                    ("POST", "/api/v3/files"),
                    ("GET", f"/api/v3/files/{digest}"),
                    ("GET", f"/api/v3/files/{digest}"),
                ],
            )

    def test_permanent_404_during_analysis_polling_stops_immediately(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.force_analysis_404 = True
            artifact = Path(tmp) / "vanished-analysis.exe"
            artifact.write_bytes(b"some-binary")
            fake = FakeClock()

            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                results = vt.scan_files(
                    [artifact],
                    api_key="test-key",
                    api_base=server.api_base,
                    min_interval=10.0,
                    poll_timeout=600.0,
                    clock=fake.clock,
                    sleep=fake.sleep,
                )

            self.assertEqual(results[0].status, "error")
            self.assertEqual(results[0].summary, "not checked")
            # Polled exactly ONCE and stopped immediately (did not loop until 600s deadline!)
            self.assertEqual(server.poll_counts, {"analysis-1": 1})
            self.assertIn("permanent polling error", stderr.getvalue())

    def test_large_file_uses_upload_url(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "IE-Recomp-0.1.32-Windows-x64.zip"
            content = b"X" * 2048
            artifact.write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=0.0,
                direct_upload_limit=1024,
                max_upload_limit=4096,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(len(results), 1)
            self.assertEqual(results[0].status, "completed")
            paths = [(r["method"], r["path"]) for r in server.requests]
            self.assertEqual(paths[0], ("GET", f"/api/v3/files/{digest}"))
            self.assertEqual(paths[1], ("GET", "/api/v3/files/upload_url"))
            self.assertEqual(paths[2], ("POST", "/large-upload/token-123"))
            self.assertEqual(server.uploads[0][2], content)

    def test_oversized_and_empty_files_handled_gracefully(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            empty = Path(tmp) / "empty.bin"
            empty.write_bytes(b"")
            huge = Path(tmp) / "huge.zip"
            huge.write_bytes(b"A" * 500)
            missing = Path(tmp) / "does-not-exist.bin"

            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                results = vt.scan_files(
                    [empty, huge, missing],
                    api_key="test-key",
                    api_base=server.api_base,
                    min_interval=0.0,
                    max_upload_limit=256,
                )

            self.assertEqual(len(results), 2)
            self.assertEqual(results[0].status, "skipped")
            self.assertEqual(results[1].status, "too_large")
            self.assertEqual(results[1].summary, "too large for VirusTotal")
            self.assertEqual(server.requests, [])

    def test_http_429_respects_retry_after_and_recovers(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.fail_429_times = 1
            server.retry_after_header = "45"
            artifact = Path(tmp) / "app.exe"
            artifact.write_bytes(b"binary-data")
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=16.0,
                retry_429_wait=60.0,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(results[0].status, "completed")
            # 1st req (GET /files/...) -> 429 -> 45s sleep, retry GET -> 404, 16s -> POST, 16s -> poll
            self.assertEqual(fake.sleeps, [45.0, 16.0, 16.0])

    def test_http_429_without_retry_after_uses_default_wait(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.fail_429_times = 1
            server.retry_after_header = None
            artifact = Path(tmp) / "app2.exe"
            artifact.write_bytes(b"binary-data-2")
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=16.0,
                retry_429_wait=60.0,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(results[0].status, "completed")
            self.assertEqual(fake.sleeps, [60.0, 16.0, 16.0])

    def test_markdown_escapes_pipe_in_filename(self) -> None:
        sample = vt.ScanResult(
            path=Path("foo|bar.exe"),
            filename="foo|bar.exe",
            size=10,
            sha256="a" * 64,
            permalink=vt.file_permalink("a" * 64),
            status="dry_run",
            summary="not sent (dry run)",
        )
        md = vt.render_markdown([sample])
        self.assertIn("`foo\\|bar.exe`", md)

    def test_http_401_aborts_cleanly_without_hammering_api(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.force_auth_error = True
            f1 = Path(tmp) / "one.exe"
            f2 = Path(tmp) / "two.exe"
            f1.write_bytes(b"111")
            f2.write_bytes(b"222")

            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                results = vt.scan_files(
                    [f1, f2],
                    api_key="bad-key",
                    api_base=server.api_base,
                    min_interval=0.0,
                )

            self.assertEqual(len(results), 2)
            self.assertTrue(all(r.status == "error" and r.summary == "not checked" for r in results))
            # Only the first lookup hit the server; the second file was skipped after 401
            self.assertEqual(len(server.requests), 1)
            self.assertIn("::warning title=VirusTotal::", stderr.getvalue())

    def test_single_file_500_error_does_not_block_remaining_files(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.fail_500_filenames.add("bad.exe")
            bad = Path(tmp) / "bad.exe"
            good = Path(tmp) / "good.exe"
            bad.write_bytes(b"bad-bytes")
            good.write_bytes(b"good-bytes")
            fake = FakeClock()

            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                results = vt.scan_files(
                    [bad, good],
                    api_key="test-key",
                    api_base=server.api_base,
                    min_interval=0.0,
                    clock=fake.clock,
                    sleep=fake.sleep,
                )

            self.assertEqual(results[0].status, "error")
            self.assertEqual(results[0].summary, "not checked")
            self.assertEqual(results[1].status, "completed")

    def test_poll_timeout_leaves_pending_with_permalink(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            server.polls_before_complete = 999
            artifact = Path(tmp) / "slow.exe"
            artifact.write_bytes(b"slow-bytes")
            fake = FakeClock()

            results = vt.scan_files(
                [artifact],
                api_key="test-key",
                api_base=server.api_base,
                min_interval=10.0,
                poll_timeout=25.0,
                clock=fake.clock,
                sleep=fake.sleep,
            )

            self.assertEqual(results[0].status, "pending")
            self.assertEqual(results[0].summary, "analysis pending")
            self.assertTrue(results[0].permalink.startswith(vt.GUI_FILE_URL + "/"))

    def test_cli_end_to_end_outputs_and_no_secret_leak(self) -> None:
        with MockVirusTotalServer() as server, tempfile.TemporaryDirectory() as tmp:
            artifact = Path(tmp) / "IE-Recomp-Launcher-0.1.32-Windows-x64-Setup.exe"
            content = b"release-setup-binary"
            artifact.write_bytes(content)
            digest = hashlib.sha256(content).hexdigest()

            md_path = Path(tmp) / "vt.md"
            txt_path = Path(tmp) / "IE-Recomp-Launcher-0.1.32-VIRUSTOTAL.txt"
            json_path = Path(tmp) / "vt.json"
            secret_token = "vt-super-secret-do-not-print-987654"

            stdout = io.StringIO()
            stderr = io.StringIO()
            with (
                mock.patch.dict(os.environ, {"VIRUSTOTAL_API_KEY": secret_token}),
                contextlib.redirect_stdout(stdout),
                contextlib.redirect_stderr(stderr),
            ):
                rc = vt.main(
                    [
                        "--api-base",
                        server.api_base,
                        "--interval",
                        "0",
                        "--poll-timeout",
                        "30",
                        "--markdown",
                        str(md_path),
                        "--summary-file",
                        str(txt_path),
                        "--json-out",
                        str(json_path),
                        str(artifact),
                    ]
                )

            self.assertEqual(rc, 0)
            md_text = md_path.read_text(encoding="utf-8")
            txt_text = txt_path.read_text(encoding="utf-8")
            json_data = json.loads(json_path.read_text(encoding="utf-8"))

            self.assertTrue(md_text.startswith(vt.MARKER))
            self.assertIn(f"https://www.virustotal.com/gui/file/{digest}", md_text)
            self.assertIn(digest, txt_text)
            self.assertIn(f"https://www.virustotal.com/gui/file/{digest}", txt_text)
            self.assertEqual(json_data["files"][0]["sha256"], digest)
            self.assertEqual(json_data["files"][0]["status"], "completed")

            for text in (stdout.getvalue(), stderr.getvalue(), md_text, txt_text, json.dumps(json_data)):
                self.assertNotIn(secret_token, text)


if __name__ == "__main__":
    unittest.main()
