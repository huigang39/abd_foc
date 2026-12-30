from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import queue
import re
import sqlite3
import struct
import subprocess
import sys
import tempfile
import threading
import time
from typing import Any, Dict, Optional, Sequence, Tuple
import urllib.error
import urllib.request


ROOT = Path(__file__).resolve().parents[2]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
LISTEN_RE = re.compile(r"rtcloud listening on (http://\S+)")
STRIP_ENV_KEYS = (
    "DATABASE_URL",
    "S3_ENDPOINT",
    "S3_BUCKET",
    "S3_REGION",
    "S3_ACCESS_KEY",
    "S3_SECRET_KEY",
    "S3_PATH_STYLE",
    "S3_AUTO_CREATE_BUCKET",
    "RTCLOUD_URL",
    "RTCLOUD_TOKEN",
    "RTCLOUD_BIND",
    "RTCLOUD_INVITE_CODE",
    "RTCLOUD_SQLITE_PATH",
    "RTCLOUD_OBJECTS_DIR",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
)


def clean_env(extra: Optional[Dict[str, str]] = None) -> Dict[str, str]:
    env = os.environ.copy()
    for key in STRIP_ENV_KEYS:
        env.pop(key, None)
    env["NO_PROXY"] = "127.0.0.1,localhost"
    env["no_proxy"] = "127.0.0.1,localhost"
    if extra:
        env.update(extra)
    return env


class CloudServer:
    def __init__(self, rtcloud_bin: Path, data_dir: Path, invite_code: str) -> None:
        self.rtcloud_bin = rtcloud_bin
        self.data_dir = data_dir
        self.invite_code = invite_code
        self.proc: Optional[subprocess.Popen] = None
        self.url: str = ""
        self._lines: "queue.Queue[str]" = queue.Queue()

    def _pump_stdout(self, pipe) -> None:
        try:
            for line in pipe:
                self._lines.put(line)
        except Exception:
            pass

    def __enter__(self) -> "CloudServer":
        env = clean_env(
            {
                "RTCLOUD_SQLITE_PATH": str(self.data_dir / "metadata.sqlite3"),
                "RTCLOUD_OBJECTS_DIR": str(self.data_dir / "objects"),
                "RTCLOUD_INVITE_CODE": self.invite_code,
            }
        )
        self.proc = subprocess.Popen(
            [str(self.rtcloud_bin), "serve", "--bind", "127.0.0.1:0"],
            cwd=ROOT,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        assert self.proc.stdout is not None
        reader = threading.Thread(target=self._pump_stdout, args=(self.proc.stdout,), daemon=True)
        reader.start()

        seen: list[str] = []
        deadline = time.monotonic() + 20.0
        while time.monotonic() < deadline:
            try:
                line = self._lines.get(timeout=0.1)
                seen.append(line.rstrip())
                match = LISTEN_RE.search(line)
                if match:
                    self.url = match.group(1)
                    return self
            except queue.Empty:
                if self.proc.poll() is not None:
                    break
        self.stop()
        raise RuntimeError(f"rtcloud serve failed to start: {' | '.join(seen)}")

    def stop(self) -> None:
        if self.proc is not None:
            if self.proc.poll() is None:
                self.proc.terminate()
                try:
                    self.proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
            self.proc = None

    def __exit__(self, exc_type, exc, tb) -> None:
        self.stop()


def run_cli(
    rtcloud_bin: Path,
    args: Sequence[str],
    *,
    expect_ok: bool = True,
    parse_json: bool = True,
) -> Any:
    proc = subprocess.run(
        [str(rtcloud_bin), *args],
        cwd=ROOT,
        env=clean_env(),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=30,
    )
    if expect_ok:
        if proc.returncode != 0:
            raise AssertionError(
                f"rtcloud {' '.join(args)} failed ({proc.returncode}): stdout={proc.stdout} stderr={proc.stderr}"
            )
        return json.loads(proc.stdout) if parse_json else proc.stdout
    if proc.returncode == 0:
        raise AssertionError(f"rtcloud {' '.join(args)} unexpectedly succeeded: {proc.stdout}")
    return proc.stderr or proc.stdout


def http_request(
    url: str,
    *,
    method: str = "GET",
    body: Optional[bytes] = None,
    headers: Optional[Dict[str, str]] = None,
) -> Tuple[int, bytes]:
    req = urllib.request.Request(url, data=body, headers=headers or {}, method=method)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(req, timeout=15) as resp:
            return resp.status, resp.read()
    except urllib.error.HTTPError as err:
        return err.code, err.read()


@contextlib.contextmanager
def open_db(db_path: Path):
    conn = sqlite3.connect(db_path)
    try:
        yield conn
    finally:
        conn.close()


def read_db_token(db_path: Path) -> str:
    with open_db(db_path) as conn:
        row = conn.execute("SELECT value FROM sync_state WHERE key = 'auth_token'").fetchone()
        assert row and row[0], "missing auth_token in local sync_state"
        return str(row[0])


def encode_rtblk(
    session_uuid: str,
    layouts: list[str],
    blocks: list[Dict[str, Any]],
    payloads: list[bytes],
) -> bytes:
    header = json.dumps(
        {"sessionUuid": session_uuid, "layouts": layouts, "blocks": blocks},
        separators=(",", ":"),
    ).encode("utf-8")
    return b"RTBLK01\x00" + struct.pack("<I", len(header)) + header + b"".join(payloads)


def run(rtcloud_bin: Path, work: Path) -> None:
    if not rtcloud_bin.is_file():
        raise FileNotFoundError(rtcloud_bin)

    server_dir = work / "server"
    db_a = work / "pc_a" / "abd_foc.sqlite3"
    db_b = work / "pc_b" / "abd_foc.sqlite3"
    invite = "TEAM-T1-SMOKE"

    help_text = run_cli(rtcloud_bin, ["--help"], parse_json=False)
    assert "rtcloud" in help_text and "fetch-blocks" in help_text, help_text
    unknown_err = run_cli(rtcloud_bin, ["unknown-subcmd"], expect_ok=False)
    assert "error" in json.loads(unknown_err), unknown_err

    st_init = run_cli(rtcloud_bin, ["status", "--db", str(db_a)])
    assert st_init["configured"] is False and st_init["loggedIn"] is False, st_init

    with CloudServer(rtcloud_bin, server_dir, invite) as srv:
        health = run_cli(rtcloud_bin, ["health", "--url", srv.url, "--db", str(db_a)])
        assert health["ok"] is True, health
        assert health["storage"] == "sqlite+local_fs", health
        assert health["authRequired"] is True, health

        for method, path, body in (
            ("GET", "/api/v1/auth/me", None),
            ("GET", "/api/v1/users", None),
            ("GET", "/api/v1/sync/pull?since=0", None),
            ("POST", "/api/v1/sync/push", b'{"machineId":"anon"}'),
            ("POST", "/api/v1/blobs/missing", b'{"sha256s":[]}'),
        ):
            code, _ = http_request(
                srv.url + path,
                method=method,
                body=body,
                headers={"Content-Type": "application/json"} if body is not None else {},
            )
            assert code == 401, (method, path, code)
        bad_auth_code, _ = http_request(
            srv.url + "/api/v1/auth/me",
            headers={"Authorization": "Token invalid-prefix"},
        )
        assert bad_auth_code == 401, bad_auth_code
        print("PASS [1/8] Server boot, CLI help/status, health & 401 auth guard", flush=True)

        run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "alice",
                "--password",
                "secret123",
                "--invite-code",
                "WRONG-CODE",
                "--db",
                str(db_a),
            ],
            expect_ok=False,
        )
        run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "a",
                "--password",
                "secret123",
                "--invite-code",
                invite,
                "--db",
                str(db_a),
            ],
            expect_ok=False,
        )
        run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "alice",
                "--password",
                "123",
                "--invite-code",
                invite,
                "--db",
                str(db_a),
            ],
            expect_ok=False,
        )

        reg_a = run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "Alice",
                "--password",
                "secret123",
                "--display-name",
                "Alice Lin",
                "--invite-code",
                invite,
                "--db",
                str(db_a),
            ],
        )
        assert reg_a["ok"] is True and reg_a["username"] == "alice" and reg_a["role"] == "admin", reg_a

        run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "alice",
                "--password",
                "another123",
                "--invite-code",
                invite,
                "--db",
                str(db_b),
            ],
            expect_ok=False,
        )

        reg_b = run_cli(
            rtcloud_bin,
            [
                "register",
                "--url",
                srv.url,
                "--username",
                "bob",
                "--password",
                "secret456",
                "--display-name",
                "Bob Wu",
                "--invite-code",
                invite,
                "--db",
                str(db_b),
            ],
        )
        assert reg_b["ok"] is True and reg_b["username"] == "bob" and reg_b["role"] == "member", reg_b

        me_a = run_cli(rtcloud_bin, ["whoami", "--db", str(db_a)])
        assert me_a["username"] == "alice" and me_a["role"] == "admin", me_a
        print("PASS [2/8] Registration validation, invite code, admin/member roles & conflict guard", flush=True)

        doc_bytes = b"NEO_75H_LD calibration manual v1 binary payload"
        doc_sha = hashlib.sha256(doc_bytes).hexdigest()
        doc_uuid = "01950000-0000-7000-8000-000000000101"
        sess_uuid = "01950000-0000-7000-8000-000000000201"
        now_ms = int(time.time() * 1000)

        with open_db(db_a) as conn:
            conn.execute(
                "INSERT INTO units(model, unit_sn, created_at, updated_at) VALUES (?, ?, ?, ?)",
                ("NEO_75H_LD", "SN-1001", "2026-12-24T10:00:00Z", now_ms),
            )
            conn.execute(
                "INSERT INTO doc_blobs(sha256, bytes, created_at, data) VALUES (?, ?, ?, ?)",
                (doc_sha, len(doc_bytes), now_ms, doc_bytes),
            )
            conn.execute(
                "INSERT INTO model_docs(doc_uuid, model_name, file_name, sha256, added_at, updated_at) "
                "VALUES (?, ?, ?, ?, ?, ?)",
                (doc_uuid, "NEO_75H_LD", "manual.pdf", doc_sha, now_ms, now_ms),
            )
            cur = conn.execute(
                "INSERT INTO sessions("
                "session_uuid, origin_machine, model, unit_sn, sn, project, transport, "
                "started_at, ended_at, samples, updated_at, blocks_total, blocks_bytes, blocks_local_cached"
                ") VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1)",
                (
                    sess_uuid,
                    "pc-a",
                    "NEO_75H_LD",
                    "SN-1001",
                    "SN-1001",
                    "NEO_75H_LD",
                    "ethercat",
                    "2026-12-24T10:00:00Z",
                    "2026-12-24T10:02:00Z",
                    200,
                    now_ms,
                    2,
                    10,
                ),
            )
            sid = cur.lastrowid
            conn.execute(
                "INSERT INTO events(session_id, seq, recorded_at, time_s, level, source, message) "
                "VALUES (?, 1, '2026-12-24 10:00:05', 5.0, 'info', 'drive', 'enabled')",
                (sid,),
            )
            conn.execute(
                "INSERT INTO snapshots(session_id, seq, recorded_at, action, source, entries_json) "
                "VALUES (?, 1, '2026-12-24 10:00:10', 'read', 'sdo', '[{\"id\":\"sdo.3102\",\"value\":1.5}]')",
                (sid,),
            )
            conn.execute(
                "INSERT INTO runs(session_id, seq, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json) "
                "VALUES (?, 1, '2026-12-24 10:00:20', 'friction_id', 'joint', 0, 200, '{\"coulomb\":0.12}', NULL)",
                (sid,),
            )
            lid = conn.execute(
                "INSERT INTO layouts(channels_json) VALUES (?)",
                ('["iq_a","id_a"]',),
            ).lastrowid
            conn.execute(
                "INSERT INTO blocks(session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload) "
                "VALUES (?, 0, 100, 0.0, 0.1, ?, 'delta-f32-zlib-v1', 5, ?)",
                (sid, lid, b"\x01\x02\x03\x04\x05"),
            )
            conn.execute(
                "INSERT INTO blocks(session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload) "
                "VALUES (?, 100, 100, 0.1, 0.2, ?, 'delta-f32-zlib-v1', 5, ?)",
                (sid, lid, b"\x06\x07\x08\x09\x0a"),
            )
            conn.commit()

        st_a_before = run_cli(rtcloud_bin, ["status", "--db", str(db_a)])
        assert (
            st_a_before["pendingUnits"],
            st_a_before["pendingDocs"],
            st_a_before["pendingBlobs"],
            st_a_before["pendingSessions"],
            st_a_before["pendingBlockBundles"],
        ) == (1, 1, 1, 1, 1), st_a_before

        push_rep = run_cli(rtcloud_bin, ["push", "--db", str(db_a)])
        assert push_rep["uploadedBlobs"] == 1 and push_rep["uploadedBlockBundles"] == 1, push_rep
        assert push_rep["pushedUnits"] == 1 and push_rep["pushedDocs"] == 1 and push_rep["pushedSessions"] == 1, push_rep

        st_a_after = run_cli(rtcloud_bin, ["status", "--db", str(db_a)])
        assert (
            st_a_after["pendingUnits"],
            st_a_after["pendingDocs"],
            st_a_after["pendingBlobs"],
            st_a_after["pendingSessions"],
            st_a_after["pendingBlockBundles"],
        ) == (0, 0, 0, 0, 0), st_a_after
        print("PASS [3/8] CLI pending counters & push upload of blobs, blocks and metadata", flush=True)

        pull_rep = run_cli(rtcloud_bin, ["pull", "--db", str(db_b)])
        assert pull_rep["pulledUnits"] == 1 and pull_rep["pulledDocs"] == 1 and pull_rep["pulledSessions"] == 1, pull_rep

        st_b = run_cli(rtcloud_bin, ["status", "--db", str(db_b)])
        assert st_b["remoteUncachedSessions"] == 1 and st_b["remoteUncachedDocs"] == 1, st_b

        with open_db(db_b) as conn:
            sess_row = conn.execute(
                "SELECT id, uploaded_by_username, blocks_local_cached, blocks_remote_ready "
                "FROM sessions WHERE session_uuid = ?",
                (sess_uuid,),
            ).fetchone()
            assert sess_row is not None, "pulled session missing on PC-B"
            b_sid, b_uploader, b_cached, b_ready = sess_row
            assert b_uploader == "alice" and b_cached == 0 and b_ready == 1, sess_row
            assert conn.execute("SELECT COUNT(*) FROM blocks WHERE session_id = ?", (b_sid,)).fetchone()[0] == 0
            assert conn.execute("SELECT COUNT(*) FROM events WHERE session_id = ?", (b_sid,)).fetchone()[0] == 1
            assert conn.execute("SELECT COUNT(*) FROM snapshots WHERE session_id = ?", (b_sid,)).fetchone()[0] == 1
            assert conn.execute("SELECT COUNT(*) FROM runs WHERE session_id = ?", (b_sid,)).fetchone()[0] == 1
            assert conn.execute("SELECT data FROM doc_blobs WHERE sha256 = ?", (doc_sha,)).fetchone()[0] is None
        print("PASS [4/8] CLI pull metadata, uploader attribution & lazy blob/block state", flush=True)

        fb1 = run_cli(rtcloud_bin, ["fetch-blocks", "--session", sess_uuid, "--db", str(db_b)])
        assert fb1["ok"] is True and fb1["downloaded"] is True, fb1
        fb2 = run_cli(rtcloud_bin, ["fetch-blocks", "--session", str(b_sid), "--db", str(db_b)])
        assert fb2["ok"] is True and fb2["downloaded"] is False, fb2

        fd1 = run_cli(rtcloud_bin, ["fetch-doc", "--sha256", doc_sha, "--db", str(db_b)])
        assert fd1["ok"] is True and fd1["downloaded"] is True, fd1
        fd2 = run_cli(rtcloud_bin, ["fetch-doc", "--sha256", doc_sha, "--db", str(db_b)])
        assert fd2["ok"] is True and fd2["downloaded"] is False, fd2

        with open_db(db_b) as conn:
            assert conn.execute("SELECT COUNT(*) FROM blocks WHERE session_id = ?", (b_sid,)).fetchone()[0] == 2
            assert conn.execute("SELECT data FROM doc_blobs WHERE sha256 = ?", (doc_sha,)).fetchone()[0] == doc_bytes

        users_doc = run_cli(rtcloud_bin, ["users", "--db", str(db_b)])
        alice_stats = next(u for u in users_doc["users"] if u["username"] == "alice")
        assert (
            alice_stats["uploadedSessions"],
            alice_stats["uploadedDocs"],
            alice_stats["uploadedBlobs"],
        ) == (1, 1, 1), alice_stats
        print("PASS [5/8] On-demand fetch-blocks/fetch-doc idempotency & team upload stats", flush=True)

        del_ts = now_ms + 5000
        with open_db(db_a) as conn:
            conn.execute(
                "UPDATE model_docs SET deleted_at = ?, updated_at = ?, synced_at = NULL WHERE doc_uuid = ?",
                (del_ts, del_ts, doc_uuid),
            )
            conn.commit()
        with open_db(db_b) as conn:
            conn.execute(
                "INSERT INTO units(model, unit_sn, created_at, updated_at) VALUES (?, ?, ?, ?)",
                ("YITA_100P_C", "SN-2002", "2026-12-24T10:05:00Z", del_ts),
            )
            conn.commit()

        run_cli(rtcloud_bin, ["sync", "--db", str(db_a)])
        sync_b = run_cli(rtcloud_bin, ["sync", "--db", str(db_b)])
        assert sync_b["pushedUnits"] == 1 and sync_b["pulledDocs"] == 1, sync_b
        sync_a = run_cli(rtcloud_bin, ["sync", "--db", str(db_a)])
        assert sync_a["pulledUnits"] == 1, sync_a

        with open_db(db_b) as conn:
            assert conn.execute("SELECT COUNT(*) FROM model_docs WHERE deleted_at IS NULL").fetchone()[0] == 0
        with open_db(db_a) as conn:
            yita_row = conn.execute(
                "SELECT uploaded_by_username FROM units WHERE model = 'YITA_100P_C' AND unit_sn = 'SN-2002'"
            ).fetchone()
            assert yita_row == ("bob",), yita_row
        print("PASS [6/8] Bidirectional sync, soft-delete propagation & cross-user attribution", flush=True)

        tok_b = read_db_token(db_b)
        auth_b = {"Authorization": f"Bearer {tok_b}"}
        missing_sha = "f" * 64
        code, raw = http_request(
            srv.url + "/api/v1/blobs/missing",
            method="POST",
            body=json.dumps({"sha256s": [doc_sha, missing_sha]}).encode("utf-8"),
            headers={**auth_b, "Content-Type": "application/json"},
        )
        assert code == 200 and json.loads(raw)["missing"] == [missing_sha], (code, raw)

        code, _ = http_request(srv.url + "/api/v1/blobs/not-a-sha", method="PUT", body=b"abc", headers=auth_b)
        assert code == 400, code
        code, _ = http_request(srv.url + f"/api/v1/blobs/{missing_sha}", method="PUT", body=b"mismatch", headers=auth_b)
        assert code == 400, code
        code, _ = http_request(srv.url + f"/api/v1/blobs/{missing_sha}", method="GET", headers=auth_b)
        assert code == 404, code

        code, _ = http_request(
            srv.url + f"/api/v1/sessions/{sess_uuid}/blocks",
            method="PUT",
            body=b"BADMAGIC1234",
            headers=auth_b,
        )
        assert code == 400, code
        mismatch_bundle = encode_rtblk("01950000-0000-7000-8000-000000009999", ['["iq_a"]'], [], [])
        code, _ = http_request(
            srv.url + f"/api/v1/sessions/{sess_uuid}/blocks",
            method="PUT",
            body=mismatch_bundle,
            headers=auth_b,
        )
        assert code == 400, code
        code, _ = http_request(
            srv.url + "/api/v1/sessions/01950000-0000-7000-8000-00000000dead/blocks",
            method="GET",
            headers=auth_b,
        )
        assert code == 404, code

        spoof_req = {
            "machineId": "spoof-machine",
            "units": [
                {
                    "model": "YITA_100P_C",
                    "unitSn": "SN-SPOOF",
                    "createdAt": "2026-12-24T10:10:00Z",
                    "updatedAt": del_ts + 1000,
                    "uploadedByUserId": "fake-admin-id",
                    "uploadedByUsername": "alice",
                }
            ],
            "modelDocs": [],
            "sessions": [],
        }
        code, raw = http_request(
            srv.url + "/api/v1/sync/push",
            method="POST",
            body=json.dumps(spoof_req).encode("utf-8"),
            headers={**auth_b, "Content-Type": "application/json"},
        )
        assert code == 200 and json.loads(raw)["uploadedByUsername"] == "bob", (code, raw)

        since = 0
        pages = 0
        saw_spoof = False
        while True:
            code, raw = http_request(srv.url + f"/api/v1/sync/pull?since={since}&limit=1", headers=auth_b)
            assert code == 200, (code, raw)
            page = json.loads(raw)
            pages += 1
            for unit in page["units"]:
                if unit["unitSn"] == "SN-SPOOF":
                    assert unit["uploadedByUsername"] == "bob", unit
                    saw_spoof = True
            if not page["hasMore"]:
                break
            assert page["nextSeq"] > since, (since, page)
            since = page["nextSeq"]
            assert pages < 50, "pagination did not terminate"
        assert pages >= 3 and saw_spoof, (pages, saw_spoof)
        print("PASS [7/8] HTTP validation (SHA-256/rtblk/404), server-side attribution & pull pagination", flush=True)

        run_cli(rtcloud_bin, ["logout", "--db", str(db_b)])
        revoked_code, _ = http_request(srv.url + "/api/v1/auth/me", headers=auth_b)
        assert revoked_code == 401, revoked_code
        assert run_cli(rtcloud_bin, ["status", "--db", str(db_b)])["loggedIn"] is False

        run_cli(
            rtcloud_bin,
            [
                "login",
                "--url",
                srv.url,
                "--username",
                "bob",
                "--password",
                "wrong-password",
                "--db",
                str(db_b),
            ],
            expect_ok=False,
        )
        relogin = run_cli(
            rtcloud_bin,
            [
                "login",
                "--url",
                srv.url,
                "--username",
                "bob",
                "--password",
                "secret456",
                "--db",
                str(db_b),
            ],
        )
        assert relogin["ok"] is True and relogin["username"] == "bob", relogin

        collab_ticket = "rtlink1:eJyrVkrLzClJLSpWsoqOrQUAJusF6Q"
        pub_room = run_cli(
            rtcloud_bin,
            [
                "collab",
                "publish",
                "--ticket",
                collab_ticket,
                "--host-label",
                "LAB-BENCH-SMOKE",
                "--device",
                "YITA-88P",
                "--permission",
                "control",
                "--db",
                str(db_a),
            ],
        )
        assert len(pub_room["shortCode"]) == 6, pub_room
        listed_rooms = run_cli(rtcloud_bin, ["collab", "list", "--db", str(db_b)])
        assert len(listed_rooms["sessions"]) == 1, listed_rooms
        assert listed_rooms["sessions"][0]["hostLabel"] == "LAB-BENCH-SMOKE", listed_rooms
        resolved_room = run_cli(
            rtcloud_bin,
            ["collab", "resolve", pub_room["displayCode"], "--db", str(db_b)],
        )
        assert resolved_room["ticket"] == collab_ticket, resolved_room
        unpub_res = run_cli(
            rtcloud_bin,
            ["collab", "unpublish", "--code", pub_room["shortCode"], "--db", str(db_a)],
        )
        assert unpub_res["ok"] is True and unpub_res["removed"] is True, unpub_res
        after_rooms = run_cli(rtcloud_bin, ["collab", "list", "--db", str(db_b)])
        assert after_rooms["sessions"] == [], after_rooms

    with CloudServer(rtcloud_bin, server_dir, invite) as srv_restarted:
        tok_a = read_db_token(db_a)
        code, raw = http_request(
            srv_restarted.url + "/api/v1/auth/me",
            headers={"Authorization": f"Bearer {tok_a}"},
        )
        assert code == 200 and json.loads(raw)["username"] == "alice", (code, raw)
        code, blob_raw = http_request(
            srv_restarted.url + f"/api/v1/blobs/{doc_sha}",
            headers={"Authorization": f"Bearer {tok_a}"},
        )
        assert code == 200 and blob_raw == doc_bytes, (code, len(blob_raw))
    print("PASS [8/8] Logout token revocation, relogin & server restart persistence", flush=True)
    print("PASS 第1层 rtcloud 回归: 服务端进程, CLI 子命令, HTTP 协议边界与重启持久化通过", flush=True)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    parser = argparse.ArgumentParser(description="第 1 层: rtcloud 服务端, CLI 与 HTTP 协议回归")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--rtcloud", type=Path, help="显式指定 rtcloud 可执行文件路径")
    args = parser.parse_args(argv)
    rtcloud_bin = args.rtcloud.resolve() if args.rtcloud else (args.bin_dir.resolve() / f"rtcloud{EXE_SUFFIX}")
    with tempfile.TemporaryDirectory(prefix="abd-rtcloud-smoke-") as folder:
        run(rtcloud_bin, Path(folder))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
