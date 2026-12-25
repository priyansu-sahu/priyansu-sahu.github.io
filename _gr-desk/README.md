# GR Desk

A desktop app for the RICOH GR IV, on macOS and Windows. Not made by Ricoh.

![Photos on the camera, with the exposure and recipe of one](docs/photos.jpg)

- **Photos.** Plug the camera in, or put its card in a reader. Go through what is
  on it with the keyboard, hold one photo beside the next, look closer, and mark
  what to keep and what to remove. Import copies, reads every copy back and
  compares it.
- **Recipes.** Take the recipe out of any GR photo, paste one from a website, or
  make one and watch it on your own photo. Keep them, share them as text or as a
  file, and put them on the camera.
- **Log.** Which focal lengths, apertures, times of day and recipes you use.

![A recipe on a photo](docs/recipes.jpg)

## What the camera decides

The GR IV does not let a computer delete its files over USB, and its USB port has
no command for recipes. GR Desk works around both:

- What you mark over the cable is remembered. Put the card in a reader and the
  marked photos can be removed in one step. Only the camera can remove photos
  from its own memory, so there GR Desk makes sure everything else is on your
  computer and tells you how to clear it in one go.
- "Set on the camera" shows a recipe one setting at a time to copy by hand, which
  takes about a minute. "Send by Bluetooth" writes it to C1, C2 or C3.

How this is known, and what else is and is not possible:
[what the camera allows](docs/what-the-camera-allows.md).

## Not tried with a real camera yet

Everything has been tested on made-up photos, a made-up camera and real memory
card images, on macOS and Windows. Nobody has connected a GR IV to it yet. The
first time:

1. **USB:** open the camera, and compare the number of shots with the camera's
   own. Import a few and look at them.
2. **Card:** remove one test photo, and check on the camera that only that one is
   gone.
3. **Bluetooth:** start with C3, and with a recipe you can afford to lose there.

## Install

Every change is built for both systems. Open the newest run of
[GR Desk under Actions](https://github.com/priyansu-sahu/priyansu-sahu.github.io/actions/workflows/gr-desk.yml) and download "GR Desk
for macOS" or "GR Desk for Windows" at the bottom of the page.

The app is not signed with a paid developer account, so both systems warn about
it once:

- **macOS** (13 or later): try to open it, then go to System Settings, Privacy &
  Security, and choose Open Anyway. When it first sees a card, macOS asks whether
  it may look at it: choose Allow.
- **Windows** (10 or later): choose More info, then Run anyway.

## Work on it

It needs [Node](https://nodejs.org) 22 or later, [Rust](https://rustup.rs), and
[what Tauri needs](https://tauri.app/start/prerequisites/) on your system: Xcode's
command line tools, or Microsoft's C++ build tools.

```bash
npm install
```

```bash
npm run app
```

"Try it without a camera" on the first screen gives you a demo camera and card.
`npm run app:build` makes the installer.

| Folder | What is in it |
|---|---|
| `core` | Rust: reading GR files, recipes, cards, the camera over USB and Bluetooth, imports. No window. |
| `src-tauri` | The window around it, with [Tauri](https://tauri.app). |
| `ui` | The interface, in React. `ui/src/render` draws the recipe previews. |
| `demo` | Photos for the demo camera. |

Tests:

```bash
cargo test -p gr-desk-core && npm test
```

`npm run walk` uses the whole app in a browser and checks what it did to the files
on disk; `ui/test/walk.mjs` says what it needs.

The folder starts with an underscore so that GitHub Pages leaves it out of the
website. It needs nothing from the rest of this repository and can move to one of
its own, with `.github/workflows/gr-desk.yml`.

What it builds on: [NOTICE.md](NOTICE.md).
