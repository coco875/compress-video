# Video Compressor

A GUI application built with Rust and Iced to compress video files using FFmpeg with AV1 codec and Opus audio.

## Supported Formats

- Input: `.mkv`, `.mp4`, `.webm`
- Output: `.mkv` (AV1 video + Opus audio)

## Prerequisites

- **FFmpeg** and **FFprobe** must be installed on your system, or you can use the built-in download feature

## Building

### Prerequisites
Need to have Rust and Cargo installed.

### Steps
1. Clone this repository:
   ```bash
   git clone https://github.com/yourusername/compress-video-ffmpeg.git
   cd compress-video-ffmpeg
   ```
2. Build:
   ```bash
   cargo build
   ```

## Usage Notes

* It will replace original file with mkv file in all cases, this file can be read with vlc but some players can have trouble.
* It should conserve most of the quality.
* It will also keep subtitles and other audio tracks and chapters.

## How It Works

1. The application scans specified folders set in settings recursively for `.mkv`, `.mp4`, and `.webm` files
2. It checks if videos already have AV1 video and Opus audio codecs
3. Files without the correct codecs are listed for compression
4. During conversion:
   - A temporary file is created during compression
   - The file is then copied to ensure integrity
   - For `.mp4` and `.webm` files, a new `.mkv` file is created
   - Original files are replaced (for `.mkv`) or removed (for `.mp4`/`.webm`)

## License

This project is open source and available under the MIT License.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
