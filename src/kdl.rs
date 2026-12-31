use crate::{
    config::{Config, Output, write_whole},
    system::beside,
};
use std::path::Path;

pub const FILE: &str = "niri-shell.kdl";
pub const MODE_FILE: &str = "niri-shell-mode.kdl";
const FAR: i32 = 20_000;
const TILT: &str = include_str!("tilt.frag");
const WIDEN: &str = include_str!("widen.frag");
pub const SETTINGS_ID: &str = "dev.NiriShell.Settings";

pub fn write(config: &Config) -> String {
    let outputs = outputs(config);
    let gap = config.windows.gap;
    let strut = -gap;
    let ring = if config.windows.ring {
        "on\n        width 2\n        active-color \"#8fd3ff\"\n        inactive-color \"#00000000\""
    } else {
        "off"
    };
    let corners: Vec<&str> = config.windows.corners.iter().map(|corner| corner.name()).collect();
    let corners = if corners.is_empty() { "off".to_owned() } else { corners.join("\n        ") };
    let radius = config.windows.radius;
    let (rounded, shadow) = if radius > 0.0 {
        (
            format!("\nwindow-rule {{\n    geometry-corner-radius {radius}\n    clip-to-geometry true\n}}\n"),
            "on\n        softness 30\n        spread 3\n        offset x=0 y=5\n        color \"#0006\"",
        )
    } else {
        (String::new(), "off")
    };
    let input = config.input.write(config.power.button.niri_lets_go());
    let own = beside("niri-shell");
    let power = config.power.write(&own);
    let cursor = cursor(config);
    let (passes, offset) = blur(config.glass.mist);
    let animations = animations(config.windows.tilt);
    format!(
        r#"// Written by niri-shell. Change it in Settings (Super+I)
{outputs}
{input}
{power}
{cursor}
environment {{
    QT_QPA_PLATFORMTHEME "gtk3"
}}

hotkey-overlay {{
    skip-at-startup
}}
{animations}
spawn-at-startup {own:?} "ask-password"

layout {{
    gaps {gap}
    struts {{
        left {strut}
        right {strut}
        top {strut}
        bottom {strut}
    }}
    focus-ring {{
        {ring}
    }}
    shadow {{
        {shadow}
    }}
}}

gestures {{
    hot-corners {{
        {corners}
    }}
}}

blur {{
    passes {passes}
    offset {offset:.2}
    noise 0.0
    saturation 1.2
}}

layer-rule {{
    match namespace="^niri-shell-(flap|level|project|apps|clipboard|note|windows)$"
    background-effect {{
        xray false
    }}
}}

window-rule {{
    draw-border-with-background false
}}
{rounded}
include optional=true "{MODE_FILE}"
"#
    )
}

fn animations(tilt: bool) -> String {
    let part = |name: &str, time: u32, curve: &str, shader: &str| {
        format!(
            "    {name} {{\n        duration-ms {time}\n        curve \"{curve}\"\n        custom-shader r#\"{shader}\"#\n    }}\n"
        )
    };
    let mut parts = part("window-resize", 240, "ease-out-quad", WIDEN);
    if tilt {
        let shader = |name: &str, turn: &str, seen: &str| {
            let body = format!("return niri_shell_tilt(coords, size, {turn}) * {seen};");
            format!("{TILT}\nvec4 {name}(vec3 coords, vec3 size) {{\n    {body}\n}}\n")
        };
        let opening = shader("open_color", "niri_clamped_progress, 0.28, 0.9", "niri_clamped_progress");
        let closing = shader("close_color", "1.0 - niri_clamped_progress, 0.21, 0.93", "(1.0 - niri_clamped_progress)");
        parts += &part("window-open", 240, "ease-out-quad", &opening);
        parts += &part("window-close", 180, "linear", &closing);
    }
    format!("\nanimations {{\n{parts}}}\n")
}

fn blur(mist: f32) -> (i32, f32) {
    let steps = 1.0 + mist.clamp(0.0, 1.0) * 5.0;
    let passes = steps.ceil();
    (passes as i32, 4.0 * 2f32.powf(steps - passes))
}

fn outputs(config: &Config) -> String {
    config.outputs.iter().enumerate().map(|(index, o)| output(&standing(config, index, o))).collect()
}

fn cursor(config: &Config) -> String {
    let (theme, size) = (&config.look.cursor, config.look.cursor_size.clamp(8, 255));
    format!("cursor {{\n    xcursor-theme {theme:?}\n    xcursor-size {size}\n}}\n")
}

pub fn write_login(config: &Config, program: &str) -> String {
    let (outputs, input, cursor) = (outputs(config), config.input.write(false), cursor(config));
    let start = format!("{program} greet; niri msg action quit --skip-confirmation");
    format!(
        r##"{outputs}
{input}
{cursor}
hotkey-overlay {{
    skip-at-startup
}}

gestures {{
    hot-corners {{
        off
    }}
}}

layout {{
    background-color "#080b11"
}}

environment {{
    XDG_CONFIG_HOME "/etc/niri-shell"
    XDG_STATE_HOME "/var/lib/niri-shell-login"
    XDG_CACHE_HOME "/var/lib/niri-shell-login"
}}

spawn-sh-at-startup {start:?}
"##
    )
}

pub fn write_mode(loose: bool, super_alone: bool) -> String {
    let rule = if loose { "\nwindow-rule {\n    open-floating true\n}\n" } else { "" };
    let bind = if super_alone { "\nbinds {\n    Mod {\n        release { toggle-overview; }\n    }\n}\n" } else { "" };
    format!("// Written by niri-shell for the focused window\n{rule}{bind}")
}

fn standing(config: &Config, index: usize, output: &Output) -> Output {
    match config.mirrored() {
        Some(source) if source != output.name => Output { x: FAR + FAR * index as i32, y: 0, ..output.clone() },
        _ => output.clone(),
    }
}

fn output(o: &Output) -> String {
    let mut lines = Vec::new();
    if o.on {
        if !o.mode.is_empty() {
            lines.push(format!("mode {:?}", o.mode));
        }
        lines.push(format!("scale {}", o.scale));
        lines.push(format!("position x={} y={}", o.x, o.y));
        if o.vrr {
            lines.push("variable-refresh-rate".to_owned());
        }
        if o.main {
            lines.push("focus-at-startup".to_owned());
        }
    } else {
        lines.push("off".to_owned());
    }
    format!("\noutput {:?} {{\n    {}\n}}\n", o.name, lines.join("\n    "))
}

pub fn with_include(main: &str) -> Option<String> {
    let file = format!("\"{FILE}\"");
    let present = main.lines().any(|l| l.trim_start().starts_with("include") && l.contains(&file));
    (!present).then(|| format!("{}\n\ninclude optional=true {file}\n", main.trim_end()))
}

pub fn apply(config: &Config, niri_dir: &Path) -> std::io::Result<()> {
    let path = niri_dir.join(FILE);
    let text = write(config);
    if std::fs::read_to_string(&path).ok().as_ref() != Some(&text) {
        write_whole(&path, &text)?;
    }
    let main = niri_dir.join("config.kdl").canonicalize()?;
    if let Some(text) = with_include(&std::fs::read_to_string(&main)?) {
        write_whole(&main, &text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_login_screen_gets_the_displays_and_nothing_to_escape_with() {
        let mut config = Config::default();
        config.outputs.push(Output {
            name: "DP-1".into(),
            on: true,
            mode: "1920x1080@144.000".into(),
            scale: 1.0,
            x: 1920,
            ..Output::default()
        });
        let text = write_login(&config, "/usr/local/lib/niri-shell/niri-shell");
        for part in [
            "output \"DP-1\" {",
            "position x=1920 y=0",
            "keyboard {",
            "XDG_CONFIG_HOME \"/etc/niri-shell\"",
            "spawn-sh-at-startup \"/usr/local/lib/niri-shell/niri-shell greet; niri msg action quit --skip-confirmation\"",
        ] {
            assert_eq!(text.matches(part).count(), 1, "{part}");
        }
        assert!(!text.contains("binds") && !text.contains("include") && !text.contains("/home/"));
    }

    #[test]
    fn windows_tilt_in_and_out_unless_told_not_to() {
        let mut config = Config::default();
        let text = write(&config);
        for part in ["window-open {", "window-close {", "vec4 open_color(", "vec4 close_color("] {
            assert_eq!(text.matches(part).count(), 1, "{part}");
        }
        config.windows.tilt = false;
        assert!(!write(&config).contains("window-open") && !write(&config).contains("window-close"));
    }

    #[test]
    fn the_list_of_keys_stays_away_at_login() {
        let config = Config::default();
        for written in [write(&config), write_login(&config, "niri-shell")] {
            assert_eq!(written.matches("hotkey-overlay {\n    skip-at-startup\n}").count(), 1);
        }
    }

    #[test]
    fn qt_apps_take_the_same_look_as_the_rest() {
        assert!(write(&Config::default()).contains("\nenvironment {\n    QT_QPA_PLATFORMTHEME \"gtk3\"\n}\n"));
        assert!(!write_login(&Config::default(), "").contains("QT_QPA"));
    }

    #[test]
    fn a_window_changing_size_keeps_its_picture_at_its_real_size() {
        for tilt in [true, false] {
            let mut config = Config::default();
            config.windows.tilt = tilt;
            let said = write(&config);
            assert_eq!(said.matches("\nanimations {").count(), 1);
            let resize = &said[said.find("window-resize {").expect("window-resize")..];
            assert!(resize.contains("duration-ms 240") && resize.contains("vec4 resize_color("));
        }
    }

    #[test]
    fn glass_blurs_as_much_as_asked_and_panels_see_the_windows_below() {
        let at = |mist| blur(mist);
        assert_eq!((at(0.0), at(0.4), at(1.0)), ((1, 4.0), (3, 4.0), (6, 4.0)));
        let reach = |mist| at(mist).1 * 2f32.powi(at(mist).0);
        assert!((0..100).all(|step| reach(step as f32 / 100.0) < reach((step + 1) as f32 / 100.0)));
        let mut config = Config::default();
        config.glass.mist = 1.0;
        let said = write(&config);
        assert!(said.contains("blur {\n    passes 6\n    offset 4.00\n") && said.contains("xray false"));
        let rule = said.lines().find(|line| line.contains("match namespace=\"^niri-shell-(")).unwrap();
        for panel in ["flap", "level", "project", "apps", "clipboard", "note", "windows"] {
            assert!(rule.contains(panel), "{panel}: {rule}");
        }
    }

    #[test]
    fn an_old_file_with_named_blur_is_still_read() {
        let old = "pinned = [\"a\"]\n[glass]\nsolid = 0.6\nblur = \"medium\"\n";
        let config: Config = toml::from_str(old).unwrap();
        assert_eq!((config.pinned.len(), config.glass.mist), (1, Config::default().glass.mist));
    }

    use crate::config::Corner;
    use crate::config::{Output, Windows};

    fn output(name: &str) -> Output {
        Output {
            name: name.into(),
            on: true,
            mode: "1920x1080@143.981".into(),
            scale: 1.0,
            x: 0,
            y: 0,
            vrr: false,
            main: false,
        }
    }

    fn config() -> Config {
        let left = Output { scale: 1.25, ..output("HDMI-A-1") };
        let right = Output { x: 1536, vrr: true, main: true, ..output("DP-1") };
        let off = Output { on: false, ..output("eDP-1") };
        Config { outputs: vec![left, right, off], ..Config::default() }
    }

    #[test]
    fn hot_corners_are_the_ticked_ones_or_off() {
        let mut config = Config::default();
        assert!(write(&config).contains("hot-corners {\n        top-left\n    }"));
        config.windows.corners = vec![Corner::TopRight, Corner::BottomLeft];
        assert!(write(&config).contains("hot-corners {\n        top-right\n        bottom-left\n    }"));
        config.windows.corners.clear();
        assert!(write(&config).contains("hot-corners {\n        off\n    }"));
    }

    #[test]
    fn windows_are_rounded_by_niri_unless_told_not_to() {
        let mut config = Config::default();
        let text = write(&config);
        assert!(text.contains("geometry-corner-radius 12\n    clip-to-geometry true\n"));
        assert!(text.contains("shadow {\n        on\n"));
        config.windows.radius = 0.0;
        let text = write(&config);
        assert!(!text.contains("geometry-corner-radius") && text.contains("shadow {\n        off\n"));
    }

    #[test]
    fn someone_answers_when_the_system_asks_for_a_password() {
        let line = write(&Config::default()).lines().find(|line| line.contains("ask-password")).unwrap().to_owned();
        assert!(line.starts_with("spawn-at-startup \"/") && line.ends_with("/niri-shell\" \"ask-password\""), "{line}");
    }

    #[test]
    fn writes_monitors() {
        let text = write(&config());
        assert!(text.contains(
            "output \"HDMI-A-1\" {\n    mode \"1920x1080@143.981\"\n    scale 1.25\n    position x=0 y=0\n}"
        ));
        assert!(text.contains("position x=1536 y=0\n    variable-refresh-rate\n    focus-at-startup\n}"));
        assert!(text.contains("output \"eDP-1\" {\n    off\n}"));
    }

    #[test]
    fn mirrored_displays_stand_far_away_from_the_pointer() {
        let mut config = config();
        config.outputs[0].x = 1920;
        config.mirror = Some(config.outputs[1].name.clone());
        let text = write(&config);
        assert!(text.contains("position x=1536 y=0") && text.contains("position x=20000 y=0"));
        config.mirror = Some("eDP-1".into());
        assert!(write(&config).contains("position x=1920 y=0"));
    }

    #[test]
    fn gap_at_the_edge_is_left_to_the_shell() {
        let text =
            write(&Config { windows: Windows { gap: 20.0, edge: 4.0, ring: false, ..Windows::default() }, ..config() });
        assert!(text.contains("gaps 20\n"));
        for side in ["left", "right", "top", "bottom"] {
            assert!(text.contains(&format!("{side} -20\n")));
        }
    }

    #[test]
    fn include_is_added_once_at_the_end() {
        let once = with_include("layout {\n}").unwrap();
        assert!(once.ends_with("}\n\ninclude optional=true \"niri-shell.kdl\"\n"));
        assert_eq!(with_include(&once), None);
        assert!(with_include("// include \"niri-shell.kdl\"\n").is_some());
    }

    #[test]
    fn niri_accepts_the_result_and_untouched_files_are_not_rewritten() {
        let dir = std::env::temp_dir().join(format!("niri-shell-kdl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.kdl"), "layout {\n    gaps 1\n}\n").unwrap();
        let ring = Config { windows: Windows { ring: true, ..Windows::default() }, ..config() };
        for config in [config(), ring] {
            apply(&config, &dir).unwrap();
            let changed = || dir.join(FILE).metadata().unwrap().modified().unwrap();
            let before = changed();
            apply(&config, &dir).unwrap();
            assert_eq!(changed(), before);
            if let Ok(o) =
                std::process::Command::new("niri").arg("validate").arg("-c").arg(dir.join("config.kdl")).output()
            {
                assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn how_new_windows_open_is_kept_apart() {
        assert!(write(&Config::default()).contains("\ninclude optional=true \"niri-shell-mode.kdl\"\n"));
        assert!(!write(&Config::default()).contains("}\n\nwindow-rule {\n    open-floating true\n}"));
        assert!(write_mode(true, false).contains("window-rule {\n    open-floating true\n}"));
        assert!(!write_mode(false, false).contains("open-floating"));
    }

    #[test]
    fn super_alone_only_where_niri_can_read_it() {
        assert!(write_mode(false, true).contains("binds {\n    Mod {\n        release { toggle-overview; }\n    }\n}"));
        assert!(!write_mode(true, false).contains("release"));
    }
}
