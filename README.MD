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

## Technical Details
Use [av1](https://en.wikipedia.org/wiki/AV1) and opus because they provide good compression and quality balance. AV1 have been made by Alliance for Open Media, a consortium of tech companies aiming to create open, royalty-free video codecs. So it have wide support and good performance. [Opus](https://en.wikipedia.org/wiki/Opus_(audio_format)) is a versatile audio codec known for its high efficiency and low latency, making it ideal for streaming and real-time applications. It's the codec use in Ogg files. with this two codecs I achieve to compress [Big Buck Bunny 720p from blender](https://video.blender.org/w/bf1f3fb5-b119-4f9f-9930-8e20e892b898) from 105,7 Mib to 61,9 Mib with almost no quality loss. Of course results may vary depending on the source video.

## License

This project is open source and available under the MIT License.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
