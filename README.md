# Tone

**Sort, edit and share your photos, all on your own computer.** Tone is a free photo library and RAW editor for Windows, Mac and Linux. There is no account and no subscription. Your photos never leave your computer, and Tone never changes your originals.

![Editing a photo in Tone](docs/images/edit.jpg)

## What you can do

- **Sort** thousands of photos into projects, with stars, picks and colour labels.
- **Edit** light, colour, detail and lens faults, or start from a preset.
- **Fix** crooked horizons, spots and unwanted objects.
- **Change one part** of a photo with a brush or a gradient.
- **Try different looks.** Tone keeps every version, so you can always go back.
- **Save time.** Copy your edits to many photos, then export them together.

**Before and after,** with the line in the middle to compare them:

![A bird on a branch: the original on the left, the edited photo on the right](docs/images/before-after.jpg)

| Your library | Change one part of a photo |
| --- | --- |
| ![The library in Tone](docs/images/library.jpg) | ![A round mask on the head of a bird](docs/images/masks.jpg) |

## Install

Download the file for your computer from the [Releases page](https://github.com/AidanInceer/tone/releases).

**Windows 10 or 11** (`Tone-windows-x64.zip`)

1. Right-click the file and choose **Extract All**.
2. Open the `Tone` folder and start `Tone.exe`.
3. If Windows shows a blue warning, choose **More info**, then **Run anyway**.

**Mac** (`Tone-macos.zip`)

1. Double-click the file, then drag Tone to **Applications** and open it.
2. If your Mac blocks it, open **System Settings**, then **Privacy & Security**, and choose **Open Anyway**.

**Linux** (`Tone-linux-x64.tar.gz`)

1. Extract the file and run `./install.sh` in the `Tone` folder.
2. Start Tone from your app menu.

You see a warning because Tone is new and not signed yet. Tone is made and used on Windows. The Mac and Linux versions pass automated tests but have had little use so far, so please [tell us about problems](https://github.com/AidanInceer/tone/issues).

## Get started

1. **Add photos.** Drop a folder on the window. Tone can use the photos where they are, or make copies.
2. **Pick the best ones.** Use the arrow keys to look through them, `1` to `5` for stars and `A` to pick. To mark many at once, draw a frame around them and right-click.
3. **Edit.** Press `Enter` to open a photo, then move the sliders on the right. Double-click a slider to reset it.
4. **Reuse your edits.** Copy them with `Ctrl+C`, select other photos and paste with `Ctrl+V`.
5. **Export.** Press `Ctrl+E` and choose a size and a folder.

Press `?` to see all shortcuts. On a Mac, use `Cmd` instead of `Ctrl`.

## AI tools (optional)

Tone works without AI. If you want more, you can add free AI models. They run on your own computer, so your photos stay private.

| Model | What it does | Size |
| --- | --- | --- |
| **Okeinla** | Removes noise from dark or grainy RAW photos | 109 MB |
| **MI-GAN** | Fills the gap when you remove an object | 30 MB |

Both also need the **AI engine**, a small helper by Microsoft (8 to 43 MB).

![The AI models window in Tone](docs/images/ai-models.jpg)

1. In Tone, open **Settings** (the gear at the top right) and choose **AI models**.
2. Choose **Download** next to the AI engine and to each model that you want. Your browser gets the files.
3. Choose **Add downloaded files** and select them. Tone checks each file and puts it in the right place.

Then use them:

- **Noise:** open a RAW photo and move the **AI noise reduction** slider in **Detail**. It takes a few seconds with a good graphics card on Windows, and half a minute or more without one.
- **Objects:** open **Heal**, paint over an object to remove it, and choose **AI on this PC**.

The AI models are tested on Windows only.

## Good to know

- **Your edits are safe.** Tone keeps them in its own library, with a second copy in the `Tone` folder in your user folder. Your original photos stay as they are.
- **To update,** download the new version and replace the old one. Your library stays.
- **Removing** a photo or project from Tone does not delete the photo files.

Do you want to build Tone or change the code? See [Developing Tone](docs/DEVELOPING.md).

## Licence

Tone is free to use, change and share under the [MIT licence](LICENSE).

<sub>Photos in the screenshots by Aidan Inceer, all rights reserved. Lens data by the [Lensfun](https://lensfun.github.io) contributors, CC BY-SA 3.0. The AI models have their own licences: Okeinla GPL-3.0, MI-GAN MIT.</sub>
