# Pulp: design for version 1

One idea: **a file's size is the thickness of a stack of paper, and your limit is a bar it has to fit under.**
A soft yellow pad presses the stack until it does, or it visibly doesn't. Everything else in the window stays quiet.

## Window
520 x 640, minimum 460 x 600, light and dark. Top to bottom: file name and page count in the title area; the stage; the
sentence "Make it under **2 MB**"; mode choices and the **Squeeze** button. The pad is the only bright colour.

## Thickness
- `src/geometry.ts` turns bytes into thickness for the stack, the bar, the previews and the results. Within one file it is a
  straight proportion, so before and after are to scale. Only the starting thickness is compressed between files (log-like).
- Anything too thin to see gets the same small minimum (3), whichever element it is. A limit above the file's own size
  slows down as it rises, so its bar always has a place in the window.
- The bar's underside sits a hair above the limit's own thickness, so a copy that meets the limit is always seen under it.
  A copy over the limit always stands at least 5 px above the bar.
- Thickness means file size, never page count. The page count stays in the title.
- The first page is real; the sheet edges are a drawn texture and do not count anything.

## The bar
- A bar on a stand, like a car park's height bar, in the plane of the stack's front face. Its sign says "Max 2 MB".
- Drag the bar or its sign, or focus the sign and use the arrow keys (Shift or Page for big steps): the number moves, and
  the number moves the bar. The sign is the slider for VoiceOver. It hangs outside the stack, so it can be grabbed at any height.
- Before a job, what is above the limit is veiled: that is what has to go. If even the smallest readable copy is thicker
  than the limit, a dashed line marks it: "smallest ~1.1 MB".
- Balanced, Smallest and Lossless have no bar. A dashed line around the stack and a dashed measure show the estimate
  ("about 4.8 MB"), with the part above veiled.
- The bar parts and slides away while the pad works, because depth then means work done, not size.

## Honest motion
- Reveal, about 1.2 s: the page stands in the box's place, lies back, and grows to its thickness while the size counts up.
  Controls work from the start, and pressing Squeeze cuts it short. From Finder's right-click it takes about 0.35 s and overlaps the job.
- The pad comes down; depth follows the engine's `fraction` through a spring. No timers that fake progress, never full depth
  before the result. The sides bulge and loose sheets tighten; a dashed outline keeps the old thickness.
- Done, fits: the pad lifts, the stack settles at its real thickness under the bar; old size on the left, new on the right.
- Over the limit: the stack stands above the bar, and the part above, the bar and the size take the over-limit colour.
  "Smallest readable copy: 3.1 MB. Your limit was 2 MB." Actions: Keep this copy, Change limit.
- No smaller copy: it springs back to its own thickness, "Already as small as it gets". Nothing to save.
- Cancel (button or Esc): the pad lets go at once from where it is; the stack springs back. "Original unchanged."
- Holding a finished stack shows its old thickness again; holding a waiting one presses it a little.
- Motion never delays work or the result text. Animation stops when at rest or hidden.
- Reduced motion: still stack, plain linear progress bar, crossfades, no pad.

## How it is drawn
One 2D canvas: `src/stage/stage.ts` (states and the loop), `stack.ts` (paper), `press.ts` (pad and base), `bar.ts` (limit),
`marks.ts` (measures and outlines), `paint.ts` (colours and kept pictures). Blurs, the pad and the sheet edges are painted
once and stamped. No SVG filters, no WebGL, no animation library.

## Controls
- The number: type it, drag it, or use arrow keys; unit MB or KB, in the engine's binary units (1 MB = 1,048,576 bytes),
  used consistently in every size shown. Presets 1, 2, 5, 10 and 20 MB.
  No preset claims to be a named service's limit.
- Default is Target size, 2 MB, or the last value used. If the file already fits, say so before running.
- Modes: Target size, Balanced, Smallest, Lossless, each with a one-line plain description.

## Estimates
The owner asked to see a size on every mode before squeezing, to choose by.

- Under each mode's name: "about 2.8 MB" when sampled, "4.7 MB" when the copy was really made, "3 to 4 MB" when a sample
  stays too uncertain, "no smaller" when nothing useful is saved. The line's place is kept from the start, so nothing moves.
- Target size says "Should fit", "Close call" or "Too small", and the line above the modes says why: the smallest readable
  copy, and that scanned text will probably drop below 300 dpi. It follows the number as it is dragged, from figures in hand.
- An estimate is never worded as a promise, and it never holds back a job.
- How: Lossless is always really run. When the pictures cost little to decode, the other modes are too, and choosing one
  hands over that copy at once. Otherwise some pages' pictures are encoded (heavy pages always, the rest spread evenly by
  kind until the scatter is within 5% or 2.5 s have gone) and a copy with stand-ins for the others is written to a counter,
  so fonts, text, shared streams and structure are measured, not guessed. See `compress::estimate`.
- One file at a time, three threads, low priority. A job, a new file or quitting stops it at once; it goes on afterwards.
- Several files: totals for each mode once every file is known ("2 of 5 files" until then). Locked files wait.

## Result
Old size, new size and percent saved. Text resolution is mentioned only if it fell below 300 dpi. Actions: **Save copy**
(beside the original), Save as, Compare, then Show in Finder once saved. Engine warnings, such as lost signatures, are shown.

**Compare:** original and new page with a draggable divider, zoom and page choice. It opens on the area that changed most,
found cheaply from renders of a few sampled pages, and says "Most changed area we found".

## Other states
- Empty: an empty page-shaped box that is itself the one button: "Drop a PDF here", "or click to choose",
  and near its foot "It never leaves this Mac". Drop on it (or anywhere in the window), or click it, or press Return or
  Space, to choose files. Hover darkens its edge; a press sinks its words. The mode control sits centred below; with the
  first file it slides left and Squeeze fades in (no slide with reduced motion). No looping motion.
- Finder right-click: skip the intro; load the file with the last settings and start squeezing at once.
- Password needed, wrong password, damaged file: plain words and a next step.
- Several files: a row of small stacks, each to its own thickness, with the one being pressed in the middle; finished ones move
  left with their old outline. A result row per file, cancel one or all, total saved.
  "Save copies" saves those that fit and says how many are over the limit; those are saved one by one from the list.
- Opening files while a finished copy is unsaved keeps that copy as a row, to save or discard. No dialog.

## Quality bar
Keyboard for everything, visible focus, VoiceOver names and a live status region, text contrast at least 4.5:1, nothing
clipped at minimum size, UI strings kept in one file. No sound in version 1. No tracking. The only network request is Check for Updates
(Pulp menu), made when the user asks: a plain GET of the latest release from GitHub, never automatic, no download.
Licences of everything inside travel in the app (Pulp menu, Acknowledgements).
