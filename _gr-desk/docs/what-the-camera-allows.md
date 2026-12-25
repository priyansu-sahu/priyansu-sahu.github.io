# What the GR IV allows

Two of the things this app was made for, removing photos and loading recipes,
are limited by the camera and not by the app. This is what is known, how it is
known, and what GR Desk does about it.

|  | USB cable | Card in a reader | Bluetooth |
|---|---|---|---|
| See and import photos | yes | yes | no |
| Remove photos | **no** | yes | no |
| Read a recipe out of a photo | yes | yes | no |
| Put a recipe in C1, C2 or C3 | **no** | no | yes |

Nothing here has been tried by GR Desk on a real GR IV yet. The limits come from
Ricoh and from other people's work with the camera; see the end.

## Removing photos

**Over USB the camera refuses.** Ricoh's questions and answers for the GR IV say:
"Files on the camera cannot be deleted from the computer. (Only copying is
allowed; moving is not possible.)" [1] The firmware agrees. A GR on a cable is a
standard PTP camera, and for the command that deletes a file, version 1.20
contains nothing but the answer "operation not supported" (0x2005). [2] No other
command gets around that.

**Wi-Fi and Bluetooth have no way either.** The camera's web server takes no
delete request for photos, its Bluetooth services have none, and Ricoh's own apps
do not offer it. [3]

**A card in a reader is an ordinary disk**, so there it works.

What GR Desk does:

- Marks made over the cable are remembered by folder, file name, size and date.
  When the card shows up in a reader, GR Desk says how many photos wait there,
  and removes them after asking once.
- Photos in the camera's own memory (about 53 GB on a GR IV) never come near a
  reader, and only the camera can remove them. The quickest way is to clear that
  memory in one go: MENU, E1, Format, Internal Memory. [7] GR Desk first looks
  for a copy of everything else in there on this computer, and offers to import
  what has none. It also asks the camera whether there is anything in that
  memory it was not shown, and says so. To remove just a few, it shows which ones you marked: in
  playback press − to see many at once, press Fn/Delete, pick them and choose
  Execute.
- A photo protected on the camera is never removed.
- What is removed from a card is gone for good, and the space is free at once. On
  an ordinary drive or folder it goes to the trash.

If a later firmware allows it, the change is small: `removal: Removal::Never` in
`core/src/source/usb_mac.rs` and `usb_windows.rs`, and a `remove` function in
each.

## Loading recipes

A recipe on a GR is an Image Control with its settings. The GR IV keeps three of
your own, Custom 1 to 3.

**Over USB there is no command for it**, and the camera reads none from a card.
[2] Modified firmware can do more. GR Desk does not use or need any.

**Over Bluetooth there is.** From firmware 1.04 the camera takes 56 bytes for each
slot and a name of up to 32 characters. It refuses anything it does not
understand completely. [4] Ricoh's phone app GR WORLD loads recipes this way, and
so does "Send by Bluetooth" here. GR Desk keeps what the slot held before, and
reads the slot back afterwards.

**On a Mac, pairing has to be repeated every time.** macOS gives the camera a
key while pairing and then connects without using it, and the camera answers
nobody who does that. An app cannot change it. [5] Before pairing again, delete
the Mac in the camera's list of paired devices and the camera in System
Settings. Windows has not been tried.

**By hand there is nothing in the way**, and it takes about a minute. "Set on the
camera" shows one setting at a time, large, in the order the camera has them:
MENU, A5, Image Control, Custom 1 to 3, Fn.

A slot holds the Image Control and nothing else. White balance and its shift,
highlight and shadow correction, ISO and exposure compensation are often part of
a recipe someone shares. GR Desk keeps them with the recipe and lists them as
things to set in the camera's menus.

## Reading recipes from photos

Every JPEG and DNG from a GR says how it was developed, in a part of the file
only Ricoh documents. Rich Adams worked out most of it on a GR III. [6] The GR IV
adds a few settings, and three things are not certain:

- the size and strength of grain,
- the toning of the Cinema looks,
- the numbers for Cinema (Yellow) and Cinema (Green) themselves.

Where a photo has one of these, GR Desk says "Check it on the camera".

## The preview

The colours follow what GR Photo worked out from the firmware, and match its
published numbers to within 2.5 steps of 255. Sharpness is not shown, and grain
and clarity are close and no more. A JPEG has its own recipe in it already, which
is taken out as far as that is possible. On a photo taken with a strong or a
black and white recipe the preview is rougher, and says so.

## Sources

Ricoh's pages were read through search results and not opened directly.

1. Ricoh Imaging, [GR IV questions and answers](https://www.ricoh-imaging.co.jp/english/support/qa/gr-4/)
2. GR Photo, [USB](https://github.com/jeph/gr-photo/blob/2576bf0/research/protocol/usb.md),
   from the firmware of the GR III 2.20 and GR IV 1.20
3. GR Photo, [HTTP API, 2.6](https://github.com/jeph/gr-photo/blob/2576bf0/research/protocol/http-api.md)
4. GR Photo, [Image Control](https://github.com/jeph/gr-photo/blob/2576bf0/research/protocol/image-control.md)
   and [Bluetooth](https://github.com/jeph/gr-photo/blob/2576bf0/research/protocol/ble.md)
5. GR Photo, [Pairing, section (a)](https://github.com/jeph/gr-photo/blob/2576bf0/research/protocol/firmware-bonding.md)
6. Rich Adams, [ricoh-gr3-metadata](https://github.com/richadams/ricoh-gr3-metadata)

7. Ricoh Imaging, [GR IV operating manual](https://www.ricoh-imaging.co.jp/resources/english/support/man-pdf/gr-4_en.pdf);
   the menus in this file and in the app are from it

Also: Ricoh's [GR IV specifications](https://www.ricoh-imaging.co.jp/english/products/gr-4/spec/)
and [Image Control in GR WORLD](https://www.ricoh-imaging.co.jp/english/products/app/gr-world/imagecontrol/).
