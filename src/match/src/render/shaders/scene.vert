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
uniform vec2 uvScale;
uniform highp sampler2D albedo;
uniform float pixelScale;
uniform highp int flags;
uniform highp uint grassSeed;
uniform bool skinned;
uniform bool instanceUv;
uniform mat4 bones[16];

out vec3 world;
out vec3 surfaceNormal;
out vec4 surfaceTangent;
out vec4 color;
out vec2 uv;

// A common root and a different lean for each blade of the tuft.
vec3 variation(uvec3 p) {
    p = p * 1664525u + 1013904223u;
    p.x += p.y*p.z; p.y += p.z*p.x; p.z += p.x*p.y;
    p ^= p >> 16u;
    p.x += p.y*p.z; p.y += p.z*p.x; p.z += p.x*p.y;
    return vec3(p >> 8u) / 16777216.0;
}

void blade() {
    float patchSize = model[0].x;
    float reach = model[1].y;
    vec2 cell = floor(eye.xz / patchSize) + model[3].xz / patchSize;
    uvec2 id = uvec2(ivec2(cell)) + uvec2(grassSeed, uint(1024.0 * patchSize));
    uint leaf = uint(position.z);
    vec3 tuft = variation(uvec3(id, leaf / 3u));
    vec3 seed = variation(uvec3(id, leaf + 3749u));
    vec2 root = cell * patchSize + tuft.xy * (patchSize - 0.014) + seed.xy * 0.014;
    vec2 st = root * uvScale + 0.5;
    float distanceToEye = length(eye - vec3(root.x, 0.0, root.y));
    if (distanceToEye >= reach || any(greaterThan(abs(st - 0.5), vec2(0.5)))) {
        gl_Position = vec4(2.0, 2.0, 2.0, 1.0);
        return;
    }
    vec4 bed = textureLod(albedo, st, 0.0);
    vec3 shape = variation(uvec3(id, leaf + 7919u));
    float size = (1.0 - smoothstep(reach * 0.56, reach, distanceToEye))
        * smoothstep(0.44, 0.93, bed.a);
    float t = position.y;
    vec2 lean = (shape.xy - 0.5) * 0.036 + (tuft.xy - 0.5) * 0.009;
    vec2 across = normalize(vec2(lean.y, -lean.x) + vec2(0.0001));
    vec2 bend = lean * t * (0.57 + 0.43 * t);
    float height = (0.006 + 0.006 * tuft.z + 0.007 * shape.z) * t;
    world.xz = root + size * (bend + across * (position.x * (0.00105 + 0.0010 * seed.z)));
    world.y = size * height;
    surfaceNormal = vec3(0.0, 1.0, 0.0);
    surfaceTangent = vec4(across.x, 0.0, across.y, 1.0);
    uv = vec2(position.x, t);
    // The lower stem sits in the shade of its neighbours.
    float light = (0.25 + 1.6 * t) * (0.40 + 0.86 * seed.z + 0.26 * tuft.z);
    vec3 pigment = vec3(0.65 + 0.85 * shape.z, 1.0, 0.88 - 0.43 * shape.z);
    color = vec4(bed.rgb * (light / 8.0) * pigment, 1.0);
    gl_Position = viewProjection * vec4(world, 1.0);
}

void main() {
    if ((flags & 4096) != 0) {
        blade();
        return;
    }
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
