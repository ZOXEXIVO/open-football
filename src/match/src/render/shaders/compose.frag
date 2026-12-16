#version 300 es
precision highp float;

uniform sampler2D scene;
uniform sampler2D captions;
uniform bool fxaa;
in vec2 uv;
out vec4 color;

float luma(vec3 c) {
    return dot(c, vec3(0.299, 0.587, 0.114));
}

vec3 filtered(vec3 centre) {
    vec2 stepUV = 1.0 / vec2(textureSize(scene, 0));
    float nw = luma(texture(scene, uv + vec2(-1, 1) * stepUV).rgb);
    float ne = luma(texture(scene, uv + stepUV).rgb);
    float sw = luma(texture(scene, uv - stepUV).rgb);
    float se = luma(texture(scene, uv + vec2(1, -1) * stepUV).rgb);
    float mid = luma(centre);
    float lo = min(mid, min(min(nw, ne), min(sw, se)));
    float hi = max(mid, max(max(nw, ne), max(sw, se)));
    if (hi - lo < max(0.0833, 0.166 * hi)) return centre;

    // Follow the edge and reject a wider filter when it crosses a feature.
    vec2 dir = vec2(nw + ne - sw - se, sw + nw - se - ne);
    float damp = max((nw + ne + sw + se) * 0.03125, 0.0078125);
    dir = clamp(dir / (min(abs(dir.x), abs(dir.y)) + damp), -8.0, 8.0) * stepUV;
    vec3 inner = 0.5 * (texture(scene, uv - dir / 6.0).rgb + texture(scene, uv + dir / 6.0).rgb);
    vec3 wide = inner * 0.5 + 0.25 * (texture(scene, uv - dir * 0.5).rgb + texture(scene, uv + dir * 0.5).rgb);
    float result = luma(wide);
    return result < lo || result > hi ? inner : wide;
}

void main() {
    vec4 centre = texture(scene, uv);
    // Stroke coverage is already antialiased. Filtering it again cuts
    // notches into thin lines as they cross between pixel rows.
    vec3 c = fxaa && centre.a == 1.0 ? filtered(centre.rgb) : centre.rgb;
    vec4 panel = texture(captions, uv);
    c = panel.rgb + c * (1.0 - panel.a);
    vec3 srgb = mix(c * 12.92, 1.055 * pow(c,vec3(1.0/2.4)) - 0.055, greaterThan(c,vec3(0.0031308)));
    color = vec4(srgb, 1.0);
}
