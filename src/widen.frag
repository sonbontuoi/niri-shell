vec4 niri_shell_lying(sampler2D picture, mat3 to_picture, vec3 at) {
    return texture2D(picture, (to_picture * at).st);
}

float niri_shell_within(vec3 at) {
    vec2 inside = step(vec2(0.0), at.xy) * step(at.xy, vec2(1.0));
    return inside.x * inside.y;
}

vec4 resize_color(vec3 coords, vec3 size) {
    vec3 at_old = niri_curr_geo_to_prev_geo * coords;
    vec3 at_new = niri_curr_geo_to_next_geo * coords;
    vec4 old = niri_shell_lying(niri_tex_prev, niri_geo_to_tex_prev, at_old);
    vec4 new = niri_shell_lying(niri_tex_next, niri_geo_to_tex_next, vec3(clamp(at_new.xy, 0.0, 1.0), 1.0));
    float only_new = 1.0 - niri_shell_within(at_old);
    float has_new = max(niri_shell_within(at_new), only_new);
    float turn = max(only_new, smoothstep(0.4, 0.9, niri_clamped_progress)) * has_new;
    return mix(old, new, turn) * niri_shell_within(coords);
}
