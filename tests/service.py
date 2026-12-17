"""Run against an isolated instance with synthetic data only."""
import json, tempfile, subprocess, time, sys, socket, uuid, pathlib, secrets
from urllib import request, error
from contextlib import contextmanager

binary = pathlib.Path(sys.argv[1]).resolve()
tmp = tempfile.TemporaryDirectory()
root = pathlib.Path(tmp.name)
password = secrets.token_urlsafe(24)
with socket.socket() as sock:
    sock.bind(('127.0.0.1',0))
    addr = '127.0.0.1:%d'%sock.getsockname()[1]
origin = 'http://'+addr
(root/'inkthread.json').write_text(json.dumps(dict(listen=addr)))
cookie = ''

@contextmanager
def server():
    proc = subprocess.Popen([binary], cwd=root)
    try:
        for _ in range(100):
            if proc.poll() is not None:
                raise RuntimeError("server stopped")
            try:
                request.urlopen(origin,timeout=.3)
                break
            except error.HTTPError:
                break
            except OSError:
                time.sleep(.05)
        yield
    finally:
        proc.terminate()
        proc.wait()

def send(path,data,tab='a',token=''):
    global cookie
    headers = {'Origin':origin,'Content-Type':'application/json','X-Ink-Tab':tab,'Cookie':cookie}
    if token:
        headers.update({'Authorization':'Bearer '+token,'Accept':'application/json, text/event-stream'})
    req=request.Request(origin+path,json.dumps(data).encode(),headers)
    try:
        response=request.urlopen(req,timeout=30)
    except error.HTTPError as e:
        response=e
    if response.headers.get("Set-Cookie"):
        cookie=response.headers['Set-Cookie'].split(';')[0]
    return json.load(response)

def login(name='one',create=False,restore=''):
    q=dict(workspace=name,password=password)
    if create:
        q.update(setup=(root/'data/setup.key').read_text(),encrypt=True,restore=restore)
    assert send('/login',q)=={'ok':True}

def api(kind,tab='a',expect='',**kw):
    q=dict(type=kind,**kw)
    q.setdefault('operation_id',uuid.uuid4().hex)
    result=send('/api',q,tab)
    if isinstance(result,dict):
        assert result.get('error','')==expect,(kind,result.get('error'))
    return result

def mcp(token,kind,**kw):
    kw.setdefault('operation_id',uuid.uuid4().hex)
    if kind in ['card_read','card_history']:
        del kw['operation_id']
    r=send('/mcp',dict(jsonrpc='2.0',method='tools/call',id=2,params=dict(name=kind,arguments=kw)),token=token)
    if 'result' not in r:
        return r
    return r['result']['structuredContent']

if __name__=="__main__":
    with server():
        login(create=True)
        a=api('snapshot')
        key=a['order'][0]
        tok=api('token_create',name='research')['token']
        tok2=api('token_create',name='editor')['token']
        lease=api('lease_acquire',id=key)['lease']
        api('lease_acquire','b','LEASE_BUSY',id=key)
        assert mcp(tok,'card_update',id=key,base_revision=0,back='note')['error']=='LEASE_BUSY'
        new=mcp(tok,'card_create',front="source")['id']
        result=api('card_update',id=key,lease=lease,base_revision=0,front='字'*302,**{'continue':True})
        second=result['continuations'][0]
        assert len(api('card_read',id=key)['front'])==300
        assert api('card_read',id=second)['front']=='字字'
        api('lease_release',id=key,lease=lease)
        api('card_update',id=key,base_revision=1,lease=lease,expect='LEASE_LOST')
        api('card_update',id=key,base_revision=0,expect='VERSION_CONFLICT')
        body=dict(id=key,base_revision=0,field='back',text='[['+new+']]',operation_id='repeat')
        receipt=mcp(tok,'card_append',**body)
        assert receipt.get('revision')==2 and receipt==mcp(tok,'card_append',**body)
        assert key in api('card_references',id=new)['in']
        assert len(api('card_history',id=key))==3
        api('card_update',id=key,base_revision=2,preconditions=[dict(card_id=new,revision=0)],expect='PRECONDITION_FAILED')
        assert mcp(tok,'card_restore',id=key,base_revision=2,revision=1)['revision']==3
        assert len(api('changes',since=0,epoch=a['epoch'])['changes'])==4
        api('box_move',id=key,base_revision=3,anchor='gone',expect='INVALID_ANCHOR')
        d=api('desk_create',name='Desk')['id']
        api('desk_place',id=key,desk_id=d,base_revision=1)
        api('desk_remove',id=key,desk_id=d,base_revision=2)
        assert key in api('snapshot')['desks'][0]['p']
        backup=api('backup')['backup']
        login('two',True)
        api('card_read',id=key,expect='NOT_FOUND')
        assert mcp(tok,'card_read',id=key)['revision']==3
        legacy=dict(cards=[dict(id='a',box='b',f='[[b]]'),dict(id='b',box='b',r='x')],boxes=[dict(id='b',name='test',sort='manual')],desks=[dict(name='test',p={'a':[3,4]},edges=[])])
        assert api('import',data=legacy)==api('import',data=legacy)
        old=api('snapshot')
        assert old['cards'][old['order'][0]]['links']==[old['order'][1]]
        api('box_delete',id='b',group=True,base_revision=1)
        api('box_restore',id='b',base_revision=2)
        assert api('snapshot')['order']==old['order']
        api('box_delete',id='b',base_revision=3)
        assert not api('card_read',id=old['order'][0])['box_id']
        api('trash_empty',confirm=True,base_revision=4)
    with server():
        assert mcp(tok,'card_read',id=key)['error']=='WORKSPACE_LOCKED'
        login()
        import hashlib
        api('token_revoke',id=hashlib.sha256(tok.encode()).hexdigest())
        assert mcp(tok,'card_read',id=key)['error']=='ACCESS_DENIED'
        assert mcp(tok2,'card_read',id=key)['revision']==3
        api('lock')
        assert mcp(tok2,'card_read',id=key)['error']=='WORKSPACE_LOCKED'
        login('copy',True,backup)
        assert api('card_read',id=key)['revision']==3
        assert api('snapshot')['epoch']!=a['epoch']
        assert not api('token_list')['tokens']
    print('isolated web + MCP + encrypted restore passed')
