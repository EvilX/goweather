uniform sampler2D cloudmap;
uniform float stars, rain, len, snow, fog, flash, ice;
uniform float middle; // of the forecast
uniform vec2 moon; // cosine of the phase, lit side: 1 left, -1 right
uniform vec3 streak, hill;

float streaks(vec2 c, float w, float ln, float speed, float slant, float seed){
  c.x+=c.y*slant; float col=floor(c.x/w); float r=h1(vec2(col,seed));
  float y=c.y-T*speed*(.8+.4*r)+r*917.; float per=ln*4.2; float row=floor(y/per); float k=h1(vec2(col,row+seed*7.));
  float f=fract(y/per)*per; float x=abs(fract(c.x/w)*w-w*(.25+.5*k));
  return step(k,.62)*smoothstep(1.,.15,x)*smoothstep(0.,ln,f)*step(f,ln);
}
void main(){
  vec2 c=vec2(v.x,1.-v.y)*L; float y=c.y/L.y; vec2 o=vec2(L.x*orb.z,orb.w); float od=distance(c,o);
  vec3 col=mix(top,bot,smoothstep(0.,.8,y));
  /* Small particles thin out behind the text. */
  vec2 tq=vec2((c.x-middle)/215.,(c.y-205.)/72.); float calm=1.-.8*smoothstep(1.25,.75,length(tq*tq));
  if(stars>0.){ for(int i=0;i<2;i++){ float g=i==0?21.:47.; vec2 q=c/g+float(i)*31.; vec2 id=floor(q); float r=h1(id);
      vec2 at=.2+.6*vec2(h1(id+4.),h1(id+8.)); float rad=(i==0?.75:1.5)*(.7+.6*h1(id+2.));
      float tw=.72+.28*sin(T*1.3+r*60.); float s=smoothstep(rad+.7,rad-.6,distance(fract(q),at)*g);
      col=mix(col,vec3(1.),s*step(.74,r)*tw*calm*stars*smoothstep(.62,.05,y)); } }
  vec3 behind=glow*exp(-od/110.)*(orb.x*.62+orb.y*.24)*(dark>.5?.62:.75);
  col=mix(col,1.-(1.-col)*(1.-clamp(behind,0.,1.)),1.);
  if(orb.x>0.){ float an=atan(c.y-o.y,c.x-o.x);
    float ray=pow(vn(vec2(an*5.+T*.03,1.))*.6+vn(vec2(an*11.-T*.02,5.))*.4,2.2);
    col+=glow*ray*exp(-od/190.)*.34*orb.x*smoothstep(28.,70.,od);
    col=mix(col,mix(vec3(1.,.985,.9),glow,smoothstep(8.,33.,od)*.55),smoothstep(34.,30.,od)*orb.x); }
  if(orb.y>0.){ vec2 m=(c-o)/27.; float r=length(m); if(r<1.1){ float k=-moon.x*sqrt(max(0.,1.-m.y*m.y));
      float litm=smoothstep(k+.09,k-.09,m.x*moon.y); float sea=smoothstep(.45,.68,fbm(m*1.7+5.))*.13;
      vec3 mc=mix(mix(col,vec3(.5,.54,.7),.28),vec3(1.,.975,.89)-sea,litm); col=mix(col,mc,smoothstep(1.03,.97,r)*orb.y); } }
  if(cover>0.){ vec4 a=texture(cloudmap,v); col=col*(1.-a.a)+a.rgb; }
  if(fog>0.){
    for(int i=0;i<4;i++){ float f=float(i); float ridge=L.y*(.2+.115*f)-(fbm(vec2(c.x/(210.-f*22.)+f*13.,f*3.))-.45)*150.;
      float trees=(vn(vec2(c.x/(5.+f*1.6),f*9.))*.7+vn(vec2(c.x/(2.2+f),f*5.))*.3)*(5.+f*6.);
      float m=smoothstep(-1.5-f*.2,1.5,c.y-ridge+trees);
      vec3 hc=mix(mix(top,bot,.6),hill,.16+f*.15); hc=mix(hc,bot,smoothstep(0.,130.,c.y-ridge)*.92); col=mix(col,hc,m); }
    float w=fbm(vec2((c.x+T*7.)/260.,c.y/66.)), w2=fbm(vec2((c.x-T*4.)/420.+9.,c.y/40.));
    col=mix(col,mix(bot,vec3(dark>.5?.62:1.),.25),smoothstep(.36,.78,w*.6+w2*.45)*.72*fog); }
  if(rain>0.){ float s=0.; for(int i=0;i<4;i++){ float f=float(i);
      s+=streaks(c,9.+f*7.,len*(.55+f*.3),(300.+f*170.)*(len/34.+.35),.13,f*11.+1.)*(.32+f*.2); }
    col=mix(col,streak,clamp(s,0.,1.)*rain*calm);
    col=mix(col,mix(bot,streak,.12),smoothstep(.35,.8,fbm(vec2((c.x+c.y*.2+T*30.)/190.,c.y/330.-T*.12)))*.2*rain); }
  if(snow>0.){ for(int i=0;i<6;i++){ float f=float(i); float g=24.+f*21.; vec2 q=c; q.y-=T*(13.+f*9.); q.x+=sin(T*.35+c.y/(80.+f*30.)+f*2.)*(5.+f*3.)+f*37.;
      vec2 id=floor(q/g); float r=h1(id+f*19.); vec2 at=(.25+.5*vec2(h1(id+3.+f),h1(id+6.+f)))*g; float rad=(.9+f*.72)*(.65+.6*r); float bl=.7+(f>3.?(f-3.)*2.1:0.);
      vec2 d=fract(q/g)*g-at; float k=step(.3,r)*(f>3.?.62:.92);
      if(dark<.5) col=mix(col,shade*.86,smoothstep(rad+bl+1.6,rad-bl,length(d-vec2(.7,1.3)))*k*.55*snow*calm);
      col=mix(col,vec3(1.),smoothstep(rad+bl,rad-bl,length(d))*k*snow*calm*(dark>.5?.85:1.)); } }
  if(flash>0.){ float bx=L.x*.845, end=300.; float n=(fbm(vec2(c.y/46.,2.))-.5)*92.+(vn(vec2(c.y/9.,7.))-.5)*13.;
    float d=abs(c.x-bx-n+c.y*.10); float on=smoothstep(end,end-70.,c.y)*smoothstep(26.,60.,c.y);
    float n2=(fbm(vec2(c.y/34.,8.))-.5)*70.; float fork=smoothstep(116.,124.,c.y)*smoothstep(238.,190.,c.y);
    float d2=abs(c.x-bx-n+c.y*.10-(c.y-118.)*.62-n2*smoothstep(118.,170.,c.y));
    vec3 e=dark>.5?vec3(.80,.74,1.):vec3(.50,.36,.86);
    if(dark>.5) col+=e*exp(-distance(c,vec2(bx,110.))/150.)*.34*flash;
    col=mix(col,e,clamp((exp(-d/11.)*.45+exp(-d2/7.)*.22*fork)*on*flash,0.,1.));
    col=mix(col,vec3(1.),(smoothstep(2.3,.7,d)*on+smoothstep(1.5,.4,d2)*on*fork*.8)*min(1.,flash*1.5)); }
  if(ice>0.){ vec2 e2=min(c,L-c); float e=min(e2.x,e2.y*1.25+6.); float n=fbm(c/52.+4.);
    float needles=0.; for(int i=0;i<3;i++){ float a=float(i)*1.047+.35+n*1.1; vec2 d=vec2(cos(a),sin(a)); needles=max(needles,1.-smoothstep(0.,.17,abs(vn(vec2(dot(c,d)/5.5,dot(c,vec2(-d.y,d.x))/70.+float(i)*5.))-.5))); }
    float m=smoothstep(64.,0.,e-(n-.5)*105.); col=mix(col,mix(vec3(.93,.97,1.),lit,dark*.35),clamp(m*(.28+.62*needles),0.,1.)*ice*(dark>.5?.55:.85)); }
  frag=vec4(col+(h1(c+T)-.5)/160.,1.);
}
