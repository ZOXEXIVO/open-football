#version 300 es
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 texCoord;
layout(location=3) in vec4 tangent;
layout(location=4) in vec4 vertexColor;
layout(location=5) in uvec4 joints;
layout(location=6) in vec4 weights;
layout(location=7) in mat4 model;
layout(location=11) in vec4 tint;

uniform mat4 viewProjection;
uniform vec3 eye;
uniform float pixelScale;
uniform highp int flags;
uniform bool skinned;
uniform bool instanceUv;
uniform mat4 bones[16];

out vec3 world;
out vec3 surfaceNormal;
out vec4 surfaceTangent;
out vec4 color;
out vec2 uv;

void main() {
    mat4 object = model;
    if (skinned) {
        object *= weights.x * bones[joints.x] + weights.y * bones[joints.y]
                + weights.z * bones[joints.z] + weights.w * bones[joints.w];
    }
    vec4 point = object * vec4(position, 1.0);
    uv = instanceUv ? texCoord + tint.xy : texCoord;
    color = instanceUv ? vertexColor : tint * vertexColor;
    if ((flags & 2048) != 0) {
        // Extend the strip by a pixel on the ground. At a shallow angle
        // the pixel stretches along the sightline across the paint.
        vec3 ray = point.xyz - eye;
        float slope = dot(ray.xz, vertexColor.xz) / max(abs(ray.y), 0.001);
        float pixel = pixelScale * length(ray) * sqrt(1.0 + slope * slope);
        float pad = min(pixel, vertexColor.y);
        point.xz += pad * vertexColor.xz;
        color = vec4(tint.rgb, sign(vertexColor.a) + pad * vertexColor.a);
        uv = point.xz;
    }
    world = point.xyz;
    surfaceNormal = transpose(inverse(mat3(object))) * normal;
    surfaceTangent = vec4(mat3(object) * tangent.xyz, tangent.w);
    gl_Position = viewProjection * point;
}
