/* Billows: rounded tops instead of smoke. */
float puff(vec2 p){ float a=.5,s=0.; for(int i=0;i<5;i++){ float n=vn(p)*2.-1.; s+=a*(1.-n*n*1.6); p=R*p*2.07+3.7; a*=.5; } return s; }
float dens(vec2 p){ vec2 w=vec2(fbm(p*.7+3.),fbm(p*.7+9.)); return mix(fbm(p+w*.9), puff(p*.9+w*.5)*.72, body); }
vec4 cloud(vec2 c, float size, float cov, float speed, float seed, vec2 orbp){
  vec2 p=vec2(c.x+T*speed, c.y*1.55)/size+seed;
  float d=dens(p), edge=1.-cov;
  float a=smoothstep(edge, edge+.17, d);
  if(a<.002) return vec4(0);
  vec2 dir=normalize(vec2(orbp.x-c.x,(orbp.y-60.-c.y)*1.4));
  float s=dens(p+dir*.16), s2=dens(p+dir*.38);
  float l=clamp(.56+(d-s)*2.6+(d-s2)*1.1,0.,1.);
  return vec4(mix(shade,lit,l),a);
}
// Both layers of clouds as one image with premultiplied alpha.
void main(){
  vec2 c=vec2(v.x,1.-v.y)*L; float y=c.y/L.y; vec2 o=vec2(L.x*orb.z,orb.w); float od=distance(c,o);
  float fall=smoothstep(1.,.5,y);
  vec4 b=cloud(c,csize*.62,cover-.05,2.2,17.,o);
  vec4 a=cloud(c,csize,cover,4.5,3.,o);
  float rim=exp(-od/120.)*(1.-a.a*.75)+exp(-od/52.)*(dark>.5?.8:.5);
  vec3 bc=mix(b.rgb,mix(top,bot,y),.35), ac=min(a.rgb+glow*rim*.35*(orb.x+orb.y*.4),1.);
  float ba=b.a*.75*fall, aa=a.a*(.35+.65*fall);
  frag=vec4(bc*ba*(1.-aa)+ac*aa, 1.-(1.-ba)*(1.-aa));
}
