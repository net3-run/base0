# /// script
# requires-python = ">=3.11"
# dependencies = ["redis==8.2.0", "psycopg[binary]==3.3.10"]
# ///
"""Differential test. Use libpq PG* variables for a PG 19 test DB with anydb_pgext."""
import os
import random
import subprocess
import tempfile
from pathlib import Path

import psycopg
from redis import Redis, ResponseError

HERE = Path(__file__).resolve().parent
SQL = HERE / "sql"
RNG = random.Random(20261214)


def be(n, size=8):
    return n.to_bytes(size, "big", signed=n < 0)


def check_math(pg, vk):
    total = 0
    for ty, width, signed in (("u8", 1, False), ("u32", 4, False), ("u64", 8, False),
                              ("bigint", 8, True), ("i128", 16, True), ("u128", 16, False)):
        high = (1 << (8 * width - signed)) - 1
        low = -high - 1 if signed else 0
        pool = [low, low + 1] if signed else []
        pool += [0, 1, high - 1, high]
        if width >= 8:
            pool += [2**53 - 1, 2**53, 2**53 + 1]
        for op in ("add", "sub"):
            name = f"calc_{ty}_{op}"
            samples = [(x, y) for x in pool for y in pool]
            samples += [(RNG.randint(low, high), RNG.randint(low, high)) for _ in range(64)]
            for a, b in samples:
                try:
                    with pg.transaction():
                        value = pg.execute(f"SELECT {name}(%s::{ty},%s::{ty})::text",
                                           (str(a), str(b))).fetchone()[0]
                    expected = be(int(value), width)
                except psycopg.errors.NumericValueOutOfRange:
                    expected = None
                try:
                    got = vk.fcall(name, 0, be(a, width), be(b, width))
                    assert got is not None
                except ResponseError as err:
                    assert "out of range" in str(err), err
                    got = None
                assert got == expected, (name, a, b, got, expected)
                total += 1
    for n in [-2**127, -2**63 - 1, -2**63, -1, 0, 1, 2**63 - 1, 2**63, 2**127 - 1]:
        if -(2**63) <= n < 2**63:
            assert vk.fcall("narrow", 0, be(n, 16)) == be(n)
            assert vk.fcall("widen", 0, be(n)) == be(n, 16)
        else:
            try:
                vk.fcall("narrow", 0, be(n, 16))
                raise AssertionError("missing bigint overflow")
            except ResponseError as err:
                assert "out of range" in str(err)
    assert vk.fcall("wide_low", 0) == be(-2**127, 16)
    for a, b in [(0, 0), (2**53 + 1, 2**53), (-2**63, 2**63 - 1)]:
        assert vk.fcall("wide_flag", 0, be(a), be(b)) is (a > b)
    assert pg.execute("SELECT wide_flag(1, NULL)").fetchone()[0] is False
    assert vk.fcall("wide_flag", 0, be(1)) is False
    assert pg.execute("SELECT wide_strict_gt(1, NULL)").fetchone()[0] is None
    assert vk.fcall("wide_strict_gt", 0, be(1)) is None
    assert pg.execute("SELECT wide_strict_gt(5, 1)").fetchone()[0] is True
    assert vk.fcall("wide_strict_gt", 0, be(5), be(1)) is True
    print("checked arithmetic", total)


def check_index(pg, vk):
    group = be(1, 4)
    end = 2**127 - 1
    bounds = (-2**127, -1, 0, 1, end)
    for i in range(1, 801):
        score = RNG.choice((*bounds, RNG.randrange(-end, end)))
        tag = RNG.getrandbits(128)
        grp = 1 if i % 4 else 2
        value = pg.execute("SELECT wide_add(%s::u64,%s::u32,%s::i128,%s::u128,%s)::text",
                           (str(i), str(grp), str(score), str(tag), str(i))).fetchone()[0]
        assert vk.fcall("wide_add", 0, be(i), be(grp, 4), be(score, 16),
                        be(tag, 16), str(i)) == be(int(value))

    def page():
        score, key = end, 2**64 - 1
        count = 0
        while True:
            limit = RNG.randint(1, 64)
            row = pg.execute("""SELECT id::text,score::text,tag::text
                FROM wide_page(1::u32,%s::i128,%s::u64,%s)""",
                             (str(score), str(key), limit)).fetchall()
            actual = vk.fcall("wide_page", 0, group, be(score, 16), be(key), be(limit))
            assert actual == [[be(int(k)), be(int(s), 16), be(int(t), 16)] for k, s, t in row]
            if not row:
                return count
            key, score = map(int, row[-1][:2])
            count += len(row)

    assert page() == 600
    for bound in bounds:
        value = pg.execute("SELECT wide_max(1::u32,%s::i128)::text", (str(bound),)).fetchone()[0]
        assert vk.fcall("wide_max", 0, group, be(bound, 16)) == (
            None if value is None else be(int(value), 16))
    assert vk.fcall("wide_min", 0, group) == be(-2**127, 16)
    for limit in [0, 1, 2, 17, 512, 599, 610]:
        expected = pg.execute("SELECT id::text,tag::text FROM wide_top(1::u32,%s)", (limit,)).fetchall()
        actual = vk.fcall("wide_top", 0, group, be(limit))
        assert actual == [[be(int(k)), be(int(t), 16)] for k, t in expected]
        if limit < 2:
            assert vk.fcall("wide_one", 0, group, be(limit)) == (actual[0][0] if limit else None)
        else:
            try:
                vk.fcall("wide_one", 0, group, be(limit))
                raise AssertionError("expected cardinality violation")
            except ResponseError as err:
                assert "more than one row" in str(err)
    for bound in bounds:
        count = pg.execute("SELECT wide_count(1::u32,%s::i128)", (str(bound),)).fetchone()[0]
        assert vk.fcall("wide_count", 0, group, be(bound, 16)) == be(count)
    for grp in (1, 3):
        for fn in ("wide_has", "wide_has_count"):
            expect = pg.execute(f"SELECT {fn}(%s::u32)", (str(grp),)).fetchone()[0]
            assert vk.fcall(fn, 0, be(grp, 4)) is expect
    for code in ("1", "missing"):
        expect = pg.execute("SELECT wide_has_code(%s)", (code,)).fetchone()[0]
        assert vk.fcall("wide_has_code", 0, code) is expect
    assert pg.execute("SELECT wide_match(1::u64,1::u32)").fetchone()[0] == 1
    assert vk.fcall("wide_match", 0, be(1), group) == be(1)
    assert pg.execute("SELECT wide_total()").fetchone()[0] == 800
    assert vk.fcall("wide_total", 0) == be(800)
    assert [int(r[0]) for r in pg.execute("SELECT x::text FROM wide_distinct_grp() AS x").fetchall()] == [1, 2]
    assert vk.fcall("wide_distinct_grp", 0) == [be(1, 4), be(2, 4)]
    for g in (1, 2, 99):
        exp_sum = pg.execute("SELECT wide_sum_grp(%s::u32)", (str(g),)).fetchone()[0]
        got_sum = vk.fcall("wide_sum_grp", 0, be(g, 4))
        assert got_sum == (None if exp_sum is None else be(exp_sum))
    for lim, off in ((5, 0), (5, 3), (10, 595), (5, 700), (3, None)):
        if off is None:
            exp_p = pg.execute("SELECT id::text,score::text FROM wide_page_off(1::u32,%s,NULL)", (lim,)).fetchall()
            got_p = vk.fcall("wide_page_off", 0, group, be(lim))
        else:
            exp_p = pg.execute("SELECT id::text,score::text FROM wide_page_off(1::u32,%s,%s)", (lim, off)).fetchall()
            got_p = vk.fcall("wide_page_off", 0, group, be(lim), be(off))
        assert got_p == [[be(int(k)), be(int(s), 16)] for k, s in exp_p]
    exp_all_off = pg.execute("SELECT id::text,score::text FROM wide_page_off(1::u32,NULL,590)").fetchall()
    assert len(exp_all_off) == 10
    for pid, g1, g2 in ((1, 1, 9), (1, 2, 9), (4, 2, 9)):
        exp_in = list(pg.execute("SELECT in_hit, not_in_null FROM wide_in_grp(%s::u64,%s::u32,%s::u32)",
                                 (str(pid), str(g1), str(g2))).fetchone())
        assert vk.fcall("wide_in_grp", 0, be(pid), be(g1, 4), be(g2, 4)) == [exp_in]
    exp_u = [r[0] for r in pg.execute("SELECT x::text FROM wide_or_union(2::u32,'1') AS x").fetchall()]
    assert vk.fcall("wide_or_union", 0, be(2, 4), "1") == [be(int(k)) for k in exp_u]
    exp_u_dup = [r[0] for r in pg.execute("SELECT x::text FROM wide_or_union(2::u32,'4') AS x").fetchall()]
    assert vk.fcall("wide_or_union", 0, be(2, 4), "4") == [be(int(k)) for k in exp_u_dup]
    assert page() == 600
    before = {k: vk.dump(k) for k in vk.scan_iter()}
    try:
        with pg.transaction():
            pg.execute("SELECT wide_drop_checked(1::u32,1::i128)")
        raise AssertionError("missing PostgreSQL overflow")
    except psycopg.errors.NumericValueOutOfRange:
        pass
    try:
        vk.fcall("wide_drop_checked", 0, group, be(1, 16))
        raise AssertionError("missing Valkey overflow")
    except ResponseError as err:
        assert "out of range" in str(err)
    assert before == {k: vk.dump(k) for k in vk.scan_iter()}, "partial DELETE on overflow"
    try:
        with pg.transaction():
            pg.execute("SELECT wide_conflict(1::u32, 'dup')")
        raise AssertionError("missing PostgreSQL conflict")
    except psycopg.errors.UniqueViolation:
        pass
    try:
        vk.fcall("wide_conflict", 0, group, "dup")
        raise AssertionError("missing Valkey conflict")
    except ResponseError as err:
        assert "unique violation" in str(err)
    assert before == {k: vk.dump(k) for k in vk.scan_iter()}
    assert pg.execute("SELECT wide_retag(1::u32,0::u128)").fetchone()[0] == 600
    assert vk.fcall("wide_retag", 0, group, bytes(16)) == be(600)
    assert page() == 600
    assert pg.execute("SELECT wide_drop(1::u32)").fetchone()[0] == 600
    assert vk.fcall("wide_drop", 0, group) == be(600)
    assert page() == 0
    assert vk.hlen("t:wide") == vk.hlen("u:wide_code") == vk.zcard("i:wide_by_score") == 200
    print("checked reverse pagination, extrema, conflict, update and delete")


def check_site(vk, site_lua):
    vk.function_load(site_lua.read_bytes())
    vk.set("s:iam_uid", 2**53 - 1)
    assert vk.fcall("iam_uid_add", 0, "first") == be(2**53)
    assert vk.fcall("iam_uid_add", 0, "second") == be(2**53 + 1)
    vk.set("s:iam_uid", 2**53)
    try:
        vk.fcall("iam_uid_add", 0, "collision")
        raise AssertionError("overwrote an existing primary key")
    except ResponseError as err:
        assert "unique violation" in str(err)
    assert vk.fcall("iam_uid_get", 0, be(2**53 + 1)) == [[be(2**53 + 1), b"second"]]

    # An independent timestamp CTE must fail before host and mail are inserted.
    vk.hset("t:iam_user_mail", be(123), be(99) + be(2**64 - 1))
    vk.zadd("i:iam_user_mail_uid_ts_idx", {be(99) + bytes(8) + be(2**64 - 1 - 123): 0})
    try:
        vk.fcall("iam_mail_bind", 0, be(99), "overflow.test", "user")
        raise AssertionError("missing timestamp overflow")
    except ResponseError as err:
        assert "out of range" in str(err)
    assert vk.exists("t:iam_host", "t:iam_mail", "s:iam_host", "s:iam_mail") == 0
    print("checked sequence precision, primary key collision and CTE preflight")


def main():
    with tempfile.TemporaryDirectory() as temp, psycopg.connect() as pg:
        lua = Path(temp) / "wide.lua"
        site_lua = Path(temp) / "site.lua"
        subprocess.run(["cargo", "run", "-q", "-p", "base0_gen", "--", "kv",
                        "--ddl", SQL / "wide_ddl.sql", "--fn", SQL / "wide_fn.sql",
                        "--lib", "wide", "--lua", lua], check=True)
        subprocess.run(["cargo", "run", "-q", "-p", "base0_gen", "--", "kv",
                        "--module", HERE.parents[1] / "mod/audit",
                        "--module", HERE.parents[1] / "mod/iam",
                        "--lib", "site_db", "--lua", site_lua], check=True)
        pg.execute("CREATE SCHEMA wide_test")
        pg.execute("SET LOCAL search_path = wide_test, public")
        for path in ("wide_ddl.sql", "wide_fn.sql"):
            pg.execute((SQL / path).read_text())
        vk = Redis(host="127.0.0.1", port=int(os.environ["VALKEY_PORT"]),
                   password=os.getenv("VALKEY_PASSWORD"), protocol=3)
        assert not vk.dbsize() and not vk.function_list(), "use an empty disposable instance"
        vk.function_load(lua.read_bytes())
        check_math(pg, vk)
        check_index(pg, vk)
        check_site(vk, site_lua)
        pg.rollback()


if __name__ == "__main__":
    main()
