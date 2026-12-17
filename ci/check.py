import argparse
import os
import pathlib
import re
import subprocess
import sys


def git(*args):
    return subprocess.check_output(['git', *args])


def scope(paths):
    checks = set()
    for p in paths:
        if p in {'README.md', 'AGENTS.md', '.github/pull_request_template.md'} or (
                p.startswith('docs/') and p.endswith('.md')):
            continue
        if p.startswith('crates/ui/'):
            checks.update(['web', 'package'])
        elif p.startswith('crates/client/'):
            checks.update(['contracts', 'web', 'package'])
        elif p.startswith(('crates/storage-sqlite/', 'crates/application/', 'crates/server/')):
            checks.update(['contracts', 'service', 'package'])
        else:
            checks.update(['contracts', 'web', 'service', 'package'])
    return sorted(checks)


def sensitive(path, data):
    if re.search(r'(^|/)(\.env(\..*)?|id_rsa|id_ed25519)$|\.(db|sqlite3?|pem|key|workspace)([-.].*)?$',path,re.I):
        return True
    if b'\0' in data or len(data)>2000000:
        return True
    return bool(re.search(rb'-----BEGIN [A-Z ]*PRIVATE KEY-----|(?:gh[pousr]_|github_pat_|sk-proj-)[A-Za-z0-9_-]{16,}|/(?:home|Users)/[^/\s]+/|[A-Za-z]:[\\/]Users[\\/]|https?://[^/\s]+:[^/\s]+@',data,re.I))


def scan(base, staged):
    merge = git('merge-base', base, 'HEAD').strip().decode()
    args = ('--cached', merge) if staged else (merge,'HEAD')
    if subprocess.run(['git','diff','--check',*args],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode:
        sys.exit('Review patch whitespace privately')
    if sensitive('',os.environ.get('SOURCE_BRANCH','').encode()):
        sys.exit('Review branch name privately')
    paths = [p.decode() for p in git('diff','--no-renames','--name-only','-z',*args).split(b'\0') if p]
    refs = git('rev-list',merge+'..HEAD').decode().split()
    for ref in refs+([''] if staged else []):
        if ref and sensitive('',git('show','-s','--format=%B',ref)):
            sys.exit('Review commit message privately')
        diff = ('diff','--cached','HEAD') if not ref else ('diff-tree','-m','--root','--no-commit-id','-r',ref)
        files = git(*diff,'--name-only','--no-renames','--diff-filter=ACMT','-z').split(b'\0')
        for file in filter(None,files):
            name=file.decode()
            if sensitive(name,file+b'\n'+git('show',ref+':'+name)):
                sys.exit('Review restricted file, binary or sensitive text privately')
    print('scope:', ', '.join(scope(paths)) or 'docs')
    return scope(paths)


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('base')
    parser.add_argument('--staged',action='store_true')
    parser.add_argument('--candidate',action='store_true')
    args=parser.parse_args()
    checks=scan(args.base,args.staged)
    if not args.candidate:
        sys.exit(0)
    if not pathlib.Path('Cargo.toml').exists():
        allowed={'AGENTS.md','README.md','.gitignore'}
        for path in git('ls-files','-z').decode().split('\0'):
            if path and path not in allowed and not path.startswith(('docs/','.github/','ci/')):
                sys.exit('Add product verification before introducing implementation files')
        print('Governance bootstrap only. No product build.')
    else:
        for check in checks:
            subprocess.run(['bash','ci/'+check+'.sh'],check=True)
