
out vec2 uv;
void main(){
 vec2 a=vec2(gl_VertexID==1?2.:0.,gl_VertexID==2?2.:0.);
 uv=vec2(a.x,1.-a.y);
 gl_Position=vec4(2.*a-1.,0.,1.);
}