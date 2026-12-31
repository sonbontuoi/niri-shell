vec4 niri_shell_tilt(vec3 coords, vec3 size, float turn, float lean, float smallest) {
    float away = 1.0 - turn;
    float angle = lean * away;
    float scale = mix(smallest, 1.0, turn);
    float far = 2.6 * size.y;
    vec2 at = (coords.xy - vec2(0.5)) * size.xy;
    float y = at.y * far / (scale * (cos(angle) * far + at.y * sin(angle)));
    float near = far / (far - y * scale * sin(angle));
    float x = at.x / (scale * near);
    vec3 place = niri_geo_to_tex * vec3(vec2(x, y) / size.xy + vec2(0.5), 1.0);
    vec2 inside = step(vec2(0.0), place.st) * step(place.st, vec2(1.0));
    return texture2D(niri_tex, place.st) * inside.x * inside.y;
}
