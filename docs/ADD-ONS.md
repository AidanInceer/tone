# Themes and models for Tone

You can add your own themes and AI models. Both are plain files with a description. Tone never runs code from them.

## Themes

A theme is one JSON file. Only `page` and `text` are needed. Tone works out the other colours from these two.

```json
{
  "name": "Deep sea",
  "colors": {
    "page": "#0f2233",
    "text": "#e6eef5",
    "accent": "#4fc3f7"
  }
}
```

| Colour | Where you see it |
| --- | --- |
| `page` | Behind the photos in the library, and in windows |
| `text` | Text and icons |
| `quiet` | Labels and hints |
| `accent` | The marks that show what is chosen |
| `window` | The bars and panels at the edges |
| `section` | The boxes in the panels |
| `photo` | Around the photo in Edit |
| `button` | Buttons |
| `line` | Thin lines |
| `control` | The lines of the sliders |

Colours look like `#1a1a1a` or `#fff`. Tone decides from `page` if a theme is dark or light. If text would be hard to read, Tone makes it clearer.

**To add a theme:** open **Settings**, **Themes** and drop the file on the page, or choose **Add a theme**. **Make your own** opens a copy of the theme in use as a text file. When you save it, Tone shows the change at once.

**Themes for VS Code** work too. Use the JSON file from the `themes` folder of a VS Code theme. Tone takes the colours of the window and leaves out the colours for code. Themes that load their colours from a second file (`include`) do not work.

A tip: strong colours around a photo change how you see its colours. A grey theme is best for editing.

## Models

An add-on is a zip file with two files in it:

- `model.json`, the description
- the model, as an ONNX file

```json
{
  "name": "My cleaner",
  "description": "Soft noise reduction for old cameras",
  "tasks": ["photo-noise", "raw-noise"],
  "input": "picture",
  "file": "model.onnx",
  "tile": 768,
  "licence": "MIT",
  "page": "https://example.com/my-cleaner"
}
```

| Field | Meaning |
| --- | --- |
| `name` | 1 to 40 letters |
| `tasks` | The jobs that it can do: `raw-noise`, `photo-noise` or `remove` |
| `input` | What the model reads: `picture`, `bayer` or `picture-and-mask` |
| `file` | The ONNX file, next to `model.json` |
| `tile` | Width and height that the model works on: 192 to 2048, in steps of 16. 512 if you leave it out |
| `description`, `licence`, `page` | Shown to the user. They are optional |

**What a model reads and writes**

| Input | Reads | Writes | Jobs |
| --- | --- | --- | --- |
| `picture` | 32-bit floats, `[1, 3, tile, tile]`, sRGB from 0 to 1 | the same | `photo-noise`, `raw-noise` |
| `bayer` | 32-bit floats, `[1, 4, tile, tile]`: red, green, green, blue from the sensor, from 0 to 1, without white balance | `[1, 3, 2 x tile, 2 x tile]` in camera colours. Tone corrects the brightness | `raw-noise` |
| `picture-and-mask` | bytes, `[1, 3, h, w]` and a mask `[1, 1, h, w]` that is 255 where the photo is good. Up to 512 pixels, in steps of 8 | bytes, `[1, 3, h, w]` | `remove` |

**To add a model:** open **Settings**, **AI models** and drop the zip on the page. Then drag the model onto a job.

**Models for darktable** (`.dtmodel`) work too, if they are of the kind `denoise` or `rawdenoise`.

Tone checks the description but cannot check how good a model is. Models that nobody tested with Tone say so. Only add models from people that you trust.
