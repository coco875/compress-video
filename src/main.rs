use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use async_process::Command;
use async_stream::stream;
use iced::Size;
use iced::widget::{
    button, center, checkbox, column, container, mouse_area, opaque, row, scrollable, stack, text,
    text_input, vertical_space,
};
use iced::{Color, Element, Task};
use iced_aw::number_input;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

struct TargetCodec {
    name: &'static str,
    label: &'static str,
    old_labels: &'static [&'static str],
}

const VIDEO_CODEC: TargetCodec = TargetCodec {
    name: "av1",
    label: "AV1",
    old_labels: &[
        "avc", "avc1", "divx", "h.264", "h.265", "h.266", "h264", "h265", "h266", "hevc", "hev1",
        "hvc1", "mpeg-2", "mpeg-4", "mpeg2", "mpeg4", "vc-1", "vc1", "vp8", "vp9", "vvc", "x264",
        "x265", "xvid",
    ],
};

const AUDIO_CODEC: TargetCodec = TargetCodec {
    name: "opus",
    label: "Opus",
    old_labels: &[
        "aac",
        "aac-lc",
        "aaclc",
        "ac-3",
        "ac3",
        "alac",
        "dd+",
        "ddp",
        "dts",
        "dts-hd",
        "dts-hd ma",
        "dts-hd.ma",
        "dtshd",
        "e-ac-3",
        "eac3",
        "ec3",
        "flac",
        "he-aac",
        "heaac",
        "mp2",
        "mp3",
        "pcm",
        "truehd",
        "vorbis",
        "wavpack",
    ],
};

fn label_boundary(character: Option<char>) -> bool {
    character.is_none_or(|character| !character.is_alphanumeric())
}

fn rename_codec_labels<'a>(
    text: &str,
    target: &TargetCodec,
    source_codecs: impl Iterator<Item = &'a str> + Clone,
) -> Option<String> {
    let lowercase = text.to_ascii_lowercase();
    let mut renamed = String::new();
    let mut last_end = 0;
    for (start, character) in lowercase.char_indices() {
        if start < last_end
            || !character.is_ascii_alphanumeric()
            || !label_boundary(lowercase[..start].chars().next_back())
        {
            continue;
        }

        let matching_label = target
            .old_labels
            .iter()
            .copied()
            .chain(source_codecs.clone())
            .filter(|label| !label.is_empty() && *label != target.name)
            .filter(|label| {
                lowercase[start..].strip_prefix(*label).is_some_and(|rest| {
                    label_boundary(rest.chars().next())
                        || (target.name == AUDIO_CODEC.name
                            && ["2.0", "5.1", "7.1"].iter().any(|&channels| {
                                rest.strip_prefix(channels)
                                    .is_some_and(|rest| label_boundary(rest.chars().next()))
                            }))
                })
            })
            .max_by_key(|label| label.len());

        if let Some(label) = matching_label {
            renamed.push_str(&text[last_end..start]);
            renamed.push_str(target.label);
            last_end = start + label.len();
        }
    }

    if last_end == 0 {
        return None;
    }
    renamed.push_str(&text[last_end..]);
    Some(renamed)
}

fn ffprobe_path(ffmpeg_path_bin: Option<String>) -> String {
    if let Some(bin_path) = ffmpeg_path_bin {
        format!("{}/ffprobe", bin_path)
    } else {
        "ffprobe".to_string()
    }
}

fn ffmpeg_path(ffmpeg_path_bin: Option<String>) -> String {
    if let Some(bin_path) = ffmpeg_path_bin {
        format!("{}/ffmpeg", bin_path)
    } else {
        "ffmpeg".to_string()
    }
}

#[derive(Debug, Clone)]
struct FileInfo {
    path: String,
    size: u64,
}

impl FileInfo {
    fn format_size(&self) -> String {
        const KB: u64 = 1024;
        const MB: u64 = KB * 1024;
        const GB: u64 = MB * 1024;

        if self.size >= GB {
            format!("{:.2} GB", self.size as f64 / GB as f64)
        } else if self.size >= MB {
            format!("{:.2} MB", self.size as f64 / MB as f64)
        } else if self.size >= KB {
            format!("{:.2} KB", self.size as f64 / KB as f64)
        } else {
            format!("{} B", self.size)
        }
    }
}

const CODEC_TO_IGNORE: &[&str] = &["mjpeg", "png", "gif"];

#[derive(Deserialize)]
struct ProbedStreams {
    streams: Vec<ProbedStream>,
    #[serde(default)]
    chapters: Vec<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct ProbedStream {
    index: usize,
    codec_name: Option<String>,
    codec_type: Option<String>,
    codec_tag_string: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

async fn probe_stream_codecs(
    ffmpeg_path_bin: Option<String>,
    file_path: &str,
    stream_type: Option<&str>,
) -> Result<ProbedStreams> {
    let mut cmd = Command::new(ffprobe_path(ffmpeg_path_bin));
    cmd.arg("-v").arg("error");
    if let Some(stream_type) = stream_type {
        cmd.arg("-select_streams").arg(stream_type);
    }
    let output = cmd
        .arg("-show_entries")
        .arg(if stream_type.is_some() {
            "stream=index,codec_name:stream_tags=title,name,handler_name"
        } else {
            "stream=index,codec_name,codec_type,codec_tag_string:chapter=id"
        })
        .arg("-of")
        .arg("json")
        .arg(file_path)
        .output()
        .await
        .context("failed to execute ffprobe")?;

    if !output.status.success() {
        anyhow::bail!("ffprobe failed with code: {:?}", output.status.code());
    }
    serde_json::from_slice(&output.stdout).context("failed to parse ffprobe output")
}

impl ProbedStream {
    fn is_ignored(&self) -> bool {
        self.codec_name
            .as_deref()
            .is_some_and(|codec| CODEC_TO_IGNORE.contains(&codec))
    }

    fn needs_encoding(&self, target: &TargetCodec) -> bool {
        !self.is_ignored() && self.codec_name.as_deref() != Some(target.name)
    }

    fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn rename_label(&self, label: &str, target: &TargetCodec) -> Option<String> {
        rename_codec_labels(label, target, self.codec_name.as_deref().into_iter())
    }

    fn add_label_metadata(&self, cmd: &mut Command, selector: &str, target: &TargetCodec) {
        let option = format!("-metadata:s:{selector}");
        let title = self.tag("title");
        let name = self.tag("name");
        let handler = self
            .tag("handler_name")
            .and_then(|label| self.rename_label(label, target));

        if let Some(label) = title {
            if let Some(renamed) = self.rename_label(label, target) {
                cmd.arg(&option).arg(format!("title={renamed}"));
            }
        } else if let Some(label) = name {
            let renamed = self.rename_label(label, target);
            cmd.arg(&option)
                .arg(format!("title={}", renamed.as_deref().unwrap_or(label)));
        } else if let Some(label) = &handler {
            cmd.arg(&option).arg(format!("title={label}"));
        }

        if let Some(label) = name.and_then(|label| self.rename_label(label, target)) {
            cmd.arg(&option).arg(format!("name={label}"));
        }
        if let Some(label) = handler {
            cmd.arg(&option).arg(format!("handler_name={label}"));
        }
    }
}

struct MediaTracks {
    video: Vec<ProbedStream>,
    audio: Vec<ProbedStream>,
}

impl MediaTracks {
    async fn probe(ffmpeg_path_bin: Option<String>, path: &str) -> Result<Self> {
        let video = probe_stream_codecs(ffmpeg_path_bin.clone(), path, Some("V"))
            .await?
            .streams;
        let audio = probe_stream_codecs(ffmpeg_path_bin, path, Some("a"))
            .await?
            .streams;
        Ok(Self { video, audio })
    }

    fn groups(&self) -> [(&[ProbedStream], &TargetCodec); 2] {
        [(&self.video, &VIDEO_CODEC), (&self.audio, &AUDIO_CODEC)]
    }

    fn needs_encoding(&self) -> bool {
        self.groups()
            .into_iter()
            .any(|(tracks, target)| tracks.iter().any(|track| track.needs_encoding(target)))
    }

    fn has_stale_track_labels(&self) -> bool {
        self.groups().into_iter().any(|(tracks, target)| {
            tracks.iter().any(|track| {
                track.codec_name.as_deref() == Some(target.name)
                    && track
                        .tags
                        .values()
                        .any(|label| track.rename_label(label, target).is_some())
            })
        })
    }

    fn output_path(&self, path: &Path) -> PathBuf {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let mut renamed = stem.to_owned();
        for (tracks, target) in self.groups() {
            let tracks = tracks.iter().filter(|track| !track.is_ignored());
            if tracks.clone().next().is_some() {
                let codecs = tracks.filter_map(|track| track.codec_name.as_deref());
                if let Some(name) = rename_codec_labels(&renamed, target, codecs) {
                    renamed = name;
                }
            }
        }

        path.with_file_name(format!("{renamed}.mkv"))
    }
}

struct MatroskaOptions {
    mov_text_subtitles: Vec<usize>,
    chapter_tracks: Vec<usize>,
}

impl MatroskaOptions {
    async fn probe(ffmpeg_path_bin: Option<String>, path: &str) -> Result<Self> {
        let input = probe_stream_codecs(ffmpeg_path_bin, path, None).await?;
        let mov_text_subtitles = input
            .streams
            .iter()
            .filter(|stream| stream.codec_type.as_deref() == Some("subtitle"))
            .enumerate()
            .filter_map(|(index, stream)| {
                (stream.codec_name.as_deref() == Some("mov_text")).then_some(index)
            })
            .collect();
        // FFmpeg exposes MOV chapter tracks as text data after decoding their chapter markers.
        let chapter_tracks = input
            .streams
            .iter()
            .filter(|stream| {
                !input.chapters.is_empty()
                    && stream.codec_type.as_deref() == Some("data")
                    && stream.codec_name.as_deref() == Some("bin_data")
                    && stream.codec_tag_string.as_deref() == Some("text")
            })
            .map(|stream| stream.index)
            .collect();
        Ok(Self {
            mov_text_subtitles,
            chapter_tracks,
        })
    }

    fn add_subtitle_encoders(&self, cmd: &mut Command) {
        for index in &self.mov_text_subtitles {
            cmd.arg(format!("-c:s:{index}")).arg("ass");
        }
    }

    fn exclude_chapter_tracks(&self, cmd: &mut Command, input: usize) {
        for index in &self.chapter_tracks {
            cmd.arg("-map").arg(format!("-{input}:{index}"));
        }
    }
}

async fn has_ffmpeg_async(ffmpeg_path_bin: Option<String>) -> bool {
    Command::new(ffmpeg_path(ffmpeg_path_bin.clone()))
        .arg("-version")
        .output()
        .await
        .is_ok()
        && Command::new(ffprobe_path(ffmpeg_path_bin))
            .arg("-version")
            .output()
            .await
            .is_ok()
}

fn has_ffmpeg(ffmpeg_path_bin: Option<String>) -> bool {
    futures::executor::block_on(has_ffmpeg_async(ffmpeg_path_bin))
}

fn download_ffmpeg() -> Result<()> {
    if std::path::Path::new("ffmpeg-bin").exists() {
        if has_ffmpeg(Some("ffmpeg-bin".to_string())) {
            println!("ffmpeg-bin already contains ffmpeg and ffprobe. Skipping download.");
            return Ok(());
        } else {
            println!("ffmpeg-bin exists but does not contain ffmpeg and ffprobe. Removing...");
            std::fs::remove_dir_all("ffmpeg-bin")?;
        }
    }
    match std::env::consts::OS {
        "windows" => {
            let file = downloader::Download::new(
                "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip",
            ).file_name(Path::new("ffmpeg-bin.zip"));
            let mut dl = downloader::downloader::Builder::default()
                .download_folder(Path::new("."))
                .build()?;
            let response = dl.download(&[file])?;

            let mut succeed = true;
            response.iter().for_each(|v| match v {
                Ok(v) => println!("Downloaded: {:?}", v),
                Err(e) => {
                    println!("Error: {:?}", e);
                    succeed = false;
                }
            });

            if succeed {
                println!("FFmpeg downloaded successfully.");
                let zip_file = std::fs::File::open("ffmpeg-bin.zip")?;
                let mut archive = zip::ZipArchive::new(zip_file)?;
                archive.extract("ffmpeg-files")?;
                std::fs::rename(
                    "ffmpeg-files/ffmpeg-master-latest-win64-gpl/bin",
                    "ffmpeg-bin",
                )?;
                std::fs::remove_file("ffmpeg-bin.zip")?;
                std::fs::remove_dir_all("ffmpeg-files")?;
                println!("FFmpeg extracted successfully.");
            } else {
                anyhow::bail!("Failed to download FFmpeg.");
            }
        }
        "macos" => {
            let ffmpeg_file = downloader::Download::new("https://evermeet.cx/ffmpeg/get/zip")
                .file_name(Path::new("ffmpeg-bin.zip"));
            let ffprobe_file =
                downloader::Download::new("https://evermeet.cx/ffmpeg/get/ffprobe/zip")
                    .file_name(Path::new("ffprobe-bin.zip"));
            let mut dl = downloader::downloader::Builder::default()
                .download_folder(Path::new("."))
                .build()?;
            let response = dl.download(&[ffmpeg_file, ffprobe_file])?;

            let mut succeed = true;
            response.iter().for_each(|v| match v {
                Ok(v) => println!("Downloaded: {:?}", v),
                Err(e) => {
                    println!("Error: {:?}", e);
                    succeed = false;
                }
            });
            if succeed {
                println!("FFmpeg and FFprobe downloaded successfully.");
                let ffmpeg_zip = std::fs::File::open("ffmpeg-bin.zip")?;
                let mut ffmpeg_archive = zip::ZipArchive::new(ffmpeg_zip)?;
                ffmpeg_archive.extract("ffmpeg-bin")?;
                std::fs::remove_file("ffmpeg-bin.zip")?;

                let ffprobe_zip = std::fs::File::open("ffprobe-bin.zip")?;
                let mut ffprobe_archive = zip::ZipArchive::new(ffprobe_zip)?;
                ffprobe_archive.extract("ffmpeg-bin")?;
                std::fs::remove_file("ffprobe-bin.zip")?;

                println!("FFmpeg and FFprobe extracted successfully.");
            } else {
                anyhow::bail!("Failed to download FFmpeg or FFprobe.");
            }
        }
        "linux" => {
            let file = downloader::Download::new(
                "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-linux64-gpl.tar.xz",
            ).file_name(Path::new("ffmpeg-bin.tar.xz"));
            let mut dl = downloader::downloader::Builder::default()
                .download_folder(Path::new("."))
                .build()?;
            let response = dl.download(&[file])?;

            let mut succeed = true;

            response.iter().for_each(|v| match v {
                Ok(v) => println!("Downloaded: {:?}", v),
                Err(e) => {
                    println!("Error: {:?}", e);
                    succeed = false;
                }
            });

            if succeed {
                println!("FFmpeg downloaded successfully.");
                let tar_xz = xz2::read::XzDecoder::new(std::fs::File::open("ffmpeg-bin.tar.xz")?);
                let mut archive = tar::Archive::new(tar_xz);
                archive.unpack("ffmpeg-files")?;
                std::fs::rename(
                    "ffmpeg-files/ffmpeg-master-latest-linux64-gpl/bin",
                    "ffmpeg-bin",
                )?;
                std::fs::remove_file("ffmpeg-bin.tar.xz")?;
                std::fs::remove_dir_all("ffmpeg-files")?;
                println!("FFmpeg extracted successfully.");
            } else {
                anyhow::bail!("Failed to download FFmpeg.");
            }
        }
        _ => {
            anyhow::bail!("Unsupported operating system for automatic FFmpeg download.");
        }
    }
    Ok(())
}

fn get_video_files_to_process(
    ffmpeg_path_bin: Option<String>,
    folders: Vec<String>,
) -> impl futures::stream::Stream<Item = FileInfo> {
    stream! {
        if !has_ffmpeg_async(ffmpeg_path_bin.clone()).await {
            return;
        }

        for folder in folders {
            for path in WalkDir::new(folder)
                .into_iter()
                .filter_map(|e| e.ok())
                .map(|entry| entry.into_path())
                .filter(|path| {
                    path.is_file()
                        && ["mkv", "mp4", "webm"]
                            .contains(&path.extension().and_then(|s| s.to_str()).unwrap_or(""))
                })
            {
                let input_path = path.to_str().unwrap();
                let tracks = MediaTracks::probe(ffmpeg_path_bin.clone(), input_path)
                    .await
                    .unwrap_or_else(|_| panic!("error get track info of {input_path}"));
                if tracks.needs_encoding()
                    || tracks.has_stale_track_labels()
                    || tracks.output_path(&path) != path
                {
                    let metadata = std::fs::metadata(&path).unwrap();
                    yield FileInfo {
                        path: input_path.to_string(),
                        size: metadata.len(),
                    };
                }
            }
        }
        return;
    }
}

/// Copy video and audio streams, it fix some corrupted/weird files
async fn copy_video(
    ffmpeg_path_bin: Option<String>,
    input_path: &Path,
    original_path: &str,
    output_path: &Path,
    options: &MatroskaOptions,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_path(ffmpeg_path_bin));

    cmd.arg("-y")
        .arg("-i")
        .arg(input_path)
        .arg("-i")
        .arg(original_path)
        .arg("-c")
        .arg("copy")
        .arg("-map")
        .arg("0")
        .arg("-map")
        .arg("1:v?")
        .arg("-map")
        .arg("-1:V")
        .arg("-map")
        .arg("1:t?")
        .arg("-map")
        .arg("1:d?");
    options.exclude_chapter_tracks(&mut cmd, 1);
    cmd.arg("-f").arg("matroska").arg(output_path);
    let status = cmd.status().await.context("error executing ffmpeg")?;

    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("FFmpeg failed with code: {:?}", status.code());
    }
}

async fn compress_video(
    ffmpeg_path_bin: Option<String>,
    input_path: &str,
    output_path: &Path,
    tracks: &MediaTracks,
    options: &MatroskaOptions,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_path(ffmpeg_path_bin));

    cmd.arg("-y")
        .arg("-i")
        .arg(input_path)
        .arg("-c:s")
        .arg("copy");
    options.add_subtitle_encoders(&mut cmd);

    // The output keeps the FFprobe order within each stream type.
    for (index, stream) in tracks.video.iter().enumerate() {
        cmd.arg(format!("-c:v:{index}"));
        if stream.needs_encoding(&VIDEO_CODEC) {
            cmd.arg("libsvtav1")
                .arg(format!("-crf:v:{index}"))
                .arg("35")
                .arg(format!("-preset:v:{index}"))
                .arg("6");
        } else {
            cmd.arg("copy");
        }
        if !stream.is_ignored() {
            stream.add_label_metadata(&mut cmd, &format!("v:{index}"), &VIDEO_CODEC);
        }
    }
    for (index, stream) in tracks.audio.iter().enumerate() {
        let encoder = if stream.codec_name.as_deref() == Some(AUDIO_CODEC.name) {
            "copy"
        } else {
            "libopus"
        };
        cmd.arg(format!("-c:a:{index}")).arg(encoder);
        stream.add_label_metadata(&mut cmd, &format!("a:{index}"), &AUDIO_CODEC);
    }

    cmd.arg("-map")
        .arg("0")
        .arg("-map")
        .arg("-v")
        .arg("-map")
        .arg("0:V?")
        .arg("-map")
        .arg("-t")
        .arg("-map")
        .arg("-d")
        .arg("-f")
        .arg("matroska")
        .arg(output_path);
    let status = cmd.status().await.context("error executing ffmpeg")?;

    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("FFmpeg failed with code: {:?}", status.code());
    }
}

async fn remux_video_to_mkv(
    ffmpeg_path_bin: Option<String>,
    input_path: &str,
    output_path: &Path,
    tracks: &MediaTracks,
    options: &MatroskaOptions,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_path(ffmpeg_path_bin));
    cmd.arg("-y")
        .arg("-i")
        .arg(input_path)
        .arg("-map")
        .arg("0")
        .arg("-c")
        .arg("copy");
    options.exclude_chapter_tracks(&mut cmd, 0);
    options.add_subtitle_encoders(&mut cmd);
    for (streams, target) in tracks.groups() {
        for stream in streams {
            if stream.codec_name.as_deref() == Some(target.name) {
                let removed = options
                    .chapter_tracks
                    .iter()
                    .filter(|&&index| index < stream.index)
                    .count();
                stream.add_label_metadata(&mut cmd, &(stream.index - removed).to_string(), target);
            }
        }
    }

    let status = cmd
        .arg("-f")
        .arg("matroska")
        .arg(output_path)
        .status()
        .await
        .context("error executing ffmpeg")?;
    anyhow::ensure!(
        status.success(),
        "FFmpeg failed with code: {:?}",
        status.code()
    );
    Ok(())
}

fn temporary_output(path: &Path) -> Result<tempfile::TempPath> {
    let directory = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(tempfile::Builder::new()
        .prefix(".compress-video-")
        .suffix(".tmp")
        .tempfile_in(directory)
        .with_context(|| {
            format!(
                "failed to create a temporary file in {}",
                directory.display()
            )
        })?
        .into_temp_path())
}

fn rename_video_file(path: &Path, output_path: &Path) -> Result<()> {
    match std::fs::hard_link(path, output_path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            anyhow::bail!("output file already exists: {}", output_path.display());
        }
        Err(_) => {
            // Filesystems without hard links can still publish a complete copy without overwriting.
            let temporary = temporary_output(output_path)?;
            std::fs::copy(path, &temporary).context("failed to copy file for renaming")?;
            temporary
                .persist_noclobber(output_path)
                .with_context(|| format!("failed to create {}", output_path.display()))?;
        }
    }
    std::fs::remove_file(path).context("failed to remove the original file after renaming")?;
    Ok(())
}

async fn convert_video_file(ffmpeg_path_bin: Option<String>, file: FileInfo) -> Result<()> {
    let path = Path::new(&file.path);
    let tracks = MediaTracks::probe(ffmpeg_path_bin.clone(), &file.path).await?;
    let encode = tracks.needs_encoding();
    let output_path = tracks.output_path(path);
    let renamed = output_path != path;
    if renamed && output_path.symlink_metadata().is_ok() {
        anyhow::bail!("output file already exists: {}", output_path.display());
    }

    let already_mkv = path.extension().is_some_and(|ext| ext == "mkv");
    if already_mkv && !encode && !tracks.has_stale_track_labels() {
        if renamed {
            rename_video_file(path, &output_path)?;
        }
        return Ok(());
    }

    let options = MatroskaOptions::probe(ffmpeg_path_bin.clone(), &file.path).await?;
    let output = temporary_output(&output_path)?;
    if encode {
        let compressed = temporary_output(&output_path)?;
        compress_video(
            ffmpeg_path_bin.clone(),
            &file.path,
            &compressed,
            &tracks,
            &options,
        )
        .await?;
        copy_video(ffmpeg_path_bin, &compressed, &file.path, &output, &options).await?;
    } else {
        remux_video_to_mkv(ffmpeg_path_bin, &file.path, &output, &tracks, &options).await?;
    }

    std::fs::set_permissions(&output, path.metadata()?.permissions())?;
    if renamed {
        output
            .persist_noclobber(&output_path)
            .with_context(|| format!("failed to create {}", output_path.display()))?;
        std::fs::remove_file(path).context("failed to remove the original file")?;
    } else {
        output
            .persist(path)
            .with_context(|| format!("failed to replace {}", path.display()))?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
enum Message {
    Refresh,
    ShowConfirmationModal,
    HideModal,
    AddFile(FileInfo),
    ShowSettingsModal,
    ApplySettings,
    CancelSettings,
    AddFolder,
    ConvertModal(usize),
    RemoveFolder(usize),
    UpdateNewFolder(String),
    SetLimit(bool),
    UpdateNbConversions(usize),
    DownloadFFmpeg,
    ProgressionDownloadFFmpeg,
    UpdateFFmpegPath(String),
    ToggleTheme,
    ErrorFFmpeg(String),
    Noop,
}

#[derive(PartialEq)]
enum ModalState {
    None,
    Confirmation,
    Settings,
    Progression,
    FFMpegMissing,
    ProgressionDownloadFFmpeg,
    ErrorFFmpeg,
    FirstTime,
}

#[derive(Serialize, Deserialize, Debug)]
struct SettingField {
    folders: Vec<String>,
    ffmpeg_path: Option<String>,
    theme: Option<String>,
}

struct App {
    settings: SettingField,
    files_not_compressed: Vec<FileInfo>,
    modal_state: ModalState,
    new_folder_input: String,
    progression_value: usize,
    limit: bool,
    nb_conversions: usize,
    error_message: Option<String>,
}

impl Default for App {
    fn default() -> Self {
        let mut initial_modal_state = ModalState::None;
        if !std::path::Path::new("settings.json").exists() {
            let default_settings = SettingField {
                folders: vec![],
                ffmpeg_path: None,
                theme: None,
            };
            initial_modal_state = ModalState::FirstTime;
            let json_settings = serde_json::to_string_pretty(&default_settings)
                .context("Failed to serialize default settings")
                .unwrap();
            std::fs::write("settings.json", json_settings)
                .context("Failed to write default settings.json")
                .unwrap();
        }
        let json_settings = std::fs::read_to_string("settings.json")
            .context("Failed to read settings.json")
            .unwrap();
        let settings: SettingField = serde_json::from_str(&json_settings)
            .context("Failed to parse settings.json")
            .unwrap();

        let has_ffmpeg_bool = has_ffmpeg(settings.ffmpeg_path.clone());
        let files = Vec::new();

        if initial_modal_state != ModalState::FirstTime && !has_ffmpeg_bool {
            initial_modal_state = ModalState::FFMpegMissing;
        }

        Self {
            settings,
            files_not_compressed: files,
            modal_state: initial_modal_state,
            new_folder_input: String::new(),
            progression_value: 0,
            limit: false,
            nb_conversions: 0,
            error_message: None,
        }
    }
}

impl App {
    fn hide_modal(&mut self) {
        self.modal_state = ModalState::None;
    }

    fn theme(&self) -> iced::Theme {
        match self.settings.theme.as_deref() {
            Some("dark") => iced::Theme::Dark,
            Some("light") => iced::Theme::Light,
            _ => iced::Theme::default(),
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => {
                self.files_not_compressed.clear();
                Task::run(
                    // FileNotCompressedStream::new(
                    //     self.settings.ffmpeg_path.clone(),
                    //     self.settings.folders.clone(),
                    // ),
                    get_video_files_to_process(
                        self.settings.ffmpeg_path.clone(),
                        self.settings.folders.clone(),
                    ),
                    // get_video_files_uncompressed(
                    //     self.settings.ffmpeg_path.clone(),
                    //     self.settings.folders.clone(),
                    // ),
                    Message::AddFile,
                )
            }
            Message::ShowConfirmationModal => {
                self.modal_state = ModalState::Confirmation;
                Task::none()
            }
            Message::HideModal => {
                if matches!(self.modal_state, ModalState::FirstTime)
                    && !has_ffmpeg(self.settings.ffmpeg_path.clone())
                {
                    self.modal_state = ModalState::FFMpegMissing;
                    return Task::none();
                }
                self.hide_modal();
                Task::none()
            }
            Message::AddFile(file) => {
                self.files_not_compressed.push(file);
                Task::none()
            }
            Message::ShowSettingsModal => {
                self.modal_state = ModalState::Settings;
                self.new_folder_input.clear();
                Task::none()
            }
            Message::AddFolder => {
                if !self.new_folder_input.trim().is_empty() {
                    self.settings.folders.push(self.new_folder_input.clone());
                    self.new_folder_input.clear();
                }
                Task::none()
            }
            Message::RemoveFolder(index) => {
                if index < self.settings.folders.len() {
                    self.settings.folders.remove(index);
                }
                Task::none()
            }
            Message::UpdateNewFolder(value) => {
                self.new_folder_input = value;
                Task::none()
            }
            Message::UpdateFFmpegPath(value) => {
                if value.trim().is_empty() {
                    self.settings.ffmpeg_path = None;
                } else {
                    self.settings.ffmpeg_path = Some(value);
                }
                Task::none()
            }
            Message::ApplySettings => {
                let json_settings = serde_json::to_string_pretty(&self.settings)
                    .context("Failed to serialize settings")
                    .unwrap();
                std::fs::write("settings.json", json_settings)
                    .context("Failed to write settings.json")
                    .unwrap();
                self.hide_modal();
                if !has_ffmpeg(self.settings.ffmpeg_path.clone()) {
                    self.modal_state = ModalState::FFMpegMissing;
                }
                Task::done(Message::Refresh)
            }
            Message::CancelSettings => {
                let json_settings = std::fs::read_to_string("settings.json")
                    .context("Failed to read settings.json")
                    .unwrap();
                let settings: SettingField = serde_json::from_str(&json_settings)
                    .context("Failed to parse settings.json")
                    .unwrap();
                self.settings = settings;
                self.hide_modal();
                Task::none()
            }
            Message::ConvertModal(index) => {
                self.modal_state = ModalState::Progression;
                self.progression_value = index;
                if index
                    >= if !self.limit {
                        self.files_not_compressed.len()
                    } else {
                        self.nb_conversions
                    }
                {
                    self.hide_modal();
                    return Task::done(Message::Refresh);
                }
                let file = self.files_not_compressed.get(index).unwrap().clone();
                let ffmpeg_path_clone = self.settings.ffmpeg_path.clone();
                let next_index = index + 1;
                Task::perform(
                    async move { convert_video_file(ffmpeg_path_clone, file).await },
                    move |result| match result {
                        Ok(_) => Message::ConvertModal(next_index),
                        Err(e) => {
                            println!("Error during conversion: {:?}", e);
                            Message::ErrorFFmpeg(format!(
                                "Error during conversion of file: {:?}",
                                e
                            ))
                        }
                    },
                )
            }
            Message::SetLimit(value) => {
                self.limit = value;
                Task::none()
            }
            Message::UpdateNbConversions(value) => {
                self.nb_conversions = value;
                Task::none()
            }
            Message::ProgressionDownloadFFmpeg => match download_ffmpeg() {
                Ok(_) => {
                    self.settings.ffmpeg_path = Some("ffmpeg-bin".to_string());
                    let json_settings = serde_json::to_string_pretty(&self.settings)
                        .context("Failed to serialize settings")
                        .unwrap();
                    std::fs::write("settings.json", json_settings)
                        .context("Failed to write settings.json")
                        .unwrap();
                    self.hide_modal();
                    Task::done(Message::Refresh)
                }
                Err(e) => {
                    println!("Failed to download FFmpeg: {:?}", e);
                    Task::done(Message::ErrorFFmpeg(format!(
                        "Failed to download FFmpeg: {:?}",
                        e
                    )))
                }
            },
            Message::DownloadFFmpeg => {
                self.modal_state = ModalState::ProgressionDownloadFFmpeg;
                Task::done(Message::ProgressionDownloadFFmpeg)
            }
            Message::ToggleTheme => {
                self.settings.theme = if self.settings.theme == Some("dark".to_string()) {
                    Some("light".to_string())
                } else {
                    Some("dark".to_string())
                };
                Task::none()
            }
            Message::ErrorFFmpeg(msg) => {
                self.error_message = Some(msg);
                self.modal_state = ModalState::ErrorFFmpeg;
                Task::none()
            }
            Message::Noop => Task::none(),
        }
    }

    fn generate_table_header() -> Element<'static, Message> {
        let header = container(
            row![
                text("Name of the file").width(iced::Length::FillPortion(3)),
                text("Size").width(iced::Length::FillPortion(1)),
            ]
            .padding(5)
            .spacing(10),
        )
        .padding(5)
        .style(|_theme| container::Style {
            background: Some(Color::from_rgb(0.2, 0.3, 0.5).into()),
            text_color: Some(Color::WHITE),
            ..container::Style::default()
        });
        header.into()
    }

    fn generate_table_row(&self) -> Element<'_, Message> {
        let mut col_elem = column![].spacing(2);
        for (index, file) in self.files_not_compressed.iter().enumerate() {
            let row_item = container(
                row![
                    text(&file.path).width(iced::Length::FillPortion(3)),
                    text(file.format_size()).width(iced::Length::FillPortion(1)),
                ]
                .padding(5)
                .spacing(10),
            )
            .padding(5)
            .style(move |theme| container::Style {
                background: Some(if theme == &iced::Theme::Dark {
                    if index % 2 == 0 {
                        Color::from_rgb(0.15, 0.15, 0.15).into()
                    } else {
                        Color::from_rgb(0.2, 0.2, 0.2).into()
                    }
                } else {
                    if index % 2 == 0 {
                        Color::from_rgb(0.95, 0.95, 0.95).into()
                    } else {
                        Color::from_rgb(0.85, 0.9, 0.95).into()
                    }
                }),
                ..container::Style::default()
            });

            col_elem = col_elem.push(row_item);
        }
        col_elem.into()
    }

    fn generate_settings_modal(&self) -> Element<'_, Message> {
        let mut folders_column = column![].spacing(5);

        let folders = self.settings.folders.clone();
        for (index, folder) in folders.iter().enumerate() {
            let folder_text = folder.clone();
            let folder_row = container(
                row![
                    text(folder_text).width(iced::Length::Fill),
                    button("Remove").on_press(Message::RemoveFolder(index))
                ]
                .spacing(10)
                .padding(5),
            )
            .padding(5)
            .style(|theme| container::Style {
                background: Some(if theme == &iced::Theme::Dark {
                    Color::from_rgb(0.2, 0.2, 0.2).into()
                } else {
                    Color::from_rgb(0.9, 0.9, 0.9).into()
                }),
                ..container::Style::default()
            });

            folders_column = folders_column.push(folder_row);
        }

        let settings_content = container(
            column![
                text("Settings - Folders to scan").size(20),
                vertical_space().height(10),
                scrollable(folders_column).height(200),
                vertical_space().height(10),
                row![
                    text_input("New folder...", &self.new_folder_input)
                        .on_input(Message::UpdateNewFolder)
                        .width(iced::Length::Fill),
                    button("Add").on_press(Message::AddFolder)
                ]
                .spacing(10),
                vertical_space().height(10),
                text("FFmpeg Path").size(16),
                text_input(
                    "FFmpeg Path...",
                    self.settings.ffmpeg_path.as_deref().unwrap_or("")
                )
                .on_input(Message::UpdateFFmpegPath)
                .width(iced::Length::Fill),
                vertical_space().height(10),
                row![
                    text("Theme:"),
                    button(if self.settings.theme == Some("dark".to_string()) {
                        "Dark"
                    } else {
                        "Light"
                    })
                    .on_press(Message::ToggleTheme)
                ]
                .spacing(10),
                row![
                    button("Apply").on_press(Message::ApplySettings),
                    button("Close")
                        .on_press(Message::CancelSettings)
                        .style(|theme, status| button::Style {
                            background: Some(if theme == &iced::Theme::Dark {
                                if status == button::Status::Pressed {
                                    Color::from_rgb(0.2, 0.2, 0.2).into()
                                } else if status == button::Status::Hovered {
                                    Color::from_rgb(0.3, 0.3, 0.3).into()
                                } else {
                                    Color::from_rgb(0.25, 0.25, 0.25).into()
                                }
                            } else {
                                if status == button::Status::Pressed {
                                    Color::from_rgb(0.8, 0.8, 0.8).into()
                                } else if status == button::Status::Hovered {
                                    Color::from_rgb(0.95, 0.95, 0.95).into()
                                } else {
                                    Color::from_rgb(0.9, 0.9, 0.9).into()
                                }
                            }),
                            ..button::Style::default()
                        })
                ]
            ]
            .spacing(10)
            .padding(20),
        )
        .width(600)
        .style(container::rounded_box);

        settings_content.into()
    }

    fn generate_confirmation_modal(end_event: Message) -> Element<'static, Message> {
        let content = container(
            column![
                text("Proceed? This can rename or replace the original files."),
                row![
                    button(text("OK")).on_press(end_event),
                    button(text("Cancel"))
                        .style(|theme, status| button::Style {
                            background: Some(if theme == &iced::Theme::Dark {
                                if status == button::Status::Pressed {
                                    Color::from_rgb(0.2, 0.2, 0.2).into()
                                } else if status == button::Status::Hovered {
                                    Color::from_rgb(0.3, 0.3, 0.3).into()
                                } else {
                                    Color::from_rgb(0.25, 0.25, 0.25).into()
                                }
                            } else {
                                if status == button::Status::Pressed {
                                    Color::from_rgb(0.8, 0.8, 0.8).into()
                                } else if status == button::Status::Hovered {
                                    Color::from_rgb(0.95, 0.95, 0.95).into()
                                } else {
                                    Color::from_rgb(0.9, 0.9, 0.9).into()
                                }
                            }),
                            ..button::Style::default()
                        })
                        .on_press(Message::HideModal)
                ]
                .spacing(10)
            ]
            .padding(10),
        )
        .style(container::rounded_box);

        content.into()
    }

    fn generate_progression_modal(&self) -> Element<'_, Message> {
        let content = container(
            column![text(format!(
                "Proceed to : {} ({}/{})",
                self.files_not_compressed
                    .get(self.progression_value)
                    .map(|f| f.path.as_str())
                    .unwrap_or("Completed"),
                self.progression_value,
                if !self.limit {
                    self.files_not_compressed.len()
                } else {
                    self.nb_conversions
                }
            )),]
            .padding(10),
        )
        .style(container::rounded_box);

        content.into()
    }

    fn generate_progression_ffmpeg_download_modal(&self) -> Element<'static, Message> {
        let content = container(column![text("Downloading FFmpeg and FFprobe..."),].padding(10))
            .style(container::rounded_box);

        content.into()
    }

    fn generate_error_ffmpeg_modal(&self) -> Element<'static, Message> {
        if let Some(error_message) = &self.error_message {
            let content = container(
                column![
                    text("An error occurred while processing the file."),
                    text(error_message.clone()),
                    button("Close").on_press(Message::HideModal)
                ]
                .padding(10),
            )
            .style(container::rounded_box);

            content.into()
        } else {
            let content = container(
                column![
                    text("An error occurred while downloading FFmpeg and FFprobe."),
                    text("Please try to download it manually and set the path in the settings."),
                    button("Close").on_press(Message::HideModal)
                ]
                .padding(10),
            )
            .style(container::rounded_box);

            content.into()
        }
    }

    fn generate_ffmpeg_missing_modal() -> Element<'static, Message> {
        let content = container(
            column![
                text("FFmpeg or FFprobe is missing from your system."),
                text("Please install it to use this application or set the path in the settings or download it."),
                button("Download FFmpeg in ffmpeg-bin").on_press(Message::DownloadFFmpeg),
                button("Close").on_press(Message::HideModal)
            ]
            .padding(10),
        )
        .style(container::rounded_box);

        content.into()
    }

    fn generate_first_time_modal() -> Element<'static, Message> {
        let content = container(
            column![
                text("Welcome to Video Compressor!").size(24),
                vertical_space().height(10),
                text("Usage Notes").size(20),
                text("• Processed files are saved as MKV."),
                text("• It should conserve most of the quality."),
                text("• It will also keep subtitles and other audio tracks and chapters."),
                vertical_space().height(10),
                text("How It Works").size(20),
                text("1. The application scans specified folders set in settings recursively for .mkv, .mp4, and .webm files"),
                text("2. It checks if videos already have AV1 video and Opus audio codecs"),
                text("3. Files that need MKV output, encoding, or updated codec labels are listed"),
                text("4. During conversion:"),
                text("   • A temporary file is created during compression"),
                text("   • The file is then copied to ensure integrity"),
                text("   • Filename and track codec labels are updated to match"),
                vertical_space().height(10),
                button("Got it!").on_press(Message::HideModal)
            ]
            .spacing(5)
            .padding(20),
        )
        .width(700)
        .style(container::rounded_box);

        content.into()
    }

    fn view(&self) -> Element<'_, Message> {
        let content = column![
            {
                let mut row_ = row![
                    button("Refresh").on_press(Message::Refresh),
                    button("Settings").on_press(Message::ShowSettingsModal),
                    text(format!(
                        "Files to process: {}",
                        self.files_not_compressed.len()
                    )),
                    checkbox("Limit conversions", self.limit).on_toggle(Message::SetLimit),
                ]
                .spacing(10);
                if self.limit {
                    row_ = row_.push(
                        number_input(
                            &self.nb_conversions,
                            0..=self.files_not_compressed.len(),
                            Message::UpdateNbConversions,
                        )
                        .width(iced::Length::Fill),
                    );
                }
                row_
            },
            App::generate_table_header(),
            scrollable(self.generate_table_row()).height(400),
            button("Convert").on_press(Message::ShowConfirmationModal),
            vertical_space(),
        ]
        .padding(10)
        .spacing(10);

        match self.modal_state {
            ModalState::None => content.into(),
            ModalState::Confirmation => modal(
                content,
                App::generate_confirmation_modal(Message::ConvertModal(0)),
                Message::HideModal,
            ),
            ModalState::Settings => {
                modal(content, self.generate_settings_modal(), Message::HideModal)
            }
            ModalState::Progression => {
                modal(content, self.generate_progression_modal(), Message::Noop)
            }
            ModalState::FFMpegMissing => modal(
                content,
                App::generate_ffmpeg_missing_modal(),
                Message::HideModal,
            ),
            ModalState::ProgressionDownloadFFmpeg => modal(
                content,
                self.generate_progression_ffmpeg_download_modal(),
                Message::Noop,
            ),
            ModalState::ErrorFFmpeg => modal(
                content,
                self.generate_error_ffmpeg_modal(),
                Message::HideModal,
            ),
            ModalState::FirstTime => {
                modal(content, App::generate_first_time_modal(), Message::Noop)
            }
        }
    }
}

fn main() -> Result<()> {
    Ok(
        iced::application("Video Compressor", App::update, App::view)
            .theme(App::theme)
            .window(iced::window::Settings {
                size: Size {
                    width: 800.0,
                    height: 600.0,
                },
                resizable: false,
                ..iced::window::Settings::default()
            })
            .run_with(|| (App::default(), Task::done(Message::Refresh)))?,
    )
}

fn modal<'a, Message>(
    base: impl Into<Element<'a, Message>>,
    content: impl Into<Element<'a, Message>>,
    on_blur: Message,
) -> Element<'a, Message>
where
    Message: Clone + 'a,
{
    stack![
        base.into(),
        opaque(
            mouse_area(center(opaque(content)).style(|_theme| {
                container::Style {
                    background: Some(
                        Color {
                            a: 0.8,
                            ..Color::BLACK
                        }
                        .into(),
                    ),
                    ..container::Style::default()
                }
            }))
            .on_press(on_blur)
        )
    ]
    .into()
}
