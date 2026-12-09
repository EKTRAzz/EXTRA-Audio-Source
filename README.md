# EXTRA Audio

A buildable Rust command-line EQ for WAV files. It reads the supplied TXT preset, applies HPQ, PK and Q-based high-shelf filters independently to each channel, and writes a 32-bit floating-point WAV. On Windows it can also list active render endpoint IDs. System-wide playback processing, signed APO installation, hot reload and the graphical interface are future milestones in [the implementation plan](PLAN.md).

## Build on GitHub

1. Extract the source ZIP. Commit its **contents** at the root of your repository, including the hidden `.github` directory, `Cargo.toml` and `Cargo.lock`. With Git, `git add .` includes the workflow and attributes.
2. Push the commit. Open **Actions → Build EXTRA Audio**. You can also run the workflow manually from the default branch if Actions is enabled.
3. After the Windows job passes formatting, linting, tests and the release build, download **EXTRA-Audio-Windows-x64** from the run's Artifacts section. Extract it and run `target\release\extra-audio.exe` from PowerShell in the extracted directory.

## Build locally

On Windows x64 install Rust through rustup and the Visual Studio C++ Build Tools with the MSVC x64 toolset and Windows SDK. Run these commands in the extracted source directory. Cargo downloads the locked dependencies on first build.

```powershell
rustup toolchain install 1.85.1 --profile minimal
cargo +1.85.1 test --locked
cargo +1.85.1 build --release --locked
.\target\release\extra-audio.exe check .\snippet.txt 48000
.\target\release\extra-audio.exe render .\snippet.txt .\input.wav .\output.wav
.\target\release\extra-audio.exe list-devices
```

Supply your own PCM or float WAV as `input.wav`. The output path must be new. The render uses the file's sample rate and preserves frame count and channel count. The Device line in a preset has no routing effect. `check` previews settings at the specified rate.

Protected gain is the default. It estimates the combined frequency-response peak and adds trim toward −1 dBFS while preserving the original TXT. Transients can exceed this estimate. Render reports the measured sample peak. To explicitly select the original gain, append `--original` to the render command and audition at low volume.
