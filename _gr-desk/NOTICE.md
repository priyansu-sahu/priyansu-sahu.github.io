# What this builds on

GR Desk is not made by, or connected with, Ricoh. RICOH, GR and the names of the
Image Controls belong to Ricoh.

## GR Photo

Much of what this app knows about the GR IV comes from
[GR Photo](https://github.com/jeph/gr-photo) and the research published with it,
read at commit 2576bf0:

- `ui/src/render/` is a port of its recipe preview to TypeScript, and
  `ui/test/reference.json` holds expected values from its tests.
- `core/src/recipe/` follows its description of the 56 bytes a recipe is stored
  in, of each Image Control's settings and of their factory values.
- `core/src/slots/` uses the Bluetooth services and rules it documents.
- What the USB port answers, in `core/src/source/`, is from its firmware
  analysis.

GR Photo is under this licence:

> MIT License
>
> Copyright (c) 2026 Jeph
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

## Reading recipes from photos

Rich Adams worked out where a GR III keeps its recipe inside a photo and
published it in
[ricoh-gr3-metadata](https://github.com/richadams/ricoh-gr3-metadata). That
repository has no licence, so only the facts in it are used, and none of its
code or text.

[ExifTool](https://exiftool.org) by Phil Harvey names many of the same fields.
It is not part of the app. One test compares results with it where it is
installed.

## Archivo

The typeface is Archivo, © 2020 The Archivo Project Authors
(https://github.com/Omnibus-Type/Archivo), under the
[SIL Open Font License 1.1](https://openfontlicense.org). It comes from the
package `@fontsource-variable/archivo`, which has the full text of the licence.

## The rest

The app also contains the Rust crates in `Cargo.lock` and the npm packages in
`package-lock.json`, each under its own licence.

The photos in `demo/photos` are smaller copies of those on this website, and
belong to their photographer.

No licence has been chosen for GR Desk's own code yet.
