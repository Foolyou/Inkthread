"""Use the Python MCP SDK to negotiate, discover, read and write."""
import asyncio
import httpx
from mcp import ClientSession
from mcp.client.streamable_http import streamable_http_client

async def check(origin,token):
    async with httpx.AsyncClient(trust_env=False,headers={"Authorization":"Bearer "+token}) as http:
        async with streamable_http_client(origin+'/mcp',http_client=http,terminate_on_close=False) as (read,write,_):
            async with ClientSession(read,write) as session:
                init=await session.initialize()
                tools=await session.list_tools()
                print("MCP",init.protocolVersion,len(tools.tools),"tools")
                assert "card_read" in [t.name for t in tools.tools]
                r=await session.call_tool("card_create",{"operation_id":"sdk-op","front":"hello"})
                assert not r.isError
                key=r.structuredContent['id']
                r=await session.call_tool("card_read",{"id":key})
                assert r.structuredContent['front']=='hello'
                r=await session.call_tool("card_update",{"id":key,"base_revision":0,"operation_id":"stale","title":"stale"})
                assert r.isError and r.structuredContent["error"]=="VERSION_CONFLICT"
if __name__=="__main__":
    from service import server,login,api,origin
    with server():
        login('sdk',True)
        asyncio.run(check(origin,api('token_create',name='sdk')['token']))
