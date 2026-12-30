//! The expression panel is one HTML page with every script, style and font
//! inlined, so the .exe needs no files beside it.

const INDEX: &str = include_str!("../ui/index.html");
const STYLE: &str = include_str!("../ui/app.css");
// The expression list script and the document script are each one closure
// cut into parts by topic; the parts only make sense joined in this order.
const SCRIPT: &str = concat!(
    include_str!("../ui/app/01-setup.js"),
    include_str!("../ui/app/02-rows.js"),
    include_str!("../ui/app/03-sims-stats.js"),
    include_str!("../ui/app/04-solve-tables.js"),
    include_str!("../ui/app/05-keys-tools.js"),
    include_str!("../ui/app/06-files-settings.js"),
);
const DOC_STYLE: &str = include_str!("../ui/doc.css");
const DOC_SCRIPT: &str = concat!(
    include_str!("../ui/doc/01-lines.js"),
    include_str!("../ui/doc/02-checking-solve.js"),
    include_str!("../ui/doc/03-graphs-library.js"),
    include_str!("../ui/doc/04-menus-export.js"),
);
const SHORTCUTS_SCRIPT: &str = include_str!("../ui/shortcuts.js");
const REFERENCE_SCRIPT: &str = include_str!("../ui/reference.js");
const DAILY_SCRIPT: &str = include_str!("../ui/daily.js");
const DAILY_STYLE: &str = include_str!("../ui/daily.css");
const PRACTICE_SCRIPT: &str = include_str!("../ui/practice.js");
const PRACTICE_STYLE: &str = include_str!("../ui/practice.css");
const UPDATE_SCRIPT: &str = include_str!("../ui/update.js");
const CHANGELOG_SCRIPT: &str = include_str!("../ui/changelog.js");
/// The repository's CHANGELOG.md, which CI brings up to date before each
/// build (tools/changelog.py).
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
const GEOMETRY_SCRIPT: &str = include_str!("../ui/geometry.js");
const FRACTAL_SCRIPT: &str = include_str!("../ui/fractal.js");
const PYTHON_SCRIPT: &str = include_str!("../ui/script.js");
const PHYSICS_SCRIPT: &str = include_str!("../ui/physics.js");
const PHYSICS_STYLE: &str = include_str!("../ui/physics.css");
const PHYSICS_HELP: &str = include_str!("../ui/physics_help.html");
const PALETTE_SCRIPT: &str = include_str!("../ui/palette.js");
const PALETTE_STYLE: &str = include_str!("../ui/palette.css");
const RECORD_SCRIPT: &str = include_str!("../ui/record.js");
const QOL_SCRIPT: &str = include_str!("../ui/qol.js");
const QOL_STYLE: &str = include_str!("../ui/qol.css");
const MAC_SCRIPT: &str = include_str!("../ui/mac.js");
const JQUERY: &str = include_str!("../ui/vendor/jquery.min.js");
const MATHQUILL_JS: &str = include_str!("../ui/vendor/mathquill/mathquill.js");
const MATHQUILL_CSS: &str = include_str!("../ui/vendor/mathquill/mathquill.css");
const SYMBOLA_WOFF2: &[u8] = include_bytes!("../ui/vendor/mathquill/Symbola.woff2");

pub fn panel_html() -> String {
    panel_html_for(cfg!(target_os = "macos"))
}

/// The page as one platform shows it: on a Mac, `mac.js` runs first.
pub fn panel_html_for(mac: bool) -> String {
    let font = format!("data:font/woff2;base64,{}", base64(SYMBOLA_WOFF2));
    INDEX
        .replace(
            "{{MATHQUILL_CSS}}",
            &MATHQUILL_CSS.replace("__SYMBOLA_WOFF2__", &font),
        )
        .replace("{{STYLE}}", STYLE)
        .replace(
            "<script>{{JQUERY}}</script>",
            &if mac {
                format!("<script>{MAC_SCRIPT}</script>\n<script>{JQUERY}</script>")
            } else {
                format!("<script>{JQUERY}</script>")
            },
        )
        .replace("{{MATHQUILL_JS}}", MATHQUILL_JS)
        .replace("{{DOC_STYLE}}", DOC_STYLE)
        .replace("{{DAILY_STYLE}}", DAILY_STYLE)
        .replace("{{PALETTE_STYLE}}", PALETTE_STYLE)
        .replace("{{PALETTE_SCRIPT}}", PALETTE_SCRIPT)
        .replace("{{DAILY_SCRIPT}}", DAILY_SCRIPT)
        .replace("{{PRACTICE_STYLE}}", PRACTICE_STYLE)
        .replace("{{PRACTICE_SCRIPT}}", PRACTICE_SCRIPT)
        .replace("{{DOC_SCRIPT}}", DOC_SCRIPT)
        .replace("{{SHORTCUTS_SCRIPT}}", SHORTCUTS_SCRIPT)
        .replace("{{REFERENCE_SCRIPT}}", REFERENCE_SCRIPT)
        .replace("{{UPDATE_SCRIPT}}", UPDATE_SCRIPT)
        .replace("{{GEOMETRY_SCRIPT}}", GEOMETRY_SCRIPT)
        .replace("{{FRACTAL_SCRIPT}}", FRACTAL_SCRIPT)
        .replace("{{PYTHON_SCRIPT}}", PYTHON_SCRIPT)
        .replace("{{PHYSICS_SCRIPT}}", PHYSICS_SCRIPT)
        .replace("{{PHYSICS_STYLE}}", PHYSICS_STYLE)
        .replace("{{PHYSICS_HELP}}", PHYSICS_HELP)
        .replace("{{CHANGELOG_SCRIPT}}", CHANGELOG_SCRIPT)
        .replace("{{RECORD_SCRIPT}}", RECORD_SCRIPT)
        .replace("{{QOL_SCRIPT}}", QOL_SCRIPT)
        .replace("{{QOL_STYLE}}", QOL_STYLE)
        .replace("{{SCRIPT}}", SCRIPT)
        // Last, so nothing the changelog quotes is taken for a placeholder.
        .replace("{{CHANGELOG_JSON}}", &changelog_json())
}

/// The changelog as a script's string. Every `<` is written as \u003c so
/// no `</script>` or `<!--` in it can end or confuse the script tag.
fn changelog_json() -> String {
    serde_json::to_string(CHANGELOG)
        .unwrap_or_else(|_| "\"\"".into())
        .replace('<', "\\u003c")
}

pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    /// Each script is one function scope, where a second `function name`
    /// silently replaces the first (two endDrag functions once left dragged
    /// rows stuck to the mouse). Checks the declarations two spaces in.
    #[test]
    fn scripts_declare_each_function_once() {
        for (file, src) in [
            ("app.js", SCRIPT),
            ("doc.js", DOC_SCRIPT),
            ("shortcuts.js", SHORTCUTS_SCRIPT),
            ("reference.js", REFERENCE_SCRIPT),
            ("daily.js", DAILY_SCRIPT),
            ("practice.js", PRACTICE_SCRIPT),
            ("update.js", UPDATE_SCRIPT),
            ("changelog.js", CHANGELOG_SCRIPT),
            ("geometry.js", GEOMETRY_SCRIPT),
            ("fractal.js", FRACTAL_SCRIPT),
            ("script.js", PYTHON_SCRIPT),
            ("physics.js", PHYSICS_SCRIPT),
            ("mac.js", MAC_SCRIPT),
            ("palette.js", PALETTE_SCRIPT),
            ("record.js", RECORD_SCRIPT),
        ] {
            let mut seen = std::collections::HashSet::new();
            for line in src.lines() {
                let Some(rest) = line.strip_prefix("  function ") else {
                    continue;
                };
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                assert!(seen.insert(name.clone()), "{file} declares {name} twice");
            }
        }
    }

    /// changelog.js reads "## #N · YYYY-MM-DD · Title" headings; a heading
    /// in any other shape would drop that entry from the app.
    #[test]
    fn changelog_entries_have_the_shape_the_app_reads() {
        let mut count = 0;
        for line in CHANGELOG.lines().filter(|l| l.starts_with("## ")) {
            let rest = line.strip_prefix("## #").expect(line);
            let mut parts = rest.splitn(3, " · ");
            let pr = parts.next().unwrap_or("");
            let date = parts.next().unwrap_or("");
            let title = parts.next().unwrap_or("");
            assert!(pr.parse::<u64>().is_ok(), "bad PR number: {line}");
            let d: Vec<&str> = date.split('-').collect();
            assert!(
                d.len() == 3 && d[0].len() == 4 && d[1].len() == 2 && d[2].len() == 2,
                "bad date: {line}"
            );
            assert!(!title.trim().is_empty(), "no title: {line}");
            count += 1;
        }
        assert!(count > 100, "only {count} changelog entries");
        assert!(!changelog_json().contains('<'));
    }

    #[test]
    fn panel_is_self_contained_and_small_enough() {
        let html = panel_html();
        for name in [
            "{{MATHQUILL_CSS}}",
            "{{STYLE}}",
            "{{JQUERY}}",
            "{{MATHQUILL_JS}}",
            "{{SCRIPT}}",
            "{{DOC_STYLE}}",
            "{{DOC_SCRIPT}}",
            "{{SHORTCUTS_SCRIPT}}",
            "{{REFERENCE_SCRIPT}}",
            "{{DAILY_STYLE}}",
            "{{DAILY_SCRIPT}}",
            "{{PRACTICE_STYLE}}",
            "{{PRACTICE_SCRIPT}}",
            "{{UPDATE_SCRIPT}}",
            "{{CHANGELOG_SCRIPT}}",
            "{{CHANGELOG_JSON}}",
            "{{PALETTE_STYLE}}",
            "{{PALETTE_SCRIPT}}",
            "{{RECORD_SCRIPT}}",
        ] {
            assert!(!html.contains(name), "unfilled placeholder {name}");
        }
        assert!(!html.contains("__SYMBOLA_WOFF2__"));
        assert!(html.contains("window.CHANGELOG_MD = \""));
        // Served through a custom protocol (gui.rs), so WebView2's limit on
        // inline pages no longer applies; this only keeps the page in check.
        assert!(html.len() < 2_000_000, "panel is {} bytes", html.len());
    }
}
