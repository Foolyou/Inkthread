import argparse
import json
import os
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
        if p.startswith(('crates/core/tests/', 'crates/client/tests/')):
            checks.add('contracts')
        elif p.startswith(('crates/ui/web/', 'crates/ui/', 'tests/browser')):
            checks.add('web')
        elif p.startswith('crates/client/'):
            checks.update(['contracts','web'])
        elif p.startswith(('crates/server/', 'crates/application/', 'crates/storage-sqlite/', 'tests/service', 'tests/mcp')):
            checks.add('service')
        else:
            checks.update(['contracts','web','service'])
    return sorted(checks)


ALLOWED = {
    'core': set(), 'protocol': {'core'},
    'application': {'core', 'protocol'},
    'storage-sqlite': {'application', 'protocol', 'core'},
    'server': {'core','protocol','application','storage-sqlite'},
    'client': {'core','protocol'}, 'ui': {'client','protocol','core'}
}


def check_modules(paths):
    required = {'Cargo.toml'} | {'crates/'+k+'/Cargo.toml' for k in ALLOWED}
    if not required.issubset(paths):
        sys.exit('Missing module')
    for path in paths:
        if path.startswith('crates/') and path.split('/')[1] not in ALLOWED:
            sys.exit('Register the new module and its checks in CI')


def boundaries(packages):
    for package in packages:
        module = package['name'].removeprefix('inkthread-')
        for dep in package['dependencies']:
            name = dep['name']
            if name.startswith('inkthread-') and name.removeprefix('inkthread-') not in ALLOWED[module]:
                sys.exit('Invalid internal dependency')
            if name.startswith('nsh-') and module != 'ui':
                sys.exit('NSH belongs in ui')
            if module in ('client','core','protocol','application') and name in {
                'web-sys','js-sys','wasm-bindgen','axum','rmcp','rusqlite','reqwest','tokio'
            }:
                sys.exit('Platform dependency outside adapter')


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
    if checks:
        check_modules(git('ls-files', '-z').decode().split('\0'))
        meta = subprocess.check_output(['cargo','metadata','--no-deps','--locked','--format-version','1'])
        boundaries(json.loads(meta)['packages'])
        subprocess.run(['cargo','fmt','--all','--','--check'],check=True)
    for check in checks:
        subprocess.run(['bash', 'ci/'+check+'.sh'], check=True)
