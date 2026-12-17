# /// script
# requires-python = ">=3.11"
# dependencies = ["redis==8.2.0"]
# ///
"""Compare bundles on a disposable Valkey, clearing data before each case group. Pass the pre-change Lua file first."""
import hashlib
import json
import random
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from redis import Redis
from redis.exceptions import ConnectionError


def docker(*args):
    return subprocess.check_output(["docker", *args], text=True).strip()


def be(n):
    return n.to_bytes(8, "big")


def be4(n):
    return n.to_bytes(4, "big")


def recorder(client, label_file, size):
    def measure(label, requests):
        before = client.info("commandstats")
        for start in range(0, len(requests), 128):
            with client.pipeline(transaction=False) as pipe:
                for req in requests[start:start + 128]:
                    pipe.fcall(req[0], 0, *req[1:])
                reply = pipe.execute()
        after = client.info("commandstats")

        def diff(cmd, metric="calls"):
            key = "cmdstat_" + cmd
            return after.get(key, {}).get(metric, 0) - before.get(key, {}).get(metric, 0)

        n = len(requests)
        assert diff("fcall") == n
        result = dict(case=label, n=size, file=label_file, calls=n,
                      us=round(diff("fcall", "usec") / n, 3),
                      commands={cmd[8:]: diff(cmd[8:]) for cmd in after
                                if cmd not in ("cmdstat_info", "cmdstat_fcall") and diff(cmd[8:])})
        result["inner"] = sum(result["commands"].values()) / n
        print(json.dumps(result), flush=True)
        return reply[-1]

    return measure


def run(client, bundle, size):
    client.flushall()
    client.function_load(bundle.read_bytes(), replace=True)
    hot = be(1)
    end = be(2**64 - 1)
    digest = bytes(16)
    rng = random.Random(20261214)

    measure = recorder(client, str(bundle), size)
    assert client.fcall("iam_agent_intern", 0, digest, b"agent") == hot
    measure("insert", [("iam_signed_sign_in", hot if i % 4 else be(i + 2), be(i + 1))
                       for i in range(size)])
    assert len(client.fcall("iam_signed_uid_li", 0, hot)) == size * 3 // 4
    print(json.dumps(dict(n=size, file=str(bundle), signed_bytes=sum(
        client.memory_usage(k, samples=0) for k in client.scan_iter(match="*:iam_signed*")))))
    assert measure("pk", [("iam_agent_get", hot)] * 3000) == b"agent"
    assert measure("unique", [("iam_agent_id_by_hash", digest)] * 3000) == hot
    assert measure("first", [("iam_signed_cur_uid", hot)] * 3000) == be(size)
    active = measure("list", [("iam_signed_uid_li", hot)] * max(12, 65536 // size))
    expected = [be(i + 1) for i in reversed(range(size)) if i % 4]
    assert [r[0] for r in active] == expected
    measure("conflict", [("iam_signed_sign_in", hot, be(2))] * 1000)
    measure("mix90", [("iam_signed_cur_uid", hot) if rng.random() < .9
                      else ("iam_signed_sign_in", hot, be(2)) for _ in range(2000)])
    count = measure("update", [("iam_signed_sign_out_device", hot)])
    assert count == be(size * 3 // 4)
    assert measure("history", [("iam_signed_history_uid_li", hot)] * max(12, 65536 // size)) == expected
    for i in range(32):
        client.fcall("iam_mail_bind", 0, hot, b"bench.test", str(i))
    mail = measure("mail_join", [("iam_mail_li", hot)] * 400)
    assert [r[0] for r in mail] == [be(i) for i in range(32, 0, -1)]
    measure("log_insert", [("audit_log_add", hot, hot, str(i % 7), hot,
                            b"" if i % 2 else b"\x04\x7f\0\0\1", bytes(i % 128))
                           for i in range(size)])
    page = min(32, size // 4)
    cursor = client.fcall("audit_log_by_uid", 0, hot, b"\0", be4(size - page))[1]
    for name, req, last in [
        ("join", ("audit_log_by_uid", hot, b"\0", be4(page)), size),
        ("deep", ("audit_log_by_uid", hot, b"\1", be4(page), cursor[0], cursor[1]), page),
    ]:
        row = measure(name, [req] * 400)[0]
        assert [r[0] for r in row] == [be(last - i) for i in range(page)]
    measure("range", [("audit_log_by_action", "1", b"\0", be4(page))] * 400)
    measure("delete", [("audit_log_purge_before", end, be(128))] * ((size + 127) // 128))
    assert client.hlen("t:audit_log") == 0


def run_wide(client):
    sql = Path(__file__).resolve().parents[1] / "tests/sql"
    with tempfile.TemporaryDirectory() as temp:
        lua = Path(temp) / "wide.lua"
        subprocess.run(["cargo", "run", "-q", "-p", "base0_gen", "--", "kv",
                        "--ddl", sql / "wide_ddl.sql", "--fn", sql / "wide_fn.sql",
                        "--lib", "wide", "--lua", lua], check=True, stdout=sys.stderr)
        client.function_load(lua.read_bytes(), replace=True)
    group = (1).to_bytes(4, "big")
    for _ in range(5):
        for size in (64, 4096):
            client.flushall()
            measure = recorder(client, "wide", size)
            tags = random.Random(20261214).randbytes(16 * size)
            assert measure("wide_insert", [
                ("wide_add", be(i + 1), group, i.to_bytes(16, "big"),
                 tags[16*i:16*i+16], str(i)) for i in range(size)]) == be(size)
            for bound in (0, size // 2, size - 1, size):
                arg = bound.to_bytes(16, "big")
                assert measure(f"count_{size-bound}", [
                    ("wide_count", group, arg)] * 1000) == be(size - bound)
            end = size.to_bytes(16, "big")
            assert measure("max", [("wide_max", group, end)] * 1000) == (size-1).to_bytes(16, "big")
            top = measure("top_8", [("wide_top", group, be(8))] * max(10, 32768 // size))
            assert [r[1] for r in top] == sorted(
                (tags[i:i+16] for i in range(0, len(tags), 16)), reverse=True)[:8]
            assert measure("wide_update", [("wide_retag", group, bytes(16))]) == be(size)
            assert measure("wide_delete", [("wide_drop", group)]) == be(size)


def main():
    container = docker("run", "--rm", "-d", "-p", "127.0.0.1::6379", "valkey/valkey:9-alpine",
                       "valkey-server", "--save", "", "--appendonly", "no")
    try:
        port = int(docker("port", container, "6379/tcp").split(":")[-1])
        client = Redis(host="127.0.0.1", port=port, protocol=3)
        for _ in range(100):
            try:
                if client.ping():
                    break
            except ConnectionError:
                time.sleep(.05)
        bundle_list = [Path(v) for v in sys.argv[1:]] or [Path("site_db/src/kv_gen.lua")]
        print(json.dumps({"version": client.info("server").get("valkey_version"),
                          "sha256": {str(p): hashlib.sha256(p.read_bytes()).hexdigest()
                                     for p in bundle_list}}))
        for _ in range(5):
            for size in (64, 4096):
                for bundle in bundle_list:
                    run(client, bundle, size)
            bundle_list.reverse()
        run_wide(client)
    finally:
        docker("rm", "-f", container)


if __name__ == "__main__":
    main()
