---
name: lisa
description: "Draw pictures with Lisa: icons, logos, game UI, buttons, sprites, pixel art, thumbnails, badges and stylized illustrations, as PNG files. Use it whenever the user asks to draw, design or change a picture, or works with .lconf files."
---

# Drawing with Lisa

You describe a picture in a `.lconf` file, `lisa` draws it, and you look at it and make it better. The file stays, so any part of the picture can be changed later.

Run `lisa docs` first and read all of it. It's the whole format. If `lisa` isn't installed, tell the user to install it with `cargo install --git https://github.com/gameree-oss/lisa`.

## How to work

1. **Decide.** Before writing, settle what's shown, the style, 3 to 5 colors, and where the light comes from (usually the top left). Give the colors names at the top of the file.
2. **Block it out.** Draw only the big shapes, with flat colors. Use `origin: center`, and name every part. Run `lisa look FILE`, then open the PNG it prints with the Read tool.
3. **Fix the outline first.** Is it clear what it is? Does it fill the canvas, with a little room around it? Details can't save a weak outline.
4. **Add form.** Gradients, then shading and shine as objects in the shapes, then `bevel`, `shadow` and `outline`.
5. **Add details**, only where people look first.
6. **Check it**, fix what you find, and check again. Then run `lisa export FILE`.

Look after every step, not only at the end. Never say that a picture is done, or describe it, without having looked at its last version.

## Ways to look

| Command | For |
| --- | --- |
| `lisa look FILE` | The whole picture. Checkers mean it's clear there |
| `lisa look FILE --part sword.handle --grid` | Up close, with coordinates to correct places by |
| `lisa look FILE --only sword` | One part, without what's around it |
| `lisa look FILE --sizes` | Icons: is it still clear at 32 pixels, on dark and on light? |
| `lisa look FILE --gray` | Do the parts stand out without color? |
| `lisa look FILE --compare REF.png` | Next to a picture it should look like |
| `lisa parts FILE` | Where every part ended up, and its line in the file |

When you look, search for what's wrong: parts that don't touch or stick out, things off center, parts that blend into each other, uneven gaps, shadows that point different ways, text that's hard to read. Name the worst one, fix it, look again. Two or three rounds are normal.

## What makes it good

- **Few, large shapes.** A simple icon with good light beats a busy one.
- **Contrast between neighbors.** Make parts that touch clearly lighter or darker than each other.
- **Shift the color, not only the light.** Shadows look better a little darker and cooler or redder: `hue(darken(c, 25%), -15)`.
- **One light.** Bright on the side it comes from, dark on the other, shadows away from it.
- **Curves through few points.** 5 to 9 are enough for a `blob`. More make it bumpy.
- **Symmetry with `mirror: x`.** Draw one half, then add something small that breaks it, like a shine.
- **Game icons and UI** like a dark `outline` in a deep version of the main color instead of black, a `bevel`, strong colors and a shine at the top.
- **Flat logos** want 2 to 4 colors, no bevels and even gaps.
- Text should name a `font` from `lisa fonts`. Other computers may not have it, so keep the exported PNG.

## Changing a picture

Change only what was asked, in the lines `lisa parts` points to, and keep the rest as it is. To show choices, use `--set 'color=#f00' -o red.png` instead of copying the file. Repeated things belong in an `object`, and shared ones in a file of their own that others `use`.

Give the user the paths of the `.lconf` and the exported PNG.
