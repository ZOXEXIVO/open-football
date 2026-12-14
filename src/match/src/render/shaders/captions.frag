#version 300 es
precision highp float;
in vec2 uv;
in vec2 position;
flat in vec2 halfSize;
flat in vec4 paint;
flat in vec3 style;
uniform sampler2D coverage;
out vec4 color;
void main(){
    float alpha=1.;
    if(style.z>0.) {
        alpha=texture(coverage,uv).r;
    } else if(style.x>0. || style.y>0.) {
        vec2 q=abs(position)-halfSize+style.x;
        float d=length(max(q,0.))+min(max(q.x,q.y),0.)-style.x;
        float pixel=max(fwidth(d),0.0001);
        alpha=clamp(0.5-d/pixel,0.,1.);
        if(style.y>0.) alpha*=clamp(0.5+(d+style.y)/pixel,0.,1.);
    }
    color=vec4(paint.rgb,paint.a*alpha);
}
