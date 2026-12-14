const VERT_BODY: &str = r#"
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    v_uv = (pos + 1.0) * 0.5;
    v_uv.y = 1.0 - v_uv.y;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const FRAG_BODY: &str = r#"
in vec2 v_uv;
out vec4 o_color;

uniform sampler2D u_tex;
uniform vec2 u_src_size;
uniform vec2 u_tex_scale;
uniform vec2 u_vp_size;
uniform int u_filter;
uniform int u_flip_y;

vec3 fetch_px(vec2 p) {
    vec2 clamped = clamp(floor(p), vec2(0.0), u_src_size - vec2(1.0));
    vec2 uv = (clamped + 0.5) / u_src_size * u_tex_scale;
    if (u_flip_y != 0) uv.y = u_tex_scale.y - uv.y;
    return texture(u_tex, uv).rgb;
}

bool eq(vec3 a, vec3 b) {
    return all(lessThan(abs(a - b), vec3(0.004)));
}

void main() {
    vec2 uv = v_uv * u_tex_scale;
    if (u_flip_y != 0) {
        uv.y = u_tex_scale.y - uv.y;
    }

    vec3 col;
    if (u_filter == 5) {
        // Scale2x (EPX)
        vec2 fp = v_uv * u_src_size;
        vec2 cell = floor(fp);
        vec2 sub = fract(fp);
        vec3 B = fetch_px(cell + vec2(0.0, -1.0));
        vec3 D = fetch_px(cell + vec2(-1.0, 0.0));
        vec3 E = fetch_px(cell);
        vec3 F = fetch_px(cell + vec2(1.0, 0.0));
        vec3 H = fetch_px(cell + vec2(0.0, 1.0));
        if (!eq(B, H) && !eq(D, F)) {
            if (sub.x < 0.5 && sub.y < 0.5) col = eq(D, B) ? D : E;
            else if (sub.x >= 0.5 && sub.y < 0.5) col = eq(B, F) ? F : E;
            else if (sub.x < 0.5 && sub.y >= 0.5) col = eq(D, H) ? D : E;
            else col = eq(H, F) ? F : E;
        } else {
            col = E;
        }
    } else if (u_filter == 6) {
        // SuperEagle
        vec2 fp = v_uv * u_src_size;
        vec2 cell = floor(fp);
        vec2 sub = fract(fp);
        vec3 c0 = fetch_px(cell + vec2(-1.0, -1.0));
        vec3 c1 = fetch_px(cell + vec2(0.0, -1.0));
        vec3 c2 = fetch_px(cell + vec2(1.0, -1.0));
        vec3 c3 = fetch_px(cell + vec2(-1.0, 0.0));
        vec3 c4 = fetch_px(cell);
        vec3 c5 = fetch_px(cell + vec2(1.0, 0.0));
        vec3 c6 = fetch_px(cell + vec2(-1.0, 1.0));
        vec3 c7 = fetch_px(cell + vec2(0.0, 1.0));
        vec3 c8 = fetch_px(cell + vec2(1.0, 1.0));
        if (sub.x < 0.5 && sub.y < 0.5) {
            col = (eq(c1, c3) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c1, c4, 0.5)
                : (eq(c0, c4) && eq(c1, c3)) ? mix(c4, c1, 0.5) : c4;
        } else if (sub.x >= 0.5 && sub.y < 0.5) {
            col = (eq(c1, c5) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c1, c4, 0.5)
                : (eq(c2, c4) && eq(c1, c5)) ? mix(c4, c5, 0.5) : c4;
        } else if (sub.x < 0.5 && sub.y >= 0.5) {
            col = (eq(c7, c3) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c7, c4, 0.5)
                : (eq(c6, c4) && eq(c7, c3)) ? mix(c4, c3, 0.5) : c4;
        } else {
            col = (eq(c7, c5) && !eq(c1, c7) && !eq(c3, c5)) ? mix(c7, c4, 0.5)
                : (eq(c8, c4) && eq(c7, c5)) ? mix(c4, c7, 0.5) : c4;
        }
    } else {
        col = texture(u_tex, uv).rgb;
    }

    // Scanlines & CRT phosphor
    bool odd_row = (int(gl_FragCoord.y) & 1) == 1 && u_vp_size.y >= u_src_size.y * 2.0;
    if (u_filter == 1 && odd_row) col *= 0.75;
    else if (u_filter == 2 && odd_row) col *= 0.50;
    else if (u_filter == 3 && odd_row) col *= 0.12;
    else if (u_filter == 7) {
        int subx = int(gl_FragCoord.x) % 3;
        if (subx == 0) col *= vec3(1.0, 0.86, 0.82);
        else if (subx == 1) col *= vec3(0.82, 1.0, 0.86);
        else col *= vec3(0.86, 0.82, 1.0);
        if (odd_row) col *= 0.62;
    } else if (u_filter == 8) {
        float lum = dot(col, vec3(0.299, 0.587, 0.114));
        col = vec3(lum);
    }

    o_color = vec4(col, 1.0);
}
"#;

/// Return `(vertex_src, fragment_src)` tailored for desktop OpenGL 3.3 Core or OpenGL ES 3.0.
pub(super) fn shader_sources(is_gles: bool) -> (String, String) {
    let header = if is_gles {
        "#version 300 es\nprecision highp float;\nprecision highp int;\n"
    } else {
        "#version 330 core\n"
    };
    (
        format!("{}{}", header, VERT_BODY),
        format!("{}{}", header, FRAG_BODY),
    )
}

