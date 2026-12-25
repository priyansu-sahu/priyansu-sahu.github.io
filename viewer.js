/* ============================================================
   Photo viewer: opens any [data-lightbox] photo on the page
   Markup: _partials/viewer.html. Styles: viewer.css.
   ============================================================ */

(function () {
  const viewer = document.getElementById('lightbox');
  const items = Array.from(document.querySelectorAll('[data-lightbox]'));
  if (!viewer || !items.length) return;

  const stage    = document.getElementById('lightbox-stage');
  const image    = stage.appendChild(new Image()); // the file the page already has
  const imageHi  = stage.appendChild(new Image()); // the larger one, over it
  const caption  = document.getElementById('lightbox-caption');
  const counter  = document.getElementById('lightbox-counter');
  const announce = document.getElementById('lightbox-announce');
  const closeBtn = viewer.querySelector('.lightbox-close');
  const zoomBtn  = viewer.querySelector('.lightbox-zoom');
  const prevBtn  = viewer.querySelector('.lightbox-prev');
  const nextBtn  = viewer.querySelector('.lightbox-next');

  viewer.tabIndex = -1; // the viewer itself takes the focus when a photo opens, so no button wears a ring until Tab is used
  image.decoding = 'sync'; // drawn together with its frame, so stepping never blinks
  imageHi.alt = '';
  imageHi.className = 'lightbox-img-hi';

  // everything the viewer covers; it is made inert while a photo is open
  const page = Array.from(document.body.children).filter(function (el) {
    return el !== viewer && el.tagName !== 'SCRIPT';
  });
  const calm  = window.matchMedia('(prefers-reduced-motion: reduce)');
  const phone = Math.min(screen.width, screen.height) < 600;
  const FADE = 300; // ms, as in viewer.css

  let current = -1;     // index of the open photo, -1 while closed
  let opened = null;    // the photo that was clicked to get here, if one was
  let closeTimer = 0;

  function captionOf(item) { return item.querySelector('.gallery-caption'); }
  // The photos to step through, in the order they show, which a filter can change.
  // Forward can return to a photo the filter now hides; then it is all of them.
  function listWith(item) {
    const all = Array.from(document.querySelectorAll('[data-lightbox]'));
    const shown = all.filter(function (it) { return !it.classList.contains('gallery-hidden'); });
    return shown.includes(item) ? shown : all;
  }

  // a photo that fails to load shows its description instead
  image.addEventListener('error', function () { stage.classList.add('is-missing'); });

  // ---- files -----------------------------------------------------------
  // The file already on the page shows at once. The 4000px one (data-large)
  // fades in over it when it has loaded, if it is wanted.

  // currentSrc is empty until a lazy photo has loaded, so fall back to the WebP
  function pageFile(item) {
    return item.querySelector('img').currentSrc || item.querySelector('source').srcset.split(/[\s,]/)[0];
  }

  // Worth fetching when the photo is shown clearly larger than the page's file
  // can fill. A phone waits until someone zooms in.
  function wantsLarge(item) {
    const has = /-2560\./.test(pageFile(item)) ? 2560 : item.querySelector('img').getAttribute('width');
    return !phone && stage.offsetWidth * window.devicePixelRatio > has * 1.15;
  }

  const largeState = {}; // url -> 'loading' | 'done' | 'error'
  function largeShown() { return imageHi.classList.contains('is-hi') && imageHi.naturalWidth > 0; }

  function requestLarge(item) {
    const url = item.dataset.large;
    if (!url || largeShown()) return;
    if (largeState[url] === 'done') { showLarge(url, true); return; }
    if (largeState[url]) return;
    largeState[url] = 'loading';
    const loader = new Image();
    loader.onload = function () {
      largeState[url] = 'done';
      if (items[current] === item) showLarge(url, false);
    };
    loader.onerror = function () { largeState[url] = 'error'; };
    loader.src = url;
  }

  function showLarge(url, instant) {
    imageHi.src = url;
    // reveal once decoded so the fade never shows a half-painted image,
    // with a short ceiling in case decode() stalls (background tabs do that)
    let revealed = false;
    const reveal = function () {
      if (revealed) return;
      revealed = true;
      if (imageHi.getAttribute('src') !== url) return; // moved on meanwhile
      if (instant) imageHi.style.transition = 'none';
      imageHi.classList.add('is-hi');
      if (instant) { void imageHi.offsetWidth; imageHi.style.transition = ''; }
    };
    imageHi.decode().then(reveal, reveal);
    setTimeout(reveal, 300);
  }

  function clearLarge() {
    imageHi.style.transition = 'none';
    imageHi.classList.remove('is-hi');
    imageHi.removeAttribute('src');
    void imageHi.offsetWidth; // flush so the fade only applies from here on
    imageHi.style.transition = '';
  }

  // ---- zoom and pan ----------------------------------------------------
  let scale = 1, tx = 0, ty = 0;

  // the scale at which one image pixel maps to one device pixel
  function oneToOne() {
    const file = largeShown() ? imageHi : image;
    return (file.naturalWidth || stage.offsetWidth) / (stage.offsetWidth * window.devicePixelRatio);
  }
  function maxScale() { return Math.min(8, Math.max(2.5, oneToOne())); }
  // the photo's resting centre, in viewport coordinates
  function center() {
    return { x: stage.offsetLeft + stage.offsetWidth / 2, y: stage.offsetTop + stage.offsetHeight / 2 };
  }
  // keep the photo's edges outside the window while it is larger than it,
  // and centred on its resting spot while it is not
  function clampPan() {
    const c = center();
    const hw = stage.offsetWidth * scale / 2, hh = stage.offsetHeight * scale / 2;
    const vw = window.innerWidth, vh = window.innerHeight;
    tx = hw * 2 <= vw ? 0 : Math.min(hw - c.x, Math.max(vw - c.x - hw, tx));
    ty = hh * 2 <= vh ? 0 : Math.min(hh - c.y, Math.max(vh - c.y - hh, ty));
  }
  function applyTransform(animate) {
    stage.style.transition = animate && !calm.matches ? 'transform 260ms cubic-bezier(.2,.7,.2,1)' : 'none';
    stage.style.transform = 'translate(' + tx + 'px,' + ty + 'px) scale(' + scale + ')';
    const zoomed = scale > 1.001;
    // the arrows hide while zoomed, and would take the focus with them
    if (zoomed && (document.activeElement === prevBtn || document.activeElement === nextBtn)) zoomBtn.focus();
    viewer.classList.toggle('is-zoomed', zoomed);
    zoomBtn.setAttribute('aria-pressed', String(zoomed));
    zoomBtn.setAttribute('aria-label', zoomed ? 'Reset zoom' : 'Zoom in');
  }
  // zoom so that the point (px, py) stays where it is
  function zoomTo(next, px, py, animate) {
    next = Math.min(maxScale(), Math.max(1, next));
    const c = center();
    if (px == null) { px = c.x; py = c.y; }
    const k = next / scale;
    tx = px - c.x - (px - c.x - tx) * k;
    ty = py - c.y - (py - c.y - ty) * k;
    scale = next;
    clampPan();
    applyTransform(animate);
    if (scale > 1) requestLarge(items[current]);
  }
  function resetZoom(animate) {
    scale = 1; tx = 0; ty = 0;
    applyTransform(animate);
  }
  function toggleZoom(px, py) {
    if (scale > 1) resetZoom(true);
    else zoomTo(Math.max(2, oneToOne()), px, py, true);
  }
  function panBy(dx, dy) {
    tx += dx; ty += dy;
    clampPan();
    applyTransform(true);
  }

  // ---- open, step, close -----------------------------------------------
  function open(item) {
    const opening = current === -1;
    clearTimeout(closeTimer);
    current = items.indexOf(item);
    resetZoom(false);
    clearLarge();

    // The frame takes the photo's own shape and colour before its file arrives. The
    // photo before it is cleared, or it would wait there stretched to the new shape.
    stage.style.setProperty('--ar', item.style.getPropertyValue('--ar'));
    stage.style.setProperty('--tone', item.style.getPropertyValue('--tone'));
    stage.classList.remove('is-missing');
    image.removeAttribute('src');
    image.src = pageFile(item);
    image.alt = item.querySelector('img').alt;
    caption.replaceChildren.apply(caption, captionOf(item).cloneNode(true).childNodes);
    // one count for each photo looked at: see count.js. Nothing is sent where that script is blocked.
    if (window.goatcounter && goatcounter.count) goatcounter.count({ path: 'photo/' + address(item).slice(1), title: caption.textContent.trim(), event: true });

    const list = listWith(item);
    const at = list.indexOf(item);
    counter.textContent = list.length > 1 ? (at + 1) + ' / ' + list.length : '';
    // aria-disabled rather than disabled, so the button keeps the focus
    prevBtn.setAttribute('aria-disabled', String(at <= 0));
    nextBtn.setAttribute('aria-disabled', String(at >= list.length - 1));

    if (opening) {
      opened = null;
      viewer.style.transition = '';
      // hiding the scrollbar would shift the page, so hold its place
      document.body.style.paddingRight = window.innerWidth - document.documentElement.clientWidth + 'px';
      document.body.classList.add('viewer-open');
      page.forEach(function (el) { el.inert = true; });
      viewer.inert = false;
      viewer.classList.add('active');
      viewer.focus();
    }
    if (wantsLarge(item)) requestLarge(item);
    [list[at - 1], list[at + 1]].forEach(function (next) { // so stepping feels instant
      if (next) new Image().src = pageFile(next);
    });

    requestAnimationFrame(function () { // after the focus, so it is not talked over
      announce.textContent = caption.textContent + ', photo ' + (at + 1) + ' of ' + list.length + '. ' + image.alt;
    });
  }

  function step(by) {
    const list = listWith(items[current]);
    const next = list[list.indexOf(items[current]) + by];
    if (!next) return;
    open(next);
    rename(next);
  }

  function close(atOnce) {
    if (current === -1) return;
    const last = items[current];
    current = -1;
    if (atOnce) viewer.style.transition = 'none';
    viewer.classList.remove('active');
    document.body.classList.remove('viewer-open');
    document.body.style.paddingRight = '';
    page.forEach(function (el) { el.inert = false; });

    // come back to the last photo seen, while the viewer still covers the page
    const box = last.getBoundingClientRect();
    if (last !== opened && (box.top < 0 || box.bottom > window.innerHeight)) {
      window.scrollBy({ top: box.top + box.height / 2 - window.innerHeight / 2, behavior: 'instant' });
    }
    last.focus({ preventScroll: true });

    // until the fade ends, the viewer keeps catching clicks meant for it
    closeTimer = setTimeout(function () {
      viewer.inert = true;
      resetZoom(false);
      clearLarge();
      image.removeAttribute('src');
      announce.textContent = '';
    }, FADE);
  }

  // ---- addresses -------------------------------------------------------
  // An open photo has an address, such as /gallery/#R0003237. Opening one adds a
  // single step to the history and stepping only renames it, so Back always
  // closes the viewer and never leaves the page.
  function address(item) { return '#' + item.querySelector('img').getAttribute('src').match(/([\w-]+)\.\w+$/)[1]; }
  function addressed() {
    return items.find(function (item) { return address(item) === location.hash; });
  }

  function visit(item) {
    if (current !== -1) return;
    // the viewer puts the page back in place itself, so the browser must not,
    // until the visitor leaves the page: Safari looks at this after popstate
    history.scrollRestoration = 'manual';
    history.pushState({ viewer: true }, '', address(item));
    open(item);
    opened = item;
  }
  window.addEventListener('pagehide', function () { history.scrollRestoration = 'auto'; });

  // Renamed once stepping settles: Safari refuses a page that does it too often,
  // and holding an arrow key would.
  let renaming = 0;
  function rename(item) {
    clearTimeout(renaming);
    renaming = setTimeout(function () { history.replaceState(history.state, '', address(item)); }, 200);
  }

  let leaving = false; // a double click on Close must not go back twice
  function leave() {
    if (current === -1 || leaving) return;
    clearTimeout(renaming);
    if (history.state && history.state.viewer) { leaving = true; history.back(); return; }
    // arrived on a shared link: there is nothing to go back to
    history.replaceState(null, '', location.pathname + location.search);
    close();
  }

  window.addEventListener('popstate', function (e) {
    clearTimeout(renaming);
    leaving = false;
    const item = addressed();
    if (item) open(item);
    else close(e.hasUAVisualTransition); // a swipe back has already slid the page in
  });

  // ---- the photos on the page act as buttons ---------------------------
  items.forEach(function (item) {
    item.tabIndex = 0;
    item.setAttribute('role', 'button');
    // what is written, then what is in the picture
    item.setAttribute('aria-label', captionOf(item).textContent.trim() + ': ' + item.querySelector('img').alt);
    item.addEventListener('click', function (e) { lastClick = e.timeStamp; visit(item); });
    item.addEventListener('keydown', function (e) {
      if (e.key !== 'Enter' && e.key !== ' ') return;
      e.preventDefault();
      if (!e.repeat) visit(item);
    });
  });

  // ---- mouse -----------------------------------------------------------
  let ignoreClick = false; // the click that ends a drag, a pinch or a swipe
  function skipNextClick() {
    ignoreClick = true;
    setTimeout(function () { ignoreClick = false; }, 300);
  }

  // The photo zooms where it is clicked; the ground around it closes the viewer. The
  // second half of a double click or tap does nothing: the browser counts clicks
  // (detail), and taps are told by when they were made, since a busy phone may
  // handle them much further apart.
  let lastClick = -Infinity; // the last one that opened or zoomed a photo
  viewer.addEventListener('click', function (e) {
    if (current === -1 || ignoreClick || e.detail > 1 || e.timeStamp - lastClick < 300) return;
    if (stage.contains(e.target)) { lastClick = e.timeStamp; toggleZoom(e.clientX, e.clientY); }
    else if (e.target === viewer) leave();
  });
  closeBtn.addEventListener('click', leave);
  zoomBtn.addEventListener('click', function () { toggleZoom(); });
  prevBtn.addEventListener('click', function () { step(-1); });
  nextBtn.addEventListener('click', function () { step(1); });

  // wheel or trackpad pinch: zoom about the cursor. A pinch arrives as many small
  // wheel steps with Ctrl held; the cap is for a real wheel turned with Ctrl held.
  viewer.addEventListener('wheel', function (e) {
    if (current === -1) return;
    e.preventDefault();
    const by = e.ctrlKey ? Math.max(-25, Math.min(25, e.deltaY)) * 0.01
             : e.deltaY * (e.deltaMode === 1 ? 0.05 : 0.0015);
    zoomTo(scale * Math.exp(-by), e.clientX, e.clientY, false);
  }, { passive: false });

  // drag to pan while zoomed: mouse, pen or one finger
  let drag = null, pinch = null;
  stage.addEventListener('pointerdown', function (e) {
    if (scale <= 1 || pinch || (e.pointerType === 'mouse' && e.button !== 0)) return;
    drag = { id: e.pointerId, x: e.clientX, y: e.clientY, tx: tx, ty: ty, moved: false };
    try { stage.setPointerCapture(e.pointerId); } catch (_) {}
    stage.classList.add('is-panning');
    e.preventDefault();
  });
  stage.addEventListener('pointermove', function (e) {
    if (!drag || e.pointerId !== drag.id || pinch) return;
    const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (Math.abs(dx) + Math.abs(dy) > 4) drag.moved = true;
    tx = drag.tx + dx; ty = drag.ty + dy;
    clampPan();
    applyTransform(false);
  });
  function endDrag(e) {
    if (!drag || e.pointerId !== drag.id) return;
    if (drag.moved) skipNextClick();
    drag = null;
    stage.classList.remove('is-panning');
  }
  stage.addEventListener('pointerup', endDrag);
  stage.addEventListener('pointercancel', endDrag);

  // ---- touch: swipe to step, pinch to zoom -----------------------------
  let touchX = 0, touchY = 0;
  function spread(t) { return Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY); }
  viewer.addEventListener('touchstart', function (e) {
    if (e.touches.length === 2) {
      drag = null;
      stage.classList.remove('is-panning');
      pinch = { spread: spread(e.touches), scale: scale };
    } else if (e.touches.length === 1) {
      touchX = e.touches[0].clientX; touchY = e.touches[0].clientY;
    }
  }, { passive: true });
  viewer.addEventListener('touchmove', function (e) {
    if (!pinch || e.touches.length !== 2) return;
    e.preventDefault();
    const [a, b] = e.touches;
    zoomTo(pinch.scale * spread(e.touches) / pinch.spread, (a.clientX + b.clientX) / 2, (a.clientY + b.clientY) / 2, false);
  }, { passive: false });
  viewer.addEventListener('touchend', function (e) {
    if (pinch) { // over when both fingers are up, or the second would count as a swipe
      if (!e.touches.length) pinch = null;
      skipNextClick();
      return;
    }
    if (scale > 1 || current === -1) return;
    const dx = e.changedTouches[0].clientX - touchX, dy = e.changedTouches[0].clientY - touchY;
    if (Math.abs(dx) > 48 && Math.abs(dx) > Math.abs(dy) * 1.5) {
      skipNextClick();
      step(dx < 0 ? 1 : -1);
    }
  }, { passive: true });
  viewer.addEventListener('touchcancel', function () { pinch = null; }, { passive: true });

  // ---- keyboard --------------------------------------------------------
  const ARROWS = { ArrowLeft: [1, 0], ArrowRight: [-1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] };
  document.addEventListener('keydown', function (e) {
    if (current === -1 || e.altKey || e.ctrlKey || e.metaKey) return;
    const arrow = ARROWS[e.key];
    if (e.repeat && (e.key === 'Enter' || e.key === ' ')) { /* still held down from opening */ }
    else if (e.key === 'Escape') { if (scale > 1) resetZoom(true); else leave(); }
    else if (arrow && scale > 1) panBy(arrow[0] * window.innerWidth * 0.2, arrow[1] * window.innerHeight * 0.2);
    else if (e.key === 'ArrowLeft') step(-1);
    else if (e.key === 'ArrowRight') step(1);
    else if (e.key === '+' || e.key === '=') zoomTo(scale * 1.5, null, null, true);
    else if (e.key === '-') zoomTo(scale / 1.5, null, null, true);
    else if (e.key === '0') resetZoom(true);
    else if (e.key === 'Tab') {
      // stay inside the viewer, among the buttons that show
      const buttons = [closeBtn, zoomBtn, prevBtn, nextBtn].filter(function (b) {
        return getComputedStyle(b).visibility !== 'hidden';
      });
      // from the viewer itself, Tab goes to the first button and Shift+Tab to the last
      const at = Math.max(buttons.indexOf(document.activeElement), e.shiftKey ? 0 : -1);
      buttons[(at + (e.shiftKey ? -1 : 1) + buttons.length) % buttons.length].focus();
    } else return;
    e.preventDefault();
  });

  window.addEventListener('resize', function () {
    if (scale > 1) { clampPan(); applyTransform(false); }
  });

  // a shared link opens straight onto its photo
  const shared = addressed();
  if (shared) open(shared);
})();
