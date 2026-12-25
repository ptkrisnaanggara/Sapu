// Glass bubble (KIND 13) and domed push button (KIND 14), shaded per pixel without ray marching.
// The shape has radius 1; the quad reaches to 1.5 to leave room for shadow and glow.
in vec2 uv;
out vec4 color;
uniform float time;
uniform float work;   // hover, 0..1
uniform vec2 turn;    // light offset from the pointer
uniform float grow;   // 1 at rest, lower while pressed
uniform float fade;
uniform float pixel;
uniform vec3 accent;

float hash(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }

// Oval of light, brightest at its upper edge and dissolving on every side.
float sheen(vec2 p, vec2 at, vec2 size) {
    vec2 q = (p - at - turn * .1) / size;
    float d = 1. - dot(q, q);
    return d <= 0. ? 0. : d * d * (3. - 2. * d) * smoothstep(-1.1, 1., q.y);
}

void main() {
    vec2 p = uv * 1.5 / grow;
    float r = length(p), aa = pixel * 1.5 / grow;
    float inside = smoothstep(aa, -aa, r - 1.);

    // Shadow below and coloured light around.
    float drop = length((p - vec2(0., -.16)) * vec2(1., 1.04));
    float shadow = .5 * smoothstep(1.32, .8, drop);
    float halo = (.2 + .3 * work) * pow(smoothstep(1.5, .94, r), 2.);
    vec4 around = vec4(accent * halo, clamp(shadow * (1. - halo) + halo * .55, 0., 1.));
    around *= smoothstep(1.5, 1.38, r);

    vec3 n;
    float bezel = 0., z = sqrt(max(1. - r * r, 0.));
#if KIND == 13
    n = vec3(p, z);
#else
    // A shallow dome set into a rounded glass ring.
    vec2 dir = p / max(r, 1e-4);
    bezel = smoothstep(.875 - aa, .875 + aa, r);
    float tube = clamp((r - .935) / .065, -1., 1.);
    vec3 dome = normalize(vec3(p * .72, 1. - .45 * r * r));
    vec3 ring = vec3(dir * tube, sqrt(max(1. - tube * tube, 0.)));
    n = normalize(mix(dome, ring, bezel));
#endif
    vec3 key = normalize(vec3(-.42 + turn.x * .3, .78 + turn.y * .3, .62));
    vec3 view = vec3(0., 0., 1.), refl = reflect(-view, n);
    float lit = max(dot(n, key) * .5 + .5, 0.);
    float fres = pow(1. - max(n.z, 0.), 3.);

    vec3 deep = accent * accent * .3 + accent * .05, bright = mix(accent, vec3(1.), .42 + .1 * work);
#if KIND == 13
    // Clear coloured glass: shaded from the lamp, with light gathering on the far side.
    vec3 c = mix(deep, accent * 1.12, smoothstep(.08, 1., lit));
    c += accent * .3 * smoothstep(.95, 0., length(p - vec2(-.24, .32)));
    vec2 away = -normalize(key.xy);
    c += bright * .55 * pow(smoothstep(.15, 1., dot(p, away)), 2.) * smoothstep(1.02, .8, r);
    // A thin film gives the rim a hint of changing colour.
    vec3 film = .5 + .5 * cos(6.2832 * (vec3(0., .33, .67) + r * .9 + p.y * .3 + time * .03));
    c += mix(bright, film, .3) * fres * .5;
    c += sheen(p, vec2(-.06, .56), vec2(.66, .36)) * (.62 + .2 * work);
    c += pow(max(dot(refl, key), 0.), 20.) * .18;
#else
    // The dome falls off softly to the edge; its ring is tinted glass.
    vec3 c = mix(deep, accent * 1.1, smoothstep(.2, 1., lit));
    c += accent * .34 * smoothstep(1., 0., length((p - vec2(0., -.5)) * vec2(.9, 1.2)));
    c *= mix(.72, 1., smoothstep(.86, .66, r));
    c += sheen(p, vec2(0., .46), vec2(.68, .38)) * (.5 + .16 * work);
    vec3 glass = mix(accent * .5, mix(accent, bright, .7), smoothstep(.3, .95, lit));
    glass += pow(max(dot(refl, key), 0.), 14.) * .38 + bright * .22 * smoothstep(-.6, -1., p.y);
    c = mix(c, glass, bezel);
    c *= 1. - .32 * smoothstep(.045, 0., abs(r - .875));
#endif
    c = 1. - exp(-c * 1.4);
    // Breaks up the bands that 8-bit colour would show in such soft gradients.
    c += (hash(gl_FragCoord.xy) - .5) / 160.;

    vec4 body = vec4(clamp(c, 0., 1.), 1.) * inside;
    color = (body + around * (1. - inside)) * fade;
}
