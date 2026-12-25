// Small 3D objects drawn by ray marching signed distance fields.
// KIND is defined per program, so each one compiles only the object it draws.
// Colours are written in gamma space with premultiplied alpha, as egui expects.
in vec2 uv;
out vec4 color;
uniform float time;   // seconds of animation, stands still while idle
uniform float work;   // 0 at rest, 1 while a job runs
uniform vec2 turn;    // yaw and pitch from the pointer
uniform float grow;   // entrance scale
uniform float fade;  // page opacity
uniform float pixel;  // size of a pixel in uv units
uniform vec3 accent;

mat2 rot(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }
float box(vec3 p, vec3 b, float r) { vec3 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, max(q.y, q.z)), 0.) - r; }
float cyl(vec3 p, float h, float r, float e) { vec2 q = abs(vec2(length(p.xz), p.y)) - vec2(r, h) + e; return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - e; }
float cone(vec3 p, float h, float low, float high, float e) {
    float r = mix(low, high, clamp(p.y / h * .5 + .5, 0., 1.));
    vec2 q = vec2((length(p.xz) - r) * .93, abs(p.y) - h) + e;
    return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - e;
}
float capsule(vec3 p, vec3 a, vec3 b, float r) { vec3 pa = p - a, ba = b - a; return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0., 1.)) - r; }
float torus(vec3 p, float r, float t) { return length(vec2(length(p.xy) - r, p.z)) - t; }
float extrude(float d, float z, float h, float r) { vec2 q = vec2(d, abs(z) - h) + r; return min(max(q.x, q.y), 0.) + length(max(q, 0.)) - r; }
float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }

float bolt2(vec2 p) {
    vec2 v[7] = vec2[7](vec2(-.2, 1.05), vec2(.42, 1.05), vec2(.14, .24), vec2(.6, .24), vec2(-.32, -1.1), vec2(-.06, -.14), vec2(-.56, -.14));
    float d = dot(p - v[0], p - v[0]), s = 1.;
    for (int i = 0, j = 6; i < 7; j = i, i++) {
        vec2 e = v[j] - v[i], w = p - v[i], b = w - e * clamp(dot(w, e) / dot(e, e), 0., 1.);
        d = min(d, dot(b, b));
        bvec3 c = bvec3(p.y >= v[i].y, p.y < v[j].y, e.x * w.y > e.y * w.x);
        if (all(c) || all(not(c))) s = -s;
    }
    return s * sqrt(d);
}
float shield2(vec2 p) {
    p.x = abs(p.x);
    float side = length(p - vec2(-.62, .28)) - 1.42;    // two arcs meeting in a point
    return max(side, p.y - .86 + .16 * p.x * p.x - .1 * cos(p.x * 3.6));
}

// Distance and material: 0 accent, 1 white, 2 gold, 3 deep accent, 4 light accent
vec2 near(vec2 a, vec2 b) { return a.x < b.x ? a : b; }

vec2 sparkles(vec3 p, vec2 d) {
    for (int i = 0; i < 4; i++) {
        float a = time * .5 + float(i) * 1.57;
        vec3 c = vec3(cos(a) * 1.22, sin(a * 1.3 + float(i)) * .55, sin(a) * .8);
        d = near(d, vec2(length(p - c) - (.045 + .02 * float(i % 2)), i % 2 == 0 ? 1. : 2.));
    }
    return d;
}

vec2 map(vec3 p) {
    vec2 d = vec2(1e3, 0.);
#if KIND == 0 // broom
        vec3 q = p;
        q.xy = rot(-.55 + sin(time * 1.4) * (.05 + .22 * work)) * q.xy;
        q.y -= .1;
        d = near(d, vec2(capsule(q, vec3(0, .1, 0), vec3(0, 1.15, 0), .07), 2.));
        d = near(d, vec2(cyl(q - vec3(0, .08, 0), .12, .2, .06), 1.));
        vec3 b = q - vec3(0, -.48, 0); b.z *= 1.5;
        float comb = .022 * sin(atan(b.z, b.x) * 20.) * smoothstep(.3, -.4, b.y);
        d = near(d, vec2((cone(b, .46, .6, .22, .07) + comb) * .62, 0.));
        d = near(d, vec2((abs(cone(b, .42, .585, .24, .05)) + max(0., abs(b.y - .16) - .035) * 1.5 - .035) * .62, 4.));
        d = sparkles(p, d);
#elif KIND == 1 // bin whose lid lifts while working
        vec3 q = p + vec3(0, .1, 0);
        float a = atan(q.z, q.x);
        float ribs = .02 * smoothstep(.55, .1, abs(q.y)) * cos(a * 14.);
        d = near(d, vec2((cone(q + vec3(0, .1, 0), .64, .5, .64, .1) + ribs) * .85, 0.));
        float lift = .06 + work * (.18 + .12 * sin(time * 6.)) + .02 * sin(time * 1.5);
        vec3 l = q - vec3(0, .62 + lift, 0);
        l.xy = rot(work * .25 * sin(time * 3.)) * l.xy;
        d = near(d, vec2(cyl(l, .075, .72, .07), 1.));
        d = near(d, vec2(torus(l - vec3(0, .1, 0), .17, .05), 1.));
        for (int i = 0; i < 3; i++) { // rubbish falling in
            float t = fract(time * .9 + float(i) / 3.);
            vec3 c = q - vec3(sin(float(i) * 2.4) * .3, 1.7 - t * 1.1, cos(float(i) * 2.4) * .3);
            c.xy = rot(time * 3. + float(i)) * c.xy;
            d = near(d, vec2(box(c, vec3(.09), .03) + (1. - work) * 9., 2.));
        }
#elif KIND == 2 // shield
        float s = shield2(p.xy);
        d = near(d, vec2(extrude(s, p.z, .13, .09), 1.));
        d = near(d, vec2(extrude(s + .13, p.z, .2, .07), 0.));
        vec3 q = p - vec3(0, 0, .24);
        q.z = -abs(p.z) + .24; // the tick shows on both faces
        d = near(d, vec2(min(capsule(q, vec3(-.3, .06, 0), vec3(-.07, -.2, 0), .075), capsule(q, vec3(-.07, -.2, 0), vec3(.34, .32, 0), .075)), 1.));
        d = near(d, vec2(torus(vec3(p.x, p.z, p.y - mix(0., sin(time * 2.6) * .8, work)), 1.12, .02) + (1. - work) * 9., 4.));
#elif KIND == 3 // lightning with orbiting sparks
        d = near(d, vec2(extrude(bolt2(p.xy) - .05, p.z, .24, .1) * .9, 2.));
        for (int i = 0; i < 5; i++) {
            float a = time * .7 + float(i) * 1.2566;
            vec3 c = vec3(cos(a) * 1.12, sin(a) * .3 + .1 * sin(a * 2.), sin(a) * 1.0);
            d = near(d, vec2(length(p - c) - (i % 2 == 0 ? .1 : .06), i % 2 == 0 ? 0. : 1.));
        }
#elif KIND == 4 // four tiles
        for (int i = 0; i < 4; i++) {
            vec2 c = vec2(i % 2 == 0 ? -1. : 1., i < 2 ? 1. : -1.) * .43;
            float w = sin(time * 1.3 + float(i) * 1.57);
            vec3 q = p - vec3(c * (1. + .1 * work * w), .1 * w);
            q.xz = rot(work * w * .5) * q.xz;
            d = near(d, vec2(box(q, vec3(.36, .36, .2), .13), i == 0 ? 0. : i == 1 ? 1. : i == 2 ? 2. : 4.));
        }
#elif KIND == 5 // folder with papers
        vec3 q = p + vec3(0, .08, 0);
        d = near(d, vec2(min(box(q - vec3(0, 0, -.16), vec3(.95, .66, .07), .06), box(q - vec3(-.5, .68, -.16), vec3(.42, .14, .07), .06)), 3.));
        for (int i = 0; i < 2; i++) {
            float up = .2 + .1 * float(i) + work * .16 * sin(time * 5. + float(i) * 2.) + .02 * sin(time * 1.4 + float(i));
            vec3 s = q - vec3(-.08 + .18 * float(i), up, -.05 + .07 * float(i));
            s.xy = rot(.07 - .13 * float(i)) * s.xy;
            d = near(d, vec2(box(s, vec3(.68, .58, .022), .02), 1.));
        }
        vec3 f = q - vec3(0, -.62, .12);
        f.yz = rot(.24 + .08 * work * sin(time * 5.)) * f.yz;
        d = near(d, vec2(box(f - vec3(0, .55, 0), vec3(.97, .54, .06), .055), 0.));
#elif KIND == 6 // disk map as bubbles
        vec4 b[6] = vec4[6](vec4(-.3, .1, 0, .68), vec4(.66, .38, .1, .4), vec4(.6, -.44, .2, .34), vec4(-.12, -.84, .24, .25), vec4(.16, .92, -.1, .2), vec4(-.92, -.56, .1, .2));
        for (int i = 0; i < 6; i++) {
            vec3 c = b[i].xyz * (1. + (.02 + .16 * work) * sin(time * (i % 2 == 0 ? 1.3 : 1.7) + float(i) * 2.));
            d = near(d, vec2(length(p - c) - b[i].w, i == 0 ? 0. : i == 1 ? 1. : i == 2 ? 2. : i == 3 ? 4. : i == 4 ? 0. : 1.));
        }
#elif KIND == 7 // cloud
        float c = length(p - vec3(0, .12, 0)) - .54;
        c = smin(c, length(p - vec3(-.58, -.16, .05)) - .38, .1);
        c = smin(c, length(p - vec3(.6, -.12, 0)) - .42, .1);
        c = smin(c, length(p - vec3(.2, -.08, .36)) - .36, .1);
        c = smin(c, length(p - vec3(-.22, -.18, .34)) - .34, .1);
        c = smin(c, box(p - vec3(0, -.36, 0), vec3(.86, .18, .34), .175), .12);
        d = near(d, vec2(c, 1.));
        for (int i = 0; i < 3; i++) {
            float t = fract(time * .22 + float(i) / 3.);
            vec3 q = p - vec3((float(i) - 1.) * .45, mix(-.5, -1.15, t), .1);
            d = near(d, vec2(length(q) - .085 * sin(t * 3.14159) , i == 1 ? 2. : 0.));
        }
#elif KIND == 8 // gauge
        vec3 q = p; q.yz = rot(1.5708) * q.yz;
        d = near(d, vec2(cyl(q, .13, 1.0, .1), 1.));
        d = near(d, vec2(cyl(q - vec3(0, -.1, 0), .06, .84, .03), 3.));
        d = near(d, vec2(cyl(q - vec3(0, .1, 0), .06, .84, .03), 3.));
        float a = 2.2 - 1.5 * (.5 + .5 * sin(time * .8)) - .3;
        vec3 z = vec3(p.xy, abs(p.z) - .2);
        for (int i = 0; i < 7; i++) {
            float t = 3.6 - float(i) * .68;
            d = near(d, vec2(length(z - vec3(cos(t), sin(t), 0) * .66) - .055, i < 4 ? 4. : i < 6 ? 2. : 0.));
        }
        d = near(d, vec2(capsule(z, vec3(0), vec3(cos(a), sin(a), 0) * .52, .045), 0.));
        d = near(d, vec2(length(z) - .12, 1.));
#elif KIND == 9 // chip with a glowing core
        vec3 q = p; q.yz = rot(-.95) * q.yz; q.xy = rot(.6) * q.xy;
        d = near(d, vec2(box(q, vec3(.78, .78, .1), .09), 3.));
        d = near(d, vec2(box(q - vec3(0, 0, .12), vec3(.5, .5, .1), .08), 0.));
        float beat = .03 * sin(time * 1.6) * (1. + work);
        d = near(d, vec2(box(q - vec3(0, 0, .26), vec3(.22 + beat, .22 + beat, .07), .06), 2.));
        vec3 a = q; if (abs(a.y) > abs(a.x)) a.xy = a.yx;
        a.x = abs(a.x); a.y -= .3 * clamp(round(a.y / .3), -2., 2.);
        d = near(d, vec2(box(a - vec3(.9, 0, 0), vec3(.16, .06, .045), .035), 1.));
#elif KIND == 10 // three identical sheets
        for (int i = 0; i < 3; i++) {
            float f = float(i) - 1., open = 1. + .06 * sin(time * 1.4) + work * .25 * sin(time * 4.);
            vec3 q = p - vec3(.36 * f * open, -.12 * f, .3 * f);
            q.xy = rot(.09 * f) * q.xy;
            d = near(d, vec2(box(q, vec3(.56, .74, .06), .055), i == 0 ? 3. : i == 1 ? 0. : 1.));
            if (i == 2) {
                vec3 l = q - vec3(0, .1, .06);
                l.y -= .24 * clamp(round(l.y / .24), -1., 1.);
                d = near(d, vec2(box(l, vec3(.36, .035, .025), .02), 0.));
                d = near(d, vec2(box(q - vec3(-.14, -.42, .06), vec3(.22, .035, .025), .02), 2.));
            }
        }
#elif KIND == 11 // envelope
        d = near(d, vec2(box(p, vec3(.98, .66, .13), .1), 1.));
        vec3 q = vec3(abs(p.x), p.y, abs(p.z) - .14);
        d = near(d, vec2(capsule(q, vec3(.86, .5, 0), vec3(0, -.1, .03), .045), 0.));
        d = near(d, vec2(capsule(q, vec3(.84, -.5, -.02), vec3(.42, -.08, -.02), .03), 4.));
        d = near(d, vec2(length((q - vec3(0, -.12, .02)) * vec3(1, 1, 1.6)) - .19, 2.));
#elif KIND == 12 // two photos
        for (int i = 0; i < 2; i++) {
            float f = float(i) * 2. - 1.;
            vec3 q = p - vec3(.24 * f, -.12 * f, .2 * f);
            q.xy = rot(-.13 * f + .02 * sin(time * 1.3 + f)) * q.xy;
            d = near(d, vec2(box(q, vec3(.74, .62, .06), .055), 1.));
            vec3 g = q - vec3(0, .04, .05);
            d = near(d, vec2(box(g, vec3(.62, .46, .03), .025), i == 0 ? 3. : 0.));
            if (i == 1) {
                d = near(d, vec2(length((g - vec3(.3, .2, .03)) * vec3(1, 1, 2)) - .12, 2.));
                float hill = min(extrude(max(abs(g.x + .2) * .8 + g.y - .02, -.4 - g.y), g.z - .03, .03, .02),
                                 extrude(max(abs(g.x - .22) * .8 + g.y + .14, -.4 - g.y), g.z - .04, .03, .02));
                d = near(d, vec2(hill * .75, 4.));
            }
        }
#endif
    return d;
}

vec3 normal(vec3 p) {
    vec2 e = vec2(1, -1) * .0012;
    return normalize(e.xyy * map(p + e.xyy).x + e.yyx * map(p + e.yyx).x + e.yxy * map(p + e.yxy).x + e.xxx * map(p + e.xxx).x);
}

vec3 paint(float m) {
    if (m < .5) return accent * 1.12;
    if (m < 1.5) return vec3(.93, .91, .98);
    if (m < 2.5) return vec3(1., .74, .3);
    if (m < 3.5) return accent * .5;
    return mix(accent, vec3(1), .5);
}

void main() {
    vec3 ro = vec3(0, 0, 5.2), rd = normalize(vec3(uv * 1.62, -5.2));
    mat2 yaw = rot(turn.x), pitch = rot(turn.y);
    ro.yz = pitch * ro.yz; rd.yz = pitch * rd.yz;
    ro.xz = yaw * ro.xz; rd.xz = yaw * rd.xz;
    ro /= grow;

    // Skip rays that miss the bounding sphere.
    float b = dot(ro, rd), c = dot(ro, ro) - 1.72 * 1.72, disc = b * b - c;
    color = vec4(0);
    if (disc < 0.) return;
    float t = -b - sqrt(disc), end = -b + sqrt(disc), px = pixel * 1.62 / grow;
    float closest = 1e3, at = t;
    bool hit = false;
    for (int i = 0; i < 90 && t < end; i++) {
        float d = map(ro + rd * t).x;
        if (d < closest) { closest = d; at = t; }
        if (d < .0012) { hit = true; at = t; break; }
        t += d * .86;
    }
    // Rays that only just miss give the outline its antialiasing.
    float alpha = hit ? 1. : clamp(1. - closest / px, 0., 1.);
    if (alpha <= 0.) return;

    vec3 p = ro + rd * at, n = normal(p), base = paint(map(p).y);
    // Lights stay put while the object turns.
    vec3 key = vec3(-.5, .75, .65), fill = vec3(.8, -.1, .5);
    key.yz = pitch * key.yz; key.xz = yaw * key.xz; key = normalize(key);
    fill.yz = pitch * fill.yz; fill.xz = yaw * fill.xz; fill = normalize(fill);
    float shade = 1.;
    for (float s = .05; s < 1.4;) { float d = map(p + n * .01 + key * s).x; shade = min(shade, 9. * d / s); s += clamp(d, .04, .25); if (shade < .02) break; }
    shade = clamp(shade, 0., 1.);
    float ao = 1.;
    for (int i = 1; i < 4; i++) { float h = .09 * float(i); ao -= (h - map(p + n * h).x) * 1.1 / float(i); }
    ao = clamp(ao, .25, 1.);

    float wrap = max(dot(n, key) * .75 + .25, 0.);
    vec3 lit = base * (vec3(.3, .27, .4) * ao + vec3(1.0, .96, .92) * wrap * mix(.35, 1., shade) + accent * .28 * max(dot(n, fill), 0.));
    vec3 r = reflect(rd, n);
    float fres = pow(1. - max(dot(n, -rd), 0.), 3.5);
    // A studio softbox reflected in the glossy surface.
    vec3 rr = r; rr.xz = transpose(yaw) * rr.xz; rr.yz = transpose(pitch) * rr.yz;
    float window = smoothstep(.45, .62, rr.y) * smoothstep(.98, .8, rr.y);
    lit += window * .17 * ao + pow(max(dot(r, key), 0.), 70.) * .75 * shade;
    lit += fres * mix(vec3(1), accent, .35) * .5 * ao;
    lit = 1. - exp(-lit * 1.75);
    color = vec4(clamp(lit, 0., 1.) * alpha, alpha) * fade;
}
