<img src="design/logo/tone-256.png" alt="" width="72">

# Tone

**Sort, edit and share your photos, all on your own computer.** Tone is a free photo library and RAW editor for Windows, Mac and Linux. There is no account and no subscription. Your photos never leave your computer, and Tone never changes the photos themselves.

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
5. **Export.** Press `Ctrl+E`. The photo goes to the Edits folder of its project, or you choose another one. If a website has a limit, choose **File size**, for example 8 MB, and Tone finds the best quality below it.

The back and forward buttons on a mouse go between the library and the photo. Press `?` to see all shortcuts. On a Mac, use `Cmd` instead of `Ctrl`.

### Photos that are already in folders

Do you have one folder with a folder for each trip? Choose it with **Add photos**, **Set main folder**. Each trip becomes a project, and you see its subfolders in the left panel.

- **Move photos:** select them and drag them to a folder. Hold `Ctrl` to copy them instead. You can also right-click and choose **Move to folder**. `Ctrl+Z` puts moved photos back.
- **Raw and Edits:** each new project starts with these two folders, for the photos from your camera and the finished ones. For a trip that you already have, right-click it to add them.
- **More folders:** click the plus on a project. Right-click a folder to change its name or icon, or to export photos into it.

Tone and your disk stay the same: a photo that you move in Tone also moves on your computer, and changes from outside Tone show up by themselves. Edits and stars stay with the photo.

## AI tools (optional)

Tone works without AI. If you want more, you can add free AI models. They run on your own computer, so your photos stay private.

| Model | What it does | Size |
| --- | --- | --- |
| **Okeinla** | Removes noise from RAW photos, with the most detail | 109 MB |
| **RawNIND** | Removes noise from RAW photos, three times as fast | 58 MB |
| **NAFNet** | Removes noise from JPEG and other photos | 108 MB |
| **MI-GAN** | Fills the gap when you remove an object | 30 MB |

![The AI models page in Settings](docs/images/ai-models.jpg)

1. Open **Settings** (the gear at the top right) and choose **AI models**. At the top you see which model does each job.
2. Drag a model onto a job, or click it. If you don't have it yet, your browser downloads it, and Tone adds it from your Downloads folder.
3. The first time, your browser also downloads the **AI engine** by Microsoft (8 to 43 MB), which runs the models.

Then use them:

- **Noise:** open a photo and move the **AI noise reduction** slider in **Detail**. The name of the model is next to it. It takes a few seconds with a good graphics card on Windows, and half a minute or more without one.
- **Objects:** open **Heal**, choose **Remove** and **Create with AI**, then paint over an object.

Tone tells you what each choice does. **Copy from photo** fills the area with pieces of the same photo, and you can drag an outline to choose the place. **Create with AI** makes new content, so it has no place to choose.

Do you have another model? [Add your own](docs/ADD-ONS.md#models). The AI models are tested on Windows only.

## Themes

Choose from nine themes in **Settings**, **Themes**, or let Tone follow the light and dark mode of your computer. Themes for VS Code work too: drop the theme file on the page. To make your own, choose **Make your own**, change the colours and save. Tone shows the change at once.

![The themes page in Settings](docs/images/themes.jpg)

## Good to know

- **Your edits are safe.** Tone keeps them in its own library, with a second copy in the `Tone` folder in your user folder. The photo files themselves do not change.
- **To update,** download the new version and replace the old one. Your library stays.
- **Removing** a photo or project from Tone does not delete the photo files.

Do you want to build Tone or change the code? See [Developing Tone](docs/DEVELOPING.md).

## Licence

Tone is free to use, change and share under the [MIT licence](LICENSE).

<sub>Photos in the screenshots by Aidan Inceer, all rights reserved. Lens data by the [Lensfun](https://lensfun.github.io) contributors, CC BY-SA 3.0. The AI models have their own licences: Okeinla and RawNIND GPL-3.0, NAFNet and MI-GAN MIT.</sub>
