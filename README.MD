# Video Compressor

A GUI application built with Rust and Iced to compress video files using FFmpeg with AV1 codec and Opus audio.

## Supported Formats

- Input: `.mkv`, `.mp4`, `.webm`
- Output: `.mkv` (AV1 video + Opus audio)

## Prerequisites

- Install **FFmpeg** with the `libopus` encoder and **FFprobe**, or use the built-in download feature.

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

* All processed files are saved as MKV.
* It should conserve most of the quality.
* It will also keep subtitles and other audio tracks and chapters.

## How It Works

1. The application scans specified folders set in settings recursively for `.mkv`, `.mp4`, and `.webm` files
2. It checks if videos already have AV1 video and Opus audio codecs
3. MP4 and WebM files are listed for MKV conversion. MKV files are listed if they need encoding or have old codec labels.
4. During conversion:
   - Existing AV1 video and Opus audio tracks are copied directly. Other video and audio tracks are encoded as AV1 and Opus.
   - Codec labels such as `x265` and `AAC` are updated to `AV1` and `Opus`. An MKV that only needs a filename update is renamed directly.
   - MP4 text subtitles are converted to ASS, and chapter markers are copied to the MKV.
   - The output uses a single `.mkv` extension. The original is removed after the output is saved.
   - If the new filename is already taken, the app reports the conflict and keeps both files.

## Technical Details
Use [av1](https://en.wikipedia.org/wiki/AV1) and opus because they provide good compression and quality balance. AV1 have been made by Alliance for Open Media, a consortium of tech companies aiming to create open, royalty-free video codecs. So it have wide support and good performance. [Opus](https://en.wikipedia.org/wiki/Opus_(audio_format)) is a versatile audio codec known for its high efficiency and low latency, making it ideal for streaming and real-time applications. It's the codec use in Ogg files. with this two codecs I achieve to compress [Big Buck Bunny 720p from blender](https://video.blender.org/w/bf1f3fb5-b119-4f9f-9930-8e20e892b898) from 105,7 Mib to 61,9 Mib with almost no quality loss. Of course results may vary depending on the source video.

## License

This project is open source and available under the MIT License.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.
