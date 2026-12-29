# Gera assets/parakeet-ptbr.recipe: como remontar o ptbr-plus-q8_0.gguf (luizhrocha) no formato do transcribe.cpp.
# recipe.py <ptbr-plus-q8_0.gguf> <parakeet-tdt-0.6b-v3-Q8_0.gguf da handy-computer, de molde> <saida>
# Saída: tamanho do cabeçalho (u32) e ele, número de peças (u32), e cada peça: tipo (0 copia, 1 soma dois f32), de onde, de onde, quantos bytes.
import sys,struct,mmap,math,os
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); from gguf import head
def openm(f): h=open(f,'rb'); return mmap.mmap(h.fileno(),0,access=mmap.ACCESS_READ)
A,B=openm(sys.argv[1]),openm(sys.argv[2])
ka,ta,_,ea=head(A[:8_000_000]); kb,tb,kvend,eb=head(B[:8_000_000])
assert ka['parakeet.tokenizer.pieces']==kb['tokenizer.ggml.tokens'][:8192]
al=lambda x:(x+31)//32*32
size=lambda d,t:(lambda n:{0:n*4,1:n*2,8:n//32*34}[t])(math.prod(d))
used=set()
def raw(n): used.add(n); d,t,o=ta[n]; return d,t,o+al(ea),size(d,t)
R=[('enc.pre_encode','encoder.pre_encode'),('enc.blocks','encoder.layers'),('norm_ff','norm_feed_forward'),('.ff1.','.feed_forward1.'),('.ff2.','.feed_forward2.'),('norm_attn','norm_self_att'),('.attn.','.self_attn.'),('conv.pointwise','conv.pointwise_conv'),('conv.depthwise.','conv.depthwise_conv.'),('conv.bn.','conv.batch_norm.'),('pred.embed','decoder.prediction.embed'),('joint.out','joint.joint_net.2')]
out=[]
for n,(d,t,o) in tb.items():
    if n.startswith('pred.lstm'):
        _,_,l,k=n.split('.'); p='decoder.prediction.dec_rnn.lstm.'
        if k=='bias':
            x,y=[raw(p+f'bias_{w}_l{l}') for w in('ih','hh')]; assert x[1]==y[1]==0 and x[3]==y[3]; r=(x[0],0,1,x[2],y[2],x[3])
        else: x=raw(p+f"weight_{'ih' if k=='Wx' else 'hh'}_l{l}"); r=(x[0],x[1],0,x[2],0,x[3])
    else:
        m=n
        for a,b in R: m=m.replace(a,b)
        x=raw(m); r=(x[0],x[1],0,x[2],0,x[3])
    assert r[0]==d,(n,d,r[0]); out.append((n,)+r)
print('não usados:',set(ta)-used)
s=lambda x:struct.pack('<Q',len(x))+x
h=bytearray(B[:kvend]); off=0
for n,d,t,k,a,b,z in out:
    h+=s(n.encode())+struct.pack('<I',len(d))+struct.pack(f'<{len(d)}Q',*d)+struct.pack('<IQ',t,off); off=al(off+z)
h+=b'\0'*(al(len(h))-len(h))
with open(sys.argv[3],'wb') as f:
    f.write(struct.pack('<I',len(h))+h+struct.pack('<I',len(out)))
    for n,d,t,k,a,b,z in out: f.write(struct.pack('<BQQQ',k,a,b,z))
print('cabeçalho',len(h),'peças',len(out),'arquivo pronto',len(h)+off)
