import unittest
from check import scope,sensitive,check_modules,ALLOWED,boundaries

class Policy(unittest.TestCase):
    def test_docs(self):
        self.assertEqual(scope(['docs/development.md']),[])
    def test_tests_only(self):
        self.assertEqual(scope(['crates/core/tests/body.rs','README.md']), ['contracts'])

    def test_shared_or_unknown(self):
        for name in ['ci/check.py','Cargo.lock','crates/core/src/lib.rs','.github/workflows/verify.yml','new.input']:
            self.assertEqual(scope(['crates/core/tests/a.rs', name]), ['contracts','service','web'])

    def test_new_modules_require_checks(self):
        paths = ['Cargo.toml']+['crates/'+k+'/Cargo.toml' for k in ALLOWED]
        check_modules(paths)
        with self.assertRaises(SystemExit):
            check_modules(paths + ['crates/other/Cargo.toml'])
        with self.assertRaises(SystemExit):
            check_modules([])

    def test_rename(self):
        self.assertIn('web',scope(['crates/ui/old.rs','docs/new.md']))
    def test_privacy(self):
        self.assertTrue(sensitive('data.db',b''))
        self.assertTrue(sensitive('example',b'ghp_'+b'x'*24))
        self.assertTrue(sensitive('record',b'\x00'))
        self.assertFalse(sensitive('docs/intro.md',b'example'))

    def test_platform_isolation(self):
        for dep in ['web-sys','nsh-base','inkthread-server','rusqlite']:
            with self.assertRaises(SystemExit):
                boundaries([{'name':'inkthread-client','dependencies':[{'name':dep}]}])
        boundaries([{'name':'inkthread-ui','dependencies':[{'name':'inkthread-client'}]}])

    def test_scoped_checks(self):
        self.assertEqual(scope(['crates/ui/web/browser.js']),['web'])
        self.assertEqual(scope(['crates/storage-sqlite/src/lib.rs']),['service'])
        self.assertEqual(scope(['crates/client/src/lib.rs']),['contracts','web'])
