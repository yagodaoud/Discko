# Community themes

What is listed as ready works on the Mac, from version 1.1.0 on. Windows and Linux don't read themes yet.

## The idea

Like the sprites in Castle Crashers: you bring a photo of any place and Discko moves in. A treehouse, a spaceship, your own room. The app only needs to know where each thing is: the light, the record, the arm, the cover of what's playing, the shelf (recents, playlists or queue) and the lyrics.

A theme is **a photo and a list of positions**. There is never a program inside. That is what makes it safe to open a stranger's theme.

## What is ready on the Mac

- **Editor** in View › Theme › Create Theme, in three steps: Photo, Parts and Save. The photo comes in with ⌘V, by dragging or from a file. The real room appears under the handles and changes as you drag.
- **Fitting the record.** You dress an outline onto the edge of the vinyl (two sides, top and bottom) and put a point on the pin. The app works out the whole camera from that, and the math is exact. If the photo has a vinyl and white papers, the app finds the edges by itself and you just check.
- **A photo without a turntable works too.** The app paints the vinyl, the arm's base and the covers.
- **Save, export, open, install.** A `.disckotheme` opens with a double-click. Name, author and license are shown before installing.
- **Themes in the usual places**: Settings, bar and menu. Right-clicking in Settings edits a theme or moves it to the Trash.
- **Reloads by itself** when the photo or `theme.json` changes in the folder. Tested with the editor open; the room uses the same mechanism but hasn't been tested that way yet.
- **Two themes come with the app**: Treehouse and Spaceship, in `mac/themes`. They can't be changed, but you can edit a copy.
- **Lyrics color** chosen per theme.
- **Whole photo.** A 16:9 photo would lose its sides on a MacBook (1.54). The editor extends the top and bottom, stretching only the empty strip at the edge; on a 16:9 monitor the extension is left out. Below the photo you can see the room as a MacBook and as a Monitor.
- **Color markers.** The prompt tells the AI to paint the covers pink `#FF00FF`, the record green `#00FF00` and the arm's base blue `#0000FF`, always flat. The app finds the markers, fits each piece (with as many covers as the shelf has) and erases the color.
- **AI prompts.** You write the idea, choose how many covers you want on the shelf and copy the prompt and the guide, a drawing with each piece in place. The app calls no AI and stores no key.

In both trials with an image generator, the treehouse (prompt with the guide) came out almost fitted on the first attempt. The spaceship, with no turntable on purpose, looked good with the record painted by the app.

## The format

A folder with `theme.json` and images. The `.disckotheme` is a zip of it.

```json
{
  "format": "discko-theme", "version": 1,
  "id": "treehouse-7ed65c", "name": "Treehouse",
  "author": { "name": "Ana", "link": "https://example.com" },
  "license": "CC-BY-4.0", "source": "ai",
  "mood": "night", "weather": "none",
  "colors": { "swatch": ["#ffb060", "#3a2015"], "light": "#ffa145", "lyrics": "#ffe9c8" },
  "wide": {
    "image": "wide.jpg", "size": [2720, 1530],
    "record": { "center": [979, 1120], "width": 307, "depth": 100, "skew": -35, "perspective": 0.14, "rise": 294, "riseShrink": 0.02, "painted": false },
    "arm": { "base": [1335, 1050], "painted": false },
    "light": [410, 900],
    "cover": { "corners": [[1500, 615], [2101, 614], [2112, 1217], [1502, 1218]], "blank": true },
    "shelf": { "covers": [], "blank": true },
    "lyrics": [690, 548, 760, 400],
    "front": { "paths": [], "mask": "front.png" }
  }
}
```

| Part | Required? | Notes |
|---|---|---|
| `format`, `version`, `id`, `name` | yes | `id`: lowercase letters, digits and hyphens |
| `wide` or `tall` | at least one | if one is missing, the other is cropped |
| `image`, `size`, `record`, `cover` | yes, in each photo | positions in pixels of the given `size` |
| `arm`, `light`, `shelf`, `lyrics`, `front` | no | whatever is missing doesn't appear |
| `author`, `license`, `source`, `colors`, `mood`, `weather` | no | a gallery should require the first three |

- `painted: true`: the photo doesn't have it, and the app paints it. `blank: true`: there is white paper there, and the cover inherits its light.
- In `record`, `width` is the half width; `depth` and `skew` go from the center to the front edge; `perspective` is how much the far side shrinks; `rise` and `riseShrink` are the height. The editor works it all out.
- `colors.lyrics`: color of the lyrics. Without the field, the app chooses.
- `shelf.float: true`: there is no shelf in the photo, and the covers float gently in the air. Without the field, they stay still.
- The queue uses the shelf, as it does today. A place of its own would be for version 2.
- An unknown field is ignored. A higher `version` is refused with a notice to update the app.

### A theme is treated as hostile

The zip may have up to 40 MB and 64 files, and up to 40 MB unpacked. Each image may have up to 20 MB, 8192 pixels per side and 34 million in total, and only still JPG, PNG or WebP. The size is read from the header, before the image is opened. `..`, absolute paths, folders, internet addresses, links, repeated names, passwords and false sizes are refused. Only what `theme.json` mentions goes to disk. A photo brought into the editor is written again, without location or camera.

### Evidence

- `Discko --theme-proof`: today's 6 scenes become packages and come back. That's 420 pieces compared byte by byte, **0 different**.
- Whole window, original app against the new app and against the package (4 scenes, 2 shapes): a maximum difference of 3 levels in 255, in up to 111 color channels of an image with millions. The original app varies in a similar way between two runs.
- `python3 tests/themes.py build/Discko.app/Contents/MacOS/Discko`: about 100 broken or malicious packages and 200 with random bytes. None brought the app down, and every bad package built by hand was refused with a message.
- `Discko --theme-fit`: knocks the pieces of the app's photos out of place and fits them again. The error reaches 5 pixels on the cover and 31 on the record, in photos 1530 and 2720 wide. It's a good start, not the end: that's why there are handles.

There are also `--theme-check`, `--theme-export`, `--theme-pack`, `--theme-install`, `--theme-guide` and `--theme-prompt`.

## What is missing

**Windows and Linux: nothing has been done.** The format was designed for both, but the Rust app doesn't read it yet. Approximate size:

| Piece | Where | Size |
|---|---|---|
| Read and check folder and zip | new file | medium, some 350 lines |
| Camera and photo stop being fixed in the program | `camera.rs`, `bake.rs`, `arm.rs`, `lib.rs` | medium, some 200 lines in delicate code |
| Paint the vinyl and the arm's base, cover in perspective, foreground | `bake.rs` | medium, some 250 lines |
| Choose, install, reload, associate the file | `settings.rs`, installers | small, some 150 lines |
| Editor | new file | large, some 800 lines; it can wait |

The tests in `tests/themes.py` will work for the PC if it gets an equivalent `--theme-check`.

**On the Mac:**

- Try the editor with real people. The tests used simulated clicks, off screen; dragging the photo from Finder, the open and save panels and the install alert haven't been used by hand yet.
- A portrait window with only a landscape photo crops too much: the lyrics and the shelf may be cut off. The editor asks for a portrait photo.
- When the turntable covers the album cover, the app cuts out only the record. The box has to be outlined under "In front".
- A mask with transparency is read, but the editor doesn't let you choose one yet.
