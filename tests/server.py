# faz as vezes do Hugging Face: server.py <porta> <MB por segundo> <cai depois de N MB, 0 nunca> <chave=arquivo...>
import sys,http.server,time,re,os
port,rate,drop=int(sys.argv[1]),float(sys.argv[2])*1e6,int(float(sys.argv[3])*1e6); files=dict(a.split('=',1) for a in sys.argv[4:]); fell=set()
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s,*a): pass
    def do_GET(s):
        k=s.path[1:]; f=files.get(k)
        if not f: return s.send_error(404)
        bad=f.endswith('!'); f=f.rstrip('!') # com ! no fim, o arquivo chega estragado
        n=os.path.getsize(f); m=re.match(r'bytes=(\d+)-',s.headers.get('Range') or ''); a=int(m[1]) if m else 0
        print('GET',k,'de',a,flush=True)
        s.send_response(206 if m else 200); s.send_header('Content-Length',str(n-a))
        if m: s.send_header('Content-Range',f'bytes {a}-{n-1}/{n}')
        s.end_headers(); h=open(f,'rb'); h.seek(a); sent=0; t=time.time()
        try:
            while b:=h.read(1<<20):
                if bad and a+sent==0: b=b'xxxx'+b[4:]
                s.wfile.write(b); sent+=len(b)
                if drop and sent>=drop and k not in fell: fell.add(k); print('caiu em',a+sent,flush=True); s.connection.close(); return
                time.sleep(max(0,sent/rate-(time.time()-t)))
            print('fim',flush=True)
        except OSError: print('cliente saiu em',a+sent,flush=True)
http.server.ThreadingHTTPServer(('127.0.0.1',port),H).serve_forever()
