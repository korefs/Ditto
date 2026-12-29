import struct,sys
T={0:'B',1:'b',2:'H',3:'h',4:'I',5:'i',6:'f',7:'?',10:'Q',11:'q',12:'d'}
def head(b):
    p=[0]
    def u(f):
        v=struct.unpack_from('<'+f,b,p[0])[0]; p[0]+=struct.calcsize(f); return v
    def st():
        n=u('Q'); v=bytes(b[p[0]:p[0]+n]); p[0]+=n; return v.decode('utf8','replace')
    def val(t):
        if t==8: return st()
        if t==9: e=u('I'); n=u('Q'); return [val(e) for _ in range(n)]
        return u(T[t])
    p[0]=4; u('I'); nt=u('Q'); nk=u('Q'); kv={}
    for _ in range(nk): k=st(); kv[k]=val(u('I'))
    kvend=p[0]; ts={}
    for _ in range(nt):
        n=st(); d=[u('Q') for _ in range(u('I'))]; ts[n]=(d,u('I'),u('Q'))
    return kv,ts,kvend,p[0]
if __name__=='__main__':
    a=head(open(sys.argv[1],'rb').read(8_000_000)); b=head(open(sys.argv[2],'rb').read(8_000_000))
    print('mesmos tokens:',a[0]['parakeet.tokenizer.pieces']==b[0]['tokenizer.ggml.tokens'])
    import re
    for n,x in (('LUIZ',a),('MODELO',b)):
        print(n); 
        for k,v in x[1].items():
            if not re.search(r'(layers|blocks|blk)\.([1-9]|1\d|2\d)\.',k): print('  ',k,v[0],v[1])
