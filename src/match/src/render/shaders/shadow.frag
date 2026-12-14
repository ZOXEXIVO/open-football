#version 300 es
precision highp float;

in vec2 uv;
in vec4 color;
uniform sampler2D albedo;
uniform float cutoff;
uniform bool textured;

void main() {
    if (cutoff >= 0.0 && color.a * (textured ? texture(albedo, uv).a : 1.0) < cutoff) discard;
}
