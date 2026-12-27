//! Screenshot tests: draws a set of graphs offscreen, the way `--render-png`
//! does, and compares each one with a saved picture of how it should look.
//!
//! `screenshots/cases.json` lists the graphs, each `{"name", "size",
//! "args"}` with `args` as `--render-png` takes them after the size. The
//! saved pictures are in `screenshots/<platform>/<name>.png` (labels use the
//! system's fonts, so each platform keeps its own). A picture passes when
//! at most [`MAX_CHANGED`] of its pixels differ; a pixel only counts as
//! different when no pixel next to it in the other picture is close in
//! colour either, so a line one pixel over is not a failure but a missing,
//! moved or blank graph is.
//!
//! Every picture drawn is written to the output folder, with a
//! `<name>-diff.png` beside each failure (changed pixels red over a faded
//! copy). Failures and new graphs are also printed as base64 between
//! `SCREENSHOT <name> BEGIN` and `END` lines, so `tools/screenshots.py`
//! can save them from a CI log as the new saved pictures.

use graph_render::{new_instance, Gpu};
use std::path::Path;
use std::time::Instant;

/// The share of a picture's pixels that may differ before it fails.
const MAX_CHANGED: f64 = 0.001;

/// How far apart two colours may be, on any channel out of 255, and still
/// count as the same.
const TOLERANCE: u8 = 40;

/// The folder of saved pictures for the platform this runs on.
pub fn platform() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    }
}

struct Case {
    name: String,
    width: u32,
    height: u32,
    args: Vec<String>,
}

fn read_cases(dir: &Path) -> Result<Vec<Case>, String> {
    let path = dir.join("cases.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let list: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut cases = Vec::new();
    for c in list.as_array().ok_or("cases.json should be a list")? {
        let name = c["name"].as_str().ok_or("a case has no name")?.to_owned();
        let (width, height) = crate::parse_size(c["size"].as_str().unwrap_or("400x300"))?;
        let args = c["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .collect();
        cases.push(Case {
            name,
            width,
            height,
            args,
        });
    }
    Ok(cases)
}

fn read_png(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        _ => return None,
    };
    Some((info.width, info.height, rgba))
}

fn png_bytes(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(pixels).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Whether pixel `i` of `a` has a pixel of `b` close to its colour at the
/// same place or one pixel around it.
fn near(a: &[u8], b: &[u8], width: usize, height: usize, x: usize, y: usize) -> bool {
    let pa = &a[(y * width + x) * 4..][..4];
    for ny in y.saturating_sub(1)..=(y + 1).min(height - 1) {
        for nx in x.saturating_sub(1)..=(x + 1).min(width - 1) {
            let pb = &b[(ny * width + nx) * 4..][..4];
            if pa.iter().zip(pb).all(|(p, q)| p.abs_diff(*q) <= TOLERANCE) {
                return true;
            }
        }
    }
    false
}

/// The pixels that differ (see the module notes), as a mask.
pub fn changed(a: &[u8], b: &[u8], width: usize, height: usize) -> Vec<bool> {
    let mut mask = vec![false; width * height];
    for y in 0..height {
        for x in 0..width {
            mask[y * width + x] =
                !near(a, b, width, height, x, y) || !near(b, a, width, height, x, y);
        }
    }
    mask
}

fn diff_image(actual: &[u8], mask: &[bool]) -> Vec<u8> {
    let mut out = Vec::with_capacity(actual.len());
    for (p, &bad) in actual.chunks_exact(4).zip(mask) {
        if bad {
            out.extend_from_slice(&[230, 0, 0, 255]);
        } else {
            let fade = |c: u8| 255 - (255 - c) / 4;
            out.extend_from_slice(&[fade(p[0]), fade(p[1]), fade(p[2]), 255]);
        }
    }
    out
}

/// Runs every case in `dir`, writing what it drew to `out`. With `update`
/// the drawings become the saved pictures instead of being judged.
pub fn run(dir: &str, out: &str, update: bool) -> Result<(), String> {
    let dir = Path::new(dir);
    let out = Path::new(out);
    let saved = dir.join(platform());
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    if update {
        std::fs::create_dir_all(&saved).map_err(|e| format!("{}: {e}", saved.display()))?;
    }
    let cases = read_cases(dir)?;
    let start = Instant::now();
    let gpu = Gpu::new(&new_instance(), None)?;
    println!("{} screenshots on {}", cases.len(), gpu.describe());
    let mut failed = Vec::new();
    for case in &cases {
        let t = Instant::now();
        let (w, h) = (case.width, case.height);
        let pixels = match crate::headless::render_pixels(&gpu, w, h, &case.args) {
            Ok((pixels, _)) => pixels,
            Err(e) => {
                println!("FAIL {}: could not draw: {e}", case.name);
                failed.push(case.name.clone());
                continue;
            }
        };
        let png = png_bytes(w, h, &pixels)?;
        let drawn = out.join(format!("{}.png", case.name));
        std::fs::write(&drawn, &png).map_err(|e| format!("{}: {e}", drawn.display()))?;
        let golden = saved.join(format!("{}.png", case.name));
        if update {
            std::fs::write(&golden, &png).map_err(|e| format!("{}: {e}", golden.display()))?;
            println!("saved {}", golden.display());
            continue;
        }
        let verdict = match read_png(&golden) {
            None => Err("no saved picture yet".to_owned()),
            Some((gw, gh, _)) if (gw, gh) != (w, h) => {
                Err(format!("saved picture is {gw}x{gh}, drawn {w}x{h}"))
            }
            Some((_, _, want)) => {
                let mask = changed(&pixels, &want, w as usize, h as usize);
                let n = mask.iter().filter(|&&m| m).count();
                let share = n as f64 / mask.len() as f64;
                if share <= MAX_CHANGED {
                    Ok(n)
                } else {
                    let diff = out.join(format!("{}-diff.png", case.name));
                    let bytes = png_bytes(w, h, &diff_image(&pixels, &mask))?;
                    std::fs::write(&diff, bytes).map_err(|e| format!("{}: {e}", diff.display()))?;
                    Err(format!(
                        "{n} pixels changed ({:.2}% of the picture, {:.2}% allowed)",
                        share * 100.0,
                        MAX_CHANGED * 100.0
                    ))
                }
            }
        };
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        match verdict {
            Ok(n) => println!("ok   {} ({n} pixels changed, {ms:.0} ms)", case.name),
            Err(why) => {
                println!("FAIL {}: {why}", case.name);
                println!("SCREENSHOT {} BEGIN", case.name);
                for line in crate::ui::base64(&png).as_bytes().chunks(4000) {
                    println!("{}", String::from_utf8_lossy(line));
                }
                println!("SCREENSHOT {} END", case.name);
                failed.push(case.name.clone());
            }
        }
    }
    println!("took {:.1} s", start.elapsed().as_secs_f64());
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} of {} screenshots differ: {}. If the change is meant, save the new \
             pictures with tools/screenshots.py (see screenshots/README.md).",
            failed.len(),
            cases.len(),
            failed.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::changed;

    fn picture(w: usize, h: usize, dark: &[(usize, usize)]) -> Vec<u8> {
        let mut p = vec![255; w * h * 4];
        for &(x, y) in dark {
            p[(y * w + x) * 4..][..3].copy_from_slice(&[0, 0, 200]);
        }
        p
    }

    #[test]
    fn a_line_one_pixel_over_is_the_same() {
        let a = picture(10, 10, &(0..10).map(|y| (4, y)).collect::<Vec<_>>());
        let b = picture(10, 10, &(0..10).map(|y| (5, y)).collect::<Vec<_>>());
        assert!(!changed(&a, &b, 10, 10).contains(&true));
    }

    #[test]
    fn a_missing_line_is_caught_both_ways() {
        let line = picture(10, 10, &(0..10).map(|y| (4, y)).collect::<Vec<_>>());
        let blank = picture(10, 10, &[]);
        let n = |m: Vec<bool>| m.into_iter().filter(|&b| b).count();
        assert_eq!(n(changed(&line, &blank, 10, 10)), 10);
        assert_eq!(n(changed(&blank, &line, 10, 10)), 10);
    }
}
