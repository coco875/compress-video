use std::path::Path;

use anyhow::{Context, Result};
use async_process::Command;
use iced::Size;
use iced::widget::{
    button, center, checkbox, column, container, horizontal_space, mouse_area, opaque, row,
    scrollable, stack, text, text_input, vertical_space,
};
use iced::{Color, Element, Task};
use iced_aw::number_input;
use serde::{Deserialize, Serialize};
use serde_json;
use walkdir::WalkDir;

const TMP_VIDEO_FILENAME: &str = "tmp_compressed_video.mkv";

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
    Ok(list_codecs.iter().all(|c| c == &expected_codec))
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

async fn get_video_files_uncompressed(
    ffmpeg_path_bin: Option<String>,
    folders: Vec<String>,
) -> Vec<FileInfo> {
    if has_ffmpeg_async(ffmpeg_path_bin.clone()).await == false {
        return Vec::new();
    }
    let mut files = Vec::new();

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
                .unwrap();
            let has_audio = has_correct_audio_codec(ffmpeg_path_bin.clone(), input_path, "opus")
                .await
                .unwrap();
            if has_video && has_audio {
                continue;
            } else {
                let metadata = std::fs::metadata(&path).unwrap();
                files.push(FileInfo {
                    path: input_path.to_string(),
                    size: metadata.len(),
                });
            }
        }
    }

    files
}

/// Copy video and audio streams, it fix some corrupted/weird files
async fn copy_video(input_path: &str, output_path: &str, force: bool) -> Result<()> {
    let mut cmd = Command::new("ffmpeg");

    if force {
        cmd.arg("-y");
    }

    cmd.arg("-i")
        .arg(input_path)
        .arg("-c")
        .arg("copy")
        .arg("-map")
        .arg("0")
        .arg(output_path);
    let status = cmd.status().await.context("error executing ffmpeg")?;

    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("FFmpeg failed with code: {:?}", status.code());
    }
}

async fn compress_video(input_path: &str, output_path: &str, force: bool) -> Result<()> {
    let mut cmd = Command::new("ffmpeg");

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
        .arg(output_path);
    let status = cmd.status().await.context("error executing ffmpeg")?;

    if status.success() {
        Ok(())
    } else {
        anyhow::bail!("FFmpeg failed with code: {:?}", status.code());
    }
}

async fn convert_video_file(file: FileInfo) -> Result<()> {
    let temp_output = TMP_VIDEO_FILENAME;
    let mut output_path = file.path.clone();
    let path = std::path::Path::new(&file.path);
    let mut new_file = false;
    if ["mp4", "webm"].contains(&path.extension().and_then(|s| s.to_str()).unwrap_or("")) {
        output_path = format!("{}.mkv", file.path);
        new_file = true;
    }
    compress_video(&file.path, temp_output, true).await?;
    copy_video(temp_output, &output_path, true).await?;
    std::fs::remove_file(temp_output).context("Failed to remove temporary file")?;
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
    UpdatedFiles(Vec<FileInfo>),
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
    UpdateFFmpegPath(String),
    Noop,
}

enum ModalState {
    None,
    Confirmation,
    Settings,
    Progression,
    FFMpegMissing,
}

#[derive(Serialize, Deserialize, Debug)]
struct SettingField {
    folders: Vec<String>,
    ffmpeg_path: Option<String>,
}

struct App {
    settings: SettingField,
    files_not_compressed: Vec<FileInfo>,
    modal_state: ModalState,
    new_folder_input: String,
    progression_value: usize,
    limit: bool,
    nb_conversions: usize,
}

impl Default for App {
    fn default() -> Self {
        if std::path::Path::new(TMP_VIDEO_FILENAME).exists() {
            println!("A previous temporary file was found. Removing...");
            std::fs::remove_file(TMP_VIDEO_FILENAME)
                .context("Failed to remove existing temporary file")
                .unwrap();
        }
        let json_settings = std::fs::read_to_string("settings.json")
            .context("Failed to read settings.json")
            .unwrap();
        let settings: SettingField = serde_json::from_str(&json_settings)
            .context("Failed to parse settings.json")
            .unwrap();

        let has_ffmpeg_bool = has_ffmpeg(settings.ffmpeg_path.clone());
        let mut files = Vec::new();
        if has_ffmpeg_bool {
            files = futures::executor::block_on(get_video_files_uncompressed(
                settings.ffmpeg_path.clone(),
                settings.folders.clone(),
            ));
        }
        Self {
            settings,
            files_not_compressed: files,
            modal_state: if has_ffmpeg_bool {
                ModalState::None
            } else {
                ModalState::FFMpegMissing
            },
            new_folder_input: String::new(),
            progression_value: 0,
            limit: false,
            nb_conversions: 0,
        }
    }
}

impl App {
    fn hide_modal(&mut self) {
        self.modal_state = ModalState::None;
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Refresh => Task::perform(
                get_video_files_uncompressed(
                    self.settings.ffmpeg_path.clone(),
                    self.settings.folders.clone(),
                ),
                Message::UpdatedFiles,
            ),
            Message::ShowConfirmationModal => {
                self.modal_state = ModalState::Confirmation;
                Task::none()
            }
            Message::HideModal => {
                self.hide_modal();
                Task::none()
            }
            Message::UpdatedFiles(files) => {
                self.files_not_compressed = files;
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
                if has_ffmpeg(self.settings.ffmpeg_path.clone()) == false {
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
                Task::perform(
                    async move {
                        convert_video_file(file).await.unwrap();
                        index + 1
                    },
                    Message::ConvertModal,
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
            Message::DownloadFFmpeg => {
                match download_ffmpeg() {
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
                        Task::none()
                    }
                }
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
            let bg_color = if index % 2 == 0 {
                Color::from_rgb(0.95, 0.95, 0.95)
            } else {
                Color::from_rgb(0.85, 0.9, 0.95)
            };

            let row_item = container(
                row![
                    text(&file.path).width(iced::Length::FillPortion(3)),
                    text(file.format_size()).width(iced::Length::FillPortion(1)),
                ]
                .padding(5)
                .spacing(10),
            )
            .padding(5)
            .style(move |_theme| container::Style {
                background: Some(bg_color.into()),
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
            let folder_text = folder.clone(); // Cloner pour éviter les problèmes de durée de vie
            let folder_row = container(
                row![
                    text(folder_text).width(iced::Length::Fill),
                    button("Remove").on_press(Message::RemoveFolder(index))
                ]
                .spacing(10)
                .padding(5),
            )
            .padding(5)
            .style(|_theme| container::Style {
                background: Some(Color::from_rgb(0.9, 0.9, 0.9).into()),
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
                row![
                    button("Apply").on_press(Message::ApplySettings),
                    button("Close")
                        .on_press(Message::CancelSettings)
                        .style(|_theme, status| button::Style {
                            background: Some(if status == button::Status::Pressed {
                                Color::from_rgb(0.8, 0.8, 0.8).into()
                            } else if status == button::Status::Hovered {
                                Color::from_rgb(0.95, 0.95, 0.95).into()
                            } else {
                                Color::from_rgb(0.9, 0.9, 0.9).into()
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
                        .style(|_theme, status| button::Style {
                            background: Some(if status == button::Status::Pressed {
                                Color::from_rgb(0.8, 0.8, 0.8).into()
                            } else if status == button::Status::Hovered {
                                Color::from_rgb(0.95, 0.95, 0.95).into()
                            } else {
                                Color::from_rgb(0.9, 0.9, 0.9).into()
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
            scrollable(self.generate_table_row()),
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
        }
    }
}

fn main() -> Result<()> {
    Ok(
        iced::application("FFmpeg Compressor", App::update, App::view)
            .window(iced::window::Settings {
                size: Size {
                    width: 800.0,
                    height: 600.0,
                },
                resizable: false,
                ..iced::window::Settings::default()
            })
            .run()?,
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
