# Local admin tool

A local-only tool for adding content to the site (**quotes, writing posts, and gallery photos**) through a browser form instead of hand-editing HTML.

This folder is **never deployed**. GitHub Pages runs Jekyll, which ignores `_`-prefixed paths, so nothing in `_admin/` reaches the live site.

## Run it

```
npm run admin
```

Starts a local server on <http://localhost:4517> and opens it in your browser. Three tabs:

- **Quote**: appends a `<li>` to `quotes/index.html`. Straight quotes/apostrophes become typographic (`&rsquo;`, `&ldquo;…&rdquo;`). No em dashes, ever.
- **Post**: creates `writing/<slug>/index.html` from `templates/post.html` and prepends an entry to `writing/index.html`. Write the body as plain text, one blank line between paragraphs.
- **Photo**: pick a JPG, then give it a caption, a city and a short **description** of what is in the picture. The description is what blind visitors hear, so say what someone would see ("a striped cat asleep on a branch near the ceiling"), not the caption again. The file is auto-rotated and resized to 1600px on the long edge, written as `.jpg` (q88) + `.webp` (q82) in `assets/`, plus a 4000px `-lg.webp` (q90) that the lightbox swaps in and zooms into, and the photo is added to the **top** of `gallery/index.html`, where it waits until you give it a place (see below). The photo's proportions and its average color (shown while it loads) are baked into the markup; camera settings are not. `npm run photo-meta` re-derives both for every existing photo. `npm run large` builds the `-lg.webp` tier for every existing photo from the camera originals (searches `~/Desktop`, or `PHOTO_SOURCES`) and bakes `data-large` into the markup; `LARGE_EDGE=6192 npm run large -- --force` for full resolution.

After each action you get an **open preview** link; the server also serves the real site from disk, so you see the actual page before anything is public.

## The order of the gallery

`order.txt` in this folder lists the rows of the gallery: one line is one row, and a photo on a line of its own runs the full width. Move the names around, then run:

```
npm run order
```

It only moves photos, never edits or drops one. New photos that have no line yet stay at the top, and the command names them. Two upright photos side by side are allowed but reported, since they make a narrow pair.

A wide photo with a row to itself is shown larger than its 1600px file on sharp screens. `npm run wide -- R0004551` makes a 2560px one from the 4000px file, and the next `npm run order` puts it to use.

## Shared parts of every page

The header, the footer, the security tags and the photo viewer's markup live in `_partials/`. Edit them there, then run `npm run sync` to copy them into every page, including new posts.

## Visitor counts

Every page sends one small count to GoatCounter (<https://priontherun.goatcounter.com>): the page, its title, where the visitor came from and their screen width. It sets no cookies. Opening a photo, choosing a place and reaching the end of a post are counted too, as events named like `photo/R0003093`, `place/kyoto` and `read/solo-travels`. So are clicks on the email address and the Instagram link on the home page (`contact/email`, `contact/instagram`): those two links carry a `data-goatcounter-click` tag, and nothing else is needed.

- The tag, and the one outside address the security line lets pages talk to, are in `_partials/meta.html`.
- `count.js` is an unchanged copy of <https://gc.zgo.at/count.js>, kept here so that no page loads a script from another site.
- To leave your own visits out, open `priontherun.com/#toggle-goatcounter` once in each of your browsers.
- A copy of the site on your own computer counts nothing: the script skips `localhost`.

## Publishing

The tool only writes files locally; it never commits or pushes. When the preview looks right, push the way you normally do (or ask Claude). GitHub Pages rebuilds in ~1–2 min.

## Notes

- **Home page featuring is manual**: that layout is hand-tuned, so new photos go to the gallery only.
- **Link previews**: the home page, and every page without a photo of its own, shows the p of the favicon on the site's cream (`assets/og-mark.png`, a file kept by hand like the icons). The gallery and "solo travels" show one whole photo each; to change one, change its name in `scripts/generate-og.js` and run `npm run og`.
- A **new city** won't get a gallery filter automatically; add a button for it in `gallery/index.html` if you want it filterable.
- Needs `npm install` once (for `sharp`).
- Env: `ADMIN_PORT` to change the port; `ADMIN_NO_OPEN=1` to skip auto-opening the browser.
