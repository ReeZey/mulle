# 3DS resolution preview

`preview-3ds.html` (served next to `play.html`) runs the game in DirPlayer and mirrors the stage live onto a mock 3DS at real pixel counts. Open <http://localhost:8642/preview-3ds.html>.

## Why it fits well

- The stage is **640×480**. The 3DS bottom screen is **320×240**, exactly half, with the same 4:3 shape. Every 2×2 block of stage pixels becomes one 3DS pixel. Nothing is cropped, letterboxed or scaled by an odd factor.
- The bottom screen is the touch screen, and the game is point and click, so a stylus can replace the mouse directly. The preview forwards taps on the mock bottom screen to the real stage (at 2× coordinates). Logging in, skipping the intro and walking garage → junk yard all work from it.
- The top screen (400×240, not touch) is free for something else. The preview offers:
  - a 1:1 crop of the stage that follows the cursor (a magnifier at full detail);
  - the whole stage pillarboxed (320×240 + 40 px bars);
  - the whole stage stretched to 400 wide;
  - off.

## How it looks (checked on login, intro, garage and junk yard)

- The hand-painted backgrounds survive halving well. The *Mulle Meck* title, Mulle, the truck and the junk-yard parts are all clearly recognisable.
- Small text suffers most: the login name list and the intro credits become hard to read. Speech is audio, so little else depends on text.
- Hit targets halve too. Junk-yard parts end up around 10–25 px, which is fine for a stylus but tight for a finger.
- Smooth (2×2 area average) looks clearly better than nearest neighbour, which drops thin outlines.

## How the mirror works

- DirPlayer draws the stage with WebGL2 without `preserveDrawingBuffer`. A read between draws returns transparent pixels.
- So the preview patches the iframe's `HTMLCanvasElement.prototype.getContext` on page load, adding `preserveDrawingBuffer: true` for the stage canvas (`data-dp-stage`). The stage context is created only when a movie loads, so the patch is always in time.
- It then copies the stage each animation frame. The player itself is unchanged.
- The hardware cursor (compat row 19) is CSS, so it doesn't appear in the mirror. On a real 3DS there would be no cursor anyway.
