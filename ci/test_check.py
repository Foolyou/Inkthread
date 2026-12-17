import unittest
from check import scope,sensitive

class Policy(unittest.TestCase):
    def test_docs(self):
        self.assertEqual(scope(['docs/development.md']),[])
    def test_union(self):
        self.assertEqual(scope(['crates/ui/src/lib.rs','docs/index.md','crates/server/src/lib.rs']),['contracts','package','service','web'])
    def test_unknown(self):
        for name in ['ci/check.py','Cargo.lock','crates/core/lib.rs','.github/workflows/verify.yml','new.input']:
            self.assertEqual(len(scope([name])),4)
    def test_rename(self):
        self.assertIn('web',scope(['crates/ui/old.rs','docs/new.md']))
    def test_privacy(self):
        self.assertTrue(sensitive('data.db',b''))
        self.assertTrue(sensitive('example',b'ghp_'+b'x'*24))
        self.assertTrue(sensitive('record',b'\x00'))
        self.assertFalse(sensitive('docs/intro.md',b'example'))
