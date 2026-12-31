// Original pixel landscape. Draw each static layer once, then displace the
// reflected lake and illuminate the sky in a single WebGL pass per frame.
(() => {
  let view = document.querySelector('#landscape');
  const W = 560, H = 243, horizon = 180, btn = document.querySelector('#motion');
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  let paused = still.matches, visible = true, elapsed = 0, last = 0, raf = 0, timer;
  const colors = [
    ['#302553','#824680','#ed7377','#ffbd76','#ffedb3','#ae5470','#773d6b','#ffc091','#482958','#2c2145','#18172c','#ef8b67'],
    ['#0c1330','#202d62','#425c95','#9b9cd3','#e6f4ff','#424882','#2c315f','#adc8ec','#242849','#151a35','#0c1022','#899ed4'],
    ['#434788','#a16ba8','#ff9d9a','#ffdab1','#fff5d5','#bb7b93','#765481','#ffe6d4','#574373','#322d57','#201e3a','#ffa384']
  ];
  const layer = () => Object.assign(document.createElement('canvas'), {width: W, height: H});
  const sky = layer(), bank = layer();
  function paint(mode) {
    const p = colors[mode];
    let seed = 43;
    function rand() { seed = (seed * 16807) % 2147483647; return seed / 2147483647; }
    let ctx = sky.getContext('2d');
    function box(x,y,w,h,c) {
      ctx.fillStyle = c;
      ctx.fillRect(Math.round(x),Math.round(y),Math.max(1,Math.round(w)),Math.max(1,Math.round(h)));
    }
    function line(x1,y1,x2,y2,c,t=1) {
      const n = Math.ceil(Math.hypot(x2-x1,y2-y1));
      for(let i=0;i<=n;i++)box(x1+(x2-x1)*i/n,y1+(y2-y1)*i/n,t,t,c);
    }
    const gradient = ctx.createLinearGradient(0,0,0,horizon);
    [0,.38,.72,1].forEach((q,i) => gradient.addColorStop(q,p[i]));
    box(0,0,W,H,gradient);
    const sx = 360, sy = mode===1 ? 56 : 96, radius = mode===1 ? 23 : 40;
    const glow = ctx.createRadialGradient(sx,sy,radius*.65,sx,sy,145);
    glow.addColorStop(0,p[4]+'88'); glow.addColorStop(1,p[3]+'00');
    box(0,0,W,horizon,glow);
    for(let i=0;i<(mode===1?260:55);i++)box(rand()*W,rand()*69,1,1,p[4]+(i%4?'88':'dd'));
    for(let y=-radius;y<=radius;y++) {
      const half = Math.sqrt(radius*radius-y*y);
      box(sx-half,sy+y,half*2,1,p[4]);
    }
    for(let i=0;i<38;i++) {
      const x=rand()*W, y=18+rand()*103;
      if(Math.abs(x-sx)<42 && y<sy+10)continue;
      const len=9+rand()*68;
      box(x,y,len,rand()*2,p[3]+'55');
      box(x+rand()*20,y-2,len*.46,1,p[4]+'42');
      box(x-6,y+3,len*.4,1,p[3]+'58');
    }
    // Broken ridgelines and snow ravines on the volcanic cone.
    function ridge(points,rough,c,floor=horizon) {
      let k=1, n=0;
      for(let x=0;x<W;x++) {
        while(x>points[k][0])k++;
        const [ax,ay]=points[k-1], [bx,by]=points[k];
        n=n*.81+(rand()-.5)*rough;
        const y=ay+(by-ay)*(x-ax)/(bx-ax)+n;
        if(y<floor)box(x,y,1,floor-y,c);
      }
    }
    ridge([[0,94],[54,126],[99,116],[188,145],[290,139],[361,150],[417,124],[444,133],[530,92],[560,105]],3,p[5]);
    for(let x=30;x<460;x++) {
      const d=x-229, a=Math.abs(d);
      const h=65+Math.pow(Math.max(0,a-10),.79)*1.54+rand()*1.5;
      const edge=88+5*Math.sin(d*.31)+9*Math.sin(d*.118)+8*rand();
      for(let y=Math.ceil(h);y<horizon;y++) {
        const z=d/(y-44);
        const rock=Math.sin(z*12+Math.sin(y*.08)) + .6*Math.cos(21*z);
        const warm=z+rock*.43;
        let c=warm<0?p[6]:p[5];
        if(y<edge+rock*9) c=warm<-.1?p[2]:p[7];
        else if(warm<-.7)c=p[8];
        else if(warm>1.15 && y<125)c=p[2];
        box(x,y,1,1,c);
      }
    }
    for(let i=0;i<52;i++)box(rand()*W,108+rand()*54,rand()*93,rand()*3,p[3]+'30');
    ridge([[0,94],[58,127],[109,139],[152,132],[230,156],[300,149],[346,161],[395,147],[451,138],[490,115],[560,92]],3,p[8]);
    ridge([[0,122],[85,137],[145,162],[184,158],[250,174],[306,169],[372,175],[465,142],[487,152],[560,116]],2,p[9]);
    function pine(x,y,h,c) {
      box(x,y-h,1,h,c);
      for(let k=3;k<h*.96;k++) {
        const size=(k*.22)*(1-(k%5)*.09);
        box(x-size,y-h+k,size*2+rand(),1,c);
      }
    }
    for(let x=0;x<W;x+=2) {
      const y=146+Math.min(x,W-x)*.18+Math.sin(x*.044)*3;
      if(y<horizon) {
        box(x,y,2,horizon-y,p[10]);
        pine(x,y,rand()*12+3,p[10]);
      } else if(x%6===0)box(x,176+rand()*4,rand()*3,1,p[4]+'dd');
    }
    // Two upturned beams and wood posts on a rocky spit.
    const dark=p[10];
    for(let i=0;i<68;i++)box(386+rand()*98,175+rand()*6,rand()*17,5,dark);
    for(let x of [418,460]) {
      const end=x<440?414:464;
      line(x,116,end,176,dark,6); line(x,119,end,171,p[11],1);
      box(x-2,134,10,3,dark);box(end-2,169,10,9,dark);
    }
    box(406,130,73,4,dark);box(440,117,5,15,dark);
    for(let i=-43;i<=43;i++) {
      let y=112-5*Math.pow(i/43,4);
      box(442+i,y,1,5,dark);
      if(Math.abs(i)<38)box(442+i,y+5,1,3,p[11]);
      if(Math.abs(i)<34)box(442+i,y+8,1,3,dark);
    }
    for(let i=0;i<8;i++){
      const x=265+rand()*73,y=37+rand()*41,h=i%3+1;
      line(x-2*h,y-h,x,y,dark);line(x,y,x+2*h,y-h-1,dark);
    }
    ctx=bank.getContext('2d');ctx.clearRect(0,0,W,H);
    for(let x=0;x<W;x++) {
      const a=Math.min(x,W-x), y=178+a*.27+Math.sin(x*.047)*3;
      if(y<244)box(x,y,1,245-y,dark);
      if(a<90 && x%4===0)pine(x,y+5,8+rand()*(90-a)*.96,dark);
    }
    for(let i=0;i<42;i++)box(rand()*W,188+rand()*53,2+rand()*25,1,p[3]+'7f');
    // Overhanging branches with clusters of blossom.
    function twig(x,y,ang,len,n) {
      let a=x+Math.cos(ang)*len,b=y+Math.sin(ang)*len;
      line(x,y,a,b,dark,Math.max(1,n-1));
      if(n>1) {
        twig(a,b,ang+.16+(rand()-.5)*.5,len*.74,n-1);
        twig(a,b,ang-.58+rand()*.32,len*.68,n-1);
      }
      if(n<4)for(let i=0;i<26;i++){
        const xx=a+(rand()-.5)*25, yy=b+(rand()-.5)*14;
        box(xx,yy,2+rand()*4,2+rand()*3,rand()<.72?p[8]:p[2]);
      }
    }
    twig(-12,93,-.7,51,7);twig(-7,22,-.24,64,7);
    for(let i=0;i<33;i++)box(rand()*164,rand()*98,2,1,p[2]);
  }
  let gl;
  try { gl=view.getContext('webgl2',{alpha:false,antialias:false,powerPreference:'low-power'}); } catch {}
  let program, units, clock;
  function setup() {
    program=gl.createProgram();
    function shader(type,source) {
      const s=gl.createShader(type);
      gl.shaderSource(s,'#version 300 es\n'+source);
      gl.compileShader(s);
      if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(s));
      gl.attachShader(program,s);gl.deleteShader(s);
    }
    shader(gl.VERTEX_SHADER,`out vec2 uv;
    void main(){
      vec2 p=vec2(gl_VertexID==1?2.:0.,gl_VertexID==2?2.:0.);
      gl_Position=vec4(p*2.-1.,0.,1.); uv=vec2(p.x,1.-p.y);
    }`);
    shader(gl.FRAGMENT_SHADER,`precision highp float;
    uniform sampler2D sky,bank;
    uniform float t;
    in vec2 uv;out vec4 frag;
    float hash(float n){return fract(sin(n*43.1)*4358.52);}
    void main(){
      vec2 size=vec2(560.,243.);
      vec2 p=floor(uv*size)+.5;
      vec3 color=texture(sky,p/size).rgb;
      float depth=p.y-180.;
      if(depth>=0.){
        float r=hash(p.y);
        float drift=sin(t*1.6+p.y*1.1+p.x*.027)+sin(t*.72+p.x*.071+r*9.);
        vec2 q=vec2(p.x+drift*(2.+depth*.105),179.-depth*1.71+drift*2.+r*5.);
        color=texture(sky,q/size).rgb*vec3(.78,.74,.92);
        color=mix(color,vec3(.22,.15,.36),.16+r*.26);
        float glint=sin(p.x*.2+drift+t+r*20.)+sin(t*.73+r*44.);
        if(abs(q.x-360.)<12.+r*46. && glint>1.05)color=mix(color,texture(sky,vec2(.643,.23)).rgb,.85);
      }
      vec4 front=texture(bank,p/size);
      color=mix(color,front.rgb,front.a);
      vec2 cell=vec2(83.,63.);
      vec2 pos=p-vec2(t*6.,t*8.);
      float id=dot(floor(pos/cell),vec2(32.,1.));
      vec2 delta=mod(pos,cell)-vec2(20.+40.*hash(id)+10.*sin(t+id),10.+43.*hash(id+7.));
      if(abs(delta.x)<1.5 && abs(delta.y-delta.x*cos(t+id))<.8)color=mix(color,vec3(1.,.71,.56),.43+.28*sin(id+t));
      frag=vec4(color,1.);
    }`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    clock=gl.getUniformLocation(program,'t');
    units=['sky','bank'].map((name,i)=>{
      gl.uniform1i(gl.getUniformLocation(program,name),i);
      const tex=gl.createTexture();
      gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,tex);
      for(const f of [gl.TEXTURE_MIN_FILTER,gl.TEXTURE_MAG_FILTER])gl.texParameteri(gl.TEXTURE_2D,f,gl.NEAREST);
      for(const f of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,f,gl.CLAMP_TO_EDGE);
      return tex;
    });
  }
  function draw(){
    gl.uniform1f(clock,elapsed*.001);
    gl.drawArrays(gl.TRIANGLES,0,3);
  }
  function loop(now){
    if (!last)last=now;
    if(now-last>=33){elapsed+=Math.min(80,now-last);last=now;draw();}
    raf=requestAnimationFrame(loop);
  }
  function schedule(){
    cancelAnimationFrame(raf);last=0;
    if(gl&&!paused&&visible&&!document.hidden)raf=requestAnimationFrame(loop);
    const action=paused?'Play':'Pause';
    btn.title=action+' animation';btn.setAttribute('aria-label',btn.title);
    btn.innerHTML=window.hiokeIcon(paused?'play':'pause');
  }
  function show(mode,type){
    paint(mode);
    if(gl) {
      [sky,bank].forEach((layer,i)=>{
        gl.activeTexture(gl.TEXTURE0+i);gl.bindTexture(gl.TEXTURE_2D,units[i]);
        gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,layer);
      });
      draw();
    } else {
      const ctx=view.getContext('2d');
      ctx.save();ctx.scale(2,2);ctx.drawImage(sky,0,0);
      ctx.translate(0,horizon);ctx.scale(1,-.58);ctx.drawImage(sky,0,-horizon);ctx.restore();
      ctx.drawImage(bank,0,0,W*2,H*2);
      document.querySelector('#renderer').textContent='2D';
      btn.style.visibility='hidden';
    }
    const phase=['dusk','night','dawn'][mode], command='./landscape '+phase;
    view.setAttribute('aria-label','A pixel art mountain at '+phase+', a shrine gate and a lake');
    const text=document.querySelector('#typed');
    clearInterval(timer);text.textContent=command;
    if(type&&!paused) {
      let i=0;text.textContent='';
      timer=setInterval(()=>{text.textContent=command.slice(0,++i);if(i===command.length||paused){clearInterval(timer);text.textContent=command;}},46);
    }
  }
  let mode=0;
  if(gl)try{setup();}catch(e){console.warn(e);const alt=view.cloneNode();view.replaceWith(alt);view=alt;gl=null;}
  view.addEventListener('webglcontextlost',event=>{event.preventDefault();cancelAnimationFrame(raf)});
  view.addEventListener('webglcontextrestored',()=>{setup();show(mode,false);schedule()});
  show(mode,true);
  const buttons=document.querySelectorAll('[data-scene]');
  for(const item of buttons)item.onclick=()=>{
    for(const other of buttons)other.setAttribute('aria-pressed',String(other===item));
    mode=Number(item.dataset.scene);show(mode,true);
  };
  btn.onclick=()=>{paused=!paused;schedule()};
  document.addEventListener('visibilitychange',schedule);
  still.addEventListener('change',()=>{paused=still.matches;schedule()});
  new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;schedule()}).observe(view);
  schedule();
})();
