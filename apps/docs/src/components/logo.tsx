import { useEffect, useRef } from 'react';

/** The drawing of brand/logos/auris-dark.svg, in parts that can move. A test compares the two. */
export const drawing = {
  shell: 'M 31 0 H 77 C 75 11 84 18 94 18 H 100 V 78 C 100 94 88 106 72 106 H 28 C 12 106 0 94 0 78 V 31 C 0 14 14 0 31 0 Z M 36 22 C 27 22 21 29 21 37 V 69 C 21 78 27 84 36 84 H 64 C 73 84 79 78 79 69 V 37 C 79 29 73 22 64 22 Z',
  core: 'M 36 57 H 43 C 46.5 57 49 60 49 63 V 70 C 49 74 46.5 76 43 76 H 36 C 32.5 76 30 73.5 30 70 V 63 C 30 60 32.5 57 36 57 Z',
  a: 'M 668 241 C 721 241 770 276 770 334 V 405 C 770 421 759 432 744 432 C 731 432 721 423 718 411 C 704 425 687 432 665 432 C 611 432 568 389 568 337 C 568 283 613 241 668 241 Z M 668 291 C 643 291 625 310 625 337 C 625 362 644 382 668 382 C 694 382 714 362 714 337 C 714 310 694 291 668 291 Z',
  u: 'M 789 270 C 789 255 801 244 816 244 C 831 244 843 255 843 270 V 337 C 843 365 858 383 881 383 C 905 383 920 365 920 337 V 270 C 920 255 932 244 947 244 C 962 244 974 255 974 270 V 338 C 974 400 938 433 881 433 C 824 433 789 399 789 338 Z',
  r: 'M 992 330 C 992 277 1027 244 1080 244 H 1097 C 1112 244 1123 255 1123 270 C 1123 285 1112 296 1097 296 H 1080 C 1060 296 1047 310 1047 332 V 405 C 1047 421 1035 432 1020 432 C 1004 432 992 421 992 405 Z',
  s: 'M 1302 242 C 1327 242 1354 250 1369 264 C 1382 276 1380 294 1367 301 C 1357 307 1347 301 1336 295 C 1325 289 1312 286 1300 286 C 1289 286 1281 290 1281 298 C 1281 307 1297 314 1316 321 C 1353 333 1380 346 1380 378 C 1380 412 1349 435 1299 435 C 1270 435 1242 426 1225 410 C 1213 399 1217 383 1227 375 C 1238 366 1248 372 1260 379 C 1274 386 1287 390 1302 390 C 1313 390 1319 385 1319 378 C 1319 369 1307 365 1284 357 C 1246 344 1222 330 1222 298 C 1222 263 1254 242 1302 242 Z',
};

/** The `data-play` sequences in styles/site.css. Each ends within a second. */
const sequences = 6;
const length = 1000;
const rest = 180;

/**
 * The name of the family. While its link is hovered, or has the focus of a keyboard, it plays one
 * sequence after the other, and never the same one twice in a row.
 */
export function LivingLogo() {
  const logo = useRef<SVGSVGElement>(null);
  useEffect(() => {
    const mark = logo.current;
    const link = mark?.closest('a');
    if (!mark || !link) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const wanted = () => link.matches(':hover, :focus-visible');
    const play = (last = 0) => {
      const next = last ? ((last + Math.floor(Math.random() * (sequences - 1))) % sequences) + 1 : 1;
      mark.dataset.play = String(next);
      timer = setTimeout(() => {
        delete mark.dataset.play;
        timer = setTimeout(() => {
          timer = undefined;
          if (wanted()) play(next);
        }, rest);
      }, length);
    };
    const start = () => {
      if (timer || !wanted() || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
      play();
    };
    link.addEventListener('pointerenter', start);
    link.addEventListener('focus', start);
    return () => {
      link.removeEventListener('pointerenter', start);
      link.removeEventListener('focus', start);
      clearTimeout(timer);
      delete mark.dataset.play;
    };
  }, []);
  return (
    <svg ref={logo} className="au-living-logo" viewBox="0 0 1220 380" role="img" aria-label="Auris">
      <g transform="translate(0 10) scale(3.4)">
        <g className="glyph">
          <path className="shell" fillRule="evenodd" d={drawing.shell} />
          <path className="core" d={drawing.core} />
        </g>
      </g>
      <g className="letters" transform="translate(-166 -112)">
        <path fillRule="evenodd" d={drawing.a} />
        <path d={drawing.u} />
        <path d={drawing.r} />
        <g>
          <circle className="dot" cx="1170" cy="197.5" r="29.5" />
          <rect x="1143" y="245" width="56" height="187" rx="28" />
        </g>
        <path d={drawing.s} />
      </g>
    </svg>
  );
}
