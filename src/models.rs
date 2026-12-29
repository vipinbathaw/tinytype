use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use flate2::read::GzDecoder;

use crate::catalog::{ModelInfo, ResolvedLang};
use crate::paths::Paths;

/// The upstream tinyasr revision whose source is vendored in `vendor/tinyasr`.
/// Model files are fetched from the same revision so library and TZF format match.
pub const TINYASR_REV: &str = "ded454fb883c967cbb970a866170ada4b7f85fc9";
const RAW_BASE: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr";
pub const VAD_FILE: &str = "silero_vad.onnx";
const VAD_DOWNLOAD_MB: f32 = 1.9;

fn raw_url(file: &str) -> String {
    format!("{RAW_BASE}/{TINYASR_REV}/models/{file}.gz")
}

/// Download one model file (gzip) from tinyasr's repository and unpack it into
/// `models_dir`. Existing non-empty files are kept unless `force` is set.
pub fn ensure_model_file(
    models_dir: &Path,
    name: &str,
    download_mb: f32,
    force: bool,
) -> Result<PathBuf> {
    let final_path = models_dir.join(name);
    if !force && final_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(final_path);
    }
    fs::create_dir_all(models_dir)
        .with_context(|| format!("create models dir {}", models_dir.display()))?;

    let gz_tmp = models_dir.join(format!(".{name}.gz.part"));
    let out_tmp = models_dir.join(format!(".{name}.part"));
    let _ = fs::remove_file(&gz_tmp);
    let _ = fs::remove_file(&out_tmp);

    let url = raw_url(name);
    println!("downloading {name} (~{download_mb:.1} MB compressed)…");
    let output = Command::new("curl")
        .args([
            "-fL",
            "--retry",
            "3",
            "--retry-delay",
            "1",
            "--connect-timeout",
            "20",
            "--max-time",
            "600",
            "-sS",
            "-o",
        ])
        .arg(&gz_tmp)
        .arg(&url)
        .output()
        .context("could not run `curl` (needed to download models)")?;
    if !output.status.success() {
        let _ = fs::remove_file(&gz_tmp);
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("download failed for {name}: {}\nURL: {url}", stderr.trim());
    }

    let unpack = (|| -> Result<u64> {
        let file =
            File::open(&gz_tmp).with_context(|| format!("open downloaded {}", gz_tmp.display()))?;
        let mut decoder = GzDecoder::new(BufReader::new(file));
        let mut out = BufWriter::new(
            File::create(&out_tmp).with_context(|| format!("create {}", out_tmp.display()))?,
        );
        let bytes = io::copy(&mut decoder, &mut out).with_context(|| format!("unpack {name}"))?;
        out.flush()?;
        Ok(bytes)
    })();

    let bytes = match unpack {
        Ok(b) => b,
        Err(e) => {
            let _ = fs::remove_file(&gz_tmp);
            let _ = fs::remove_file(&out_tmp);
            return Err(e);
        }
    };
    let _ = fs::remove_file(&gz_tmp);
    if bytes == 0 {
        let _ = fs::remove_file(&out_tmp);
        bail!("downloaded {name} was empty");
    }
    fs::rename(&out_tmp, &final_path)
        .with_context(|| format!("install {}", final_path.display()))?;
    println!(
        "installed {name} ({:.1} MB on disk)",
        bytes as f64 / 1_000_000.0
    );
    Ok(final_path)
}

/// Ensure the VAD model (shared by every language) and every request language's
/// package are installed. Languages sharing a package (en/ru/uk) download it once.
pub fn install_models(paths: &Paths, langs: &[ResolvedLang], force: bool) -> Result<()> {
    ensure_model_file(&paths.models_dir, VAD_FILE, VAD_DOWNLOAD_MB, force)?;
    let mut seen: HashSet<&'static str> = HashSet::new();
    for lang in langs {
        if seen.insert(lang.model.file) {
            ensure_model_file(
                &paths.models_dir,
                lang.model.file,
                lang.model.download_mb,
                force,
            )?;
        }
    }
    Ok(())
}

pub fn model_installed(paths: &Paths, info: &ModelInfo) -> bool {
    paths
        .models_dir
        .join(info.file)
        .metadata()
        .map(|m| m.len() > 0)
        .unwrap_or(false)
        && paths
            .models_dir
            .join(VAD_FILE)
            .metadata()
            .map(|m| m.len() > 0)
            .unwrap_or(false)
}

pub fn installed_size(paths: &Paths, file: &str) -> Option<u64> {
    paths.models_dir.join(file).metadata().ok().map(|m| m.len())
}

/// Number of inference threads to use when `threads = 0`.
pub fn auto_threads() -> usize {
    #[cfg(target_os = "macos")]
    {
        // Performance cores only: tinyasr's parallel steps wait for the slowest
        // task, so spilling onto E-cores is usually slower than staying on P-cores.
        let mut count: libc::c_int = 0;
        let mut len = std::mem::size_of::<libc::c_int>() as libc::size_t;
        let name = c"hw.perflevel0.physicalcpu";
        let ok = unsafe {
            libc::sysctlbyname(
                name.as_ptr(),
                &mut count as *mut _ as *mut libc::c_void,
                &mut len,
                std::ptr::null_mut(),
                0,
            )
        };
        if ok == 0 && count > 0 {
            return count as usize;
        }
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        (n / 2).clamp(1, 4)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let n = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        (n / 2).clamp(1, 4)
    }
}

pub fn effective_threads(configured: usize) -> usize {
    if configured == 0 {
        auto_threads().max(1)
    } else {
        configured
    }
}

/// A language package loaded into memory. Dropping it frees the ~120 MB working set.
pub struct LoadedModel {
    pub info: &'static ModelInfo,
    pub threads: usize,
    inner: tinyasr::Models,
}

impl LoadedModel {
    pub fn load(paths: &Paths, lang: &ResolvedLang, threads: usize) -> Result<Self> {
        let asr_path = paths.models_dir.join(lang.model.file);
        let vad_path = paths.models_dir.join(VAD_FILE);
        if !asr_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            bail!(
                "model file missing: {}\nrun: tinytype models install {}",
                asr_path.display(),
                lang.code
            );
        }
        if !vad_path.metadata().map(|m| m.len() > 0).unwrap_or(false) {
            bail!(
                "VAD file missing: {}\nrun: tinytype models install {}",
                vad_path.display(),
                lang.code
            );
        }
        let threads = threads.max(1);
        let mut inner = tinyasr::Models::load_file(&asr_path, &vad_path)
            .map_err(|e| anyhow!("could not load {}: {e}", asr_path.display()))?;
        inner.set_threads(threads);
        Ok(Self {
            info: lang.model,
            threads,
            inner,
        })
    }

    /// Full-context second pass over finished 16 kHz mono audio.
    pub fn transcribe(&self, lang: &str, beam: usize, pcm: &[f32]) -> Result<String> {
        let mut tr = tinyasr::Transcription::new(&self.inner, lang, beam)
            .map_err(|e| anyhow!("could not start transcription: {e}"))?;
        tr.push(pcm);
        tr.finish();
        let mut words = Vec::new();
        for piece in &mut tr {
            words.extend(piece);
        }
        Ok(join_words(&words))
    }
}

/// Join tinyasr words exactly like the upstream web demo: a space before every
/// word except the first and words flagged `join` (scripts written without spaces).
pub fn join_words(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for (i, word) in words.iter().enumerate() {
        if i > 0 && !word.join {
            out.push(' ');
        }
        out.push_str(&word.text);
    }
    out.trim().to_string()
}

/// Probe whether the model files can actually be opened; used by `doctor`.
pub fn probe_models(
    paths: &Paths,
    langs: &[ResolvedLang],
    threads: usize,
) -> Vec<(String, Result<()>)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for lang in langs {
        if !seen.insert(lang.model.file) {
            continue;
        }
        let res = LoadedModel::load(paths, lang, threads).map(|_| ());
        out.push((lang.model.file.to_string(), res));
    }
    out
}

/// Read a WAV file into mono 16 kHz samples. Accepts 8/16/24/32-bit integer and
/// 32-bit float PCM. Returns (samples, original sample rate, original channels).
pub fn read_wav_16k(path: &Path) -> Result<(Vec<f32>, u32, u16)> {
    let mut reader =
        hound::WavReader::open(path).with_context(|| format!("open WAV {}", path.display()))?;
    let spec = reader.spec();
    let mut raw: Vec<f32> = Vec::with_capacity(reader.len() as usize);

    match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => {
            for s in reader.samples::<f32>() {
                raw.push(s.context("read WAV sample")?);
            }
        }
        (hound::SampleFormat::Int, bits @ (8 | 16 | 24 | 32)) => {
            let scale = (1i64 << (bits - 1)) as f32;
            for s in reader.samples::<i32>() {
                raw.push(s.context("read WAV sample")? as f32 / scale);
            }
        }
        (fmt, bits) => {
            bail!("unsupported WAV format: {fmt:?}, {bits} bits (use 16-bit PCM or 32-bit float)");
        }
    }

    let channels = spec.channels.max(1) as usize;
    let mono: Vec<f32> = if channels == 1 {
        raw
    } else {
        raw.chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32)
            .collect()
    };
    let rate = spec.sample_rate;
    let samples = if rate == tinyasr::SAMPLE_RATE {
        mono
    } else {
        resample_16k(&mono, rate).with_context(|| format!("resample WAV from {rate} Hz"))?
    };
    Ok((samples, rate, spec.channels))
}

/// Resample mono audio captured at `rate` to tinyasr's 16 kHz.
pub fn resample_16k(input: &[f32], rate: u32) -> Result<Vec<f32>> {
    if rate == tinyasr::SAMPLE_RATE {
        return Ok(input.to_vec());
    }
    if !tinyasr::lid::RATES.contains(&rate) {
        bail!("unsupported sample rate {rate} Hz");
    }
    Ok(tinyasr::lid::resample(input, rate, tinyasr::SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_like_web_demo() {
        let w = |text: &str, join: bool| tinyasr::Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        };
        let words = vec![
            w("Hello,", false),
            w("world", false),
            w("!", false),
            w("你好", false),
            w("世界", true),
        ];
        assert_eq!(join_words(&words), "Hello, world ! 你好世界");
        assert_eq!(join_words(&[]), "");
    }

    #[test]
    fn resamples_without_touching_16k() {
        let input = vec![0.1f32, -0.2, 0.3];
        assert_eq!(resample_16k(&input, 16_000).unwrap(), input);
        let up = resample_16k(&vec![0.0f32; 48_000], 48_000).unwrap();
        assert_eq!(up.len(), 16_000);
    }
}
