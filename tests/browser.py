"""Black-box acceptance for the packaged web site. No secrets are logged."""
import os,sys,subprocess,tempfile,pathlib,secrets,socket,time
from playwright.sync_api import sync_playwright,expect
from urllib.request import urlopen

exe=pathlib.Path(sys.argv[1]).resolve()
temp=tempfile.TemporaryDirectory()
root=pathlib.Path(temp.name)
with socket.socket() as sock:
    sock.bind(('127.0.0.1',0))
    port=sock.getsockname()[1]
url=f'http://127.0.0.1:{port}'
(root/'inkthread.json').write_text('{"listen":"127.0.0.1:'+str(port)+'"}')
proc=subprocess.Popen([exe],cwd=root)
try:
    for _ in range(100):
        try:
            if urlopen(url).status==200:
                break
        except OSError:
            time.sleep(.05)
    with sync_playwright() as p:
        b=p.chromium.launch(executable_path=os.getenv('CHROMIUM'),args=['--disable-gpu','--disable-dev-shm-usage'])
        password=secrets.token_urlsafe(24)
        errors=[]
        def open_page(mobile=False):
            t=b.new_page(viewport={'width':390,'height':844} if mobile else {'width':1250,'height':820},is_mobile=mobile,has_touch=mobile,permissions=['clipboard-read','clipboard-write'])
            t.on('pageerror',lambda e:errors.append(str(e)))
            t.set_default_timeout(9000)
            t.goto(url)
            t.fill('[name=workspace]','pocket' if mobile else 'main')
            t.fill('[name=password]',password)
            t.click('summary')
            t.fill('[name=setup]',(root/'data/setup.key').read_text())
            t.click('#enter')
            t.wait_for_selector('article',timeout=20000)
            return t
        for mobile in [False,True]:
            t=open_page(mobile)
            selector='#reader' if mobile else 'main'
            face=t.locator(selector+' [data-field=front]').first
            face.click()
            t.evaluate("text=>navigator.clipboard.writeText(text)",'字'*302)
            t.keyboard.press('Control+v')
            if not mobile:
                expect(t.locator('main article')).to_have_count(2)
            else:
                expect(face).to_have_text('字字')
            lens=sorted([len(s) for s in t.locator('main .body').all_inner_texts()])
            assert lens==[2,300],lens
            with t.expect_response(lambda r:r.url.endswith('/api') and r.request.post_data_json.get('type')=='card_update' and r.status==200):
                t.keyboard.insert_text(' https://example.org/'+'x'*800)
            expect(t.locator('output')).to_have_text('已保存')
            t.locator(selector+' article:focus-within [data-a=back]').click()
            back=t.locator(selector+' [data-field=back]').first
            back.click()
            with t.expect_response(lambda r:r.url.endswith('/api') and r.request.post_data_json.get('type')=='card_update' and r.status==200):
                t.keyboard.insert_text('**补充**')
            expect(t.locator('output')).to_have_text('已保存')
            t.reload()
            expect(t.locator("main article")).to_have_count(2)
            if not mobile:
                t.click('[data-a=box][data-k="_"]')
            t.click('#rail [data-k="1"][data-a=turn]')
            expect(t.locator('#reader a')).to_have_attribute('href','https://example.org/'+'x'*800)
            t.click('#reader [data-a=back]')
            expect(t.locator('#reader strong')).to_have_text('补充')
            assert not errors,errors
            t.close()
            print('mobile' if mobile else 'desktop','clipboard, continuation, Markdown, reload passed')
        # Race an additional input against an intentionally delayed save response.
        t=b.new_page()
        t.goto(url)
        t.fill('[name=workspace]','race')
        t.fill('[name=password]',password)
        t.click('summary')
        t.fill('[name=setup]',(root/'data/setup.key').read_text())
        t.click('#enter')
        t.click('main .body')
        t.evaluate("""() => {
            const send = window.fetch;
            window.fetch = async (...args) => {
              const result = await send(...args);
              if (args[0]==='/api' && JSON.parse(args[1].body).type==='card_update')
                await new Promise(done=>setTimeout(done,400));
              return result;
            };
        }""")
        with t.expect_request(lambda r:r.url.endswith('/api') and r.post_data_json.get('type')=='card_update'):
            t.keyboard.insert_text('字'*302)
        with t.expect_response(lambda r:r.url.endswith('/api') and r.request.post_data_json.get('front')=='字字追写' and r.status==200):
            t.keyboard.insert_text('追写')
        t.reload()
        expect(t.locator('main article')).to_have_count(2)
        assert sorted(t.locator('main .body').all_inner_texts())==sorted(['字'*300,'字字追写'])
        print('delayed save and subsequent input passed')
        b.close()
finally:
    proc.terminate()
    proc.wait()
