// One warp computes one output channel across four frames. The input allocation
// is rounded up to four frames. Only valid frames are copied back to the host.
// K is a multiple of 32. Blocks contain eight warps and N is a multiple of 8.
R"ptx(
.version 6.0
.target sm_50
.address_size 64
.visible .entry linear(.param .u64 X, .param .u64 W, .param .u64 Y,
                      .param .u32 N, .param .u32 K) {
    .reg .b64 x,w,y,offset,stride;
    .reg .b32 i,j,k,n,frame,lane,delta,t;
    .reg .b16 halfw;
    .reg .f32 a,b,c,d,u,v,p,q,f;
    .reg .pred more;

    ld.param.u64 x,[X];
    ld.param.u64 w,[W];
    ld.param.u64 y,[Y];
    ld.param.u32 n,[N];
    ld.param.u32 k,[K];
    mov.u32 lane,%laneid;
    mov.u32 t,%tid.x;
    shr.u32 j,t,5;
    mov.u32 t,%ctaid.x;
    mad.lo.u32 j,t,8,j;
    mov.u32 frame,%ctaid.y;
    shl.b32 frame,frame,2;
    mad.lo.u32 t,j,k,lane;
    mul.wide.u32 offset,t,2;
    add.u64 w,w,offset;
    mad.lo.u32 t,frame,k,lane;
    mul.wide.u32 offset,t,4;
    add.u64 x,x,offset;
    mul.wide.u32 stride,k,4;
    mov.f32 a,0f00000000;
    mov.f32 b,a;
    mov.f32 c,a;
    mov.f32 d,a;
    mov.u32 i,0;
dot:
    ld.global.u16 halfw,[w];
    ld.global.f32 u,[x];
    add.u64 offset,x,stride;
    ld.global.f32 v,[offset];
    add.u64 offset,offset,stride;
    ld.global.f32 p,[offset];
    add.u64 offset,offset,stride;
    ld.global.f32 q,[offset];
    cvt.f32.f16 f,halfw;
    fma.rn.f32 a,u,f,a;
    fma.rn.f32 b,v,f,b;
    fma.rn.f32 c,p,f,c;
    fma.rn.f32 d,q,f,d;
    add.u64 w,w,64;
    add.u64 x,x,128;
    add.u32 i,i,32;
    setp.lt.u32 more,i,k;
    @more bra dot;
    mov.u32 delta,16;
reduce:
    shfl.sync.down.b32 u,a,delta,31,0xffffffff;
    shfl.sync.down.b32 v,b,delta,31,0xffffffff;
    shfl.sync.down.b32 p,c,delta,31,0xffffffff;
    shfl.sync.down.b32 q,d,delta,31,0xffffffff;
    add.f32 a,a,u;
    add.f32 b,b,v;
    add.f32 c,c,p;
    add.f32 d,d,q;
    shr.u32 delta,delta,1;
    setp.ne.u32 more,delta,0;
    @more bra reduce;
    setp.ne.u32 more,lane,0;
    @more ret;
    mad.lo.u32 t,frame,n,j;
    mul.wide.u32 offset,t,4;
    add.u64 y,y,offset;
    mul.wide.u32 stride,n,4;
    st.global.f32 [y],a;
    add.u64 y,y,stride;
    st.global.f32 [y],b;
    add.u64 y,y,stride;
    st.global.f32 [y],c;
    add.u64 y,y,stride;
    st.global.f32 [y],d;
    ret;
}
)ptx"
