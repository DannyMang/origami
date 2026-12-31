# Get started

Install Origami, write a five-line script and export it as a video.

## Install

You need a Mac with Apple silicon (M1 or later) and macOS 15 or later.

1. Download [Origami.dmg](https://origami.video/Origami.dmg), open it and drag Origami to Applications.
2. Open Origami from Applications. macOS asks once whether to open an app downloaded from the internet: click **Open**. The app is signed with an Apple Developer ID and notarized by Apple.

There is nothing else to install: the app includes ffmpeg, which it uses to read and export video.

## Your first video

1. Click **New project** on the launch screen, or press cmd+n. Type a name and press Enter. Origami makes a folder with that name, puts a script called `edit.js` in it and opens it.
2. Click in the code, press cmd+a, and paste this over what is there:

```origami
settings({ size: [1280, 720] })
stack(
  color("#203040").for(3),
  text("my first video", { size: 96 }).fade(0.5),
)
```

3. Press cmd+s to save. The picture changes when the script is saved, not while you type.
4. Press Esc to leave the code, then Space to play.
5. Press Export at the top right, or cmd+shift+e, to export. The dialog shows where the video will be saved: in the project folder, named after it. Press Enter. When it is done, a box at the bottom right names the file, with Show in Finder and Open.

You get a 3-second H.264 `.mp4`, 1280 by 720, with the title fading in and out.

If the picture does not change after a save, read the status bar: it shows the error and its line.

## Add your own footage

Drag a video from Finder onto the timeline. Origami writes a line for the file and adds the clip to the `stack`. Or put the file in the project folder and name it in the script:

```js
stack(
  video("holiday.mp4").trim(0, 5),
  text("day one").for(2),
)
```

[Supported formats](supported-formats.html) lists the video, picture and sound files Origami reads.

Next: [Basics](basics.html) explains scripts, times and sizes, [Arranging](arranging.html) covers `cat` and `stack`, [Editor](editor.html) covers the timeline and the export choices, and [Shortcuts and settings](shortcuts-and-settings.html) lists every key.
