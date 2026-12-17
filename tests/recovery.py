import service as s
from service import server,api,login,origin,request,error,root
import base64,json,io,tarfile
from websockets.sync.client import connect
def recv(url,method="GET",extra={}):
    req=request.Request(origin+url,method=method,headers={'Cookie':s.cookie,'Origin':origin,'Content-Type':'application/json','X-Ink-Tab':'b',**extra})
    return request.urlopen(req)
with server():
    login(create=True)
    v=api('snapshot')
    session=recv('/') .headers['x-ink-session']
    a=v['order'][0]
    b=v['boxes'][0]['id']
    ws=connect(origin.replace('http:','ws:')+'/events',origin=origin,additional_headers={'Cookie':s.cookie},proxy=None)
    assert ws.recv(timeout=3)=='0'
    api('card_update',id=a,title='一',num='1a10',box_id=b,base_revision=0)
    assert ws.recv(timeout=3)=='1'
    ws.close()
    second=api('card_create',front='[['+a+']]',box_id=b,num='1a2')['id']
    api('box_update',id=b,base_revision=0,sort='number',name='改名')
    assert api('box_browse',box_id=b)['items'][0]['id']==second
    api('box_update',id=b,base_revision=1,sort='manual')
    assert api('box_browse',box_id=b)['items'][0]['id']==a
    assert api('card_references',id=a)['in']==[second]
    ws=connect(origin.replace('http:','ws:')+'/events',origin=origin,additional_headers={'Cookie':s.cookie},proxy=None)
    assert ws.recv(timeout=3)=='4'
    assert len(api('changes',since=1,epoch=v['epoch'])['changes'])==3
    ws.close()
    print('websocket disconnect, replay, numbering and references passed')
    img=b'\x89PNG\r\n\x1a\n' + b'example'
    k=api('asset_put',data=base64.b64encode(img).decode())['id']
    for key in [a,second]:
        api('card_update',id=key,back='![](asset:'+k+')',base_revision=1)
    api('card_delete',id=a,base_revision=2)
    api('card_update',id=a,base_revision=2,expect='DELETED')
    api('trash_empty',base_revision=8,confirm=True)
    assert recv('/asset/'+k).read()==img
    snap=api('snapshot')
    assert a not in snap['cards'] and not api('card_history',id=a)
    assert 'snapshot' in api('changes',since=7,epoch=v['epoch'])
    out=tarfile.open(fileobj=io.BytesIO(recv('/export','POST').read()))
    assert out.extractfile('assets/'+k).read()==img
    assert out.extractfile('cards/'+second+'-back.md').read().decode()=='![](../assets/'+k+')'
    print('purge, shared attachment, export passed')
    old_epoch=snap['epoch']
    for i in range(101):
        api('card_update',id=second,base_revision=i+2,title=str(i))
    assert 'snapshot' in api('changes',since=9,epoch=old_epoch)
    backup=api('backup')['backup']
    login('other',True)
    try:
        recv('/api','POST',{'x-ink-session':session})
        raise AssertionError('stale session')
    except error.HTTPError as e:
        assert json.load(e)['error']=='SESSION_CHANGED'
    print('expired cursor and session switch passed')
root.joinpath('data').rename(root/'unavailable')
with server():
    login('copy',True,backup)
    assert recv('/asset/'+k).read()==img
    assert api('card_read',id=second)['title']=='100'
    print('fresh instance restore passed')
