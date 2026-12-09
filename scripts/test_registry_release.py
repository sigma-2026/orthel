import io
import json
from contextlib import redirect_stderr
from unittest import TestCase, mock

import registry_release as release


class ReleaseTests(TestCase):
    version = "0.1.0-alpha.2"

    def test_wrong_ref_refused_before_any_registry_access(self):
        for ref_args in [[], ["--ref", "refs/heads/main"], ["--ref", "refs/tags/v0.1.0"]]:
            with self.subTest(ref=ref_args), mock.patch("sys.argv", ["release", "npm", ".", *ref_args]), \
                    mock.patch.object(release, "read_url") as read, redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit):
                    release.main()
                read.assert_not_called()

    def test_npm_partial_release_and_old_tag(self):
        def check(versions, tag):
            packument = {"versions": versions, "dist-tags": {"alpha": tag}}
            with mock.patch.object(release, "read_url", return_value=json.dumps(packument)):
                return release.registry_state("npm", "orthel", self.version, "sha512-expected")

        metadata = {self.version: {"dist": {"integrity": "sha512-expected"}}}
        self.assertFalse(check({}, "0.1.0-alpha.1"))
        self.assertTrue(check(metadata, self.version))
        self.assertTrue(check(metadata, "0.1.0-alpha.10"))
        with self.assertRaisesRegex(ValueError, "backwards"):
            check({}, "0.1.0-alpha.10")
        with self.assertRaisesRegex(ValueError, "reconcile"):
            check(metadata, None)
        with self.assertRaisesRegex(ValueError, "immutable version conflict"):
            check({self.version: {"dist": {"integrity": "sha512-other"}}}, self.version)

    def test_sparse_index_distinguishes_missing_identical_conflicting_and_yanked(self):
        def check(entry):
            body = b'{"vers":"0.0.1"}\n' + json.dumps(entry).encode()
            with mock.patch.object(release, "read_url", return_value=body):
                return release.registry_state("cargo", "orthel-core", self.version, "expected")

        entry = {"vers": self.version, "cksum": "expected", "yanked": False}
        self.assertFalse(check(dict(entry, vers="0.1.0-alpha.1")))
        self.assertTrue(check(entry))
        with self.assertRaisesRegex(ValueError, "immutable version conflict"):
            check(dict(entry, cksum="unexpected"))
        with self.assertRaisesRegex(ValueError, "yanked"):
            check(dict(entry, yanked=True))

    def test_only_a_404_is_absence(self):
        for status in [404, 403, 429, 503]:
            error = release.HTTPError("https://registry.npmjs.org/", status, "test", {}, None)
            with self.subTest(status=status), mock.patch.object(release, "urlopen", side_effect=error):
                if status == 404:
                    self.assertIsNone(release.read_url("https://registry.npmjs.org/"))
                else:
                    with self.assertRaises(release.HTTPError):
                        release.read_url("https://registry.npmjs.org/")
