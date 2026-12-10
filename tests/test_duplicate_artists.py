"""Unit and disposable-PostgreSQL integration tests for Phase 1 duplicate Artist tooling."""

from __future__ import annotations

import csv
import importlib.util
import shutil
import socket
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
OPS_DIR = REPO_ROOT / "scripts" / "ops"
MIGRATIONS_DIR = REPO_ROOT / "api" / "migrations"

sys.path.insert(0, str(OPS_DIR))
import artist_dedup_lib as lib  # noqa: E402


def _load_script(name: str):
    mod_name = name.replace("-", "_")
    spec = importlib.util.spec_from_file_location(mod_name, OPS_DIR / f"{name}.py")
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    sys.modules[mod_name] = mod
    spec.loader.exec_module(mod)
    return mod


detect_mod = _load_script("detect-duplicate-artists")
merge_mod = _load_script("merge-duplicate-artists")


def _art(
    aid: int,
    name: str,
    *,
    rel: int = 1,
    tac: int = 5,
    kind: str = "group",
    system_key: str | None = None,
    lock: int = 0,
    ext: int = 0,
    artw: int = 0,
) -> lib.ArtistRecord:
    return lib.ArtistRecord(
        id=aid,
        public_id=f"00000000-0000-4000-8000-{aid:012d}",
        display_name=name,
        name_key=" ".join(name.strip().lower().split()),
        kind=kind,
        sort_name=None,
        system_key=system_key,
        revision=1,
        release_count=rel,
        track_credit_count=tac,
        field_lock_count=lock,
        external_id_count=ext,
        artwork_count=artw,
    )


def _rel(
    rid: int,
    aid: int,
    title: str,
    *,
    year: int | None = 1971,
    classification: str = "studio",
) -> lib.ReleaseRecord:
    return lib.ReleaseRecord(
        id=rid,
        main_artist_id=aid,
        title=title,
        canonical_title_key=" ".join(title.strip().lower().split()),
        original_year=year,
        release_kind="real",
        classification=classification,
    )


class TestArtistDedupUnit(unittest.TestCase):
    def test_unicode_normalization_preserves_cjk_and_normalizes_punctuation(self) -> None:
        self.assertEqual(lib.normalize_unicode_soft_key("AC/DC"), lib.normalize_unicode_soft_key("AC-DC"))
        self.assertEqual(
            lib.normalize_unicode_soft_key("Bachman-Turner Overdrive"),
            lib.normalize_unicode_soft_key("Bachman–Turner Overdrive"),
        )
        self.assertEqual(
            lib.normalize_unicode_soft_key("Dinosaur Jr."),
            lib.normalize_unicode_soft_key("Dinosaur Jr"),
        )
        self.assertEqual(
            lib.normalize_unicode_soft_key("Ah! Kosmos, Hainbach"),
            lib.normalize_unicode_soft_key("Ah__x21 Kosmos, Hainbach"),
        )
        # Distinct Japanese CJK voice-actor strings MUST NOT collapse to "cv"!
        jp1 = lib.normalize_unicode_soft_key("ゴールドシップ (CV. 上田 瞳)")
        jp2 = lib.normalize_unicode_soft_key("オグリキャップ (CV.高柳知葉)")
        self.assertNotEqual(jp1, jp2)
        self.assertNotEqual(lib.fold_diacritics(jp1), lib.fold_diacritics(jp2))

    def test_billy_joel_comma_inversion_plus_release_is_tier1(self) -> None:
        a = _art(1, "Billy Joel", rel=18)
        b = _art(2, "Joel, Bill", rel=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Cold Spring Harbor", year=1971)],
                2: [_rel(11, 2, "Cold Spring Harbor", year=1971)],
            },
        )
        counts = lib.compute_release_title_artist_counts(ctx.releases_by_artist)
        ev = lib.evaluate_pair(a, b, ctx, counts)
        self.assertEqual(ev.tier, lib.TIER_HIGH)
        self.assertEqual(ev.default_action, lib.ACTION_MERGE)
        self.assertEqual(ev.lev_dist, 1)
        self.assertEqual(ev.shared_releases, 1)
        self.assertEqual(lib.choose_winner([a, b]).id, 1)

    def test_simply_red_typo_with_shared_release_is_tier1(self) -> None:
        a = _art(1, "Simply Red", rel=10)
        b = _art(2, "Simpley Red", rel=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Picture Book", year=1985)],
                2: [_rel(11, 2, "Picture Book", year=1985)],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_HIGH)
        self.assertEqual(ev.lev_dist, 1)

    def test_diacritics_without_shared_release_require_review(self) -> None:
        a = _art(1, "Motörhead", rel=10)
        b = _art(2, "Motorhead", rel=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Ace of Spades", year=1980)],
                2: [_rel(11, 2, "Overkill", year=1979)],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_REVIEW)
        self.assertIn("diacritic_folded", ev.signals)

    def test_leading_the_without_shared_release_guards_cake_vs_the_cake(self) -> None:
        a = _art(1, "Cake", rel=5)
        b = _art(2, "The Cake", rel=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Fashion Nugget", year=1996)],
                2: [_rel(11, 2, "The Cake", year=1967)],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_REVIEW)
        self.assertNotEqual(ev.tier, lib.TIER_HIGH)

    def test_backing_bands_and_projects_are_protected_even_with_shared_releases(self) -> None:
        pairs = [
            ("Colin Hay", "Colin Hay Band", "backing_band_of"),
            ("Bob Marley", "Bob Marley & The Wailers", "backing_band_of"),
            ("Nick Cave", "Nick Cave & the Bad Seeds", "backing_band_of"),
            ("Prince", "Prince And The Revolution", "backing_band_of"),
            ("Devin Townsend", "Devin Townsend Project", "side_project_of"),
            ("George Jones", "George Jones & Tammy Wynette", "collaborates_with"),
            ("Busta Rhymes", "Busta Rhymes & J Dilla", "collaborates_with"),
        ]
        for idx, (n1, n2, expected_rel) in enumerate(pairs, start=1):
            a = _art(idx * 10, n1, rel=5)
            b = _art(idx * 10 + 1, n2, rel=5)
            ctx = lib.DetectionContext(
                artists={a.id: a, b.id: b},
                releases_by_artist={
                    a.id: [_rel(100 + idx, a.id, "Shared Album", year=1984)],
                    b.id: [_rel(200 + idx, b.id, "Shared Album", year=1984)],
                },
            )
            ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
            self.assertEqual(ev.tier, lib.TIER_RELATED, f"Failed for {n1} vs {n2}")
            self.assertEqual(ev.default_action, lib.ACTION_KEEP_SEPARATE)
            self.assertTrue(ev.cannot_merge)
            self.assertEqual(ev.proposed_relationship_type, expected_rel)

    def test_compound_formatting_variant_routes_to_review_without_alias(self) -> None:
        a = _art(1, "Busta Rhymes & J Dilla", rel=1)
        b = _art(2, "Busta Rhymes X J Dilla", rel=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Dillagence II", year=2008)],
                2: [_rel(11, 2, "Dillagence II", year=2008)],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_REVIEW)
        self.assertIn("compound_format_variant", ev.signals)
        add_alias, note = lib.check_alias_eligibility(a, b, ev.tier, ctx)
        self.assertFalse(add_alias)
        self.assertEqual(note, "compound_billing")

    def test_conflicting_external_ids_block_merge_even_for_identical_soft_keys(self) -> None:
        a = _art(1, "AC/DC", rel=10, ext=1)
        b = _art(2, "AC-DC", rel=1, ext=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            external_ids_by_artist={
                1: [lib.ExternalIdRecord(1, "musicbrainz", "mbid-1")],
                2: [lib.ExternalIdRecord(2, "musicbrainz", "mbid-2")],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, {})
        self.assertEqual(ev.tier, lib.TIER_DISTINCT)
        self.assertTrue(ev.ext_id_conflict)
        self.assertTrue(ev.cannot_merge)

    def test_soundtracks_and_splits_are_filtered_as_distinct(self) -> None:
        a = _art(1, "Travis Scott", rel=5)
        b = _art(2, "Ludwig Göransson", rel=5)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Tenet (Original Motion Picture Soundtrack)", year=2020, classification="soundtrack")],
                2: [_rel(11, 2, "Tenet (Original Motion Picture Soundtrack)", year=2020, classification="soundtrack")],
            },
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_DISTINCT)
        self.assertTrue(ev.cannot_merge)

    def test_historical_name_change_with_rare_release_and_tracks_routes_to_review(self) -> None:
        a = _art(1, "Terence Trent D'Arby", rel=4)
        b = _art(2, "Sananda Maitreya", rel=2)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b},
            releases_by_artist={
                1: [_rel(10, 1, "Introducing The Hardline According To", year=1987)],
                2: [_rel(11, 2, "Introducing The Hardline According To", year=1987)],
            },
            shared_track_counts={(1, 2): 9},
        )
        ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
        self.assertEqual(ev.tier, lib.TIER_REVIEW)

    def test_transitive_merge_protection_and_independent_executor_guard(self) -> None:
        # Bob Marley + Marley, Bob -> valid tier1_high cluster.
        # Bob Marley & The Wailers -> distinct musical entity, MUST NOT be pulled in transitively!
        a = _art(1, "Bob Marley", rel=10)
        b = _art(2, "Marley, Bob", rel=1)
        c = _art(3, "Bob Marley & The Wailers", rel=12)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b, 3: c},
            releases_by_artist={
                1: [_rel(10, 1, "Exodus", year=1977)],
                2: [_rel(11, 2, "Exodus", year=1977)],
                3: [_rel(12, 3, "Exodus", year=1977)],
            },
        )
        counts = lib.compute_release_title_artist_counts(ctx.releases_by_artist)
        evals = [
            lib.evaluate_pair(a, b, ctx, counts),
            lib.evaluate_pair(a, c, ctx, counts),
            lib.evaluate_pair(b, c, ctx, counts),
        ]
        clusters, _ = lib.build_constrained_clusters(ctx, evals)
        self.assertEqual(clusters, [[1, 2]])

        # Even if an operator manually edits the CSV to merge (3 -> 1) alongside (2 -> 1),
        # validate_merge_set_constraints MUST reject it!
        errors = lib.validate_merge_set_constraints([(2, 1), (3, 1)], ctx)
        self.assertTrue(any("entity-distinction guard" in e for e in errors))

    def test_report_generation_emits_all_five_reports(self) -> None:
        a = _art(1, "Billy Joel", rel=18)
        b = _art(2, "Joel, Bill", rel=1)
        c = _art(3, "Bob Marley", rel=6)
        d = _art(4, "Bob Marley & The Wailers", rel=6)
        orphan = _art(5, "Orphan Artist", rel=0, tac=0, artw=1)
        ctx = lib.DetectionContext(
            artists={1: a, 2: b, 3: c, 4: d, 5: orphan},
            releases_by_artist={
                1: [_rel(10, 1, "Cold Spring Harbor", year=1971)],
                2: [_rel(11, 2, "Cold Spring Harbor", year=1971)],
                3: [_rel(12, 3, "Exodus", year=1977)],
                4: [_rel(13, 4, "Exodus", year=1977)],
            },
        )
        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            stats = detect_mod.build_reports(ctx, "test_db", "2026-12-10T00:00:00Z", out)
            self.assertEqual(stats["tier1_clusters"], 1)
            self.assertEqual(stats["tier1_merges"], 1)
            self.assertEqual(stats["tier3_related"], 1)
            self.assertEqual(stats["orphans"], 1)
            self.assertEqual(stats["release_attribution_candidates"], 1)
            for fname in (
                "duplicate-artists-plan.csv",
                "duplicate-artists-summary.md",
                "related-artists-candidates.csv",
                "compound-artist-credit-candidates.csv",
                "orphans.csv",
                "release-attribution-candidates.csv",
            ):
                self.assertTrue((out / fname).is_file(), f"Missing {fname}")
            # Verify orphan report captures non-catalog reference (artwork_count=1).
            with (out / "orphans.csv").open(encoding="utf-8") as fh:
                rows = list(csv.DictReader(fh))
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["has_any_reference"], "true")
            self.assertEqual(rows[0]["artwork_count"], "1")

    def test_high_risk_punctuation_short_names_and_featuring_guards(self) -> None:
        # Identity-bearing punctuation / short names with 0 shared releases MUST demote to tier2_review.
        for n1, n2 in [
            ("Frost*", "Frost"),
            ("Therapy?", "Therapy"),
            ("Free!!", "Free"),
            ("God?", "God"),
            ("TM", "TM (PT)"),
            ("Harm's Way", "Harms Way"),
        ]:
            a = _art(1, n1, rel=2)
            b = _art(2, n2, rel=2)
            ctx = lib.DetectionContext(
                artists={1: a, 2: b},
                releases_by_artist={
                    1: [_rel(10, 1, "Album Alpha", year=2001)],
                    2: [_rel(11, 2, "Album Beta", year=2005)],
                },
            )
            ev = lib.evaluate_pair(a, b, ctx, lib.compute_release_title_artist_counts(ctx.releases_by_artist))
            self.assertEqual(ev.tier, lib.TIER_REVIEW, f"{n1} vs {n2} should be demoted to tier2_review")

        # Featured-artist billing MUST be compound credit, NEVER side_project_of!
        u2 = _art(10, "U2", rel=20)
        feat = _art(11, "U2 Feat. Ed Sheeran & Taras Topolia", rel=1)
        ctx2 = lib.DetectionContext(artists={10: u2, 11: feat})
        ev2 = lib.evaluate_pair(u2, feat, ctx2, {})
        self.assertEqual(ev2.tier, lib.TIER_RELATED)
        self.assertTrue(ev2.is_compound_credit_candidate)
        self.assertNotEqual(ev2.proposed_relationship_type, "side_project_of")

        # Separate canonical display name proposal (Olivia Newton John 16r survives, proposes Olivia Newton-John).
        onj1 = _art(20, "Olivia Newton John", rel=16)
        onj2 = _art(21, "Olivia Newton-John", rel=13)
        prop, rename, _, _ = lib.propose_canonical_display_name(onj1, [onj1, onj2])
        self.assertEqual(prop, "Olivia Newton-John")
        self.assertTrue(rename)


def _free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


@unittest.skipUnless(
    shutil.which("initdb") and shutil.which("pg_ctl") and shutil.which("psql"),
    "Local PostgreSQL binaries (initdb/pg_ctl/psql) required for disposable DB integration test",
)
class TestDisposablePostgresIntegration(unittest.TestCase):
    """End-to-end disposable PostgreSQL integration test covering all Phase 1 safety guarantees."""

    @classmethod
    def setUpClass(cls) -> None:
        cls._tmpdir = tempfile.TemporaryDirectory(prefix="melodee_dedup_pg_")
        cls._pgdata = Path(cls._tmpdir.name) / "data"
        cls._sockdir = Path(cls._tmpdir.name) / "sock"
        cls._sockdir.mkdir()
        cls._port = _free_port()
        cls._dsn = f"postgresql://postgres@127.0.0.1:{cls._port}/melodee_test"

        subprocess.run(
            ["initdb", "-D", str(cls._pgdata), "-U", "postgres", "--auth=trust", "--no-locale", "-E", "UTF8"],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "pg_ctl",
                "-D",
                str(cls._pgdata),
                "-o",
                f"-p {cls._port} -k {cls._sockdir} -c listen_addresses=127.0.0.1",
                "-l",
                str(Path(cls._tmpdir.name) / "pg.log"),
                "start",
            ],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["psql", f"postgresql://postgres@127.0.0.1:{cls._port}/postgres", "-c", "CREATE DATABASE melodee_test;"],
            check=True,
            capture_output=True,
        )
        # Apply all repository migrations in numeric order.
        for mig in sorted(MIGRATIONS_DIR.glob("*.sql")):
            proc = subprocess.run(
                ["psql", cls._dsn, "-X", "-v", "ON_ERROR_STOP=1", "-f", str(mig)],
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                raise RuntimeError(f"Migration {mig.name} failed: {proc.stderr}")

    @classmethod
    def tearDownClass(cls) -> None:
        subprocess.run(["pg_ctl", "-D", str(cls._pgdata), "-m", "immediate", "stop"], capture_output=True)
        cls._tmpdir.cleanup()

    def _psql(self, sql: str) -> str:
        proc = subprocess.run(
            ["psql", self._dsn, "-X", "-q", "-t", "-A", "-v", "ON_ERROR_STOP=1"],
            input=sql,
            text=True,
            capture_output=True,
            check=False,
        )
        if proc.returncode != 0:
            raise AssertionError(f"psql error: {proc.stderr}")
        return proc.stdout.strip()

    def test_end_to_end_detect_guard_merge_and_idempotency(self) -> None:
        # Seed synthetic artists, releases, tracks, credits, listener state, artwork, locks, and a storage volume.
        self._psql(
            """
            INSERT INTO account (public_id, display_name)
            VALUES ('11111111-1111-4111-8111-111111111111', 'Tester')
            ON CONFLICT DO NOTHING;

            INSERT INTO storage_volume (public_id, name, kind, mount_path)
            VALUES ('22222222-2222-4222-8222-222222222222', 'vol1', 'local', '/tmp/vol1')
            ON CONFLICT DO NOTHING;

            -- Winner: Billy Joel (sort_name NULL so loser's sort_name transfers!)
            INSERT INTO artist (public_id, kind, display_name, name_key, sort_name)
            VALUES
              ('aaaaaaaa-0000-4000-8000-000000000001', 'person', 'Billy Joel', 'billy joel', NULL),
              ('aaaaaaaa-0000-4000-8000-000000000002', 'person', 'Joel, Bill', 'joel, bill', 'Joel, Billy'),
              ('aaaaaaaa-0000-4000-8000-000000000003', 'person', 'Bob Marley', 'bob marley', NULL),
              ('aaaaaaaa-0000-4000-8000-000000000004', 'group',  'Bob Marley & The Wailers', 'bob marley & the wailers', NULL),
              ('aaaaaaaa-0000-4000-8000-000000000005', 'group',  'Orphan Entity', 'orphan entity', NULL);

            -- Releases (both Billy Joel & Joel, Bill have Cold Spring Harbor -> exposes collision for fold!)
            INSERT INTO release (public_id, title, title_key, release_kind, classification, main_artist_id, original_year)
            SELECT 'bbbbbbbb-0000-4000-8000-000000000001'::uuid, 'Cold Spring Harbor', 'cold spring harbor', 'real', 'studio',
                   (SELECT id FROM artist WHERE name_key = 'billy joel'), 1971
            UNION ALL
            SELECT 'bbbbbbbb-0000-4000-8000-000000000002'::uuid, 'Piano Man', 'piano man', 'real', 'studio',
                   (SELECT id FROM artist WHERE name_key = 'billy joel'), 1973
            UNION ALL
            SELECT 'bbbbbbbb-0000-4000-8000-000000000003'::uuid, 'Cold Spring Harbor', 'cold spring harbor', 'real', 'studio',
                   (SELECT id FROM artist WHERE name_key = 'joel, bill'), 1971
            UNION ALL
            SELECT 'bbbbbbbb-0000-4000-8000-000000000004'::uuid, 'Exodus', 'exodus', 'real', 'studio',
                   (SELECT id FROM artist WHERE name_key = 'bob marley'), 1977
            UNION ALL
            SELECT 'bbbbbbbb-0000-4000-8000-000000000005'::uuid, 'Exodus', 'exodus', 'real', 'studio',
                   (SELECT id FROM artist WHERE name_key = 'bob marley & the wailers'), 1977;

            -- Conflicting listener rating: survivor has rating 5, loser has rating 3 -> survivor MUST win untouched!
            INSERT INTO artist_rating (account_id, artist_id, rating, source)
            VALUES
              ((SELECT id FROM account WHERE display_name = 'Tester'), (SELECT id FROM artist WHERE name_key = 'billy joel'), 5, 'test'),
              ((SELECT id FROM account WHERE display_name = 'Tester'), (SELECT id FROM artist WHERE name_key = 'joel, bill'), 3, 'test');

            -- Non-conflicting favorite on loser -> MUST transfer to survivor!
            INSERT INTO artist_favorite (account_id, artist_id, source)
            VALUES ((SELECT id FROM account WHERE display_name = 'Tester'), (SELECT id FROM artist WHERE name_key = 'joel, bill'), 'test');

            -- Primary artwork on BOTH -> loser primary MUST transfer as 'additional' with bumped revision (lossless)!
            INSERT INTO artwork (public_id, owner_kind, owner_public_id, revision, source_kind, content_digest, width, height, media_type, storage_volume_id, relative_path, byte_size, role)
            VALUES
              ('cccccccc-0000-4000-8000-000000000001', 'artist', 'aaaaaaaa-0000-4000-8000-000000000001', 1, 'upload', repeat('a', 64), 500, 500, 'image/jpeg', (SELECT id FROM storage_volume WHERE name = 'vol1'), 'a1.jpg', 100, 'primary'),
              ('cccccccc-0000-4000-8000-000000000002', 'artist', 'aaaaaaaa-0000-4000-8000-000000000002', 1, 'upload', repeat('b', 64), 500, 500, 'image/jpeg', (SELECT id FROM storage_volume WHERE name = 'vol1'), 'a2.jpg', 100, 'primary');
            """
        )

        with tempfile.TemporaryDirectory() as td:
            out = Path(td)
            # 1. Run read-only detector.
            rc = detect_mod.main(["--dsn", self._dsn, "--out-dir", str(out)])
            self.assertEqual(rc, 0)
            plan_csv = out / "duplicate-artists-plan.csv"
            sha = lib.compute_plan_sha256(plan_csv)

            # 2. Dry-run merge succeeds.
            rc = merge_mod.main(["--dsn", self._dsn, "--plan", str(plan_csv)])
            self.assertEqual(rc, 0)

            # 3. Wrong SHA-256 rejected on --apply!
            rc = merge_mod.main(
                ["--dsn", self._dsn, "--plan", str(plan_csv), "--apply", "--approved-plan-sha256", "0" * 64, "--actor", "steven"]
            )
            self.assertEqual(rc, 2)

            # 4. Manually tampered CSV attempting to merge Bob Marley & The Wailers -> Bob Marley MUST be rejected!
            tampered = out / "tampered.csv"
            wailers_id = self._psql("SELECT id FROM artist WHERE name_key = 'bob marley & the wailers';")
            marley_id = self._psql("SELECT id FROM artist WHERE name_key = 'bob marley';")
            with tampered.open("w", newline="", encoding="utf-8") as fh:
                w = csv.writer(fh)
                w.writerow(
                    [
                        "action", "tier", "cluster_id", "winner_id", "winner_public_id", "winner_name",
                        "winner_revision", "winner_releases", "winner_credits", "loser_id", "loser_public_id",
                        "loser_name", "loser_revision", "loser_releases", "loser_credits", "add_alias", "signals",
                    ]
                )
                w.writerow(
                    [
                        "MERGE", "tier1_high", "C9999", marley_id, "aaaaaaaa-0000-4000-8000-000000000003", "Bob Marley",
                        "1", "1", "0", wailers_id, "aaaaaaaa-0000-4000-8000-000000000004",
                        "Bob Marley & The Wailers", "1", "1", "0", "false", "manual_override",
                    ]
                )
            rc = merge_mod.main(
                [
                    "--dsn", self._dsn, "--plan", str(tampered), "--apply",
                    "--approved-plan-sha256", lib.compute_plan_sha256(tampered), "--actor", "steven",
                ]
            )
            self.assertEqual(rc, 1)

            # 5. Apply approved plan cleanly!
            rc = merge_mod.main(
                ["--dsn", self._dsn, "--plan", str(plan_csv), "--apply", "--approved-plan-sha256", sha, "--actor", "steven"]
            )
            self.assertEqual(rc, 0)

            # Verify survivor-wins rating (5), transferred favorite, sort_name preserved, lossless artwork demotion,
            # ingestion alias created, redirect created, loser retired, audit written!
            self.assertEqual(
                self._psql("SELECT rating FROM artist_rating WHERE artist_id = (SELECT id FROM artist WHERE name_key = 'billy joel');"),
                "5",
            )
            self.assertEqual(
                self._psql("SELECT count(*) FROM artist_favorite WHERE artist_id = (SELECT id FROM artist WHERE name_key = 'billy joel');"),
                "1",
            )
            self.assertEqual(
                self._psql("SELECT sort_name FROM artist WHERE name_key = 'billy joel';"),
                "Joel, Billy",
            )
            self.assertEqual(
                self._psql(
                    "SELECT count(*) FROM artwork WHERE owner_public_id = 'aaaaaaaa-0000-4000-8000-000000000001' AND role = 'additional';"
                ),
                "1",
            )
            self.assertEqual(
                self._psql("SELECT count(*) FROM artist_alias WHERE name_key = 'joel, bill' AND scope = 'ingestion';"),
                "1",
            )
            self.assertEqual(
                self._psql("SELECT count(*) FROM artist_redirect;"),
                "1",
            )
            self.assertEqual(
                self._psql("SELECT count(*) FROM artist WHERE name_key = 'joel, bill' AND retired_at IS NOT NULL;"),
                "1",
            )
            self.assertEqual(
                self._psql("SELECT count(*) FROM operations_audit WHERE action = 'artist.merged';"),
                "1",
            )

            # 6. Idempotency: re-applying the exact same plan is a clean no-op (exit 0)!
            rc = merge_mod.main(
                ["--dsn", self._dsn, "--plan", str(plan_csv), "--apply", "--approved-plan-sha256", sha, "--actor", "steven"]
            )
            self.assertEqual(rc, 0)


if __name__ == "__main__":
    unittest.main()
