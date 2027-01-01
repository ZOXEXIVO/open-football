#version 300 es
precision highp float;
precision highp int;
precision highp sampler3D;

in vec3 world;
in vec3 surfaceNormal;
in vec4 surfaceTangent;
in vec4 color;
in vec2 uv;
out vec4 result;

uniform vec3 eye;
uniform vec3 sun;
uniform vec4 baseColor;
uniform vec3 emission;
uniform vec2 uvScale;
uniform vec3 finish;
uniform float cutoff;
uniform highp int flags;
uniform highp uint grassSeed;
uniform highp sampler2D albedo;
uniform sampler2D relief;
uniform sampler2D fabric;
uniform highp sampler2D turfDetail;
uniform sampler3D tone;
uniform highp sampler2DShadow sunDepth;
uniform mat4 sunProjection;
uniform float shadowTexel;

const float PI = 3.14159265359;
const float exposure = exp2(-9.7) / 1.2;
bool enabled(int mask) { return (flags & mask) != 0; }

vec3 linearLight(vec3 rgb) {
    return mix(rgb / 12.92, pow((rgb + 0.055) / 1.055, vec3(2.4)), greaterThan(rgb, vec3(0.04045)));
}

vec3 display(vec3 linear) {
    vec3 coords = (linear / (1.0 + linear) * 47.0 + 0.5) / 48.0;
    return texture(tone, coords).rgb;
}

// The pitch normal describes the lean of the grass. Shadow receivers
// and the tangent frame for individual leaves lie on the flat ground.
vec3 planeNormal() {
    return enabled(1024) ? vec3(0.0, 1.0, 0.0) : normalize(surfaceNormal);
}

vec3 mappedNormal(vec3 local) {
    vec3 n = planeNormal();
    vec3 t = normalize(surfaceTangent.xyz - dot(surfaceTangent.xyz,n) * n);
    vec3 b = cross(n,t) * surfaceTangent.w;
    return normalize(mat3(t,b,n) * local);
}

// Pick an independent part of the blade sheet at each lattice point.
vec2 patchOffset(vec2 cell) {
    uvec2 h = uvec2(ivec2(cell)) + uvec2(grassSeed * 313u, grassSeed * 607u);
    h = h * 1664525u + 1013904223u;
    h.x += h.y * 1664525u;
    h.y += h.x * 1664525u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    return vec2(h >> 8u) / 16777216.0;
}

// Three overlapping patches meet on a triangular lattice. Neighbours
// share both samples on their common edge. Differentiate the original
// blade coordinates so a change of patch can't blur a row of pixels.
vec3 leaves(vec2 coords, out vec3 n) {
    vec2 grid = mat2(1.0, 0.0, -0.57735, 1.1547) * coords * 2.7;
    vec2 cell = floor(grid);
    vec2 f = fract(grid);
    float diagonal = 1.0 - f.x - f.y;
    float upper = step(diagonal, 0.0);
    vec3 w = vec3(abs(diagonal), abs(f - upper));
    w *= w;
    w /= dot(w, vec3(1.0));
    vec2 a = coords + patchOffset(cell + upper);
    vec2 b = coords + patchOffset(cell + vec2(1.0 - upper, upper));
    vec2 c = coords + patchOffset(cell + vec2(upper, 1.0 - upper));
    vec2 dx = dFdx(coords) * 0.79;
    vec2 dy = dFdy(coords) * 0.79;
    vec3 rgb = w.x * textureGrad(albedo,a,dx,dy).rgb
             + w.y * textureGrad(albedo,b,dx,dy).rgb
             + w.z * textureGrad(albedo,c,dx,dy).rgb;
    // Maintain contrast where patches overlap.
    float gain = inversesqrt(dot(w,w));
    vec3 mean = textureLod(albedo, vec2(0.5), 10.0).rgb;
    n = planeNormal();
    if (enabled(2)) {
        vec3 local = w.x * textureGrad(relief,a,dx,dy).rgb
                   + w.y * textureGrad(relief,b,dx,dy).rgb
                   + w.z * textureGrad(relief,c,dx,dy).rgb;
        n = mappedNormal((local * 2.0 - 1.0) * vec3(gain, gain, 1.0));
    }
    return max(vec3(0.0), mean + gain * (rgb - mean));
}

// Pair adjacent samples of a 1,3,4,3,1 tent. Hardware interpolates the
// two comparisons at each tap, including the fractional texel at each end.
void taps(float f, out vec3 offset, out vec3 weight) {
    weight = vec3(4.0 - 3.0*f, 7.0, 1.0 + 3.0*f);
    offset = vec3(-2.0,0.0,2.0) + vec3(3.0-2.0*f,3.0+f,f) / weight - f;
}

float visibility() {
    if (shadowTexel == 0.0 || enabled(64)) return 1.0;
    vec3 n = planeNormal();
    vec4 pos = sunProjection * vec4(world, 1.0);
    vec3 p = pos.xyz / pos.w * 0.5 + 0.5;
    if (any(lessThan(p,vec3(0.0))) || any(greaterThan(p,vec3(1.0)))) return 1.0;
    // Test against the receiving plane at each tap. The light frustum
    // covers twice as much depth as width. Ignore texture bumps here.
    vec2 slope = (mat3(sunProjection) * n).xy * 33.5 / max(0.20,dot(n,sun));
    vec2 f = fract(p.xy / shadowTexel - 0.5);
    vec3 dx,dy,wx,wy;
    taps(f.x,dx,wx);
    taps(f.y,dy,wy);
    float z = p.z - 0.008 / 268.0 - 1.15 * shadowTexel * length(slope);
    float light = 0.0;
    for (int y = 0; y < 3; ++y) {
        for (int x = 0; x < 3; ++x) {
            vec2 d = vec2(dx[x],dy[y]) * shadowTexel;
            light += wx[x]*wy[y]*texture(sunDepth, vec3(p.xy+d, z+dot(d,slope)));
        }
    }
    return light / 144.0;
}

float fifth(float x) { float x2 = x * x; return x * x2 * x2; }

// Integrated GGX response under a uniform sky, using the mobile split-sum approximation.
vec3 sky(vec3 f0, float rough, float nv) {
    float a = 1.0 - rough;
    float fit = min(a*a, exp2(-9.28*nv)) * a + 0.0425 - 0.0275 * rough;
    float scale = 1.04 - 0.572*rough - 1.04*fit;
    float bias = 1.04*fit + 0.022*rough - 0.04;
    return f0 * max(0.00005,scale) + max(0.00005,bias);
}

// Sparse kicks lift a lip of grass and expose darker roots behind it.
// The extents are in metres, with jitter from the surrounding clumps.
float scuff(vec2 point, vec2 clump, float tuft) {
    vec2 cell = floor(point / 1.8);
    vec2 centre = patchOffset(cell);
    vec2 push = patchOffset(cell + 221.0) * 2.0 - 1.0;
    float pressure = smoothstep(0.73, 1.24, length(push) + clump.y);
    push /= max(length(push), 0.01);
    vec2 delta = point - (cell + 0.2 + centre * 0.6) * 1.8;
    vec2 p = mat2(push.x, -push.y, push.y, push.x) * delta;
    vec2 part = p * vec2(6.5, 14.0) + clump;
    float edge = dot(part,part) + 1.5 * tuft;
    return pressure * (1.0 - smoothstep(0.15, 1.55, edge)) * clamp(part.x - 0.35, -1.0, 1.0);
}

// The root bed stays in field space, continuous across the cuts. Small
// clumps disturb the edges of traffic without moving the worn areas.
void turf(inout vec3 base, inout vec3 n, vec4 detail, vec2 clump, out float live) {
    float cover = clamp(color.a, 0.0, 1.0);
    float wear = 1.0 - cover;
    float tuft = detail.r - 0.5;
    float grain = detail.g - 0.5;
    float broken = wear + (3.4 * tuft + 2.8 * clump.x) * wear * cover;
    float pressed = smoothstep(0.01, 0.34, broken);
    float stems = smoothstep(0.30, 0.78, broken);
    float earth = smoothstep(0.50, 0.98, broken);

    float nick = scuff(world.xz, clump, tuft);
    base *= 1.0 + nick * vec3(0.30, 0.54, 0.62);
    vec3 straw = vec3(0.090, 0.064, 0.021) * (1.0 + 1.2 * grain + 0.4 * clump.x);
    vec3 soil = vec3(0.041, 0.029, 0.017) * (1.0 + 1.0 * grain + 0.56 * tuft + 0.6 * clump.y);
    base = mix(base, base * vec3(1.45, 0.96, 0.77), pressed);
    base = mix(base, straw, stems);
    base = mix(base, soil, earth);

    vec2 slope = (detail.ba * 255.0 - 128.0) * (0.74 / 127.0);
    live = (1.0 - 0.42 * pressed) * (1.0 - stems);
    n = normalize(mix(planeNormal(), n, live) + vec3(slope.x, 0.0, slope.y) * stems);
}

vec3 grassLight(vec3 base, vec3 n, float live) {
    // Low-angle light passes through the thin sunlit edges of the blades.
    // The light reaching the roots is cooler and much less directional.
    vec3 v = normalize(eye-world);
    float edge = 1.0 - max(0.0, v.y);
    float back = max(0.0, -dot(v.xz, sun.xz));
    float glow = (0.49 + back * 2.39) * edge * edge;
    float nl = max(0.0, dot(n,sun));
    vec3 through = vec3(0.28 * base.r + 0.21 * base.g, 0.80 * base.g, 0.18 * base.b);
    vec3 reflected = base * mix(vec3(1.0), vec3(1.02,0.96,0.44), live);
    vec3 daylight = reflected * nl + through * live * (0.49 + glow);
    daylight *= 1.0 - live * finish.z * dot(v.xz, surfaceNormal.xz);
    vec3 direct = daylight * linearLight(vec3(1.0,0.966,0.892)) * (10400.0 / PI * visibility());
    // The stands occlude more of the sky at the edge of the field.
    vec2 rim = smoothstep(vec2(0.24), vec2(0.58), abs(world.xz * uvScale));
    float occlusion = 1.0 - (1.0 - rim.x) * (1.0 - rim.y);
    vec3 ambient = base * linearLight(vec3(0.83,0.91,1.0)) * (1340.0 - 940.0 * occlusion);
    vec3 light = exposure * (direct + ambient);

    // Deep Moss on living grass. Ease off in shade and limit the extra
    // warmth on pitches that already lean towards olive.
    vec3 gain = vec3(0.6671, 0.5854, 0.2990);
    float olive = smoothstep(0.38, 0.71, light.r / max(light.g, 0.0001));
    gain.r = mix(gain.r, gain.g, olive);
    float amount = live * (0.55 + 0.45 * smoothstep(0.015, 0.145, light.g));
    return light * mix(vec3(1.0), gain, amount);
}

vec3 grass(vec3 tint) {
    // Offset the root bed once per venue. Mowing, traffic and shadows keep
    // their pitch coordinates as the home field changes.
    vec2 field = mat2(0.8, 0.6, -0.6, 0.8) * world.xz + 88.0 * patchOffset(vec2(0.0));
    vec2 growth = texture(turfDetail, field / 88.0).rg - 0.5;
    vec2 clump = texture(turfDetail, world.xz / 10.37 + 0.18 * growth).rg - 0.5;
    vec4 detail = texture(turfDetail, field / 1.34 + 0.20 * growth);
    vec3 n;
    vec3 base = tint * leaves(uv, n);
    float density = 1.0 + dot(clump,vec2(0.15,0.33)) + dot(detail.rg - 0.5, vec2(0.28,0.46));
    // Leaf clusters just large enough to catch the light in a wide shot.
    vec2 heads = texture(turfDetail, field / 6.69 + growth * 0.17, -0.44).ba;
    density += dot(heads - 128.0 / 255.0, vec2(0.78, 0.53));
    // The top of the canopy shades the roots beneath the raised blades.
    density *= mix(0.56, 1.0, smoothstep(0.55, 2.20, distance(eye,world)));
    base *= density * (1.0 + vec3(0.45, 0.12, -0.29) * growth.x + 0.09 * growth.y);

    float live = 1.0;
    if (enabled(2)) turf(base, n, detail, clump, live);

    return grassLight(base, n, live);
}

vec3 lit(vec3 base, vec3 n) {
    vec3 factors = finish;
    if (enabled(4)) factors.xy *= texture(fabric, uv).gb;
    vec3 v = normalize(eye-world);
    vec3 h = normalize(v+sun);
    float nl = max(0.0,dot(n,sun));
    float nv = max(0.0001,dot(n,v));
    float nh = max(0.0,dot(n,h));
    float lh = max(0.0,dot(sun,h));
    float rough = clamp(factors.x,0.089,1.0);
    float alpha = rough * rough;
    float a2 = alpha * alpha;
    vec3 f0 = mix(vec3(0.16 * factors.z * factors.z),base,factors.y);
    vec3 diffuse = base * (1.0-factors.y);
    float grazing = 2.0 * alpha * lh * lh - 0.5;
    float scatter = (1.0+grazing*fifth(1.0-nv)) * (1.0+grazing*fifth(1.0-nl));
    float denominator = 1.0 + nh * nh * (a2 - 1.0);
    float distribution = a2 / (PI * denominator * denominator);
    float geometry = 0.5 / (nl * sqrt(mix(nv*nv,1.0,a2)) + nv * sqrt(mix(nl*nl,1.0,a2)));
    float specularWeight = clamp(dot(f0,vec3(16.5)),0.0,1.0);
    vec3 fresnel = mix(f0,vec3(specularWeight),fifth(1.0-lh));
    vec3 direct = (diffuse * scatter / PI + distribution * geometry * fresnel)
        * linearLight(vec3(1.0,0.966,0.892)) * (10400.0 * nl * visibility());
    vec3 ambient = (sky(diffuse,1.0,nv) + sky(f0,rough,nv) * specularWeight)
        * linearLight(vec3(0.83,0.91,1.0)) * 1340.0;
    return exposure * (direct + ambient) + emission * (enabled(128) ? base : vec3(1.0));
}

void main() {
    vec4 base = baseColor * color;
    if (enabled(2048)) {
        // The paint runs from -1 to +1. For a subpixel line, spread its
        // coverage across adjacent pixels while keeping the total opacity.
        float halfWidth = 1.0 / max(fwidth(color.a), 0.0001);
        // Paint catches on the tips of the leaves. Only disturb the edge
        // when there are enough pixels across a line to resolve stubble.
        float close = smoothstep(2.0, 10.0, halfWidth);
        float chalk = texture(albedo, uv * uvScale).r;
        float stubble = clamp((chalk - 0.90) * 9.0, -1.0, 1.0);
        float distancePx = (abs(color.a) - close * (0.072 * stubble - 0.025)) * halfWidth;
        float coverage = clamp(0.5 + max(0.5, halfWidth) - distancePx, 0.0, 1.0);
        base.a = coverage * min(1.0, 2.0 * halfWidth) * (1.0 - close * 0.16 * (1.0 - stubble));
    }
    if (enabled(1) && !enabled(1024 | 4096)) {
        base *= texture(albedo,uv * uvScale);
    }
    // Keep the edge of a magnified shirt print one pixel wide.
    if (enabled(512)) {
        float width = max(fwidth(base.a), 0.0001);
        base.a = clamp(0.5 + (base.a - 0.5) / width, 0.0, 1.0);
    }
    if (cutoff >= 0.0 && base.a < cutoff) discard;
    vec3 light = base.rgb;
    if (enabled(1024)) {
        light = grass(base.rgb);
    } else if (enabled(4096)) {
        vec3 n = normalize(surfaceNormal + surfaceTangent.xyz * uv.x * 0.45);
        light = grassLight(base.rgb * mix(vec3(0.58,0.78,0.9),vec3(1.20,1.1,0.55),uv.y), n, 1.0);
    } else if (!enabled(8)) {
        vec3 n = enabled(2) ? mappedNormal(texture(relief,uv).rgb * 2.0 - 1.0) : normalize(surfaceNormal);
        light = lit(base.rgb,n);
    }
    float fog = clamp((distance(world,eye)-82.0) / (670.0-82.0),0.0,1.0);
    if (!enabled(256)) light = mix(light, linearLight(vec3(0.66,0.77,0.85)),fog);
    result = vec4(display(max(light,vec3(0))),enabled(16) ? base.a : 1.0);
}
