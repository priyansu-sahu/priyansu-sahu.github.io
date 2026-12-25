/* ============================================================
   Photography Portfolio — App JS
   ============================================================ */

// --- Theme Toggle ---
(function () {
  const toggle = document.querySelector('[data-theme-toggle]');
  const root = document.documentElement;

  // Priority: 1) saved preference, 2) system preference
  let theme;
  function readTheme() {
    let saved; try { saved = localStorage.getItem('theme'); } catch(e) {}
    theme = saved || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
    root.setAttribute('data-theme', theme);
    nameToggle();
  }
  readTheme();

  // Back can show a page the browser kept in memory, from before a switch made
  // on another page
  window.addEventListener('pageshow', function (e) {
    if (e.persisted) withoutTransitions(readTheme);
  });

  toggle && toggle.addEventListener('click', function () {
    theme = theme === 'dark' ? 'light' : 'dark';
    withoutTransitions(function () {
      root.setAttribute('data-theme', theme);
    });
    try { localStorage.setItem('theme', theme); } catch(e) {}
    nameToggle();
  });

  // A theme flip repaints colour, background and border on nearly everything at
  // once. Anything mid-transition smears instead of snapping, so mute them for
  // one frame.
  function withoutTransitions(apply) {
    const mute = document.createElement('style');
    mute.textContent = '*,*::before,*::after{transition:none !important}';
    document.head.appendChild(mute);
    apply();
    void document.body.offsetHeight; // force reflow so the swap lands muted
    requestAnimationFrame(function () {
      requestAnimationFrame(function () { mute.remove(); });
    });
  }

  function nameToggle() {
    if (toggle) toggle.setAttribute('aria-label', 'Switch to ' + (theme === 'dark' ? 'light' : 'dark') + ' mode');
  }
})();

// --- Gallery location filter ---
(function () {
  const bar = document.querySelector('.gallery-filter');
  if (!bar) return;
  const chips = Array.from(bar.querySelectorAll('[data-filter]'));
  const grid = document.querySelector('.gallery-full');
  const items = Array.from(grid.querySelectorAll('.gallery-item'));
  const rows = Array.from(grid.querySelectorAll('.row'));
  const announce = document.getElementById('gallery-announce');

  // On a filtered page, rows that are still whole stay as they are. What is left
  // of the others gathers in one last row, so no row stops short mid-page. On
  // phones the photos are a single column (gallery.css), so they keep their order.
  const paired = window.matchMedia('(min-width: 608px)');
  const members = rows.map(function (row) { return Array.from(row.children); });
  const loose = document.createElement('div');
  loose.className = 'row row--loose';
  grid.append(loose);

  // On phones the places sit on one row that scrolls sideways (gallery.css).
  // Fade whichever edge still has places beyond it, and keep the selected
  // place in view. Where the places wrap instead, there is nothing to scroll
  // and all of this does nothing.
  let gutter = 0, lastWidth = 0, touched = false, fadeRaf = 0;

  function fades() {
    const max = bar.scrollWidth - bar.clientWidth;
    // clamped: iOS reports positions past either end while the row bounces
    const x = Math.max(0, Math.min(bar.scrollLeft, max));
    bar.style.setProperty('--fade-start', Math.min(x, gutter).toFixed(1) + 'px');
    bar.style.setProperty('--fade-end', Math.max(0, Math.min(max - x, gutter * 2)).toFixed(1) + 'px');
  }

  function measure() {
    gutter = parseFloat(getComputedStyle(bar).paddingLeft) || 0;
    lastWidth = bar.clientWidth;
    fades();
  }

  function reveal(chip, smooth) {
    const max = bar.scrollWidth - bar.clientWidth;
    if (!chip || max <= 0) return;
    const inset = gutter * 2; // clear of the fade, with a glimpse of the next place
    const b = bar.getBoundingClientRect();
    const c = chip.getBoundingClientRect();
    let dx = 0;
    if (c.left < b.left + inset) dx = c.left - (b.left + inset);
    else if (c.right > b.right - inset) dx = c.right - (b.right - inset);
    const to = Math.max(0, Math.min(bar.scrollLeft + dx, max));
    if (Math.abs(to - bar.scrollLeft) < 1) return;
    const calm = window.matchMedia && matchMedia('(prefers-reduced-motion: reduce)').matches;
    bar.scrollTo({ left: to, behavior: smooth && !calm ? 'smooth' : 'auto' });
  }

  bar.addEventListener('scroll', function () {
    cancelAnimationFrame(fadeRaf);
    fadeRaf = requestAnimationFrame(fades);
  }, { passive: true });
  ['pointerdown', 'wheel'].forEach(function (type) {
    bar.addEventListener(type, function () { touched = true; }, { passive: true });
  });

  let place = 'all';

  function apply(loc, push) {
    place = loc;
    let shown = 0;
    items.forEach(function (it) {
      const show = loc === 'all' || it.getAttribute('data-loc') === loc;
      it.classList.toggle('gallery-hidden', !show);
      if (show) shown++;
    });
    rows.forEach(function (row, i) {
      const left = members[i].filter(function (it) { return !it.classList.contains('gallery-hidden'); });
      if (row.children.length < members[i].length) row.append.apply(row, members[i]);
      if (paired.matches && left.length < members[i].length) loose.append.apply(loose, left);
    });
    chips.forEach(function (c) {
      const active = c.getAttribute('data-filter') === loc;
      c.classList.toggle('is-active', active);
      c.setAttribute('aria-pressed', active ? 'true' : 'false');
    });
    reveal(bar.querySelector('.filter-chip.is-active'), push !== false);
    // the grid changes silently otherwise — nothing tells a screen reader
    if (announce && push !== false) {
      announce.textContent = shown + (shown === 1 ? ' photo' : ' photos') +
        (loc === 'all' ? '' : ' from ' + loc);
    }
    if (push !== false) {
      if (loc === 'all') history.replaceState(null, '', location.pathname + location.search);
      else history.replaceState(null, '', address(loc));
    }
  }

  // choosing the active place again brings everything back
  chips.forEach(function (c) {
    const loc = c.getAttribute('data-filter');
    c.addEventListener('click', function () {
      apply(loc === place ? 'all' : loc, true);
      // one count for each place chosen: see count.js
      if (place !== 'all' && window.goatcounter && goatcounter.count) goatcounter.count({ path: 'place/' + place, title: place, event: true });
    });
  });

  // a place's own address, such as /gallery/#east-sussex
  function address(loc) { return '#' + encodeURIComponent(loc.replace(/ /g, '-')); }
  function linked() {
    const chip = chips.find(function (c) { return address(c.getAttribute('data-filter')) === location.hash; });
    return chip && chip.getAttribute('data-filter');
  }
  measure();
  apply(linked() || 'all', false);

  // Back can return to a place, for instance after a reload with one of its photos open
  window.addEventListener('popstate', function () {
    if (linked() && linked() !== place) apply(linked(), false);
  });

  // turning the screen can change a column into rows and back
  paired.addEventListener('change', function () { apply(place, false); });

  // Widths change when the screen turns or the label font arrives, so put
  // the selected place back in view then. A phone also fires resize as its
  // toolbar slides away mid-scroll; the row's width is unchanged then and a
  // row moved by hand is left where it is.
  window.addEventListener('resize', function () {
    if (bar.clientWidth === lastWidth) return;
    measure();
    reveal(bar.querySelector('.filter-chip.is-active'), false);
  });
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(function () {
      measure();
      if (!touched) reveal(bar.querySelector('.filter-chip.is-active'), false);
    });
  }
})();

// --- Photos fade in over their placeholder colour ---
// A photo is only hidden once this script is running, so nothing stays
// invisible if it never does. One that fails to load shows its description.
document.querySelectorAll('.gallery-item img').forEach(function (img) {
  const done = function () {
    img.classList.remove('is-loading');
    if (!img.naturalWidth) img.closest('.gallery-item').classList.add('is-missing');
  };
  if (img.complete) { done(); return; }
  if (img.loading === 'lazy') img.classList.add('is-loading');
  img.addEventListener('load', done, { once: true });
  img.addEventListener('error', done, { once: true });
});

// --- A post read to its end ---
// One count when "back to writing" comes into view: see count.js. That script
// loads on its own, so a post short enough to show its end at once waits for it.
(function () {
  const end = document.querySelector('.article-back');
  if (!end || !('IntersectionObserver' in window)) return;
  const title = document.querySelector('.article-title');
  const send = function () {
    if (window.goatcounter && goatcounter.count) {
      goatcounter.count({ path: 'read/' + location.pathname.split('/').filter(Boolean).pop(), title: title ? title.textContent.trim() : document.title, event: true });
    }
  };
  const watch = new IntersectionObserver(function (entries) {
    if (!entries.some(function (entry) { return entry.isIntersecting; })) return;
    watch.disconnect();
    if (document.readyState === 'complete') send();
    else window.addEventListener('load', send, { once: true });
  });
  watch.observe(end);
})();
