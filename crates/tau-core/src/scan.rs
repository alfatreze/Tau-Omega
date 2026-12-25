//! Split out of the parent module unchanged (see the parent's docs).

use super::*;
use tau_engine::filetypes::is_playable_audio;

/// Characters of a playlist's name that the index keeps (what the Pocket shows), and how many of them stay when a number has to
/// follow because the name is taken. Tau Alpha message 039.
const PLAYLIST_NAME: usize = 63;
const PLAYLIST_NAME_STEM: usize = 60;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Entry {
    pub rel: String,
    pub dir: String,
    pub file: String,
    pub tags: BTreeMap<String, String>,
    pub secs: u16,
    pub fmt: u8,
    /// Virtual cue segment boundaries `(start_samples, end_samples)` when `TF_CUE` applies (`end = 0` means EOF).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub marks: Option<(u32, u32)>,
    /// Ordered ID3 chapter marks `(start_samples, title)` when `TF_CHAP` applies.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub chapters: Vec<(u32, String)>,
}

impl Entry {
    /// Decodes the MP3 seek table (`_sk`) collected during an index-building scan, if any.
    pub fn seek_table(&self) -> Vec<(u32, u32)> {
        self.tags
            .get("_sk")
            .map(|h| crate::seek::decode_hex(h))
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Playlist {
    pub name: String,
    pub rel_ids: Vec<usize>,
    /// The `.m3u` file this playlist was read from, relative to the media
    /// root -- lets a front-end target rename/reorder/import operations at a
    /// specific file without re-deriving the scan's own naming rules.
    pub file: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Scan {
    pub entries: Vec<Entry>,
    pub playlists: Vec<Playlist>,
    pub warnings: Vec<Warning>,
    /// Files whose tags came from the verification ledger instead of being read (0 without a ledger).
    pub reused: u64,
    /// Files whose tags were read from the file itself.
    pub read: u64,
}

/// Returns printable device ASCII. Latin characters needed by common music tags
/// are folded explicitly; unsupported Unicode is dropped just as the reference does.
pub fn ascii_text(input: &str, limit: usize) -> String {
    let mut out = String::new();
    for c in input.chars() {
        let folded = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä'
            | 'Å' | 'Ā' | 'Ă' | 'Ą' => "a",
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' | 'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "c",
            'ď' | 'đ' | 'Ð' | 'Ď' | 'Đ' => "d",
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'È' | 'É' | 'Ê' | 'Ë' | 'Ē'
            | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī'
            | 'Ĭ' | 'Į' => "i",
            'ñ' | 'ń' | 'ņ' | 'ň' | 'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö'
            | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => "o",
            'ß' => "ss",
            'ŕ' | 'ŗ' | 'ř' | 'Ŕ' | 'Ŗ' | 'Ř' => "r",
            'ś' | 'ŝ' | 'ş' | 'š' | 'Ś' | 'Ŝ' | 'Ş' | 'Š' => "s",
            'ţ' | 'ť' | 'ŧ' | 'Ţ' | 'Ť' | 'Ŧ' => "t",
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' | 'Ù' | 'Ú' | 'Û' | 'Ü'
            | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => "u",
            'ý' | 'ÿ' | 'ŷ' | 'Ý' | 'Ÿ' | 'Ŷ' => "y",
            'ź' | 'ż' | 'ž' | 'Ź' | 'Ż' | 'Ž' => "z",
            x if x.is_ascii() && !x.is_ascii_control() => {
                out.push(x);
                continue;
            }
            x if x.is_whitespace() => " ",
            _ => "",
        };
        out.push_str(folded);
    }
    out.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn ascii_name(input: &str) -> String {
    let mut name = ascii_text(input, usize::MAX);
    for bad in ['<', '>', ':', '"', '|', '?', '*', '\\'] {
        name = name.replace(bad, "_");
    }
    name.trim().to_string()
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) enum Token {
    Number(u64),
    Text(String),
}
impl Ord for Token {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self, o) {
            (Self::Number(a), Self::Number(b)) => a.cmp(b),
            (Self::Text(a), Self::Text(b)) => a.cmp(b),
            (Self::Number(_), Self::Text(_)) => Ordering::Less,
            (Self::Text(_), Self::Number(_)) => Ordering::Greater,
        }
    }
}
impl PartialOrd for Token {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
pub(super) fn tokens(input: &str) -> Vec<Token> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut digits: Option<bool> = None;
    for c in input.to_lowercase().chars() {
        let d = c.is_ascii_digit();
        if digits.is_some_and(|old| old != d) {
            parts.push(if digits == Some(true) {
                Token::Number(buf.parse().unwrap_or(0))
            } else {
                Token::Text(buf.clone())
            });
            buf.clear();
        }
        digits = Some(d);
        buf.push(c);
    }
    if !buf.is_empty() {
        parts.push(if digits == Some(true) {
            Token::Number(buf.parse().unwrap_or(0))
        } else {
            Token::Text(buf)
        });
    }
    parts
}
pub(super) fn sort_key(input: &str) -> (u8, Vec<Token>) {
    let mut t = input.trim().to_lowercase();
    for article in ["the ", "a "] {
        if t.starts_with(article) && t.len() > article.len() {
            t = t[article.len()..].to_string();
            break;
        }
    }
    // A letter with a mark sorts as its plain letter (as the reference does).
    let t: String = {
        use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
        t.nfkd().filter(|&c| !is_combining_mark(c)).collect()
    };
    let class = t
        .as_bytes()
        .first()
        .filter(|b| b.is_ascii_lowercase())
        .map(|b| b - b'a' + 1)
        .unwrap_or(0);
    (class, tokens(&t))
}
/// Play order key of a file name. The name is taken in NFC first, as the reference does: macOS lists accented
/// names on an exFAT card decomposed, but the index stores them precomposed (code page 437) and a checker
/// sorts them that way, so `ö` (one letter) must not sort as `o` plus a mark.
pub(super) fn natural(input: &str) -> Vec<Token> {
    use unicode_normalization::UnicodeNormalization;
    let nfc: String = input.nfc().collect();
    tokens(&nfc)
}

/// Scans a destination media root. Source paths remain read-only; this operation only reads tags.
pub fn scan_dir(common: &Path, playlists: bool) -> Result<Scan, TauError> {
    scan_dir_with_progress(common, playlists, &mut None)
}

/// Same as [`scan_dir`], reporting per-file progress through an optional
/// observer that can also cancel the scan (see [`ProgressObserver`]).
pub fn scan_dir_with_progress(
    common: &Path,
    playlists: bool,
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<Scan, TauError> {
    scan_dir_options(
        common,
        playlists,
        ScanKind {
            convertible: false,
            details: true,
            silence: false,
            expand_cues: true,
        },
        progress,
    )
}

/// A scan that also measures the silence at the start and end of each track not measured before, when Skip silence is on. Only the
/// scans that write the skip tables ask for it: a plain read of a library must never pay for a decode of every track.
pub fn scan_dir_measuring(
    common: &Path,
    playlists: bool,
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<Scan, TauError> {
    scan_dir_options(
        common,
        playlists,
        ScanKind {
            convertible: false,
            details: true,
            silence: crate::trim::active().enabled,
            expand_cues: true,
        },
        progress,
    )
}

/// Plain scan without cue/chapter expansion (used when targeting a v1-only Tau Alpha firmware).
pub(crate) fn scan_dir_measuring_plain(
    common: &Path,
    playlists: bool,
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<Scan, TauError> {
    scan_dir_options(
        common,
        playlists,
        ScanKind {
            convertible: false,
            details: true,
            silence: crate::trim::active().enabled,
            expand_cues: false,
        },
        progress,
    )
}

/// [`scan_dir`] without cue/chapter expansion: every audio file is one plain track (what a v1-only Tau Alpha can list).
pub fn scan_dir_plain(common: &Path, playlists: bool) -> Result<Scan, TauError> {
    scan_dir_options(
        common,
        playlists,
        ScanKind {
            convertible: false,
            details: true,
            silence: false,
            expand_cues: false,
        },
        &mut None,
    )
}

/// A scan for listing a library: titles, artists, albums and lengths only. It skips the technical details the card's index needs, so a
/// first read of a big library, or of one on a network share, opens each file once and reads as little of it as it can.
pub fn scan_dir_listing(
    common: &Path,
    playlists: bool,
    convertible: bool,
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<Scan, TauError> {
    scan_dir_options(
        common,
        playlists,
        ScanKind {
            convertible,
            details: false,
            silence: false,
            expand_cues: true,
        },
        progress,
    )
}

/// What one scan does beyond reading the tags.
#[derive(Clone, Copy)]
struct ScanKind {
    /// Also list the audio files the Pocket cannot play but can be converted (a source library only).
    convertible: bool,
    /// Read the technical details of each track (the index needs them; a plain listing does not).
    details: bool,
    /// Measure the silence at the start and end of each track not measured before.
    silence: bool,
    /// Expand cue sheets and ID3 chapters (v2 index).
    expand_cues: bool,
}

/// How many files are read at once. A network share is waiting on the network, not on the processor, so more
/// readers than cores still pay off; measuring silence is processor work and gains from every core.
fn scan_threads() -> usize {
    // WebAssembly (WASI) has no threads: a scan there reads one file after the other (Tau Alpha 016, A016/R-1).
    #[cfg(target_os = "wasi")]
    {
        1
    }
    #[cfg(not(target_os = "wasi"))]
    {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        (cores * 2).clamp(4, 16)
    }
}

/// Runs `f` over `items` on several threads and returns the results in the order of the items. With one thread (or one item) it runs
/// them here, in order, and starts no thread at all.
fn par_map<T: Sync, R: Send>(items: &[T], threads: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if threads <= 1 || items.len() <= 1 {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (tx, rx) = std::sync::mpsc::channel::<(usize, R)>();
    let mut out: Vec<Option<R>> = (0..items.len()).map(|_| None).collect();
    std::thread::scope(|scope| {
        for _ in 0..threads.min(items.len()).max(1) {
            let (tx, next, f) = (tx.clone(), &next, &f);
            scope.spawn(move || {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= items.len() || tx.send((i, f(&items[i]))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        for (i, r) in rx {
            out[i] = Some(r);
        }
    });
    out.into_iter().flatten().collect()
}

type TagRead = Result<(BTreeMap<String, String>, u16, u8), String>;

/// Reads one track from the file: tags, duration and format, plus the details and the silence when asked.
fn read_track(path: &Path, convert: bool, kind: ScanKind) -> TagRead {
    if convert {
        return crate::workbench::read_convertible(path);
    }
    let mut result = read_tags(path).map_err(|e| e.to_string())?;
    // The track's technical details travel in the tag map (hex, plus the encoder text) so the ledger cache keeps
    // them with the rest.
    if kind.details
        && let Ok(det) = crate::details::extract(path)
    {
        result.0.insert("_det".into(), det.to_hex());
        result.0.insert("_denc".into(), det.encoder);
    }
    // MP3 seek table (spec section 18): walk frames once during index-building scans so variable-bitrate
    // MP3s get exact landing points and true duration when untagged. Empty `_sk` marks CBR / no-table files.
    if kind.details && result.2 == 1 {
        let sk = match fs::read(path) {
            Ok(bytes) => {
                let (tab, exact) = crate::seek::analyse(&bytes, crate::seek::SEEK_STEP_S);
                if exact > 0 {
                    result.1 = exact.min(u32::from(u16::MAX)) as u16;
                }
                crate::seek::encode_hex(&tab)
            }
            Err(_) => String::new(),
        };
        result.0.insert("_sk".into(), sk);
    }
    // Leading and trailing silence at every level, only while trimming is switched on. A file that cannot be
    // measured is marked so it is not tried again on every scan.
    if kind.silence {
        let measured = tau_audio::silence::measure_levels(path, &mut |_| true)
            .ok()
            .and_then(|l| crate::trim::encode_levels(&l));
        match measured {
            Some(text) => result.0.insert("_sil".into(), text),
            None => result.0.insert("_silx".into(), "1".into()),
        };
    }
    Ok(result)
}

fn scan_dir_options(
    common: &Path,
    playlists: bool,
    kind: ScanKind,
    progress: &mut Option<&mut dyn ProgressObserver>,
) -> Result<Scan, TauError> {
    scan_dir_threads(common, playlists, kind, progress, scan_threads())
}

/// The scan itself, reading with `threads` readers (one: no other thread is started, which is the only way on WebAssembly).
fn scan_dir_threads(
    common: &Path,
    playlists: bool,
    kind: ScanKind,
    progress: &mut Option<&mut dyn ProgressObserver>,
    threads: usize,
) -> Result<Scan, TauError> {
    let mut files = Vec::new();
    collect_files(common, common, &mut files)?;
    files.sort();
    let mut output = Scan::default();
    // First pass: which files are media (no file access), then what each looks like (one `stat` each, several at a
    // time: on a network share these are round trips). The ledger needs the whole set before it can say whether
    // this card's modified times mean anything.
    struct Media {
        path: PathBuf,
        rel: String,
        is_flac: bool,
        /// A file the Pocket cannot play but this tool can convert: read through the decoder, listed with format 0.
        convert: bool,
        print: Option<ledger::Fingerprint>,
    }
    let mut media: Vec<Media> = Vec::new();
    for path in files {
        let extension = path
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let convert = kind.convertible
            && !is_playable_audio(&extension)
            && crate::convert::convertible_extension(&path);
        if !(is_playable_audio(&extension) || convert)
            || path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("._"))
        {
            continue;
        }
        let rel = path
            .strip_prefix(common)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        media.push(Media {
            path,
            rel,
            is_flac: extension == "flac",
            convert,
            print: None,
        });
    }
    let total = media.len() as u64;
    let prints = par_map(&media, threads, |m| {
        fs::metadata(&m.path)
            .ok()
            .and_then(|md| ledger::fingerprint(&md))
    });
    for (m, p) in media.iter_mut().zip(prints) {
        m.print = p;
    }
    let mut cache = ledger::Session::open(common);
    if let Some(session) = cache.as_mut() {
        let prints: Vec<_> = media.iter().filter_map(|m| m.print).collect();
        session.assess(&prints);
    }
    // What the ledger already knows. A record from before details existed has no `_det` tag, and one from before
    // silence was measured has no `_sil`: those are read again, only when this scan needs them.
    let cached: Vec<Option<ledger::TagRecord>> = media
        .iter()
        .map(|m| match (cache.as_mut(), m.print.as_ref()) {
            (Some(session), Some(print)) => session.tags(&m.rel, print),
            _ => None,
        })
        .map(|hit| {
            hit.filter(|h| {
                (!kind.details
                    || (h.tags.contains_key("_det") && (h.fmt != 1 || h.tags.contains_key("_sk"))))
                    && (!kind.silence
                        || h.tags.contains_key("_sil")
                        || h.tags.contains_key("_silx"))
            })
        })
        .collect();
    let misses: Vec<usize> = (0..media.len()).filter(|&i| cached[i].is_none()).collect();
    // Read what is not known, several files at a time. Results come back to this thread as they finish, so the
    // progress observer (which is not shared between threads) is only ever called here, and a cancel stops the workers.
    let mut read: Vec<Option<TagRead>> = (0..media.len()).map(|_| None).collect();
    if !misses.is_empty() {
        let mut stopped: Option<TauError> = None;
        let mut done = total - misses.len() as u64;
        // One report of progress per file read, always made on this thread.
        let mut report = |i: usize, done: u64| {
            tick(
                progress,
                Progress {
                    stage: if kind.silence {
                        Stage::Silence
                    } else {
                        Stage::Scanning
                    },
                    done,
                    total,
                    path: Some(media[i].rel.clone()),
                },
            )
        };
        if threads <= 1 {
            // No other thread (WebAssembly has none): one file after the other, with the same results and the same progress.
            for &i in &misses {
                read[i] = Some(read_track(&media[i].path, media[i].convert, kind));
                done += 1;
                if let Err(e) = report(i, done) {
                    stopped = Some(e);
                    break;
                }
            }
        } else {
            let cancel = std::sync::atomic::AtomicBool::new(false);
            let next = std::sync::atomic::AtomicUsize::new(0);
            let (tx, rx) = std::sync::mpsc::channel::<(usize, TagRead)>();
            std::thread::scope(|scope| {
                for _ in 0..threads.min(misses.len()).max(1) {
                    let (tx, next, cancel, media, misses) =
                        (tx.clone(), &next, &cancel, &media, &misses);
                    scope.spawn(move || {
                        loop {
                            let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if n >= misses.len()
                                || cancel.load(std::sync::atomic::Ordering::Relaxed)
                            {
                                break;
                            }
                            let i = misses[n];
                            if tx
                                .send((i, read_track(&media[i].path, media[i].convert, kind)))
                                .is_err()
                            {
                                break;
                            }
                        }
                    });
                }
                drop(tx);
                for (i, result) in rx {
                    read[i] = Some(result);
                    done += 1;
                    if stopped.is_none()
                        && let Err(e) = report(i, done)
                    {
                        stopped = Some(e);
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            });
        }
        if let Some(e) = stopped {
            return Err(e);
        }
    } else {
        tick(
            progress,
            Progress {
                stage: Stage::Scanning,
                done: total,
                total,
                path: None,
            },
        )?;
    }
    // Put it together in file order. The cover-file flag of the details describes the folder as it is now, not as
    // it was when the tags were cached, so it is looked at once per folder.
    let mut sidecar: BTreeMap<PathBuf, bool> = BTreeMap::new();
    for (i, m) in media.into_iter().enumerate() {
        let Media {
            path,
            rel,
            is_flac,
            convert,
            print,
        } = m;
        let (tags, secs, fmt) = if let Some(hit) = cached[i].clone() {
            output.reused += 1;
            (hit.tags, hit.secs, hit.fmt)
        } else {
            output.read += 1;
            match read[i].take() {
                Some(Ok(result)) => {
                    if let (Some(session), Some(print)) = (cache.as_mut(), print) {
                        session.put_tags(
                            &rel,
                            print,
                            ledger::TagRecord {
                                tags: result.0.clone(),
                                secs: result.1,
                                fmt: result.2,
                            },
                        );
                    }
                    result
                }
                other => {
                    let why = match other {
                        Some(Err(e)) => e,
                        _ => "not read".into(),
                    };
                    output.warnings.push(Warning::new(
                        WarningCode::TagsUnreadable,
                        format!("{rel}: tags unreadable ({why})"),
                    ));
                    (
                        BTreeMap::new(),
                        0,
                        if convert {
                            0
                        } else if is_flac {
                            2
                        } else {
                            1
                        },
                    )
                }
            }
        };
        let mut tags = tags;
        if let Some(mut det) = tags
            .get("_det")
            .and_then(|hex| crate::details::Details::from_hex(hex, ""))
        {
            let has = path.parent().is_some_and(|p| {
                *sidecar
                    .entry(p.to_path_buf())
                    .or_insert_with(|| p.join(crate::details::SIDECAR).is_file())
            });
            det.flags = (det.flags & !crate::details::F_SIDECAR)
                | if has { crate::details::F_SIDECAR } else { 0 };
            tags.insert("_det".into(), det.to_hex());
        }
        let (dir, file) = rel
            .rsplit_once('/')
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or((String::new(), rel.clone()));
        output.entries.push(Entry {
            rel,
            dir,
            file,
            tags,
            secs,
            fmt,
            marks: None,
            chapters: Vec::new(),
        });
    }
    if let Some(session) = cache {
        session.finish_scan();
    }
    if kind.expand_cues && !kind.convertible {
        output.entries = crate::cue::apply_cues(common, output.entries, &mut output.warnings);
    }
    if playlists {
        output.playlists = scan_playlists(common, &output.entries, &mut output.warnings)?;
    }
    Ok(output)
}

pub(super) fn collect_files(root: &Path, at: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(at)? {
        let entry = entry?;
        let child = entry.path();
        // The directory listing already says what each entry is, so nothing is asked of the file system again
        // (on a network share that is a round trip per entry). Only a link needs following.
        let (is_dir, is_file) = match entry.file_type() {
            Ok(t) if !t.is_symlink() => (t.is_dir(), t.is_file()),
            _ => (child.is_dir(), child.is_file()),
        };
        if is_dir {
            collect_files(root, &child, out)?;
        } else if is_file
            && !child
                .strip_prefix(root)
                .unwrap_or(&child)
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with("._"))
        {
            out.push(child);
        }
    }
    Ok(())
}

/// The paths a `.m3u` names, under the media folder: relative to the file's folder, or to the media folder with a leading `/`.
pub(crate) fn m3u_paths(bytes: &[u8], base: &str) -> Vec<String> {
    use unicode_normalization::UnicodeNormalization;
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| match line.strip_prefix('/') {
            Some(rest) => rest.nfc().collect(),
            None if base.is_empty() => line.nfc().collect(),
            None => format!("{base}/{line}").nfc().collect(),
        })
        .collect()
}

pub(super) fn scan_playlists(
    common: &Path,
    entries: &[Entry],
    warnings: &mut Vec<Warning>,
) -> Result<Vec<Playlist>, TauError> {
    let mut found = Vec::new();
    collect_files(common, common, &mut found)?;
    found.sort();
    use unicode_normalization::UnicodeNormalization;
    let mut by_rel: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        by_rel.entry(e.rel.nfc().collect()).or_default().push(i);
    }
    let mut used = BTreeSet::new();
    let mut output = Vec::new();
    for file in found.into_iter().filter(|f| {
        f.extension().is_some_and(|x| x.eq_ignore_ascii_case("m3u"))
            && !f
                .file_name()
                .is_some_and(|x| x.to_string_lossy().starts_with("._"))
    }) {
        let base = file
            .parent()
            .unwrap()
            .strip_prefix(common)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let mut ids = Vec::new();
        let mut dropped = 0;
        for rel in m3u_paths(&fs::read(&file)?, &base) {
            if let Some(track_ids) = by_rel.get(&rel) {
                ids.extend(track_ids.iter().copied());
            } else {
                dropped += 1;
            }
        }
        if dropped > 0 {
            warnings.push(Warning::new(
                WarningCode::PlaylistEntriesDropped,
                format!(
                    "{}: {dropped} line(s) not in the library, dropped",
                    file.file_name().unwrap().to_string_lossy()
                ),
            ));
        }
        let own_set: BTreeSet<&str> = entries
            .iter()
            .filter(|e| e.dir == base)
            .map(|e| e.rel.as_str())
            .collect();
        let mut own: Vec<&str> = own_set.into_iter().collect();
        own.sort_by_key(|r| natural(r.rsplit('/').next().unwrap_or(r)));
        let mut seen_list_rels = BTreeSet::new();
        let list_rels: Vec<&str> = ids
            .iter()
            .map(|&id| entries[id].rel.as_str())
            .filter(|r| seen_list_rels.insert(*r))
            .collect();
        if !base.is_empty() && list_rels == own {
            continue;
        }
        if ids.is_empty() {
            continue;
        }
        if ids.len() > MAX_TRACKS {
            warnings.push(Warning::new(
                WarningCode::PlaylistTruncated,
                format!(
                    "{}: {} entries, truncated to {MAX_TRACKS}",
                    file.file_name().unwrap().to_string_lossy(),
                    ids.len()
                ),
            ));
            ids.truncate(MAX_TRACKS);
        }
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let mut name = ascii_text(&stem, PLAYLIST_NAME);
        if name.is_empty() || name.eq_ignore_ascii_case("playlist") {
            name = if base.is_empty() {
                "Playlist".into()
            } else {
                ascii_text(
                    file.parent()
                        .unwrap()
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .as_ref(),
                    PLAYLIST_NAME,
                )
            };
        }
        let basename = if name.is_empty() {
            "Playlist".into()
        } else {
            name.clone()
        };
        let mut n = 2;
        while used.contains(&name.to_lowercase()) {
            name = format!(
                "{} {n}",
                basename
                    .chars()
                    .take(PLAYLIST_NAME_STEM)
                    .collect::<String>()
            );
            n += 1;
        }
        used.insert(name.to_lowercase());
        let rel_file = file
            .strip_prefix(common)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        output.push(Playlist {
            name,
            rel_ids: ids,
            file: rel_file,
        });
    }
    Ok(output)
}

pub(crate) fn read_tags(path: &Path) -> Result<(BTreeMap<String, String>, u16, u8), TauError> {
    let mut f = fs::File::open(path)?;
    let size = f.metadata()?.len();
    if path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("flac"))
    {
        let (t, s) = read_flac(&mut f)?;
        return Ok((t, s.min(u16::MAX as u64) as u16, 2));
    }
    let (mut tags, start) = read_id3v2(&mut f)?;
    for (k, v) in read_id3v1(&mut f, size)? {
        tags.entry(k).or_insert(v);
    }
    let secs = mp3_seconds(&mut f, start, size)?
        .unwrap_or(0)
        .min(u16::MAX as u64) as u16;
    Ok((tags, secs, 1))
}

#[cfg(test)]
mod parallel_tests {
    use super::par_map;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn par_map_returns_results_in_item_order_whatever_the_thread_count_or_timing() {
        let items: Vec<u64> = (0..200).collect();
        for threads in [1, 2, 7, 16, 500] {
            // Early items take longest, so a worker that finishes later must still land in its own place.
            let out = par_map(&items, threads, |&n| {
                std::thread::sleep(std::time::Duration::from_micros((200 - n) * 5));
                n * 3
            });
            assert_eq!(out, items.iter().map(|n| n * 3).collect::<Vec<_>>());
        }
    }

    #[test]
    fn par_map_runs_every_item_exactly_once_and_handles_nothing_to_do() {
        let calls = AtomicUsize::new(0);
        let items: Vec<usize> = (0..1000).collect();
        let out = par_map(&items, 8, |&n| {
            calls.fetch_add(1, Ordering::SeqCst);
            n
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1000);
        assert_eq!(out, items);
        let none: Vec<u8> = Vec::new();
        assert!(par_map(&none, 8, |&n| n).is_empty());
    }
}

#[cfg(test)]
mod natural_tests {
    use super::natural;

    /// macOS lists names on an exFAT card decomposed (`o` + U+0308); the play order must be the one of the precomposed
    /// names (`ö` U+00F6 sorts after `s`), which is what the index stores and what Tau Alpha's checker expects.
    #[test]
    fn play_order_does_not_depend_on_the_unicode_form_of_the_file_name() {
        let composed = "\u{f6}\u{fc} Stra\u{df}e.mp3";
        let decomposed = "o\u{308}u\u{308} Stra\u{df}e.mp3";
        assert_eq!(natural(composed), natural(decomposed));
        assert!(natural("S\u{e6}m.mp3") < natural(decomposed));
        assert!(natural("S\u{e6}m.mp3") < natural(composed));
    }
}

#[cfg(test)]
mod reader_tests {
    use super::*;
    use std::fs;

    /// A small MP3 with an ID3v2 title, the same shape the ledger tests use.
    fn mp3(title: &str) -> Vec<u8> {
        let mut body = vec![0u8];
        body.extend(title.as_bytes());
        let mut frame = b"TIT2".to_vec();
        frame.extend((body.len() as u32).to_be_bytes());
        frame.extend([0, 0]);
        frame.extend(body);
        let size = frame.len();
        let mut file = b"ID3\x03\x00\x00".to_vec();
        file.extend([
            (size >> 21 & 0x7f) as u8,
            (size >> 14 & 0x7f) as u8,
            (size >> 7 & 0x7f) as u8,
            (size & 0x7f) as u8,
        ]);
        file.extend(frame);
        file.extend(vec![0u8; 600]);
        file
    }

    /// `std::env::temp_dir()` panics on WebAssembly ("not supported by WASI yet"); a WASI host gives the test `/tmp`.
    fn tmp() -> PathBuf {
        #[cfg(target_os = "wasi")]
        {
            PathBuf::from("/tmp")
        }
        #[cfg(not(target_os = "wasi"))]
        {
            std::env::temp_dir()
        }
    }

    fn library(count: usize) -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // No process id in the name: `std::process::id()` panics on WebAssembly ("no pids on this platform").
        let root = tmp().join(format!(
            "tau-readers-{}-{nanos}",
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Artist/Album")).unwrap();
        for i in 0..count {
            fs::write(
                root.join(format!("Artist/Album/{:02} Track.mp3", i + 1)),
                mp3(&format!("Title {:02}", i + 1)),
            )
            .unwrap();
        }
        root
    }

    const KIND: ScanKind = ScanKind {
        convertible: false,
        details: false,
        silence: false,
        expand_cues: true,
    };

    /// The call Tau Alpha's plugin makes: a plain `scan_dir`. On WebAssembly it has one reader (there are no threads) and must read every
    /// file, in order. This runs on every target, so a build for WebAssembly run under a WASI host keeps it honest.
    #[test]
    fn a_plain_scan_reads_every_file_in_order_on_any_platform() {
        let root = library(12);
        let scan = scan_dir(&root, false).unwrap();
        assert_eq!(scan.entries.len(), 12);
        assert_eq!(scan.read, 12);
        for (i, e) in scan.entries.iter().enumerate() {
            assert_eq!(
                e.tags.get("TIT2").map(String::as_str),
                Some(format!("Title {:02}", i + 1).as_str())
            );
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// One reader gives exactly what many readers give (computers only: a WebAssembly host has no threads to compare with).
    #[cfg(not(target_os = "wasi"))]
    #[test]
    fn one_reader_gives_what_many_readers_give() {
        let root = library(12);
        let one = scan_dir_threads(&root, false, KIND, &mut None, 1).unwrap();
        let many = scan_dir_threads(&root, false, KIND, &mut None, 8).unwrap();
        assert_eq!(one.entries.len(), 12);
        assert_eq!(
            one.entries, many.entries,
            "the same entries in the same order"
        );
        assert_eq!(one.read, many.read);
        let _ = fs::remove_dir_all(&root);
    }

    /// A cancel from the progress observer stops the one-reader scan after the file that asked, and the scan reports it.
    #[test]
    fn a_cancel_stops_the_one_reader_scan_at_once() {
        let root = library(10);
        let mut reads = 0;
        let mut observer = |p: Progress| {
            if p.stage == Stage::Scanning && p.path.is_some() {
                reads += 1;
            }
            reads < 3
        };
        let mut progress: Option<&mut dyn ProgressObserver> = Some(&mut observer);
        let result = scan_dir_threads(&root, false, KIND, &mut progress, 1);
        assert!(
            result.is_err(),
            "a cancelled scan is an error, not a partial answer"
        );
        assert_eq!(reads, 3, "no file is read after the one that was cancelled");
        let _ = fs::remove_dir_all(&root);
    }
}
