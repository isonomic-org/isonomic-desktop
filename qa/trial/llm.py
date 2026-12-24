# a tiny OpenAI-style server of invented answers, and an MCP server at /mcp
import http.server,json
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s,*a): print(s.command,s.path,dict(s.headers).get('Authorization','')[:12],flush=True)
    def out(s,o,c=200,t='application/json'):
        b=o if isinstance(o,bytes) else json.dumps(o).encode(); s.send_response(c); s.send_header('Content-Type',t); s.send_header('Content-Length',str(len(b))); s.end_headers(); s.wfile.write(b)
    def do_GET(s):
        if 'models' in s.path:
            if 'bad' in s.headers.get('Authorization',''): return s.out({'error':{'message':'Incorrect API key'}},401)
            return s.out({'object':'list','data':[{'id':'demo-small','object':'model'}]})
        s.out({},405)
    def do_DELETE(s): s.out({})
    def do_POST(s):
        d=json.loads(s.rfile.read(int(s.headers.get('Content-Length',0))) or b'{}')
        if s.path=='/mcp':
            m=d.get('method'); 
            if 'id' not in d: s.send_response(202); s.send_header('Content-Length','0'); s.end_headers(); return
            r={'initialize':{'protocolVersion':d.get('params',{}).get('protocolVersion','2025-06-18'),'capabilities':{'tools':{}},'serverInfo':{'name':'demo','version':'1'}},'tools/list':{'tools':[{'name':'add','description':'Adds two numbers','inputSchema':{'type':'object','properties':{'a':{'type':'number'}}}}]}}.get(m,{})
            return s.out({'jsonrpc':'2.0','id':d['id'],'result':r})
        if 'bad' in s.headers.get('Authorization',''): return s.out({'error':{'message':'Incorrect API key'}},401)
        if d.get('stream'):
            e=lambda o:b'data: '+json.dumps(o).encode()+b'\n\n'
            return s.out(e({'id':'1','object':'chat.completion.chunk','model':'demo-small','choices':[{'index':0,'delta':{'role':'assistant','content':'Hello there.'}}]})+e({'id':'1','object':'chat.completion.chunk','choices':[{'index':0,'delta':{},'finish_reason':'stop'}]})+b'data: [DONE]\n\n',t='text/event-stream')
        s.out({'id':'1','object':'chat.completion','model':'demo-small','choices':[{'index':0,'message':{'role':'assistant','content':'Hi'},'finish_reason':'stop'}],'usage':{'prompt_tokens':1,'completion_tokens':1,'total_tokens':2}})
http.server.ThreadingHTTPServer(('127.0.0.1',8177),H).serve_forever()
