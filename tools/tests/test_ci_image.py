"""The release workflow names the CI image built from this tree (.forgejo/ci-image/Dockerfile + rust-toolchain.toml):
a toolchain bump or a Dockerfile change needs a new image (tools/ci-image.sh) and the workflow's tag changed to it."""
import hashlib
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[2]


class CiImage(unittest.TestCase):
    def test_workflow_names_this_trees_image(self):
        data = (ROOT / ".forgejo/ci-image/Dockerfile").read_bytes() + (ROOT / "rust-toolchain.toml").read_bytes()
        want = "ferrite-ci:" + hashlib.sha256(data).hexdigest()[:12]
        wf = (ROOT / ".forgejo/workflows/release.yml").read_text()
        got = re.search(r"^\s*image:\s*(\S+)", wf, re.M).group(1)
        self.assertEqual(got, want, "run tools/ci-image.sh, load the image on the runner host and update release.yml's image")


if __name__ == "__main__":
    unittest.main()
