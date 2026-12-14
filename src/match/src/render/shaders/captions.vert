#version 300 es
precision highp float;
layout(location=0) in vec4 box;
layout(location=1) in vec4 tile;
layout(location=2) in vec4 tint;
layout(location=3) in vec4 shape;
uniform vec2 panel;
out vec2 uv;
out vec2 position;
flat out vec2 halfSize;
flat out vec4 paint;
flat out vec3 style;
void main(){
    vec2 corner=vec2(gl_VertexID & 1,gl_VertexID >> 1);
    vec2 at=box.xy+box.zw*corner;
    gl_Position=vec4((at/panel-0.5)*vec2(2.,-2.),0.,1.);
    uv=tile.xy+tile.zw*corner;
    position=(corner-0.5)*box.zw;
    halfSize=box.zw*0.5;
    vec3 linear=mix(tint.rgb/12.92,pow((tint.rgb+0.055)/1.055,vec3(2.4)),
        greaterThan(tint.rgb,vec3(0.04045)));
    paint=vec4(linear,tint.a);
    style=vec3(shape.xy,tile.z);
}
