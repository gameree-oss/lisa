---
name: lisa
description: "Draw pictures with Lisa: 3D renders, icons, logos, game UI, characters, items, sprites, pixel art, thumbnails and illustrations, as PNG files, also with the user's own images in them. Use it whenever the user asks to draw, render, design or change a picture, or works with .lconf files."
---

# Drawing with Lisa

Describe the picture in a `.lconf` file, draw it with `lisa`, look, fix, export. This page is enough for nearly everything. `lisa docs` has every detail, so only search it for what's missing here (`lisa docs | grep -A8 bevel`).

If `lisa` isn't there: `cargo install --git https://github.com/gameree-oss/lisa --locked`, or a download from https://github.com/gameree-oss/lisa/releases.

## Work fast

1. Pick 3D or flat. **Use a `model` for anything with volume**: characters, items, vehicles, buildings, game icons, "render", "tilted". Lisa does all light, shadow and reflection, so it's shorter to write and looks better. Use flat shapes for logos, UI, text, patterns and pixel art.
2. Write the whole picture at once. Aim for 20 to 60 short lines. Let groups pass `color` and `material` down, draw one half and `mirror` it, `repeat` what repeats.
3. `lisa look FILE`, and open the PNG it prints with Read.
4. List everything that's wrong, fix all of it in **one** edit, and look again. Usually 2 looks are enough, at most 4. Look closer (`--part NAME`) only when you can't tell.
5. `lisa export FILE`. Tell the user where the `.lconf` and the PNG are.

Never call a picture done without having looked at its last version. For changes, edit only the lines that matter (`lisa parts FILE` finds them) and don't rewrite the file.

## The format

```lconf
canvas: 1024, 1024
origin: center              // 0, 0 is the middle
background: radial(#4a5a8a, #1a1f38)
export: "robot.png", 512

red = #ff4d5e               // a named value

model robot {
  size: 860
  view: 30, 15
  floor: shadow
  group { color: red; smooth: 10
    box body { size: 90, 80, 70; round: 20 }
    limb arm { points: (48, 20), (80, 0, 10), (76, -34, 26); width: 26, 22, 24; mirror: x }
  }
  box head { at: 0, 74; size: 84, 64, 64; round: 18; color: #e8ecf5 }
  ball eye { at: 20, 76, 32; r: 9; color: #35d0ff; material: light; mirror: x }
}
```

`key: value` sets, `name = value` names, `kind name { }` is an object. One entry per line, or `;` between them. What's written later goes on top.

## 3D: `model`

y goes **up**, z towards the viewer, any units: it's scaled to fit `size`. Things sit around their center.

- Settings: `size: 900` or `w, h`. `view: turn, tilt` (30, 18 is from the right and above) or `front`, `side`, `back`, `top`, `iso`, `hero`. `lens: 25` (0 is flat like isometric, 60 is dramatic). `light: -40, 50, #fff0dc` (from the left, up, color). `rim: #ff7a4a` (light from behind). `floor: shadow`. `style: toon` for a cartoon with ink lines, `ink: 8, #2a1013` for the lines alone.
- `ball { r: 30 }` or `r: x, y, z`. `box { size: w, h, d; round: 5 }`. `cylinder { r: 20; height: 50; round: 3 }`, `r: 20, 0` is a cone. `donut { r: 40, 6 }` stands up like a wheel.
- `limb { points: (x, y, z), ...; width: 30, 20, 2 }`: a smooth, tapered tube. For arms, legs, horns, tails, cables, fingers.
- `slab { depth: 12; round: 3; ... }`: any flat shapes, `text` or `image` in it, made thick. In it y goes down. Without a `color` it keeps theirs. For blades, shields, letters, signs, wings.
- `lathe { points: (0, 0), (40, 0), (30, 80), (0, 80); round: 6 }`: an outline as (distance from the middle, height), spun around. For bottles, vases, chess pieces, wheels, columns.
- `group { smooth: 12; ... }` melts its parts into one, for bodies and faces. `cut { ball { ... } }` in a group takes away.
- Everywhere: `at: x, y, z`. `rotate: x, y, z` or `rotate: z=20` (90 around x lays a donut flat). `scale: 1.5`. `mirror: x`. `repeat: 8, rotate=45` (around y; also `x=`, `y=`, `z=`). `hidden: true`.
- `color:` a color or a paint, seen from the front. `material:` `plastic`, `matte`, `skin`, `metal`, `stone`, `wood`, `cloth`, `glass`, `light` (glows). `shine: 80%`.

Faces: melt the head with `smooth`, then push eyes a little out of the surface. Make parts touch or overlap, since gaps look broken. Characters look best with a large head and hands. Turn the view 20 to 40 degrees, and don't look from straight ahead.

## Flat

y goes **down**. Angles: 0 right, 90 down.

- `circle { r: 50 }` or `r: 50, 30`. `rect { size: 200, 90; radius: 20 }`. `star { tips: 5; r: 50, 24; round: 4 }`. `ngon { sides: 6; r: 50 }`. `ring { r: 50, 35 }`. `poly { points: (0, 0), ...; round: 8 }`. `blob { points }` is smooth and closed, `curve { points }` a smooth line, `brush { points; width: 2, 20, 4 }` a tapered one. `path { d: "M..." }`. `text { text: "HI"; font: "Noto Sans"; weight: 900; size: 90 }`.
- Objects **in** a shape are painted onto it and stay inside. In a `group`, `inside { }` does that, `cut { }` takes away and `mask { }` keeps.
- `fill:` color, `linear(a, b, angle=90)`, `radial(a, b, at=(-0.3, -0.4))`, `noise(a, b, size=40)`, `stripes(a, b)`, `dots(a, b)`, `image("photo.jpg")`. `stroke: #000, 8`.
- Colors: `lighten(c, 20%)`, `darken`, `saturate`, `hue(c, 30)`, `alpha(c, 50%)`, `mix(a, b)`.
- `at`, `rotate`, `scale`, `mirror: x`, `repeat: 8, rotate=45`, `opacity: 50%`, `blend: multiply`.
- Effects, also on a whole `model`, in order: `outline: 14, #2a1030`, `shadow: 0, 20, 30, #0008`, `glow: 30, #fc0`, `bevel: 20`, `extrude: 0, 20, #800`, `inner_shadow`, `blur: 8`, `grain`, `roughen`, `adjust: saturation=20%`.

## The user's images

Images (PNG, JPG, WebP, GIF) have to be next to the `.lconf`, so `cp` them there. When the user pasted one into the chat and you have no file for it, `lisa paste photo.png` saves it from their clipboard.

- `image { file: "logo.png"; size: 400 }`. `cutout: 10%` clears a plain background.
- Cropped into any shape: `circle { r: 200; fill: image("me.jpg") }`.
- In 3D: `slab { depth: 16; round: 4; image { file: "logo.png"; size: 90; cutout: 10% } }`, or `color: image("skin.png")` on a solid.
- To draw something like it, look at it with Read, then check with `lisa look FILE --compare photo.png`.

## Repeated and shared things

`object gem { color = #f00; ball { r: 9; color: color } }` defines one, `gem { at: 5, 0; color = #0f0 }` uses it. `use "gems.lconf"` takes them from another file. `--set 'red=#0af' -o blue.png` tries another value without changing the file.

Icons: add an `outline` in a dark version of the main color, and check `lisa look FILE --sizes`.
