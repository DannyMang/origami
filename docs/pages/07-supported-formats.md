# Supported formats

The video, picture, 3D and sound files you can use in a script, and what Origami exports. Every video, picture, 3D and sound format listed here was tried on an M3 Mac with macOS 15.6.

The ffmpeg inside the app reads video, sound and most pictures. It includes the dav1d AV1 decoder. macOS reads HEIC, AVIF, JPEG XL and WebP pictures.

## Video

These work in `video`, in the preview and in exports:

- H.264
- HEVC: 8-bit, 10-bit and HLG HDR phone footage. HDR is shown as it is stored, not adjusted for a normal screen.
- AV1: 8-bit, 10-bit and 4:4:4
- ProRes 422 and 4444
- DNxHR, GoPro CineForm and DV
- VP8 and VP9, also 10-bit
- MPEG-2, MPEG-4, Motion JPEG and WMV
- GIF and animated PNG

The video can be in an MP4, MOV, MKV, WebM, MTS, TS, MPG, AVI, FLV or WMV file. Playlist files (`.m3u8`, `.m3u`) are refused.

Transparency stored in ProRes 4444 video is kept: what lies under the clip shows through. Transparency stored in HEVC or VP9 video is dropped: the clip shows solid.

On an M3 or later chip, the Mac's own hardware decodes 8-bit and 10-bit 4:2:0 AV1. dav1d decodes 4:4:4 AV1, and all AV1 on M1 and M2 Macs. AV1 has not been tried on an M1 or M2 Mac.

## Pictures

These work in `image`, in the preview and in exports:

- PNG, TIFF, BMP, TGA, OpenEXR, PSD and JPEG 2000
- JPEG. A photo saved on its side with a rotation tag is shown upright.
- HEIC and HEIF, including the photos iPhones take
- AVIF: 8-bit, 10-bit and with transparency
- JPEG XL
- WebP. An animated WebP shows its first frame.

HEIC, AVIF, JPEG XL and WebP pictures, and JPEGs with a rotation tag, are read by macOS. Their colours are converted to sRGB, so a wide-colour (Display P3) or HDR photo looks as it does in Preview on a normal screen.

SVG pictures are not supported: export them as PNG first. An animated GIF or PNG goes in `video`, not `image`. Camera RAW files have not been tried.

## 3D objects

These work in [`model`](space.html#model), with the 3D plugin from Settings, under Plugins:

- glTF binary (`.glb`)
- glTF (`.gltf`), with its `.bin` and texture files beside it
- FBX (`.fbx`), binary or text, with meshes, materials, textures, animation, skins and blend shapes
- OBJ (`.obj`), with its `.mtl` and texture files beside it

glTF keeps materials best. FBX and OBJ materials are matched to it as well as they allow.

Blender scenes (`.blend`) and USD files are not supported: export them as `.glb` first. glTF files that need Draco, Meshopt, KTX2 or WebP textures are not read: export them again without compression, with PNG or JPEG textures.

## Sound

These work in `sound`, and as the sound of a video: MP3, AAC, ALAC, FLAC, WAV, AIFF, AC-3, E-AC-3, Opus, Vorbis and WMA.

## Captions, LUTs and fonts

- `captions` reads `.srt` files, up to 16 MB and 262,144 lines. WebVTT (`.vtt`) is not supported: its captions and times load, but tags such as `<v Bob>` are drawn as words. Convert the file to `.srt`.
- `look` and `inputLut` read `.cube` files with a 0 to 1 domain.
- `font` takes the name of a `.ttf`, `.otf` or `.ttc` font that is installed, next to the script or in a `fonts` folder beside it.

## When a file cannot be read

The first time a script uses a file, Origami decodes one frame of it. A file that fails gives an error on its line, such as:

```
line 3: image("logo.svg"): SVG pictures are not supported: export it as PNG first
line 2: video("clip.mkv"): this is unrecognised video, which Origami cannot read: convert it to H.264, HEVC or ProRes first
line 5: video("take.mp4"): this H264 video cannot be read: the file may be damaged
```

The check runs once for each file and again when the file changes. It reads the first frame only. A video damaged further in holds its last good picture from that point, and an export that reaches it ends with a note naming the file and the second it stops at. [Troubleshooting](troubleshooting.html#a-file-is-not-found-or-will-not-play) lists more messages and their fixes.

## Exports

Exports are H.264 or HEVC in an `.mp4` file, or ProRes 422 in a `.mov` file, with AAC sound. An H.264 export more than 4096 pixels wide or tall is written as HEVC. [Only the sound](editor.html#export-only-the-sound) can be exported too, as M4A, WAV or, with an ffmpeg that can make it, MP3.

`origami frame` writes stills such as PNG, JPEG, TIFF, BMP, OpenEXR and DPX.

The ffmpeg inside the app reads every format ffmpeg can, but writes only MP4, MOV, MKV, M4A, WAV, a few older containers and stills. To run the command from `:export --dry-run` with other encoders, use your own ffmpeg.
