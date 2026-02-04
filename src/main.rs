use std::path::Path;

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

const TMP_VIDEO_FILENAME: &str = "tmp_compressed_video.mkv";
const TMP_VIDEO_FILENAME_ALL: &str = "tmp_compressed_video_all.mkv";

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

async fn has_correct_codec(
    ffmpeg_path_bin: Option<String>,
    file_path: &str,
    expected_codec: &str,
    stream_type: &str,
) -> Result<bool> {
    let status = Command::new(ffprobe_path(ffmpeg_path_bin))
        .arg("-v")
        .arg("error")
        .arg("-select_streams")
        .arg(stream_type)
        .arg("-show_entries")
        .arg("stream=codec_name")
        .arg("-of")
        .arg("default=noprint_wrappers=1:nokey=1")
        .arg(file_path)
        .output()
        .await
        .context("failed to execute ffprobe")?;

    if !status.status.success() {
        anyhow::bail!("ffprobe failed with code: {:?}", status.status.code());
    }
    let output = String::from_utf8_lossy(&status.stdout);
    let list_codecs = output
        .split("\n")
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    Ok(list_codecs
        .iter()
        .filter(|c| !CODEC_TO_IGNORE.contains(c))
        .all(|c| c == &expected_codec))
}

async fn has_correct_video_codec(
    ffmpeg_path_bin: Option<String>,
    file_path: &str,
    expected_codec: &str,
) -> Result<bool> {
    has_correct_codec(ffmpeg_path_bin, file_path, expected_codec, "v").await
}

async fn has_correct_audio_codec(
    ffmpeg_path_bin: Option<String>,
    file_path: &str,
    expected_codec: &str,
) -> Result<bool> {
    has_correct_codec(ffmpeg_path_bin, file_path, expected_codec, "a").await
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

fn get_video_files_uncompressed_stream(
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
                let has_video = has_correct_video_codec(ffmpeg_path_bin.clone(), input_path, "av1")
                    .await
                    .unwrap_or_else(|_| panic!("error get video info of {input_path}"));
                let has_audio = has_correct_audio_codec(ffmpeg_path_bin.clone(), input_path, "opus")
                    .await
                    .unwrap_or_else(|_| panic!("error get audio info of {input_path}"));
                if has_video && has_audio {
                    continue;
                } else {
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
    input_path: &str,
    original_path: &str,
    output_path: &str,
    force: bool,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_path(ffmpeg_path_bin.clone()));

    if force {
        cmd.arg("-y");
    }

    cmd.arg("-i")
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
        .arg("1:d?")
        .arg(output_path);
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
    output_path: &str,
    force: bool,
) -> Result<()> {
    let mut cmd = Command::new(ffmpeg_path(ffmpeg_path_bin.clone()));

    if force {
        cmd.arg("-y");
    }

    cmd.arg("-i")
        .arg(input_path)
        .arg("-c:v")
        .arg("libsvtav1")
        .arg("-crf")
        .arg("35")
        .arg("-preset")
        .arg("6")
        .arg("-c:a")
        .arg("opus")
        .arg("-strict")
        .arg("-2")
        .arg("-c:s")
        .arg("copy")
        .arg("-map")
        .arg("0")
        .arg("-map")
        .arg("-v")
        .arg("-map")
        .arg("V")
        .arg("-map")
        .arg("-t")
        .arg("-map")
        .arg("-d")
        .arg(output_path);
    let status = cmd.status().await.context("error executing ffmpeg")?;

    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("FFmpeg failed with code: {:?}", status.code());
    }
}

async fn convert_video_file(ffmpeg_path_bin: Option<String>, file: FileInfo) -> Result<()> {
    let mut output_path = file.path.clone();
    let path = std::path::Path::new(&file.path);
    let mut new_file = false;
    if ["mp4", "webm"].contains(&path.extension().and_then(|s| s.to_str()).unwrap_or("")) {
        output_path = format!("{}.mkv", file.path);
        new_file = true;
    }
    compress_video(
        ffmpeg_path_bin.clone(),
        &file.path,
        TMP_VIDEO_FILENAME,
        true,
    )
    .await?;
    copy_video(
        ffmpeg_path_bin.clone(),
        TMP_VIDEO_FILENAME,
        &file.path,
        TMP_VIDEO_FILENAME_ALL,
        true,
    )
    .await?;
    std::fs::copy(TMP_VIDEO_FILENAME_ALL, &output_path)
        .context("Failed to copy temporary file to output path")?;
    std::fs::remove_file(TMP_VIDEO_FILENAME).context("Failed to remove temporary file")?;
    std::fs::remove_file(TMP_VIDEO_FILENAME_ALL).context("Failed to remove temporary file")?;
    if new_file {
        std::fs::remove_file(&file.path).context("Failed to remove original file")?;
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
        if std::path::Path::new(TMP_VIDEO_FILENAME).exists() {
            println!("A previous temporary file was found. Removing...");
            std::fs::remove_file(TMP_VIDEO_FILENAME)
                .context("Failed to remove existing temporary file")
                .unwrap();
        }
        if std::path::Path::new(TMP_VIDEO_FILENAME_ALL).exists() {
            println!("A previous temporary non-codec file was found. Removing...");
            std::fs::remove_file(TMP_VIDEO_FILENAME_ALL)
                .context("Failed to remove existing temporary non-codec file")
                .unwrap();
        }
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
                    get_video_files_uncompressed_stream(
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
                text("Are you sure you want to proceed ? (This will replace the original files)"),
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
                    text("An error occurred with FFmpeg or FFprobe."),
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
                text("• It will replace original file with mkv file in all cases, this file can be read with VLC but some players can have trouble."),
                text("• It should conserve most of the quality."),
                text("• It will also keep subtitles and other audio tracks and chapters."),
                vertical_space().height(10),
                text("How It Works").size(20),
                text("1. The application scans specified folders set in settings recursively for .mkv, .mp4, and .webm files"),
                text("2. It checks if videos already have AV1 video and Opus audio codecs"),
                text("3. Files without the correct codecs are listed for compression"),
                text("4. During conversion:"),
                text("   • A temporary file is created during compression"),
                text("   • The file is then copied to ensure integrity"),
                text("   • For .mp4 and .webm files, a new .mkv file is created"),
                text("   • Original files are replaced (for .mkv) or removed (for .mp4/.webm)"),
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
                        "Files not compressed: {}",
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
