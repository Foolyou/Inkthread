import unittest
from check import scope,sensitive,check_modules

class Policy(unittest.TestCase):
    def test_docs(self):
        self.assertEqual(scope(['docs/development.md']),[])
    def test_tests_only(self):
        self.assertEqual(scope(['crates/core/tests/body.rs','README.md']), ['contracts'])

    def test_shared_or_unknown(self):
        for name in ['ci/check.py','Cargo.lock','crates/core/src/lib.rs','.github/workflows/verify.yml','new.input']:
            self.assertEqual(scope(['crates/core/tests/a.rs', name]), ['contracts','web'])

    def test_new_modules_require_checks(self):
        paths = ['Cargo.toml','crates/core/Cargo.toml']
        check_modules(paths)
        with self.assertRaises(SystemExit):
            check_modules(paths + ['crates/server/Cargo.toml'])
        with self.assertRaises(SystemExit):
            check_modules([])

    def test_rename(self):
        self.assertIn('web',scope(['crates/ui/old.rs','docs/new.md']))
    def test_privacy(self):
        self.assertTrue(sensitive('data.db',b''))
        self.assertTrue(sensitive('example',b'ghp_'+b'x'*24))
        self.assertTrue(sensitive('record',b'\x00'))
        self.assertFalse(sensitive('docs/intro.md',b'example'))
