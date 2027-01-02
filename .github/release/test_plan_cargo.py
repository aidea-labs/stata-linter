import unittest
from plan_cargo import CRATES, select_packages


class ReleasePlanTests(unittest.TestCase):
    def setUp(self):
        self.sha = "a" * 40
        self.paths = [f"crates/{name}" for name in CRATES]
        self.manifest = dict.fromkeys(self.paths, "0.3.0")
        self.packages = {
            path: {"name": name, "version": "0.3.0"}
            for path, name in zip(self.paths, CRATES)
        }

    def select(self, paths=None, tag_sha=None, published=None):
        return select_packages(
            self.paths if paths is None else paths, self.manifest, self.packages,
            self.sha, tag_sha or (lambda tag: self.sha),
            published or (lambda name, version: "missing"),
        )

    def test_coordinated_release(self):
        self.assertEqual(self.select(paths=list(reversed(self.paths))), list(CRATES))

    def test_partial_release_does_not_select_other_crates(self):
        self.assertEqual(self.select(paths=self.paths[2:]), list(CRATES[2:]))

    def test_retry_skips_published_packages(self):
        self.assertEqual(self.select(published=lambda name, _: "published" if name in CRATES[:2] else "missing"), list(CRATES[2:]))
        self.assertEqual(self.select(published=lambda *_: "published"), [])

    def test_rejects_unexpected_paths(self):
        for paths in ([], ["crates/unrelated"], [self.paths[0]] * 2):
            with self.subTest(paths=paths), self.assertRaises(ValueError):
                self.select(paths=paths)

    def test_rejects_mismatched_tag(self):
        with self.assertRaisesRegex(ValueError, "does not identify"):
            self.select(tag_sha=lambda tag: "b" * 40 if tag.startswith("stata-fmt") else self.sha)

    def test_rejects_mismatched_manifest(self):
        self.manifest[self.paths[0]] = "0.3.1"
        with self.assertRaisesRegex(ValueError, "Inconsistent"):
            self.select()

    def test_rejects_yanked_version(self):
        with self.assertRaisesRegex(ValueError, "yanked"):
            self.select(published=lambda *_: "yanked")

if __name__ == "__main__":
    unittest.main()
