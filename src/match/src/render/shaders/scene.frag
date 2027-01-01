#version 300 es
precision highp float;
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
uniform sampler2D albedo;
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

vec3 mappedNormal(vec2 coords) {
    vec3 n = normalize(surfaceNormal);
    if (!enabled(2)) return n;
    vec3 t = normalize(surfaceTangent.xyz - dot(surfaceTangent.xyz,n) * n);
    vec3 b = cross(n,t) * surfaceTangent.w;
    return normalize(mat3(t,b,n) * (texture(relief,coords).rgb * 2.0 - 1.0));
}

// Read the tuft and soil channels at field scale, oblique to both mowing
// directions. A fixed mip keeps the roots anchored during zooms.
vec3 grass(out vec2 bladeUV) {
    vec2 patchUV = mat2(0.8, 0.6, -0.6, 0.8) * world.xz / 88.0;
    vec2 growth = textureLod(turfDetail, patchUV, 0.0).rg - 0.5;
    bladeUV = uv + growth * vec2(0.26, 0.055);
    vec3 leaves = texture(albedo, bladeUV).rgb;
    // The last mip of the 1024-square sheet holds the venue's grass colour.
    vec3 mean = textureLod(albedo, vec2(0.5), 10.0).rgb;

    // Use the area a pixel covers on the ground, including foreshortening.
    // Around one square centimetre several blades start to share a pixel.
    float footprint = sqrt(abs(determinant(mat2(dFdx(world.xz), dFdy(world.xz)))));
    float resolved = 0.01 / (0.01 + footprint);
    vec3 tint = 1.0 + vec3(0.22, 0.055, -0.11) * growth.x + 0.10 * growth.y;
    return mix(mean, leaves, 0.15 + 0.85 * resolved) * tint;
}

// Pair adjacent samples of a 1,3,4,3,1 tent. Hardware interpolates the
// two comparisons at each tap, including the fractional texel at each end.
void taps(float f, out vec3 offset, out vec3 weight) {
    weight = vec3(4.0 - 3.0*f, 7.0, 1.0 + 3.0*f);
    offset = vec3(-2.0,0.0,2.0) + vec3(3.0-2.0*f,3.0+f,f) / weight - f;
}

float visibility() {
    if (shadowTexel == 0.0 || enabled(64)) return 1.0;
    vec3 n = normalize(surfaceNormal);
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

// The cover interpolant is independent of the mirrored blade UVs. Sample
// across the entire draw so mip derivatives stay valid at scuff edges.
void turf(inout vec3 base, inout vec3 n, inout vec3 factors) {
    vec4 detail = texture(turfDetail, world.xz / 1.53);
    float cover = clamp(color.a, 0.0, 1.0);
    float wear = 1.0 - cover;
    float tuft = detail.r - 0.5;
    float broken = wear + 3.2 * tuft * wear * cover;
    float pressed = smoothstep(0.0, 0.30, mix(wear, broken, 0.6));
    float stems = smoothstep(0.30, 0.72, broken);
    float earth = smoothstep(0.50, 0.96, broken);

    // Keep mowing colour on surviving blades only. Stems and soil have
    // their own linear albedo and catch the same shadows as the grass.
    float grain = detail.g - 0.5;
    vec3 flattened = mix(base * vec3(1.42, 0.96, 0.76), vec3(0.070, 0.068, 0.023), 0.38);
    vec3 straw = vec3(0.054, 0.044, 0.022) * (1.0 + 0.82 * grain);
    vec3 soil = vec3(0.039, 0.027, 0.016) * (1.0 + 0.90 * grain + 0.46 * tuft);
    base = mix(base, flattened, pressed);
    base = mix(base, straw, stems);
    base = mix(base, soil, earth);

    vec2 slope = (detail.ba * 255.0 - 128.0) * (0.25 / 127.0);
    float blades = (1.0 - 0.57 * pressed) * (1.0 - 0.68 * stems) * (1.0 - earth);
    n = normalize(mix(surfaceNormal, n, blades) + vec3(slope.x, 0.0, slope.y) * stems);
    factors.x = mix(1.0, factors.x, blades);
    factors.z = mix(0.03, factors.z, blades);
}

vec3 lit(vec3 base, vec3 n) {
    vec3 factors = finish;
    if (enabled(4)) factors.xy *= texture(fabric, uv).gb;
    // Only the playing surface carries relief and wear.
    if (enabled(1024) && enabled(2)) turf(base, n, factors);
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
        float distancePx = abs(color.a) * halfWidth;
        float coverage = clamp(0.5 + max(0.5, halfWidth) - distancePx, 0.0, 1.0);
        base.a = coverage * min(1.0, 2.0 * halfWidth);
    }
    vec2 normalUV = uv;
    if (enabled(1024)) {
        base.rgb *= grass(normalUV);
        base.a = 1.0;
    } else if (enabled(1)) {
        base *= texture(albedo,uv * uvScale);
    }
    // Keep the edge of a magnified shirt print one pixel wide.
    if (enabled(512)) {
        float width = max(fwidth(base.a), 0.0001);
        base.a = clamp(0.5 + (base.a - 0.5) / width, 0.0, 1.0);
    }
    if (cutoff >= 0.0 && base.a < cutoff) discard;
    vec3 light = enabled(8) ? base.rgb : lit(base.rgb,mappedNormal(normalUV));
    float fog = clamp((distance(world,eye)-82.0) / (670.0-82.0),0.0,1.0);
    if (!enabled(256)) light = mix(light, linearLight(vec3(0.66,0.77,0.85)),fog);
    result = vec4(display(max(light,vec3(0))),enabled(16) ? base.a : 1.0);
}
