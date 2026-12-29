# o .exe tem este icone? icon.py <exe> <icon.ico> <icon.png> : procura dentro do programa cada tamanho do .ico e o .png
import sys,struct
e=open(sys.argv[1],'rb').read(); i=open(sys.argv[2],'rb').read(); p=open(sys.argv[3],'rb').read(); n=struct.unpack_from('<H',i,4)[0]
r=[]
for k in range(n): w,h,_,_,_,_,z,o=struct.unpack_from('<BBBBHHII',i,6+16*k); r.append((w or 256,i[o:o+z] in e))
print(sys.argv[1],'ico',r,'png',p in e)
