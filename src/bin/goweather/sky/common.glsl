// Shared by both passes. Coordinates are logical pixels from the top left corner.
in vec2 v;
out vec4 frag;
uniform vec2 L;
uniform float T, cover, csize, body, dark;
uniform vec4 orb; // sun, moon, x, y
uniform vec3 top, bot, lit, shade, glow;

float h1(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
float vn(vec2 p){ vec2 i=floor(p), f=fract(p); f=f*f*f*(f*(f*6.-15.)+10.);
  return mix(mix(h1(i),h1(i+vec2(1,0)),f.x),mix(h1(i+vec2(0,1)),h1(i+vec2(1,1)),f.x),f.y); }
const mat2 R=mat2(.8,.6,-.6,.8);
float fbm(vec2 p){ float a=.5,s=0.; for(int i=0;i<6;i++){ s+=a*vn(p); p=R*p*2.03+7.1; a*=.5; } return s; }
